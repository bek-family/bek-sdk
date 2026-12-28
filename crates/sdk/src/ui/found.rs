//! What a search found, shown in the text it was found in.

use super::node::Node;

/// `text` before the `words` searched for, as they are in it whatever
/// their case, and after them; all of it before, when they are not in it.
#[must_use]
pub fn marked<'a>(text: &'a str, words: &str) -> (&'a str, &'a str, &'a str) {
    let words: Vec<char> = words.trim().chars().flat_map(char::to_lowercase).collect();
    let starts = text.char_indices().map(|(at, _)| at);
    let place = (!words.is_empty())
        .then(|| starts.into_iter().find_map(|at| Some((at, at + begins(&text[at..], &words)?))))
        .flatten();
    match place {
        Some((from, to)) => (&text[..from], &text[from..to], &text[to..]),
        None => (text, "", ""),
    }
}

/// How long the beginning of `text` is that is `words`, in small letters;
/// none when it does not begin with them.
fn begins(text: &str, words: &[char]) -> Option<usize> {
    let mut left = words;
    for (at, character) in text.char_indices() {
        for small in character.to_lowercase() {
            left = left.strip_prefix(&[small])?;
        }
        if left.is_empty() {
            return Some(at + character.len_utf8());
        }
    }
    None
}

/// An element of `tag` with `text` in it, the `words` found marked (`em`).
#[must_use]
pub fn found<M>(tag: &'static str, text: &str, words: &str) -> Node<M> {
    let (before, found, after) = marked(text, words);
    let parts = [("span", before), ("em", found), ("span", after)];
    let parts = parts.into_iter().filter(|(_, part)| !part.is_empty());
    Node::new(tag).children(parts.map(|(tag, part)| Node::new(tag).text(part)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_searched_for_is_marked_in_any_case() {
        assert_eq!(marked("Dilnoza Karimova", "kar"), ("Dilnoza ", "Kar", "imova"));
        assert_eq!(marked("Ольга", "ОЛЬ"), ("", "Оль", "га"));
        assert_eq!(marked("Jasur", "jasur"), ("", "Jasur", ""));
        assert_eq!(marked("Jasur", "kar"), ("Jasur", "", ""));
        assert_eq!(marked("Jasur", " "), ("Jasur", "", ""));
        assert_eq!(marked("Jas", "jasur"), ("Jas", "", ""));
    }

    #[test]
    fn only_the_parts_there_are_are_shown() {
        let name: Node<()> = found("b", "Jasur", "sur");
        let tags: Vec<&str> = name.children.iter().map(|part| part.tag).collect();
        assert_eq!(tags, ["span", "em"]);
    }
}
