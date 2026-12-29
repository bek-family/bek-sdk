//! A node of the UI an app describes: an element of Bek UI (or any tag),
//! its attributes, its text or its children, and what the app is told when
//! a person acts on it. Widgets build these; the runtime puts them on the
//! page and keeps the page as the newest description says.

use std::rc::Rc;

use super::Caret;

/// What makes the app's message from an event's value (a field's text,
/// "true" or "false" for a switch, a number for a slider; for a tap, where on
/// it, "12.5 40").
pub type Handler<M> = Rc<dyn Fn(&str) -> M>;

/// A node of the UI.
pub struct Node<M> {
    pub(crate) tag: &'static str,
    pub(crate) attrs: Vec<(String, String)>,
    pub(crate) text: Option<String>,
    pub(crate) children: Vec<Node<M>>,
    pub(crate) handlers: Vec<(&'static str, Handler<M>)>,
    /// What tells it from its siblings however they move: a list's item's
    /// own id, so that its element is kept, moved, as items come and go.
    pub(crate) key: Option<String>,
    /// Whether the keyboard is given to it (to the field in it) when it
    /// shows.
    pub(crate) focus: bool,
    /// The class it goes out in as it goes from the view.
    pub(crate) leaves: Option<String>,
}

impl<M> Node<M> {
    /// An element of `tag`, with nothing yet.
    #[must_use]
    pub fn new(tag: &'static str) -> Self {
        let (attrs, children, handlers) = (Vec::new(), Vec::new(), Vec::new());
        let (text, key, leaves) = (None, None, None);
        Self { tag, attrs, text, children, handlers, key, focus: false, leaves }
    }

    /// The keyboard given to it, or to the field in it, when it shows: a
    /// new note's title, a search as it opens. Given once each time it
    /// comes, not again while it stays.
    #[must_use]
    pub fn focus(mut self) -> Self {
        self.focus = true;
        self
    }

    /// Its key among its siblings: the page keeps its element, moving it,
    /// wherever it goes among them, rather than matching it by its place.
    #[must_use]
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// An attribute set; one of the same name set before is replaced.
    #[must_use]
    pub fn attr(mut self, name: &str, value: impl Into<String>) -> Self {
        let value = value.into();
        match self.attrs.iter_mut().find(|(set, _)| set == name) {
            Some((_, old)) => *old = value,
            None => self.attrs.push((name.to_owned(), value)),
        }
        self
    }

    /// A class added to its classes.
    #[must_use]
    pub fn class(self, class: &str) -> Self {
        let classes =
            self.get("class").map_or_else(|| class.to_owned(), |old| format!("{old} {class}"));
        self.attr("class", classes)
    }

    /// A class added when `on`.
    #[must_use]
    pub fn class_if(self, class: &str, on: bool) -> Self {
        if on { self.class(class) } else { self }
    }

    /// A CSS custom property set in its style: `--tint`, a token or a color.
    #[must_use]
    pub fn var(self, name: &str, value: &str) -> Self {
        let declaration = format!("{name}: {value}");
        let style = self
            .get("style")
            .map_or_else(|| declaration.clone(), |old| format!("{old}; {declaration}"));
        self.attr("style", style)
    }

    /// Its text: what it shows when it has no children.
    #[must_use]
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// A child added at its end.
    #[must_use]
    pub fn child(mut self, child: impl Into<Node<M>>) -> Self {
        self.children.push(child.into());
        self
    }

    /// Children added at its end.
    #[must_use]
    pub fn children(mut self, children: impl IntoIterator<Item = Node<M>>) -> Self {
        self.children.extend(children);
        self
    }

    /// A child added if there is one.
    #[must_use]
    pub fn child_if(self, child: Option<Node<M>>) -> Self {
        match child {
            Some(child) => self.child(child),
            None => self,
        }
    }

    /// `make` turns an event of `kind` on it into the app's message.
    #[must_use]
    pub fn on(mut self, kind: &'static str, make: impl Fn(&str) -> M + 'static) -> Self {
        self.handlers.push((kind, Rc::new(make)));
        self
    }

    /// A tap on it sends `message`.
    #[must_use]
    pub fn on_tap(self, message: M) -> Self
    where
        M: Clone + 'static,
    {
        self.on("click", move |_| message.clone())
    }

    /// A tap on it sends what `make` makes of where on it, across and down.
    #[must_use]
    pub fn on_tap_at(self, make: impl Fn(f32, f32) -> M + 'static) -> Self {
        self.on("click", move |place| {
            let mut place = place.split(' ').map(|part| part.parse().unwrap_or_default());
            make(place.next().unwrap_or_default(), place.next().unwrap_or_default())
        })
    }

