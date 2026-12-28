//! Text messages, as an app whose manifest needs messaging sees them:
//! those the phone has, how far each is on its way, and what the app does
//! with them. What it sends or takes away is so in its own view at once;
//! the phone does it after the app's update.

use crate::bindings::bek::phone::messaging;
use crate::calls::{PhoneAsk, PhoneView, is_number};
use crate::state::AppState;

/// The longest message: ten texts' worth.
const MAX_TEXT: usize = 1600;

/// A text message the phone has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageRecord {
    pub number: String,
    pub text: String,
    /// When it came or was sent, as now-millis counts; 0 when not known.
    pub at_millis: i64,
    pub progress: MessageProgress,
}

/// How far a message is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageProgress {
    /// It came to the phone.
    Came,
    /// It is on its way to the network, or waits for one.
    Going,
    /// The network has it.
    Gone,
    /// It is on the phone it was sent to, as the network says.
    Delivered,
    Failed(MessageTrouble),
}

/// Why a message did not go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageTrouble {
    Airplane,
    NoNetwork,
    Refused,
    /// Nothing was said of it: it may have gone.
    Unsure,
    /// The network took it, and could not bring it to its number.
    Undelivered,
}

/// Each way a message may be, by the word it is written with.
const WORDS: [(&str, MessageProgress); 9] = [
    ("came", MessageProgress::Came),
    ("going", MessageProgress::Going),
    ("gone", MessageProgress::Gone),
    ("delivered", MessageProgress::Delivered),
    ("airplane", MessageProgress::Failed(MessageTrouble::Airplane)),
    ("no-network", MessageProgress::Failed(MessageTrouble::NoNetwork)),
    ("refused", MessageProgress::Failed(MessageTrouble::Refused)),
    ("unsure", MessageProgress::Failed(MessageTrouble::Unsure)),
    ("undelivered", MessageProgress::Failed(MessageTrouble::Undelivered)),
];

impl MessageProgress {
    /// The word it is written with, in a file of messages.
    ///
    /// # Panics
    ///
    /// Never: each has its word.
    #[must_use]
    pub fn word(self) -> &'static str {
        let (word, _) = WORDS.iter().find(|(_, each)| *each == self).expect("each has its word");
        word
    }

    #[must_use]
    pub fn of(word: &str) -> Option<Self> {
        WORDS.iter().find(|(each, _)| *each == word).map(|(_, progress)| *progress)
    }

    /// Whether the message came, or the network took it: what an app that
    /// knows nothing of the rest is shown.
    fn is_past(self) -> bool {
        !matches!(self, Self::Going | Self::Failed(_)) || self.is_undelivered()
    }

    fn is_undelivered(self) -> bool {
        self == Self::Failed(MessageTrouble::Undelivered)
    }
}

impl MessageRecord {
    #[must_use]
    pub fn incoming(&self) -> bool {
        self.progress == MessageProgress::Came
    }

    /// Whether it is the message `other` is, however far either is: one may
    /// have gone since an app looked at it.
    #[must_use]
    pub fn is(&self, other: &Self) -> bool {
        (self.at_millis, self.incoming()) == (other.at_millis, other.incoming())
            && (&self.number, &self.text) == (&other.number, &other.text)
    }
}

impl PhoneView {
    /// The first message just like `message` taken away; whether there was
    /// one.
    pub fn forget_message(&mut self, message: &MessageRecord) -> bool {
        let at = self.messages.iter().position(|kept| kept.is(message));
        at.map(|at| self.messages.remove(at)).is_some()
    }

    /// `message`, which did not go, going again, as of `now`: the last one.
    /// Whether there was one like it that did not go.
    pub fn send_again(&mut self, message: &MessageRecord, now: i64) -> bool {
        let failed = |kept: &MessageRecord| {
            kept.is(message) && matches!(kept.progress, MessageProgress::Failed(_))
        };
        let Some(at) = self.messages.iter().position(failed) else {
            return false;
        };
        let message = self.messages.remove(at);
        let progress = MessageProgress::Going;
        self.messages.push(MessageRecord { at_millis: now, progress, ..message });
        true
    }
}

impl From<MessageRecord> for messaging::KeptMessage {
    fn from(message: MessageRecord) -> Self {
        let MessageRecord { number, text, at_millis, progress } = message;
        Self { number, text, at_millis, progress: progress.into() }
    }
}

impl From<messaging::KeptMessage> for MessageRecord {
    fn from(message: messaging::KeptMessage) -> Self {
        let messaging::KeptMessage { number, text, at_millis, progress } = message;
        Self { number, text, at_millis, progress: progress.into() }
    }
}

impl From<MessageProgress> for messaging::Progress {
    fn from(progress: MessageProgress) -> Self {
        match progress {
            MessageProgress::Came => Self::Came,
            MessageProgress::Going => Self::Going,
            MessageProgress::Gone => Self::Gone,
            MessageProgress::Delivered => Self::Delivered,
            MessageProgress::Failed(trouble) => Self::Failed(match trouble {
                MessageTrouble::Airplane => messaging::Trouble::Airplane,
                MessageTrouble::NoNetwork => messaging::Trouble::NoNetwork,
                MessageTrouble::Refused => messaging::Trouble::Refused,
                MessageTrouble::Unsure => messaging::Trouble::Unsure,
                MessageTrouble::Undelivered => messaging::Trouble::Undelivered,
            }),
        }
    }
}

