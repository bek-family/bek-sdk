//! Pictures that move (`moving`): each drawn on a thread beside the app's,
//! frame by frame as it is due and seen, and put in the place of the one
//! before it, the app not run for it. The next frame is asked for only once
//! the last one is there: what cannot keep up passes frames over, and never
//! falls behind.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use bek_moving::{Frame, Manner, Player};
use page::Images;
use render::Bitmap;

use crate::bindings::bek::phone::moving;
use crate::state::AppState;

/// How many bytes of the frames of those that begin again an app has kept.
const KEPT: usize = 24 << 20;
/// How far one goes on at most at once: not seen for a while, it goes on
/// from where it was.
const FARTHEST: Duration = Duration::from_millis(500);

type Waker = Arc<dyn Fn() + Send + Sync>;

/// What is asked of the thread that draws them.
enum Ask {
    /// The first frame of a new one, drawn so large.
    Play(u32, Vec<u8>, u32, Manner),
    /// The frame so many ms on.
    Next(u32, u32),
    Stop(u32),
}

/// A frame drawn, of the picture of that number, and in how many ms another
/// is due; nothing for one that cannot be drawn.
type Drawn = (u32, Option<(Bitmap, Option<u32>)>);

struct Drawing {
    asks: Sender<Ask>,
    drawn: Receiver<Drawn>,
}

/// One that moves.
struct Playing {
    picture: u32,
    /// When its last frame was put in its place.
    shown: Instant,
    next: Next,
}

/// The frame after the one shown.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    Due(Instant),
    /// Asked for, and not there yet.
    Asked,
    /// It rests: there is none.
    None,
}

/// The pictures of an app that move.
#[derive(Default)]
pub struct Moves {
    drawing: Option<Drawing>,
    playing: Vec<Playing>,
    /// Whether a frame is drawn that was not taken.
    moved: Arc<AtomicBool>,
    /// The numbers of the app's pictures that are seen.
    pub seen: Vec<u32>,
}

impl Moves {
    pub fn moved(&self) -> bool {
        self.moved.load(Ordering::Acquire)
    }

    /// Whether one asked for is not there yet.
    pub fn draws(&self) -> bool {
        self.playing.iter().any(|it| it.next == Next::Asked)
    }

    pub fn due(&self) -> Option<Instant> {
        let seen = self.playing.iter().filter(|it| self.seen.contains(&it.picture));
        let due = seen.filter_map(|it| match it.next {
            Next::Due(at) => Some(at),
            Next::Asked | Next::None => None,
        });
        due.min()
    }

    /// The frames drawn put in their places, and those due by `now` of the
    /// ones seen asked for; whether there were any drawn.
    pub fn go_on(&mut self, images: &mut Images, now: Instant) -> bool {
        self.moved.store(false, Ordering::Release);
        let Some(drawing) = &self.drawing else {
            return false;
        };
        let mut any = false;
        for (picture, frame) in drawing.drawn.try_iter() {
            let playing = self.playing.iter_mut().find(|it| it.picture == picture);
            let Some(playing) = playing else {
                continue;
            };
            playing.next = Next::None;
            if let Some((bitmap, next)) = frame {
                let due = next.map(|next| now + Duration::from_millis(next.into()));
                playing.next = due.map_or(Next::None, Next::Due);
                playing.shown = now;
                any |= images.replace(picture, bitmap);
            }
        }
        for playing in self.playing.iter_mut().filter(|it| self.seen.contains(&it.picture)) {
            if matches!(playing.next, Next::Due(due) if due <= now) {
                playing.next = Next::Asked;
                let on = now.saturating_duration_since(playing.shown).min(FARTHEST);
                // A thread that is gone draws no more.
                let _ = drawing.asks.send(Ask::Next(playing.picture, on.as_millis() as u32));
            }
        }
        any
    }

    /// The picture of that number, if it moves, moves no more.
    pub fn stop(&mut self, picture: u32) {
        let playing = self.playing.len();
        self.playing.retain(|it| it.picture != picture);
        if let Some(drawing) = self.drawing.as_ref().filter(|_| self.playing.len() < playing) {
            let _ = drawing.asks.send(Ask::Stop(picture));
        }
    }

