//! Pure-std parser: also testable with `rustc --test` without compiling GPUI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    pub start_ms: u64,
    pub duration_ms: u64,
    pub text: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub start_ms: u64,
    pub duration_ms: Option<u64>,
    pub text: String,
    pub words: Vec<Word>,
}
#[derive(Clone, Debug, Default)]
pub struct Lyrics {
    pub lines: Vec<Line>,
    pub translation: Vec<Line>,
    pub word_timed: bool,
}
impl Lyrics {
    pub fn select(yrc: &str, lrc: &str, ytlrc: &str, tlyric: &str) -> Self {
        let timed = parse_yrc(yrc);
        let word_timed = !timed.is_empty();
        Self {
            lines: if word_timed { timed } else { parse_lrc(lrc) },
            translation: parse_lrc(if word_timed && !ytlrc.trim().is_empty() {
                ytlrc
            } else {
                tlyric
            }),
            word_timed,
        }
    }
    pub fn active_index(&self, position_ms: u64) -> Option<usize> {
        self.lines
            .partition_point(|line| line.start_ms <= position_ms)
            .checked_sub(1)
    }
    pub fn translation_for(&self, line: &Line) -> Option<&str> {
        self.translation
            .iter()
            .find(|v| v.start_ms.abs_diff(line.start_ms) < 250)
            .map(|v| v.text.as_str())
    }
}

pub fn parse_yrc(source: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    for raw in source.lines() {
        let Some(raw) = raw.trim().strip_prefix('[') else {
            continue;
        };
        let Some((stamp, body)) = raw.split_once(']') else {
            continue;
        };
        let Some((start, duration)) = stamp.split_once(',') else {
            continue;
        };
        let (Ok(start_ms), Ok(duration_ms)) = (start.parse::<u64>(), duration.parse::<u64>())
        else {
            continue;
        };
        let mut words = Vec::new();
        let mut rest = body;
        let mut valid = true;
        while !rest.is_empty() {
            let Some(raw) = rest.strip_prefix('(') else {
                valid = false;
                break;
            };
            let Some((time, tail)) = raw.split_once(')') else {
                valid = false;
                break;
            };
            let values: Vec<_> = time.split(',').collect();
            if values.len() != 3 || values[2].parse::<u64>().is_err() {
                valid = false;
                break;
            }
            let (Ok(word_start), Ok(word_duration)) =
                (values[0].parse::<u64>(), values[1].parse::<u64>())
            else {
                valid = false;
                break;
            };
            let end = tail.find('(').unwrap_or(tail.len());
            let text = &tail[..end];
            if word_start < start_ms
                || word_start.saturating_add(word_duration)
                    > start_ms.saturating_add(duration_ms).saturating_add(50)
            {
                valid = false;
                break;
            }
            if !text.is_empty() {
                words.push(Word {
                    start_ms: word_start,
                    duration_ms: word_duration,
                    text: text.to_string(),
                });
            }
            rest = &tail[end..];
        }
        if valid
            && !words.is_empty()
            && words
                .windows(2)
                .all(|pair| pair[0].start_ms <= pair[1].start_ms)
        {
            lines.push(Line {
                start_ms,
                duration_ms: Some(duration_ms),
                text: words.iter().map(|w| w.text.as_str()).collect(),
                words,
            });
        }
    }
    lines.sort_by_key(|line| line.start_ms);
    lines
}

fn timestamp(stamp: &str) -> Option<u64> {
    let (minute, rest) = stamp.split_once(':')?;
    let (second, fraction) = rest.split_once('.').unwrap_or((rest, ""));
    let minutes = minute.parse::<u64>().ok()?;
    let seconds = second.parse::<u64>().ok()?;
    if seconds >= 60 || fraction.len() > 3 || !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let millis = if fraction.is_empty() {
        0
    } else {
        fraction.parse::<u64>().ok()? * 10_u64.pow(3 - fraction.len() as u32)
    };
    minutes
        .checked_mul(60_000)?
        .checked_add(seconds * 1000)?
        .checked_add(millis)
}

pub fn parse_lrc(source: &str) -> Vec<Line> {
    let offset = source
        .lines()
        .find_map(|raw| {
            raw.trim()
                .strip_prefix("[offset:")?
                .strip_suffix(']')?
                .parse::<i64>()
                .ok()
        })
        .unwrap_or(0);
    let mut lines = Vec::new();
    for raw in source.lines() {
        let mut rest = raw.trim();
        let mut stamps = Vec::new();
        while let Some(tail) = rest.strip_prefix('[') {
            let Some((stamp, tail)) = tail.split_once(']') else {
                break;
            };
            let Some(time) = timestamp(stamp) else { break };
            stamps.push(time.saturating_add_signed(offset));
            rest = tail;
        }
        if rest.trim().is_empty() {
            continue;
        }
        for start_ms in stamps {
            lines.push(Line {
                start_ms,
                duration_ms: None,
                text: rest.trim().to_string(),
                words: Vec::new(),
            });
        }
    }
    lines.sort_by_key(|line| line.start_ms);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn yrc_word_times_are_absolute_and_segments_can_have_multiple_characters() {
        let lines = parse_yrc("[1000,2000](1000,500,0)你好(1500,1500,0)世界");
        assert_eq!(lines[0].words[1].start_ms, 1500);
        assert_eq!(lines[0].words[0].text, "你好");
        assert_eq!(lines[0].text, "你好世界");
    }
    #[test]
    fn malformed_yrc_falls_back_and_uses_lrc_translation() {
        let lyrics = Lyrics::select(
            "not actually YRC",
            "[00:01.00]你好",
            "[00:01.00]wrong",
            "[00:01.00]hello",
        );
        assert!(!lyrics.word_timed);
        assert_eq!(lyrics.translation[0].text, "hello");
        assert!(lyrics.lines[0].words.is_empty());
    }
    #[test]
    fn valid_yrc_prefers_matching_translation() {
        let lyrics = Lyrics::select(
            "[1000,500](1000,500,0)你好",
            "[00:01]其他",
            "[00:01]hello",
            "[00:01]other",
        );
        assert!(lyrics.word_timed);
        assert_eq!(lyrics.translation[0].text, "hello");
        assert_eq!(lyrics.active_index(999), None);
        assert_eq!(lyrics.active_index(1000), Some(0));
    }
    #[test]
    fn lrc_supports_multiple_tags_fraction_precision_and_offset() {
        let lines =
            parse_lrc("[offset:-100]\n[00:02.123][00:01.2]你好\n[ar:metadata]\n[00:99.00]invalid");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].start_ms, 1100);
        assert_eq!(lines[1].start_ms, 2023);
    }
    #[test]
    fn empty_or_unrecognized_text_does_not_claim_instrumental() {
        assert!(Lyrics::select("", "", "", "").lines.is_empty());
        assert!(parse_yrc("[1000,500](0,500,0)invalid").is_empty());
        assert!(parse_yrc("[1000,500](1000,9999,0)invalid").is_empty());
    }
}
