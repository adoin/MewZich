use crate::{
    lyrics::Lyrics,
    models::{self, Platform, Quality, ResolvedTrack, Track},
};
use reqwest::blocking::Client;
use serde_json::Value;
use std::{
    fmt,
    io::Read,
    thread,
    time::{Duration, Instant},
};

const BASE: &str = "https://api.chksz.com";
const MAX_JSON: u64 = 32 * 1024 * 1024;

// Intentionally neither Debug nor Serialize. Persistent storage belongs to the OS vault.
#[derive(Clone)]
pub struct ApiKey(String);
impl ApiKey {
    pub fn parse(value: &str) -> Result<Self, ApiError> {
        let value = value.trim();
        if !value.starts_with("chksz_")
            || value.len() < 12
            || value.len() > 512
            || !value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err(ApiError::local("请粘贴有效的 chksz_ 个人 API Key"));
        }
        Ok(Self(value.to_owned()))
    }
    /// Only pass this to the OS credential vault or the fixed ChKSz request builder.
    pub fn expose_for_authentication(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, Default)]
pub struct Quota {
    pub free: Option<u64>,
    pub paid: Option<u64>,
    pub rate_limit: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct ApiError {
    pub status: Option<u16>,
    pub message: String,
    pub retry_after: Option<u64>,
}
impl ApiError {
    pub fn local(message: impl Into<String>) -> Self {
        Self {
            status: None,
            message: message.into(),
            retry_after: None,
        }
    }
}
impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(status) = self.status {
            write!(f, "HTTP {status} · ")?;
        }
        write!(f, "{}", self.message)?;
        if let Some(wait) = self.retry_after {
            write!(f, "（请等待 {wait} 秒后再试）")?;
        }
        Ok(())
    }
}
impl std::error::Error for ApiError {}