    /// A finger held on it sends `message`; its lift is then no tap.
    #[must_use]
    pub fn on_hold(self, message: M) -> Self
    where
        M: Clone + 'static,
    {
        self.on("hold", move |_| message.clone())
    }

    /// The same, sending what `make` makes of where on it the finger is, and
    /// of where it is itself on the page as it is scrolled: a menu put under
    /// what was held, or over it where there is no room.
    #[must_use]
    pub fn on_hold_at(self, make: impl Fn(Seen) -> M + 'static) -> Self {
        self.on("hold", move |told| make(Seen::told(told)))
    }

    /// A finger moving it sideways moves it along; lifted far enough
    /// along, it sends what `make` makes of the way it went, and less far,
    /// it goes back. A row swiped away, a photo swiped to the next one.
    #[must_use]
    pub fn on_swipe(self, make: impl Fn(Swipe) -> M + 'static) -> Self {
        self.on("swipe", move |way| make(if way == "left" { Swipe::Left } else { Swipe::Right }))
    }

    /// Which ways it is swiped: those another is beside it, a tab, a photo.
    /// Let go, it glides there, and sends its message as it is there; the
    /// other ways it goes a third as far as the finger, and back.
    #[must_use]
    pub fn swipe_ways(self, left: bool, right: bool) -> Self {
        let ways = [(left, "left"), (right, "right")];
        let ways: Vec<&str> =
            ways.into_iter().filter(|(goes, _)| *goes).map(|(_, way)| way).collect();
        self.attr("data-swipe-ways", ways.join(" "))
    }

    /// A finger moving it to the left moves it by `most` pixels at most, and
    /// sends `message` when it is lifted past 56 of them; to the right it is
    /// not moved. A message pulled aside to be answered.
    #[must_use]
    pub fn on_swipe_left(self, most: f32, message: M) -> Self
    where
        M: Clone + 'static,
    {
        self.attr("data-swipe-most", most.to_string()).on("swipe-left", move |_| message.clone())
    }

    /// Of a page over the one it was opened on: a finger moving it to the
    /// right turns it back. It `Begins` as the finger has gone a little way:
    /// the app then shows the page as it does when Back takes it off, in the
    /// class of an animation of its CSS that takes it to the right
    /// (`transform`), and the one under it as it is then, but keeps the page.
    /// That animation, and all that began with it, go as the finger does.
    /// Let go far enough or fast it goes on, and is `Away`: the app takes the
    /// page off, with nothing more to be seen of it. Else it is `Back` where
    /// it was: the app takes the class off. Where the person wants no motion
    /// `Away` alone is sent. What scrolls sideways on the page has the finger
    /// first, and the keyboard is put away.
    #[must_use]
    pub fn on_turned_back(self, make: impl Fn(TurnedBack) -> M + 'static) -> Self {
        self.on("turn", move |how| make(TurnedBack::told(how)))
    }

    /// Of what scrolls: a finger that scrolls it up or down puts the keyboard
    /// away, for more of it to be seen: what was found, a conversation.
    #[must_use]
    pub fn scroll_blurs(self) -> Self {
        self.attr("data-scroll-blurs", "true")
    }

    /// Of what scrolls: sends what `make` makes of whether its end is seen,
    /// or within `near` pixels of what is. Told as it first shows, and then
    /// only when that changes. The button that brings a conversation down to
    /// its last message.
    #[must_use]
    pub fn on_end(self, near: f32, make: impl Fn(bool) -> M + 'static) -> Self {
        self.attr("data-near-end", near.to_string()).on("end", move |is| make(is == "true"))
    }

    /// Of an element in what scrolls: sends what `make` makes of whether it
    /// is seen, or within `near` pixels of what is. Told once as it comes
    /// (as it first shows, if it is there already) and once as it goes, or
    /// is hidden. A picture decoded as it is about to be seen and let go
    /// far from there; one that moves only while it is looked at.
    #[must_use]
    pub fn on_sight(self, near: f32, make: impl Fn(bool) -> M + 'static) -> Self {
        self.attr("data-near-sight", near.to_string()).on("sight", move |is| make(is == "true"))
    }

