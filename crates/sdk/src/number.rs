//! Phone numbers: as a person types them (digits, a `+` before them for a
//! country's code, and the spaces, hyphens and brackets put between
//! digits), as the phone keeps them, and as people write them.

/// The fewest digits a phone number has: a short service number's.
const FEWEST_DIGITS: usize = 3;
/// The most digits a phone number has, as E.164 allows.
const MOST_DIGITS: usize = 15;
/// The most digits a service's number has; a person's has more.
const SERVICE_DIGITS: usize = 6;
/// How many of its last digits tell a number, written without its
/// country's code.
const OWN_DIGITS: usize = 9;

/// Whether `character` is written between a number's digits and dropped.
fn is_spacing(character: char) -> bool {
    matches!(character, ' ' | '-' | '(' | ')')
}

/// The digits of `text`, in order.
#[must_use]
pub fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

/// The number typed as the phone keeps it: its digits, with `+` before them
/// when it has one. None when it is not a phone number: a `+` that is not
/// first, any other character, or too few or too many digits.
#[must_use]
pub fn clean(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let (plus, rest) = match typed.strip_prefix('+') {
        Some(rest) => ("+", rest),
        None => ("", typed),
    };
    if !rest.chars().all(|character| character.is_ascii_digit() || is_spacing(character)) {
        return None;
    }
    let digits = digits(rest);
    (FEWEST_DIGITS..=MOST_DIGITS).contains(&digits.len()).then(|| format!("{plus}{digits}"))
}

/// Whether `typed` has a character no phone number has: said at once,
/// before the person is done typing.
#[must_use]
pub fn has_stray(typed: &str) -> bool {
    typed
        .chars()
        .any(|character| !(character.is_ascii_digit() || character == '+' || is_spacing(character)))
}

/// Whether `one` and `other` are one number: the same digits, or, when one
/// of them is written without its country's code, the same last ones.
#[must_use]
pub fn same(one: &str, other: &str) -> bool {
    if one == other {
        return true;
    }
    if one.starts_with('+') && other.starts_with('+') {
        return false;
    }
    let (one, other) = (digits(one), digits(other));
    let own = |number: &str| number.len().checked_sub(OWN_DIGITS).map(|at| number[at..].to_owned());
    own(&one).is_some() && own(&one) == own(&other)
}

/// Whether `number` is a service's, not a person's: a short one, or a name
/// (`Uzcard`) in a number's place.
#[must_use]
pub fn is_service(number: &str) -> bool {
    digits(number).len() <= SERVICE_DIGITS || number.chars().any(char::is_alphabetic)
}

/// `number` as people write it: Uzbekistan's in its groups, any other as it
/// is. What is typed of one is in its groups so far.
#[must_use]
pub fn written(number: &str) -> String {
    /// Its country's code, and how many digits each group after it has.
    const COUNTRY: &str = "+998";
    const GROUPS: [usize; 4] = [2, 3, 2, 2];
    let rest = number.strip_prefix(COUNTRY);
    let is_own =
        |rest: &&str| rest.len() <= OWN_DIGITS && rest.bytes().all(|digit| digit.is_ascii_digit());
    let Some(mut rest) = rest.filter(is_own) else {
        return number.to_owned();
    };
    let mut parts = vec![COUNTRY];
    for size in GROUPS {
        let (group, after) = rest.split_at(size.min(rest.len()));
        if !group.is_empty() {
            parts.push(group);
        }
        rest = after;
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_keeps_its_digits_and_its_plus() {
        assert_eq!(clean("+998 (90) 123-45-67").as_deref(), Some("+998901234567"));
        assert_eq!(clean("  0 800 ").as_deref(), Some("0800"));
        assert_eq!(clean("103").as_deref(), Some("103"));
    }

    #[test]
    fn what_is_no_number_is_refused() {
        assert_eq!(clean(""), None);
        assert_eq!(clean("12"), None, "too few digits");
        assert_eq!(clean("1234567890123456"), None, "too many digits");
        assert_eq!(clean("90+123"), None, "a plus not first");
        assert_eq!(clean("++998"), None);
        assert_eq!(clean("90 12a"), None);
    }

    #[test]
    fn a_stray_character_is_seen_at_once() {
        assert!(has_stray("90a") && has_stray("Aziz"));
        assert!(!has_stray("+998 (90)-1") && !has_stray(""));
    }

    #[test]
    fn a_number_is_the_same_without_its_countrys_code() {
        assert!(same("+998901234567", "901234567") && same("998901234567", "+998901234567"));
        assert!(same("103", "103") && !same("103", "0103"));
        assert!(!same("+998901234567", "+998901234568"));
        assert!(!same("+998901234567", "+7901234567"), "another country's");
        assert!(!same("1234567", "91234567"), "too short to tell");
    }

    #[test]
    fn a_service_has_a_short_number_or_a_name() {
        assert!(is_service("1050") && is_service("Uzcard") && is_service("4U2"));
        assert!(!is_service("+998901234567") && !is_service("901234567"));
    }

    #[test]
    fn a_number_is_written_in_its_groups_as_far_as_it_is_typed() {
        assert_eq!(written("+998901234567"), "+998 90 123 45 67");
        assert_eq!(written("+99890123"), "+998 90 123");
        assert_eq!(written("+9989012345678"), "+9989012345678", "too long to be one");
        assert_eq!(written("+12025550123"), "+12025550123");
        assert_eq!((written("103"), written("+998")), ("103".to_owned(), "+998".to_owned()));
    }
}
