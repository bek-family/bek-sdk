//! A line's description, as others are to read it. The one media line of an
//! offer is named "0" in it, as everyone else names their first: the ways
//! to it are told by that name.

/// The name others know it by.
pub const FIRST: &str = "0";

/// `sdp` with its media line `from` named `to`.
pub fn renamed(sdp: &str, from: &str, to: &str) -> String {
    let line = |line: &str| {
        let (text, end) = line.split_at(line.trim_end().len());
        ["a=mid:", "a=group:BUNDLE "]
            .iter()
            .find(|name| text.strip_prefix(*name) == Some(from))
            .map_or_else(|| line.to_owned(), |name| format!("{name}{to}{end}"))
    };
    sdp.split_inclusive('\n').map(line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_media_line_is_named_anew_and_all_else_stays() {
        let sdp = "v=0\r\na=group:BUNDLE Xy1\r\na=mid:Xy1\r\na=msid:Xy1 a\r\n";
        let named = renamed(sdp, "Xy1", FIRST);
        assert_eq!(named, "v=0\r\na=group:BUNDLE 0\r\na=mid:0\r\na=msid:Xy1 a\r\n");
        assert_eq!(renamed(&named, FIRST, "Xy1"), sdp);
    }
}