    /// Sends what `make` makes of its name as an animation of the element's
    /// (`animation` in its CSS) ends, and at once where the person wants no
    /// motion: when to take away what has gone out. Not of what is in it.
    #[must_use]
    pub fn on_animation_end(self, make: impl Fn(&str) -> M + 'static) -> Self {
        self.on("animationend", make)
    }

    /// The same as a `transition` of the element's ends, of the property that
    /// it is of: `opacity`, `transform`, `background-color` or `color`.
    #[must_use]
    pub fn on_transition_end(self, make: impl Fn(&str) -> M + 'static) -> Self {
        self.on("transitionend", make)
    }

    /// As it goes from the view it stays on the page in `class` too, until
    /// the animation that class gives it in its CSS ends; nothing on it is
    /// told to the app any more. A menu that fades as it is shut. Among
    /// siblings that come and go it is to have a `key`, and what holds it is
    /// to stay: with that, it is gone at once.
    #[must_use]
    pub fn leaves(mut self, class: impl Into<String>) -> Self {
        self.leaves = Some(class.into());
        self
    }

    /// Begun at its end, and kept there as more comes, while it is there: a
    /// conversation's messages. Scrolled up from it, what is seen stays where
    /// it is as earlier messages come above; brought back to its end, it keeps
    /// to it again.
    #[must_use]
    pub fn from_end(self) -> Self {
        self.attr("data-scroll", "end")
    }

    /// Of a text field: sends what `make` makes of where its caret is, or of
    /// what is selected, as it is given the keyboard and each time that
    /// changes: after what is typed is told (`input`), and as a finger moves
    /// it. What it was told last is where it is for as long as the field is
    /// not in use: an emoji of the app's own panel goes there.
    #[must_use]
    pub fn on_caret(self, make: impl Fn(Caret) -> M + 'static) -> Self {
        self.on("caret", move |told| make(Caret::told(told)))
    }

    /// Of a text field: its caret put there, or that much selected, as
    /// `caret` changes, as the app gives the field another text, and as the
    /// field is given the keyboard. With none given, the caret goes to the
    /// end of a text the app changes. An app that gives one keeps it as
    /// [`Node::on_caret`] tells it.
    #[must_use]
    pub fn caret(self, caret: Caret) -> Self {
        self.attr("data-caret", caret.said())
    }

    /// Of a text field: the phone's keyboard is not put up for it, and it
    /// keeps its caret: the app shows a panel of its own in the keyboard's
    /// place.
    #[must_use]
    pub fn without_keyboard(self) -> Self {
        self.attr("inputmode", "none")
    }

    /// A finger put on it and moved, any way, sends what `make` makes of
    /// where along it the finger is, from its top (0) to its foot (1); and
    /// of none once it is lifted. A list's letters at its edge.
    #[must_use]
    pub fn on_point(self, make: impl Fn(Option<f32>) -> M + 'static) -> Self {
        self.on("point", move |told| {
            make(told.split(' ').next().and_then(|along| along.parse().ok()))
        })
    }

    /// The same finger both ways: where on it, across and down in the
    /// page's pixels, past its edges too; and none once it is lifted. A
    /// corner dragged, a row moved. What it is put on neither scrolls nor is
    /// swiped.
    #[must_use]
    pub fn on_trace(self, make: impl Fn(Option<(f32, f32)>) -> M + 'static) -> Self {
        self.on("point", move |told| make(pointed(told).map(|[_, _, across, down]| (across, down))))
    }

    /// The same as shares of it, from its left and top (0) to its right and
    /// foot (1), never past them: a picture drawn on, as large as it may be
    /// shown.
    #[must_use]
    pub fn on_sketch(self, make: impl Fn(Option<(f32, f32)>) -> M + 'static) -> Self {
        self.on("point", move |told| make(pointed(told).map(|[down, across, ..]| (across, down))))
    }

    /// It has a finger put on it from that moment until it is lifted, moved
    /// or not: told where on it as it is put down and at each move, across
    /// and down in the page's pixels, past its edges too, from its top left
    /// as it was put down, wherever it goes meanwhile; and of none once
    /// it is lifted, or taken away by something else (a call, the screen
    /// turned off). That finger is no tap and no hold, and neither scrolls
    /// nor swipes. A microphone held to speak. Shown again otherwise
    /// meanwhile, it goes on being told while it is the same node: given a
    /// [`Node::key`], where others come and go beside it.
    #[must_use]
    pub fn on_finger(self, make: impl Fn(Option<(f32, f32)>) -> M + 'static) -> Self {
        self.on("finger", move |told| {
            make(pointed(told).map(|[_, _, across, down]| (across, down)))
        })
    }