impl From<messaging::Progress> for MessageProgress {
    fn from(progress: messaging::Progress) -> Self {
        match progress {
            messaging::Progress::Came => Self::Came,
            messaging::Progress::Going => Self::Going,
            messaging::Progress::Gone => Self::Gone,
            messaging::Progress::Delivered => Self::Delivered,
            messaging::Progress::Failed(trouble) => Self::Failed(match trouble {
                messaging::Trouble::Airplane => MessageTrouble::Airplane,
                messaging::Trouble::NoNetwork => MessageTrouble::NoNetwork,
                messaging::Trouble::Refused => MessageTrouble::Refused,
                messaging::Trouble::Unsure => MessageTrouble::Unsure,
                messaging::Trouble::Undelivered => MessageTrouble::Undelivered,
            }),
        }
    }
}

impl AppState {
    /// The phone's messages for the app: none, for one that may not.
    fn messages(&self) -> impl Iterator<Item = MessageRecord> {
        let may = self.may("messaging");
        self.phone.messages.iter().filter(move |_| may).cloned()
    }

    fn past_messages(&self) -> impl Iterator<Item = MessageRecord> {
        self.messages().filter(|message| message.progress.is_past())
    }
}

impl messaging::Host for AppState {
    fn list(&mut self) -> wasmtime::Result<Vec<messaging::Message>> {
        let listed = self.past_messages().map(|message| messaging::Message {
            incoming: message.incoming(),
            number: message.number,
            text: message.text,
        });
        Ok(listed.collect())
    }

    fn dated(&mut self) -> wasmtime::Result<Vec<messaging::DatedMessage>> {
        let dated = self.past_messages().map(|message| messaging::DatedMessage {
            incoming: message.incoming(),
            number: message.number,
            text: message.text,
            at_millis: message.at_millis,
        });
        Ok(dated.collect())
    }

    fn all(&mut self) -> wasmtime::Result<Vec<messaging::KeptMessage>> {
        Ok(self.messages().map(Into::into).collect())
    }

    fn send(&mut self, number: String, text: String) -> wasmtime::Result<()> {
        if self.may("messaging") && is_number(&number) && text.len() <= MAX_TEXT {
            self.phone.messages.push(MessageRecord {
                number: number.clone(),
                text: text.clone(),
                at_millis: self.now_millis(),
                progress: MessageProgress::Going,
            });
            self.ask_phone(PhoneAsk::Send { number, text });
        }
        Ok(())
    }

    fn again(&mut self, message: messaging::KeptMessage) -> wasmtime::Result<()> {
        let (message, now) = (MessageRecord::from(message), self.now_millis());
        if self.may("messaging") && self.phone.send_again(&message, now) {
            self.ask_phone(PhoneAsk::SendAgain(message));
        }
        Ok(())
    }

    fn reading(&mut self, number: String) -> wasmtime::Result<()> {
        if self.may("messaging") {
            self.phone.unread.retain(|unread| *unread != number);
            self.ask_phone(PhoneAsk::Reading(number));
        }
        Ok(())
    }

    fn unread(&mut self) -> wasmtime::Result<Vec<String>> {
        Ok(if self.may("messaging") { self.phone.unread.clone() } else { Vec::new() })
    }

    fn seen(&mut self, number: String) -> wasmtime::Result<()> {
        if self.may("messaging") {
            self.phone.unread.retain(|unread| *unread != number);
            self.ask_phone(PhoneAsk::Seen(number));
        }
        Ok(())
    }

    fn remove(&mut self, message: messaging::DatedMessage) -> wasmtime::Result<()> {
        let messaging::DatedMessage { number, text, incoming, at_millis } = message;
        let progress = if incoming { MessageProgress::Came } else { MessageProgress::Gone };
        let message = MessageRecord { number, text, at_millis, progress };
        if self.may("messaging") && self.phone.forget_message(&message) {
            self.ask_phone(PhoneAsk::RemoveMessage(message));
        }
        Ok(())
    }

    fn forget(&mut self, number: String) -> wasmtime::Result<()> {
        if self.may("messaging") {
            self.phone.messages.retain(|message| message.number != number);
            self.phone.unread.retain(|unread| *unread != number);
            self.ask_phone(PhoneAsk::ForgetMessages(number));
        }
        Ok(())
    }

    fn muted(&mut self) -> wasmtime::Result<Vec<String>> {
        Ok(if self.may("messaging") { self.phone.muted.clone() } else { Vec::new() })
    }

    fn mute(&mut self, number: String, on: bool) -> wasmtime::Result<()> {
        if self.may("messaging") && is_number(&number) {
            self.phone.muted.retain(|kept| *kept != number);
            if on {
                self.phone.muted.push(number.clone());
            }
            self.ask_phone(PhoneAsk::Mute { number, on });
        }
        Ok(())
    }

