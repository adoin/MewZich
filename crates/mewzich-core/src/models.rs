use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Platform {
    #[default]
    Netease,
    Qq,
    Kugou,
    Local,
}

impl Platform {
    pub const ALL: [Self; 3] = [Self::Netease, Self::Qq, Self::Kugou];
    pub fn label(self) -> &'static str {
        match self {
            Self::Netease => "网易云音乐",
            Self::Qq => "QQ 音乐",
            Self::Kugou => "酷狗音乐",
            Self::Local => "本地音乐",
        }
    }
    pub fn tag(self) -> &'static str {
        match self {
            Self::Netease => "163",
            Self::Qq => "qq",
            Self::Kugou => "kugou",
            Self::Local => "local",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Quality {
    Standard,
    High,
    #[default]
    Lossless,
    HiRes,
    Master,
}

impl Quality {
    pub const ALL: [Self; 5] = [
        Self::Standard,
        Self::High,
        Self::Lossless,
        Self::HiRes,
        Self::Master,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "标准",
            Self::High => "高品质",
            Self::Lossless => "无损",
            Self::HiRes => "Hi-Res",
            Self::Master => "母带",
        }
    }
    pub fn parameter(self, platform: Platform) -> &'static str {
        match (platform, self) {
            (Platform::Netease, Self::Standard) => "standard",
            (Platform::Netease, Self::High) => "exhigh",
            (Platform::Netease, Self::Lossless) => "lossless",
            (Platform::Netease, Self::HiRes) => "hires",
            (Platform::Netease, Self::Master) => "jymaster",
            (_, Self::Standard) => "128k",
            (_, Self::High) => "320k",
            (_, Self::Lossless) => "flac",
            (_, Self::HiRes) => "hires",
            (_, Self::Master) => "master",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub platform: Platform,
    pub name: String,
    pub singer: String,
    pub album: String,
    pub duration_secs: Option<u64>,
}

impl Track {
    pub fn key(&self) -> String {
        format!("{}:{}", self.platform.tag(), self.id)
    }
}

// Never Debug/Serialize a resolved URL: providers can return signed URLs.
#[derive(Clone)]
pub struct ResolvedTrack {
    pub track: Track,
    pub url: String,
    pub format: String,
    pub lrc: String,
}

pub fn text(value: &Value, names: &[&str]) -> String {
    names
        .iter()
        .find_map(|name| {
            let v = value.get(*name)?;
            match v {
                Value::String(s) if !s.is_empty() => Some(s.clone()),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            }
        })
        .unwrap_or_default()
}

fn artist(value: &Value) -> String {
    let direct = text(
        value,
        &[
            "singer",
            // ChKSz 163_search returns `artists` as a plain string.
            "artists",
            "artist",
            "author",
            "singername",
            "artistName",
            "author_name",
        ],
    );
    if !direct.is_empty() {
        return direct;
    }
    ["ar", "artists", "singer", "singers", "artist"]
        .iter()
        .find_map(|key| {
            let list = value.get(*key)?.as_array()?;
            let names = list
                .iter()
                .map(|v| match v.as_str() {
                    Some(name) => name.to_owned(),
                    None => text(v, &["name", "singerName", "title"]),
                })
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>();
            (!names.is_empty()).then(|| names.join(" / "))
        })
        .unwrap_or_default()
}

pub fn parse_track(value: &Value, platform: Platform) -> Option<Track> {
    let id = text(
        value,
        if platform == Platform::Qq {
            &["mid", "songmid", "id"]
        } else {
            &["id", "songid"]
        },
    );
    let name = text(value, &["name", "songname", "title"]);
    if id.is_empty() || name.is_empty() {
        return None;
    }
    let mut album = text(value, &["album", "albumname"]);
    if album.is_empty() {
        album = value
            .get("al")
            .or_else(|| value.get("album"))
            .map(|v| text(v, &["name"]))
            .unwrap_or_default();
    }
    let milliseconds = value
        .get("dt")
        .or_else(|| value.get("duration_ms"))
        .and_then(Value::as_u64);
    let seconds = value
        .get("duration")
        .or_else(|| value.get("interval"))
        .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()));
    Some(Track {
        id,
        platform,
        name,
        singer: artist(value),
        album,
        duration_secs: milliseconds.map(|v| v / 1000).or(seconds.map(|v| {
            // Some sources put milliseconds in `duration`; no track runs 10 h.
            if v > 36_000 { v / 1000 } else { v }
        })),
    })
}