pub struct ApiClient {
    client: Client,
    key: ApiKey,
    next_request: Instant,
    paused: Option<ApiError>,
    pub quota: Quota,
}
impl ApiClient {
    pub fn new(key: ApiKey) -> Result<Self, ApiError> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(12))
            .timeout(Duration::from_secs(60))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("MewZich/0.1")
            .build()
            .map_err(|_| ApiError::local("无法初始化 HTTPS 客户端"))?;
        Ok(Self {
            client,
            key,
            next_request: Instant::now(),
            paused: None,
            quota: Quota::default(),
        })
    }

    fn request(&mut self, path: &str, params: &[(&str, String)]) -> Result<Value, ApiError> {
        if let Some(error) = &self.paused {
            return Err(error.clone());
        }
        let now = Instant::now();
        if self.next_request > now {
            let delay = self.next_request - now;
            if delay > Duration::from_secs(4) {
                return Err(ApiError {
                    status: Some(429),
                    message: "仍处于服务端限流等待期".into(),
                    retry_after: Some(delay.as_secs() + 1),
                });
            }
            thread::sleep(delay);
        }
        // One worker, at most 19.35 requests/minute. Every request, including errors, counts.
        self.next_request = Instant::now() + Duration::from_millis(3100);
        let response = self
            .client
            .get(format!("{BASE}{path}"))
            .query(params)
            .query(&[("apikey", self.key.expose_for_authentication())])
            .send()
            .map_err(|_| ApiError::local("连接 ChKSz 失败或超时，请检查网络后重试"))?;
        let status = response.status().as_u16();
        let header_num = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok())
        };
        self.quota = Quota {
            free: header_num("X-Quota-Free-Remaining"),
            paid: header_num("X-Quota-Paid-Remaining"),
            rate_limit: header_num("X-RateLimit-Limit"),
        };
        let retry_after = header_num("Retry-After");
        let mut bytes = Vec::new();
        response
            .take(MAX_JSON + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| ApiError::local("读取 API 响应失败"))?;
        if bytes.len() as u64 > MAX_JSON {
            return Err(ApiError::local("API 响应过大，已停止读取"));
        }
        let parsed = serde_json::from_slice::<Value>(&bytes);
        let value = parsed.as_ref().ok();
        let upstream_message = value
            .map(|v| models::text(v, &["msg", "message"]))
            .unwrap_or_default();
        let business_code = value
            .and_then(|v| v.get("code"))
            .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()));
        let failed = !(200..300).contains(&status)
            || business_code.is_some_and(|code| !matches!(code, 0 | 1 | 200))
            || value
                .and_then(|v| v.get("success"))
                .and_then(Value::as_bool)
                == Some(false);
        if failed {
            let message = if upstream_message.is_empty() {
                "接口调用失败，响应未提供错误说明".into()
            } else {
                redact_keys(&upstream_message)
            };
            let error = ApiError {
                status: Some(status),
                message,
                retry_after: if status == 429 {
                    Some(retry_after.unwrap_or(60))
                } else {
                    None
                },
            };
            if status == 429 {
                self.next_request =
                    Instant::now() + Duration::from_secs(retry_after.unwrap_or(60).min(86400));
            }
            if matches!(status, 401 | 402 | 403) {
                self.paused = Some(error.clone());
            }
            return Err(error);
        }
        parsed.map_err(|_| ApiError::local("API 未返回有效 JSON"))
    }

    pub fn search(&mut self, platform: Platform, keyword: &str) -> Result<Vec<Track>, ApiError> {
        let keyword = keyword.trim();
        if keyword.is_empty() {
            return Err(ApiError::local("请输入歌曲、歌手或专辑"));
        }
        let (path, params) = match platform {
            Platform::Local => return Err(ApiError::local("本地音乐不会调用在线搜索")),
            Platform::Netease => (
                "/api/163_search",
                vec![
                    ("keyword", keyword.to_owned()),
                    ("limit", "30".into()),
                    ("offset", "0".into()),
                ],
            ),
            Platform::Qq => (
                "/api/qq_music",
                vec![("msg", keyword.to_owned()), ("num", "30".into())],
            ),
            Platform::Kugou => ("/api/kugou_music", vec![("msg", keyword.to_owned())]),
        };
        let value = self.request(path, &params)?;
        models::parse_search(&value, platform).map_err(ApiError::local)
    }

    pub fn resolve(&mut self, track: &Track, quality: Quality) -> Result<ResolvedTrack, ApiError> {
        let (path, id_key, quality_key) = match track.platform {
            Platform::Local => {
                return Err(ApiError::local("本地文件不存在或未导入，已停止网络解析"));
            }
            Platform::Netease => ("/api/163_music", "id", "level"),
            Platform::Qq => ("/api/qq_music", "mid", "size"),
            Platform::Kugou => ("/api/kugou_music", "id", "size"),
        };
        let value = self.request(
            path,
            &[
                (id_key, track.id.clone()),
                (quality_key, quality.parameter(track.platform).into()),
                ("type", "json".into()),
            ],
        )?;
        models::parse_resolved(&value, track.clone()).map_err(ApiError::local)
    }

    pub fn lyrics(&mut self, id: &str) -> Result<Lyrics, ApiError> {
        let value = self.request("/api/163_lyric", &[("id", id.to_owned())])?;
        let data = value.get("data").unwrap_or(&value);
        Ok(Lyrics::select(
            &models::text(data, &["yrc"]),
            &models::text(data, &["lrc"]),
            &models::text(data, &["ytlrc"]),
            &models::text(data, &["tlyric"]),
        ))
    }

    pub fn playlist(&mut self, id: &str) -> Result<(String, Vec<Track>), ApiError> {
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(ApiError::local("请输入网易云歌单数字 ID"));
        }
        let value = self.request("/api/163_playlist", &[("id", id.to_owned())])?;
        let data = value
            .pointer("/data/playlist")
            .or_else(|| value.get("playlist"))
            .or_else(|| value.get("data"))
            .unwrap_or(&value);
        let title = models::text(data, &["name", "title"]);
        let list = data
            .get("tracks")
            .or_else(|| data.get("songs"))
            .or_else(|| data.get("list"))
            .and_then(Value::as_array)
            .ok_or_else(|| ApiError::local("无法识别歌单歌曲结构"))?;
        let tracks: Vec<_> = list
            .iter()
            .filter_map(|v| models::parse_track(v, Platform::Netease))
            .collect();
        if !list.is_empty() && tracks.is_empty() {
            return Err(ApiError::local("歌单中没有可识别的歌曲 ID"));
        }
        Ok((title, tracks))
    }
}

pub fn redact_keys(text: &str) -> String {
    let mut result = String::new();
    let mut rest = text;
    while let Some(index) = rest.find("chksz_") {
        result.push_str(&rest[..index]);
        result.push_str("[API Key 已隐藏]");
        let tail = &rest[index + 6..];
        let end = tail
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
            .unwrap_or(tail.len());
        rest = &tail[end..];
    }
    result.push_str(rest);
    result
}