    /// Whether the picture of that number is being drawn from here on.
    fn play(
        &mut self,
        picture: u32,
        (bytes, side): (Vec<u8>, u32),
        manner: Manner,
        waker: Waker,
    ) -> bool {
        if self.drawing.is_none() {
            self.drawing = drawing(Arc::clone(&self.moved), waker);
        }
        let ask = Ask::Play(picture, bytes, side, manner);
        let begun = self.drawing.as_ref().is_some_and(|it| it.asks.send(ask).is_ok());
        if begun {
            self.playing.push(Playing { picture, shown: Instant::now(), next: Next::Asked });
        }
        begun
    }
}

/// The thread that draws an app's begun; it ends with the app.
fn drawing(moved: Arc<AtomicBool>, waker: Waker) -> Option<Drawing> {
    let (asks, asked) = mpsc::channel();
    let (done, drawn) = mpsc::channel();
    let spawned = thread::Builder::new().name("moving".to_owned()).spawn(move || {
        let (mut players, mut room) = (HashMap::new(), KEPT);
        for ask in asked {
            let Some((picture, frame)) = answered(ask, &mut players, &mut room) else {
                continue;
            };
            if done.send((picture, frame.and_then(shown))).is_err() {
                return;
            }
            moved.store(true, Ordering::Release);
            waker();
        }
    });
    spawned.ok().map(|_| Drawing { asks, drawn })
}

/// What `ask` asks drawn, if it asks for a frame.
fn answered(
    ask: Ask,
    players: &mut HashMap<u32, Player>,
    room: &mut usize,
) -> Option<(u32, Option<Frame>)> {
    match ask {
        Ask::Play(picture, bytes, side, manner) => {
            let mut player = Player::open(bytes, side, manner);
            let frame = player.as_mut().and_then(|player| player.on(0, room));
            players.extend(player.map(|player| (picture, player)));
            Some((picture, frame))
        }
        Ask::Next(picture, on) => {
            Some((picture, players.get_mut(&picture).and_then(|player| player.on(on, room))))
        }
        Ask::Stop(picture) => {
            *room += players.remove(&picture).map_or(0, |player| player.held());
            None
        }
    }
}

fn shown(frame: Frame) -> Option<(Bitmap, Option<u32>)> {
    let bitmap = Bitmap::from_premultiplied(frame.width, frame.height, frame.pixels)?;
    Some((bitmap, frame.next))
}

impl moving::Host for AppState {
    fn play(
        &mut self,
        bytes: Vec<u8>,
        side: u32,
        manner: moving::Manner,
    ) -> wasmtime::Result<Result<u32, String>> {
        let manner = match manner {
            moving::Manner::Ever => Manner::Ever,
            moving::Manner::Once => Manner::Once,
            moving::Manner::Still => Manner::Still,
        };
        Ok(self.play((bytes, side), manner).map_err(str::to_owned))
    }

    fn stop(&mut self, picture: u32) -> wasmtime::Result<()> {
        self.moves.stop(picture);
        self.images.remove(picture);
        Ok(())
    }
}

impl AppState {
    fn play(&mut self, (bytes, side): (Vec<u8>, u32), manner: Manner) -> Result<u32, &'static str> {
        const FULL: &str = "past the pixels an app may hold";
        let Some((width, height)) = bek_moving::sides(&bytes, side) else {
            return Err("no picture that moves, or too large a one");
        };
        // Where time stands still it is as it begins, at once.
        if self.context.fixed_millis.is_some() {
            let player = Player::open(bytes, side, Manner::Still);
            let frame = player.and_then(|mut player| player.on(0, &mut 0));
            let bitmap = frame.and_then(shown).ok_or("it cannot be read")?.0;
            return self.shown(bitmap, 0).ok_or(FULL);
        }
        let clear = vec![0; width as usize * height as usize * 4];
        let clear = Bitmap::from_premultiplied(width, height, clear).ok_or(FULL)?;
        let picture = self.shown(clear, 0).ok_or(FULL)?;
        let waker = self.fetches.waker();
        if self.moves.play(picture, (bytes, side), manner, waker) {
            Ok(picture)
        } else {
            self.images.remove(picture);
            Err("nothing can be drawn now")
        }
    }
}