    /// Of what scrolls, or of what is around that: a finger drawing it down
    /// while it is at its top sends what `make` makes of how far down it is
    /// drawn, in the page's pixels, and of none once the finger is lifted;
    /// it does not scroll meanwhile. A sheet drawn down to be shut.
    #[must_use]
    pub fn on_pull(self, make: impl Fn(Option<f32>) -> M + 'static) -> Self {
        self.on("pull", move |told| make(told.parse().ok()))
    }

    /// Two fingers on it, coming apart or together, or turning: told as they
    /// move, and
    /// of none once one of them is lifted. A photo seen from nearer.
    #[must_use]
    pub fn on_pinch(self, make: impl Fn(Option<Pinch>) -> M + 'static) -> Self {
        self.on("pinch", move |told| {
            let mut numbers = told.split(' ').map_while(|part| part.parse::<f32>().ok());
            let mut next = || numbers.next();
            let [scale, turn, x, y] = [(); 4].map(|()| next());
            make(scale.zip(turn).zip(x.zip(y)).map(|((scale, turn), (x, y))| Pinch {
                scale,
                turn,
                x,
                y,
            }))
        })
    }

    /// Seen at the top of what scrolls it, as it shows next: a list moved to
    /// its first contact of a letter. Asked again with another `ask` each
    /// time, as it is done once for each.
    #[must_use]
    pub fn scroll_to_top(self, ask: u32) -> Self {
        self.attr("data-scroll-top", ask.to_string())
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(set, _)| set == name).map(|(_, value)| value.as_str())
    }
}

/// What a finger on an element is told of: how far down and across it it is,
/// as shares of it, and in pixels; none of one lifted.
fn pointed(told: &str) -> Option<[f32; 4]> {
    let mut told = told.split(' ').map(|part| part.parse().ok());
    let [down, across, x, y] = [(); 4].map(|()| told.next().flatten());
    Some([down?, across?, x?, y?])
}

/// Two fingers on an element: how many times farther apart they are than as
/// they were put down (less than 1, nearer), how far the line between them
/// has turned since, in degrees clockwise, and where on it the middle
/// between them is now, in the page's pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pinch {
    pub scale: f32,
    pub turn: f32,
    pub x: f32,
    pub y: f32,
}

/// Something held, as the person sees it, in the page's pixels: where on it
/// the finger is, and where it is itself, from the page's top left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seen {
    pub x: f32,
    pub y: f32,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl Seen {
    /// Of what a hold is told of, "left top width height x y"; nothing of
    /// what cannot be read.
    fn told(told: &str) -> Self {
        let mut told = told.split(' ').map(|part| part.parse().unwrap_or_default());
        let [left, top, width, height, x, y] = [(); 6].map(|()| told.next().unwrap_or_default());
        Self { x, y, left, top, width, height }
    }
}

/// What becomes of a page that a finger turns back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnedBack {
    Begins,
    /// It is gone, to the right.
    Away,
    /// It is where it was.
    Back,
}

impl TurnedBack {
    fn told(how: &str) -> Self {
        match how {
            "begins" => Self::Begins,
            "away" => Self::Away,
            _ => Self::Back,
        }
    }
}

