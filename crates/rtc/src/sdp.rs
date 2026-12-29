//! A line's description, as others are to read it. The media lines of an
//! offer are named "0", the voices', and "1", the pictures', in it, as
//! everyone else names theirs: the ways to them all are told by the first's
//! name.

/// The names others know them by.
pub const NAMES: [&str; 2] = ["0", "1"];

/// `sdp` with each of its media lines `from` named as the one in its place
/// in `to`.
pub fn renamed(sdp: &str, from: &[&str], to: &[&str]) -> String {
    let anew = |name: &str| {
        let known = from.iter().zip(to).find(|(from, _)| **from == name);
        known.map_or(name, |(_, to)| to).to_owned()
    };
    let line = |line: &str| {
        let (text, end) = line.split_at(line.trim_end().len());
        let has = ["a=mid:", "a=group:BUNDLE "].into_iter().find(|has| text.starts_with(has));
        has.map_or_else(
            || line.to_owned(),
            |has| {
                let names: Vec<String> = text[has.len()..].split(' ').map(anew).collect();
                format!("{has}{}{end}", names.join(" "))
            },
        )
    };
    sdp.split_inclusive('\n').map(line).collect()
}

/// `sdp` of one who sends no picture, though they take the other's.
pub fn only_taken(sdp: &str) -> String {
    let mut in_picture = false;
    let line = |line: &str| {
        if line.starts_with("m=") {
            in_picture = line.starts_with("m=video ");
        }
        match line.trim_end() {
            "a=sendrecv" if in_picture => line.replace("sendrecv", "recvonly"),
            "a=sendonly" if in_picture => line.replace("sendonly", "inactive"),
            _ => line.to_owned(),
        }
    };
    sdp.split_inclusive('\n').map(line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_media_line_is_named_anew_and_all_else_stays() {
        let sdp = "v=0\r\na=group:BUNDLE Xy1\r\na=mid:Xy1\r\na=msid:Xy1 a\r\n";
        let named = renamed(sdp, &["Xy1"], &NAMES);
        assert_eq!(named, "v=0\r\na=group:BUNDLE 0\r\na=mid:0\r\na=msid:Xy1 a\r\n");
        assert_eq!(renamed(&named, &NAMES, &["Xy1"]), sdp);
        let two = "a=group:BUNDLE Xy1 b2\r\na=mid:Xy1\r\na=mid:b2\r\n";
        let named = renamed(two, &["Xy1", "b2"], &NAMES);
        assert_eq!(named, "a=group:BUNDLE 0 1\r\na=mid:0\r\na=mid:1\r\n");
    }

    #[test]
    fn one_without_a_camera_takes_a_picture_and_sends_none() {
        let sdp = "m=audio 9 a\r\na=sendrecv\r\nm=video 9 b\r\na=sendrecv\r\n";
        let taken = "m=audio 9 a\r\na=sendrecv\r\nm=video 9 b\r\na=recvonly\r\n";
        assert_eq!(only_taken(sdp), taken);
    }
}
