//! Portable file names; independent from platform directories and external crates.
pub fn safe_component(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(64)
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').trim();
    if cleaned.is_empty() {
        return "untitled".into();
    }
    let stem = cleaned
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|n| n.len() == 1 && matches!(n.as_bytes()[0], b'1'..=b'9'));
    if reserved {
        format!("_{cleaned}")
    } else {
        cleaned.to_string()
    }
}

pub fn audio_filename(
    singer: &str,
    title: &str,
    platform: &str,
    id: &str,
    extension: &str,
) -> String {
    let extension = match extension {
        "mp3" | "flac" | "m4a" | "wav" | "ogg" => extension,
        _ => "audio",
    };
    format!(
        "{} - {} [{}-{}].{extension}",
        safe_component(singer),
        safe_component(title),
        safe_component(platform),
        safe_component(id)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn removes_paths_and_windows_reserved_names() {
        assert_eq!(safe_component("../../a:b?"), "_.._a_b_");
        assert_eq!(safe_component("CON.txt"), "_CON.txt");
        assert_eq!(safe_component("LPT1"), "_LPT1");
        assert_eq!(safe_component("..."), "untitled");
        assert_eq!(safe_component("你好. "), "你好");
    }
    #[test]
    fn extension_cannot_escape_destination() {
        let name = audio_filename("A", "B", "qq", "../../evil", "../../exe");
        assert!(!name.contains('/'));
        assert!(!name.contains('\\'));
        assert!(name.ends_with(".audio"));
    }
}