pub fn parse_search(value: &Value, platform: Platform) -> Result<Vec<Track>, String> {
    let candidates = [
        "/list",
        "/data/list",
        "/data/songs",
        "/result/songs",
        "/data/result/songs",
        "/songs",
        "/data",
    ];
    let list = candidates
        .iter()
        .find_map(|path| value.pointer(path).and_then(Value::as_array))
        .ok_or("音乐源返回了无法识别的歌曲列表结构")?;
    let tracks: Vec<_> = list
        .iter()
        .filter_map(|v| parse_track(v, platform))
        .collect();
    if !list.is_empty() && tracks.is_empty() {
        return Err("歌曲列表缺少有效的 ID 或歌名，请检查上游响应结构".into());
    }
    Ok(tracks)
}

pub fn parse_resolved(value: &Value, track: Track) -> Result<ResolvedTrack, String> {
    let candidates = [Some(value), value.get("data"), value.pointer("/data/0")];
    let data = candidates
        .into_iter()
        .flatten()
        .find(|v| !text(v, &["url", "music_url", "musicUrl"]).is_empty())
        .ok_or("音乐源未返回可播放地址")?;
    let url = text(data, &["url", "music_url", "musicUrl"]);
    let parsed = url::Url::parse(&url).map_err(|_| "音乐源返回了无效地址")?;
    if !matches!(parsed.scheme(), "https" | "http")
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err("不支持音乐源返回的地址协议或凭据形式".into());
    }
    let raw_format = text(data, &["format", "type"]);
    let format = match raw_format.to_ascii_lowercase().as_str() {
        "flac" => "flac",
        "mp3" => "mp3",
        "m4a" | "aac" => "m4a",
        "wav" => "wav",
        "ogg" => "ogg",
        _ => "audio",
    }
    .to_string();
    Ok(ResolvedTrack {
        track,
        url,
        format,
        lrc: text(data, &["lrc", "lyric"]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_netease_and_qq_search_shapes() {
        let n = parse_search(&json!({"result":{"songs":[{"id":1,"name":"歌","ar":[{"name":"人"}],"al":{"name":"专辑"},"dt":123000}]}}), Platform::Netease).unwrap();
        assert_eq!(n[0].duration_secs, Some(123));
        assert_eq!(n[0].album, "专辑");
        let ms = parse_search(
            &json!({"list":[{"id":"7","name":"歌","duration":294600,"singers":[{"name":"人"}]}]}),
            Platform::Kugou,
        )
        .unwrap();
        assert_eq!(ms[0].duration_secs, Some(294));
        assert_eq!(ms[0].singer, "人");
        let netease = parse_search(
            &json!({"code":200,"data":[{"id":1,"name":"歌","artists":"周杰伦","album":"专辑"}]}),
            Platform::Netease,
        )
        .unwrap();
        assert_eq!(netease[0].singer, "周杰伦");
        let q = parse_search(
            &json!({"list":[{"mid":"abc","name":"歌","singer":"人"}]}),
            Platform::Qq,
        )
        .unwrap();
        assert_eq!(q[0].id, "abc");
    }

    #[test]
    fn never_maps_native_quality_to_an_alias() {
        assert_eq!(Quality::Lossless.parameter(Platform::Qq), "flac");
        assert_eq!(Quality::Master.parameter(Platform::Netease), "jymaster");
    }
}
