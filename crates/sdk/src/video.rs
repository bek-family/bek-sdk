//! Calls with pictures, as every app that calls offers them: a button beside
//! the one that calls, dimmed while there can be none, and why said when it
//! is tapped. None on a phone that never does, nor for a service's number.
//! The words are the app's, in its translations: `video-off`,
//! `video-waiting`, `video-not-offered`, `video-short`.

use crate::bek::phone::telephony::{self, VideoStanding};
use crate::number;

/// Whether there can be a call with pictures now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Video {
    Ready,
    /// Not now: the key of the words that say why.
    Not(&'static str),
}

/// Whether the phone calls with pictures now; none on one that never does.
#[must_use]
pub fn video() -> Option<Video> {
    stands(telephony::video())
}

/// Whether `number` can be called so now; none for a service's too.
#[must_use]
pub fn video_to(number: &str) -> Option<Video> {
    video().filter(|_| !number::is_service(number))
}

/// `number` called with pictures; or, where there can be none, the key of
/// the words that say why.
#[must_use]
pub fn call(number: &str) -> Option<&'static str> {
    match video_to(number) {
        Some(Video::Ready) => {
            telephony::dial_with_pictures(number);
            None
        }
        Some(Video::Not(why)) => Some(why),
        None => Some("video-short"),
    }
}

fn stands(standing: VideoStanding) -> Option<Video> {
    match standing {
        VideoStanding::None => None,
        VideoStanding::Off => Some(Video::Not("video-off")),
        VideoStanding::Waiting => Some(Video::Not("video-waiting")),
        VideoStanding::NotOffered => Some(Video::Not("video-not-offered")),
        VideoStanding::Ready => Some(Video::Ready),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_offered_wherever_the_phone_ever_has_it_and_why_not_now_is_said() {
        assert_eq!(stands(VideoStanding::None), None);
        assert_eq!(stands(VideoStanding::Ready), Some(Video::Ready));
        assert_eq!(stands(VideoStanding::NotOffered), Some(Video::Not("video-not-offered")));
    }
}