/// The way a finger swiped something: the way it moved it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Swipe {
    Left,
    Right,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tap_says_where_on_it() {
        let node: Node<(f32, f32)> = Node::new("div").on_tap_at(|x, y| (x, y));
        assert_eq!((node.handlers[0].1)("12.5 40"), (12.5, 40.0));
        assert_eq!((node.handlers[0].1)(""), (0.0, 0.0));
    }

    #[test]
    fn classes_and_variables_add_up_and_attributes_are_replaced() {
        let node: Node<()> =
            Node::new("x-row").class("link").class_if("chosen", true).class_if("no", false);
        let node = node.var("--tint", "red").var("--size", "2px").attr("id", "a").attr("id", "b");
        assert_eq!(node.get("class"), Some("link chosen"));
        assert_eq!(node.get("style"), Some("--tint: red; --size: 2px"));
        assert_eq!(node.get("id"), Some("b"));
    }

    #[test]
    fn a_handler_makes_the_message_from_the_events_value() {
        let node: Node<String> = Node::new("input").on("input", |value| format!("typed {value}"));
        let (kind, make) = &node.handlers[0];
        assert_eq!(*kind, "input");
        assert_eq!(make("hi"), "typed hi");
    }

    #[test]
    fn a_finger_on_it_is_told_along_it_or_both_ways() {
        let along: Node<Option<f32>> = Node::new("div").on_point(|along| along);
        assert_eq!((along.handlers[0].1)("0.250 0.6 12 -3.5"), Some(0.25));
        assert_eq!((along.handlers[0].1)("up 0 0"), None);
        let trace: Node<Option<(f32, f32)>> = Node::new("div").on_trace(|at| at);
        assert_eq!((trace.handlers[0].1)("0.250 0.6 12 -3.5"), Some((12.0, -3.5)));
        assert_eq!((trace.handlers[0].1)("up 0 0"), None);
        let sketch: Node<Option<(f32, f32)>> = Node::new("div").on_sketch(|at| at);
        assert_eq!((sketch.handlers[0].1)("0.250 0.6 12 -3.5"), Some((0.6, 0.25)));
        assert_eq!((sketch.handlers[0].1)("up 0 0"), None);
    }

    #[test]
    fn a_finger_put_on_it_is_told_where_and_two_how_far_apart() {
        let node: Node<Option<(f32, f32)>> = Node::new("button").on_finger(|at| at);
        let (kind, make) = &node.handlers[0];
        assert_eq!(*kind, "finger");
        assert_eq!((make("0.250 0.6 12 -3.5"), make("up 0 0")), (Some((12.0, -3.5)), None));
        let node: Node<Option<Pinch>> = Node::new("img").on_pinch(|pinch| pinch);
        let (kind, make) = &node.handlers[0];
        assert_eq!(*kind, "pinch");
        let pinch = Pinch { scale: 1.5, turn: -30.0, x: 40.0, y: -2.5 };
        assert_eq!(make("1.5000 -30.00 40 -2.5"), Some(pinch));
        assert_eq!(make("up 0 0"), None);
    }

    #[test]
    fn a_pull_says_how_far_down_it_is_drawn() {
        let node: Node<Option<f32>> = Node::new("div").on_pull(|down| down);
        let (kind, make) = &node.handlers[0];
        assert_eq!((*kind, make("12.5"), make("up")), ("pull", Some(12.5), None));
    }

    #[test]
    fn a_hold_says_where_on_it_and_where_it_is() {
        let node: Node<Seen> = Node::new("p").on_hold_at(|seen| seen);
        let (kind, make) = &node.handlers[0];
        assert_eq!(*kind, "hold");
        let seen = Seen { x: 12.5, y: 4.0, left: 24.0, top: -8.5, width: 200.0, height: 40.0 };
        assert_eq!(make("24 -8.5 200 40 12.5 4"), seen);
        assert_eq!(make(""), Seen::default());
    }

    #[test]
    fn what_is_watched_says_how_near_and_is_told_whether_it_is() {
        let end: Node<bool> = Node::new("div").from_end().on_end(120.0, |is| is);
        assert_eq!((end.get("data-near-end"), end.get("data-scroll")), (Some("120"), Some("end")));
        assert_eq!((end.handlers[0].0, (end.handlers[0].1)("false")), ("end", false));
        let sight: Node<bool> = Node::new("img").on_sight(0.0, |is| is);
        assert_eq!(sight.get("data-near-sight"), Some("0"));
        assert_eq!((sight.handlers[0].0, (sight.handlers[0].1)("true")), ("sight", true));
    }

    #[test]
    fn a_swipe_to_the_left_alone_says_how_far_it_goes() {
        let node: Node<u8> = Node::new("p").on_swipe_left(72.0, 7);
        assert_eq!(node.get("data-swipe-most"), Some("72"));
        assert_eq!((node.handlers[0].0, (node.handlers[0].1)("")), ("swipe-left", 7));
    }

    #[test]
    fn a_page_turned_back_says_what_becomes_of_it() {
        let node: Node<TurnedBack> = Node::new("div").on_turned_back(|how| how).scroll_blurs();
        let (kind, make) = &node.handlers[0];
        assert_eq!((*kind, node.get("data-scroll-blurs")), ("turn", Some("true")));
        let told = ["begins", "away", "back"].map(|how| make(how));
        assert_eq!(told, [TurnedBack::Begins, TurnedBack::Away, TurnedBack::Back]);
    }

    #[test]
    fn a_swipe_says_its_way() {
        let node: Node<Swipe> = Node::new("x-row").on_swipe(|way| way);
        let (kind, make) = &node.handlers[0];
        assert_eq!(*kind, "swipe");
        assert_eq!((make("left"), make("right")), (Swipe::Left, Swipe::Right));
    }
}
