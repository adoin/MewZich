//! Stable plugin identities and release-version ordering, without dependencies.
pub fn valid_id(id: &str) -> bool {
    if id.len() > 96 {
        return false;
    }
    let parts: Vec<_> = id.split('.').collect();
    parts.len() >= 3
        && parts.iter().enumerate().all(|(index, part)| {
            let Some(first) = part.bytes().next() else {
                return false;
            };
            if index == 0 {
                first.is_ascii_lowercase()
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            } else {
                (first.is_ascii_lowercase() || first.is_ascii_digit())
                    && part.bytes().all(|b| {
                        b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_')
                    })
            }
        })
}
pub fn version_parts(version: &str) -> Option<[u32; 3]> {
    let parts: Vec<_> = version.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let mut numbers = [0; 3];
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty()
            || part.len() > 9
            || (part.len() > 1 && part.starts_with('0'))
            || !part.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        numbers[i] = part.parse().ok()?;
    }
    Some(numbers)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identity_cannot_escape_storage_paths() {
        assert!(valid_id("com.mewzich.lyrics"));
        for bad in [
            "../escape",
            "com..bad",
            "com.x../",
            "Com.x.y",
            "a.b.",
            "a.b",
        ] {
            assert!(!valid_id(bad));
        }
    }
    #[test]
    fn release_versions_are_unambiguous() {
        assert_eq!(version_parts("1.10.0"), Some([1, 10, 0]));
        for bad in ["01.1.0", "1.0", "1.0.0-beta", "../bad", "1.2.9999999999"] {
            assert!(version_parts(bad).is_none());
        }
    }
    #[test]
    fn numeric_comparison_is_not_lexical() {
        assert!(version_parts("1.10.0") > version_parts("1.9.9"));
    }
}