    fn guarded(&mut self) -> wasmtime::Result<bool> {
        Ok(self.phone.guarded)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calls::tests::state;

    const ONE: &str = "+998901111111";
    const TWO: &str = "+998902222222";

    fn message(number: &str, at_millis: i64, progress: MessageProgress) -> MessageRecord {
        let (number, text) = (number.to_owned(), "Salom".to_owned());
        MessageRecord { number, text, at_millis, progress }
    }

    #[test]
    fn a_message_and_a_conversation_are_taken_away() {
        let mut app = state(&["messaging"]);
        let came = |number, at| message(number, at, MessageProgress::Came);
        app.phone.messages = vec![came(ONE, 0), came(ONE, 0), came(TWO, 5)];
        let dated = messaging::Host::dated(&mut app).unwrap().remove(0);
        messaging::Host::remove(&mut app, dated).unwrap();
        assert_eq!(app.phone.messages.len(), 2, "one of two alike");
        messaging::Host::forget(&mut app, ONE.to_owned()).unwrap();
        assert_eq!(app.phone.messages, [came(TWO, 5)]);
        assert_eq!(app.requests.phone.len(), 2);
        let mut stranger = state(&["contacts"]);
        stranger.phone.messages = vec![came(ONE, 0)];
        messaging::Host::forget(&mut stranger, ONE.to_owned()).unwrap();
        assert_eq!(messaging::Host::all(&mut stranger).unwrap().len(), 0);
        assert!(stranger.phone.messages.len() == 1 && stranger.requests.phone.is_empty());
    }

    #[test]
    fn a_message_sent_is_going_at_once_and_in_the_older_lists_once_it_is_gone() {
        let mut app = state(&["messaging"]);
        messaging::Host::send(&mut app, ONE.to_owned(), "Salom".to_owned()).unwrap();
        let all = messaging::Host::all(&mut app).unwrap();
        assert!(matches!(all[0].progress, messaging::Progress::Going));
        assert_eq!(messaging::Host::dated(&mut app).unwrap().len(), 0);
        app.phone.messages[0].progress = MessageProgress::Gone;
        assert_eq!(messaging::Host::dated(&mut app).unwrap().len(), 1);
        assert_eq!(messaging::Host::list(&mut app).unwrap().len(), 1);
        messaging::Host::send(&mut app, "not a number".to_owned(), "Hi".to_owned()).unwrap();
        assert_eq!((app.phone.messages.len(), app.requests.phone.len()), (1, 1));
    }

    #[test]
    fn one_that_did_not_go_is_sent_again_as_of_now_and_no_other_is() {
        let mut app = state(&["messaging"]);
        let failed = MessageProgress::Failed(MessageTrouble::NoNetwork);
        app.phone.messages = vec![message(ONE, 5, failed), message(TWO, 6, MessageProgress::Gone)];
        let all = messaging::Host::all(&mut app).unwrap();
        for kept in all {
            messaging::Host::again(&mut app, kept).unwrap();
        }
        assert_eq!(app.requests.phone, [PhoneAsk::SendAgain(message(ONE, 5, failed))]);
        let last = app.phone.messages.last().unwrap();
        assert_eq!((last.number.as_str(), last.progress), (ONE, MessageProgress::Going));
        assert!(last.at_millis > 5 && app.phone.messages.len() == 2);
    }

    #[test]
    fn each_way_a_message_may_be_has_a_word_that_reads_back() {
        for (word, progress) in WORDS {
            assert_eq!((progress.word(), MessageProgress::of(word)), (word, Some(progress)));
        }
        assert_eq!(MessageProgress::of("lost"), None);
    }

    #[test]
    fn a_conversation_read_is_unread_no_more() {
        let mut app = state(&["messaging"]);
        let numbers = [ONE, TWO, ONE, "+998903333333"];
        app.phone.unread = numbers.map(str::to_owned).to_vec();
        messaging::Host::reading(&mut app, numbers[0].to_owned()).unwrap();
        assert_eq!(messaging::Host::unread(&mut app).unwrap(), [numbers[1], numbers[3]]);
        messaging::Host::seen(&mut app, numbers[1].to_owned()).unwrap();
        assert_eq!(messaging::Host::unread(&mut app).unwrap(), [numbers[3]]);
        assert_eq!(app.requests.phone[1], PhoneAsk::Seen(numbers[1].to_owned()));
        let mut stranger = state(&["contacts"]);
        stranger.phone.unread = vec![numbers[0].to_owned()];
        assert_eq!(messaging::Host::unread(&mut stranger).unwrap().len(), 0);
    }

    #[test]
    fn a_conversation_is_muted_and_heard_again() {
        let mut app = state(&["messaging"]);
        let number = ONE.to_owned();
        messaging::Host::mute(&mut app, number.clone(), true).unwrap();
        assert_eq!(messaging::Host::muted(&mut app).unwrap(), [ONE]);
        messaging::Host::mute(&mut app, number.clone(), false).unwrap();
        assert_eq!(messaging::Host::muted(&mut app).unwrap(), Vec::<String>::new());
        assert_eq!(app.requests.phone[1], PhoneAsk::Mute { number, on: false });
    }
}
