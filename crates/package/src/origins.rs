//! The origins a manifest lists under `network`: each one server's
//! (`https://api.example.com`), or a family of them, `*` in the place of
//! the first name (`https://*.r2.cloudflarestorage.com`), when that name is
//! only known once the app runs.

/// The names a family has after its `*` at least: two or fewer may be
/// anyone's (`*.co.uk`, `*.github.io`).
const NAMES: usize = 3;

/// What a family's servers have in common, after their first name; none for
/// an origin of one server, or for a family larger than one may list.
fn family(listed: &str) -> Option<&str> {
    let rest = listed.strip_prefix("https://*.")?;
    let good = rest.split('.').count() >= NAMES && rest.split('.').all(|name| !name.is_empty());
    (good && !rest.contains('*')).then_some(rest)
}

/// Whether `origin` (`https://host`, in lowercase) is what a manifest lists
/// as `listed`, or is of the family that is.
#[must_use]
pub fn lists(listed: &str, origin: &str) -> bool {
    if !listed.contains('*') {
        return listed == origin;
    }
    let named = origin.strip_prefix("https://").and_then(|host| host.split_once('.'));
    family(listed).zip(named).is_some_and(|(rest, (first, of))| {
        !first.is_empty() && first != "*" && of.eq_ignore_ascii_case(rest)
    })
}

/// Why a manifest may not list `listed`, if it may not.
pub(crate) fn fault(listed: &str) -> Option<String> {
    (listed.contains('*') && family(listed.trim_end_matches('/')).is_none()).then(|| {
        format!(
            "\"{listed}\" is too many servers: a * stands for the first name alone, over \
             {NAMES} or more (https://*.r2.cloudflarestorage.com)"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_family_is_every_first_name_over_the_same_three() {
        let family = "https://*.r2.cloudflarestorage.com";
        assert!(lists(family, "https://account.r2.cloudflarestorage.com"));
        for other in [
            "https://r2.cloudflarestorage.com",
            "https://a.b.r2.cloudflarestorage.com",
            "https://.r2.cloudflarestorage.com",
            "https://account.r2.cloudflarestorage.com.evil.example",
            "https://account.r2.cloudflarestorage.com:8443",
            "http://account.r2.cloudflarestorage.com",
        ] {
            assert!(!lists(family, other), "{other}");
        }
        assert!(lists("https://api.example.com", "https://api.example.com"));
        assert!(!lists("https://api.example.com", "https://a.api.example.com"));
    }

    #[test]
    fn a_family_of_anyones_servers_is_refused() {
        for wide in [
            "https://*",
            "https://*.com",
            "https://*.github.io",
            "https://a.*.example.com",
            "https://*.*.example.com",
            "https://*.example..com",
            "http://*.a.example.com",
        ] {
            assert!(fault(wide).is_some(), "{wide}");
            assert!(!lists(wide, "https://a.b.example.com"), "{wide}");
        }
        assert_eq!(fault("https://*.r2.cloudflarestorage.com/"), None);
        assert_eq!(fault("https://api.example.com"), None);
    }
}
