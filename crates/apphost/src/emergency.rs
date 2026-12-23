//! What the phone keeps for an emergency (Settings, Safety & emergency):
//! what those who help the person are to know of them, and whom of theirs
//! to call and tell.

use std::fmt;

/// The blood types, as `Medical::blood` has them; empty for one not said.
pub const BLOOD_TYPES: [&str; 9] = ["", "O+", "O-", "A+", "A-", "B+", "B-", "AB+", "AB-"];
/// The most emergency contacts kept, and the longest name of one, and of
/// anything medical, in characters.
pub const EMERGENCY_CONTACTS: usize = 10;
const MAX_NAME: usize = 64;
const MAX_WORDS: usize = 500;

/// What those who help the person are to know of them, each empty for
/// nothing said. Never said, in a report or a failure.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Medical {
    pub name: String,
    /// One of `BLOOD_TYPES`.
    pub blood: String,
    pub allergies: String,
    pub medicines: String,
    /// Illnesses, and whatever else is to be known.
    pub notes: String,
}

impl fmt::Debug for Medical {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        let filled = self.fields().iter().filter(|field| !field.is_empty()).count();
        write!(to, "Medical {{ {filled} fields }}")
    }
}

impl Medical {
    fn fields(&self) -> [&String; 5] {
        [&self.name, &self.blood, &self.allergies, &self.medicines, &self.notes]
    }

    /// Whether nothing is said.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.fields().iter().all(|field| field.is_empty())
    }

    /// As it is kept, the spaces round each taken away; why not, in words,
    /// when one is too long or the blood type is none.
    pub(crate) fn checked(&self) -> Result<Self, String> {
        if !BLOOD_TYPES.contains(&self.blood.as_str()) {
            return Err("That is not a blood type".to_owned());
        }
        if self.fields().iter().any(|field| field.chars().count() > MAX_WORDS) {
            return Err(format!("Each takes {MAX_WORDS} characters at most"));
        }
        let trimmed = |field: &String| field.trim().to_owned();
        Ok(Self {
            name: trimmed(&self.name),
            blood: self.blood.clone(),
            allergies: trimmed(&self.allergies),
            medicines: trimmed(&self.medicines),
            notes: trimmed(&self.notes),
        })
    }
}

/// One of theirs to call and tell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EmergencyContact {
    pub name: String,
    pub number: String,
}

/// Emergency contacts as they are kept: those with a number, each once, and
/// no more than `EMERGENCY_CONTACTS`.
pub(crate) fn kept(contacts: impl IntoIterator<Item = EmergencyContact>) -> Vec<EmergencyContact> {
    let mut kept: Vec<EmergencyContact> = Vec::new();
    for EmergencyContact { name, number } in contacts {
        let Ok(number) = number_of(&number) else {
            continue;
        };
        if !kept.iter().any(|each| each.number == number) {
            kept.push(EmergencyContact { name: name.chars().take(MAX_NAME).collect(), number });
        }
    }
    kept.truncate(EMERGENCY_CONTACTS);
    kept
}

/// `value` as a number to call, without the spaces and dashes it is
/// written with: 3 to 15 digits, a plus before them or not.
pub(crate) fn number_of(value: &str) -> Result<String, String> {
    let number: String = value.chars().filter(|each| !" -()".contains(*each)).collect();
    let digits = number.strip_prefix('+').unwrap_or(&number);
    let is_number =
        (3..=15).contains(&digits.len()) && digits.bytes().all(|each| each.is_ascii_digit());
    if is_number { Ok(number) } else { Err(format!("{value:?} is not a phone number")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_to_call_is_digits_however_it_is_written() {
        assert_eq!(number_of("112").as_deref(), Ok("112"));
        assert_eq!(number_of("+1 (555) 010-0199").as_deref(), Ok("+15550100199"));
        for wrong in ["", "11", "*100#", "help", "1+12", "1234567890123456"] {
            assert!(number_of(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn emergency_contacts_are_kept_once_each_and_not_without_end() {
        let one = |number: &str| EmergencyContact { name: "A".into(), number: number.into() };
        let twice = kept([one("555 0100"), one("5550100"), one("none")]);
        assert_eq!(twice, [one("5550100")]);
        let many = (0..30).map(|each| one(&format!("55501{each:02}")));
        assert_eq!(kept(many).len(), EMERGENCY_CONTACTS);
    }

    #[test]
    fn medical_information_is_trimmed_bounded_and_never_said() {
        let said = Medical { name: " Ann ".into(), blood: "AB-".into(), ..Medical::default() };
        let kept = said.checked().unwrap();
        assert_eq!(kept.name, "Ann");
        assert!(!format!("{kept:?}").contains("Ann"));
        assert!(Medical { blood: "C+".into(), ..Medical::default() }.checked().is_err());
        let long = "a".repeat(MAX_WORDS + 1);
        assert!(Medical { notes: long, ..Medical::default() }.checked().is_err());
        assert!(Medical::default().is_empty() && !said.is_empty());
    }
}