#[cfg(test)]
mod tests {
    use moving::Host;

    use super::*;
    use crate::calls::tests::state;

    /// A square drawing a second long whose box goes from side to side.
    const DOT: &str = r#"{"w":10,"h":10,"fr":30,"ip":0,"op":30,"layers":[{"ty":4,"ip":0,"op":30,
        "ks":{"p":{"k":[{"t":0,"s":[2,5],"o":{"x":0.3,"y":0.3},"i":{"x":0.7,"y":0.7}},
        {"t":30,"s":[8,5]}]}},"shapes":[{"ty":"rc","p":{"k":[0,0]},"s":{"k":[4,4]}},
        {"ty":"fl","c":{"k":[1,0,0,1]},"o":{"k":100}}]}]}"#;

    /// Until a frame is drawn, and put in its place at `now`.
    fn drawn(app: &mut AppState, now: Instant) -> bool {
        let until = Instant::now() + Duration::from_secs(10);
        while !app.moves.moved() && Instant::now() < until {
            thread::sleep(Duration::from_millis(1));
        }
        app.moves.go_on(&mut app.images, now)
    }

    fn play(app: &mut AppState, manner: moving::Manner) -> u32 {
        Host::play(app, DOT.into(), 20, manner).unwrap().unwrap()
    }

    #[test]
    fn one_that_is_seen_goes_on_frame_by_frame_and_one_that_is_not_rests() {
        let mut app = state(&[]);
        let picture = play(&mut app, moving::Manner::Ever);
        assert_eq!(app.images.size(picture), Some((20.0, 20.0)), "clear, until it is drawn");
        let clear = app.images.replaced();
        let mut now = Instant::now();
        assert!(drawn(&mut app, now) && app.images.replaced() > clear);
        assert_eq!(app.moves.due(), None, "nobody sees it");
        now += Duration::from_secs(1);
        assert!(!app.moves.go_on(&mut app.images, now) && !app.moves.moved());

        app.moves.seen = vec![picture];
        assert!(app.moves.due().unwrap() < now);
        for _ in 0..3 {
            assert!(!app.moves.go_on(&mut app.images, now), "it is asked for");
            assert_eq!(app.moves.due(), None, "once");
            assert!(drawn(&mut app, now));
            let due = app.moves.due().unwrap();
            assert!(due > now && due <= now + Duration::from_millis(40));
            now = due;
        }
        Host::stop(&mut app, picture).unwrap();
        assert!(app.images.get(picture).is_none() && app.moves.due().is_none());
    }

    #[test]
    fn a_still_one_is_drawn_once_and_what_is_no_picture_refused() {
        let mut app = state(&[]);
        let picture = play(&mut app, moving::Manner::Still);
        app.moves.seen = vec![picture];
        assert!(drawn(&mut app, Instant::now()));
        assert_eq!(app.moves.due(), None);
        let refused = |app: &mut AppState, bytes: &[u8], side| {
            Host::play(app, bytes.to_vec(), side, moving::Manner::Ever).unwrap().is_err()
        };
        assert!(refused(&mut app, b"no picture", 20));
        assert!(refused(&mut app, DOT.as_bytes(), 9000));
        for _ in 0..8 {
            Host::play(&mut app, DOT.into(), 2000, moving::Manner::Still).unwrap().ok();
        }
        assert!(refused(&mut app, DOT.as_bytes(), 2000), "past what an app may hold");
    }

    #[test]
    fn where_time_stands_still_it_is_as_it_begins_at_once() {
        let mut app = state(&[]);
        app.context.fixed_millis = Some(0);
        let picture = play(&mut app, moving::Manner::Ever);
        app.moves.seen = vec![picture];
        assert!(app.images.get(picture).is_some() && app.moves.due().is_none());
        assert!(app.moves.drawing.is_none());
    }
}
