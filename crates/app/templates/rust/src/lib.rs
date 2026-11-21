//! {{title}}: a Bek OS app written with Bek UI's widgets. Its state, the
//! view made from it, and the messages that change it; its words are its
//! translations (`i18n/`), in the phone's language.

use bek_sdk::i18n::{t, t_with};
use bek_sdk::ui::{App, Node, Weight, button, caption, page, title};

/// The app's state: how many times its button was tapped.
#[derive(Default)]
struct State {
    taps: u32,
}

/// What a person's acts say to the app.
#[derive(Clone)]
enum Msg {
    Tap,
}

impl App for State {
    type Msg = Msg;

    fn view(&self) -> Node<Msg> {
        page([
            title(t("app-title")),
            caption(t_with("app-taps", &[("count", self.taps.into())])),
            button(t("app-tap"), Weight::Filled, Msg::Tap),
        ])
    }

    fn update(&mut self, message: Msg) {
        match message {
            Msg::Tap => self.taps += 1,
        }
    }
}

bek_sdk::run!(State);
