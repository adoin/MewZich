use crate::codec_process::ChildPipe;
use mewzich_core::identity::valid_id;
use mewzich_decoder_sdk::{F32_INTERLEAVED, StreamInfo};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DecoderChoice {
    #[default]
    Auto,
    Builtin,
    Ffmpeg,
    Native(String),
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DecoderSettings {
    pub choice: DecoderChoice,
    pub ffmpeg: Option<FfmpegBundle>,
    pub native: Vec<NativeDecoder>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct CheckedFile {
    pub path: PathBuf,
    pub sha256: String,
}
impl CheckedFile {
    pub fn register(path: &Path) -> Result<Self, String> {
        let path = path.canonicalize().map_err(|_| "解码器文件不存在")?;
        Ok(Self {
            sha256: file_hash(&path)?,
            path,
        })
    }
    pub fn verify(&self) -> Result<(), String> {
        if file_hash(&self.path)? != self.sha256 {
            return Err("解码器文件自导入后发生变化，请重新导入".into());
        }
        Ok(())
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct FfmpegBundle {
    pub ffmpeg: CheckedFile,
    pub ffprobe: CheckedFile,
    pub version: String,
    pub codecs: Vec<String>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct NativeDecoder {
    pub id: String,
    pub name: String,
    pub extensions: Vec<String>,
    pub library: CheckedFile,
}
#[derive(Deserialize)]
struct NativeProbe {
    abi_version: u32,
    id: String,
    name: String,
    extensions: String,
}
pub enum Imported {
    Ffmpeg(FfmpegBundle),
    Native(NativeDecoder),
}
fn file_hash(path: &Path) -> Result<String, String> {
    let metadata = fs::metadata(path).map_err(|_| "解码器文件不可读取")?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > 512 * 1024 * 1024 {
        return Err("解码器文件类型或大小无效（上限 512 MiB）".into());
    }
    let mut file = File::open(path).map_err(|_| "无法读取解码器")?;
    let mut hash = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let n = file.read(&mut buffer).map_err(|_| "读取解码器失败")?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}
fn executable(name: &str) -> String {
    if cfg!(target_os = "windows") {
        format!("{name}.exe")
    } else {
        name.into()
    }
}
pub fn helper_path() -> Result<PathBuf, String> {
    let current = std::env::current_exe().map_err(|_| "无法定位解码器宿主")?;
    let path = current
        .parent()
        .ok_or("无法定位解码器宿主")?
        .join(executable("mewzich-codec-host"));
    if !path.is_file() {
        return Err("发行包缺少 mewzich-codec-host，请安装包含解码器宿主的完整版本".into());
    }
    Ok(path)
}
pub fn import_ffmpeg(selection: &Path) -> Result<FfmpegBundle, String> {
    let folder = if selection.is_dir() {
        selection.to_owned()
    } else {
        selection.parent().ok_or("无效的 FFmpeg 路径")?.to_owned()
    };
    let folder = if folder.join(executable("ffmpeg")).is_file() {
        folder
    } else {
        folder.join("bin")
    };
    let ffmpeg = CheckedFile::register(&folder.join(executable("ffmpeg")))?;
    let ffprobe = CheckedFile::register(&folder.join(executable("ffprobe")))
        .map_err(|_| "请导入同时包含 ffmpeg 与 ffprobe 的完整文件夹")?;
    let mut command = Command::new(&ffmpeg.path);
    command.args(["-hide_banner", "-version"]);
    let version = String::from_utf8(ChildPipe::capture(
        command,
        64 * 1024,
        Duration::from_secs(6),
    )?)
    .map_err(|_| "FFmpeg 版本输出无效")?;
    let version = version
        .lines()
        .next()
        .filter(|line| line.starts_with("ffmpeg version "))
        .ok_or("选中的程序不是有效 FFmpeg")?
        .chars()
        .take(180)
        .collect::<String>();
    let mut command = Command::new(&ffprobe.path);
    command.args(["-hide_banner", "-version"]);
    let probe_version = ChildPipe::capture(command, 64 * 1024, Duration::from_secs(6))?;
    if !probe_version.starts_with(b"ffprobe version ") {
        return Err("ffprobe 验证失败".into());
    }
    let mut command = Command::new(&ffmpeg.path);
    command.args(["-hide_banner", "-decoders"]);
    let output = String::from_utf8(ChildPipe::capture(
        command,
        256 * 1024,
        Duration::from_secs(8),
    )?)
    .map_err(|_| "FFmpeg 能力输出无效")?;
    let mut codecs = BTreeSet::new();
    for line in output.lines() {
        let mut tokens = line.split_whitespace();
        if let (Some(flags), Some(name)) = (tokens.next(), tokens.next())
            && flags.starts_with('A')
            && (6..=8).contains(&flags.len())
            && name.len() <= 64
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            codecs.insert(name.to_owned());
        }
    }
    if codecs.is_empty() || codecs.len() > 1024 {
        return Err("未发现有效的 FFmpeg 音频解码器能力列表".into());
    }
    ffmpeg.verify()?;
    ffprobe.verify()?;
    Ok(FfmpegBundle {
        ffmpeg,
        ffprobe,
        version,
        codecs: codecs.into_iter().collect(),
    })
}
pub fn import_native(path: &Path) -> Result<NativeDecoder, String> {
    let expected = if cfg!(target_os = "windows") {
        "dll"
    } else if cfg!(target_os = "macos") {
        "dylib"
    } else {
        "so"
    };
    if path
        .extension()
        .and_then(|s| s.to_str())
        .is_none_or(|e| !e.eq_ignore_ascii_case(expected))
    {
        return Err(format!("当前平台请选择 .{expected} 解码器插件"));
    }
    let library = CheckedFile::register(path)?;
    let mut command = Command::new(helper_path()?);
    command.arg("--probe").arg(&library.path);
    let bytes = ChildPipe::capture(command, 8192, Duration::from_secs(6))
        .map_err(|_| "原生解码器验证失败：可能不符合 MewZich 接口、架构不匹配、依赖缺失或超时")?;
    let probe: NativeProbe =
        serde_json::from_slice(&bytes).map_err(|_| "动态库没有返回有效的 MewZich 解码器信息")?;
    if probe.abi_version != 1
        || !valid_id(&probe.id)
        || probe.name.trim().is_empty()
        || probe.name.chars().count() > 128
        || probe.name.chars().any(char::is_control)
    {
        return Err("解码器接口版本或身份无效".into());
    }
    let extensions: Vec<_> = probe
        .extensions
        .split(',')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_owned())
        .collect();
    if extensions.len() > 64
        || extensions.iter().any(|e| {
            e.len() > 16
                || !e
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
    {
        return Err("解码器扩展名声明无效".into());
    }
    library.verify()?;
    Ok(NativeDecoder {
        id: probe.id,
        name: probe.name,
        extensions,
        library,
    })
}
impl FfmpegBundle {
    pub fn stream_info(&self, input: &Path) -> Result<StreamInfo, String> {
        self.ffprobe.verify()?;
        let mut command = Command::new(&self.ffprobe.path);
        command
            .args([
                "-v",
                "error",
                "-protocol_whitelist",
                "file,pipe",
                "-select_streams",
                "a:0",
                "-show_entries",
                "stream=sample_rate,channels,duration:format=duration",
                "-of",
                "json",
            ])
            .arg(input);
        let bytes = ChildPipe::capture(command, 64 * 1024, Duration::from_secs(15))?;
        let value: serde_json::Value =
            serde_json::from_slice(&bytes).map_err(|_| "无法解析音频流信息")?;
        let stream = value
            .pointer("/streams/0")
            .ok_or("文件没有可识别的音频流")?;
        let number =
            |value: &serde_json::Value| value.as_u64().or_else(|| value.as_str()?.parse().ok());
        let rate = stream
            .get("sample_rate")
            .and_then(number)
            .and_then(|n| u32::try_from(n).ok())
            .ok_or("无效的采样率")?;
        let channels = stream
            .get("channels")
            .and_then(number)
            .and_then(|n| u16::try_from(n).ok())
            .ok_or("无效的声道数")?;
        let duration = stream
            .get("duration")
            .or_else(|| value.pointer("/format/duration"))
            .and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse().ok()))
            .filter(|v| v.is_finite() && *v > 0.);
        let info = StreamInfo {
            sample_rate: rate,
            channels,
            sample_format: F32_INTERLEAVED,
            total_frames: duration
                .map(|seconds| (seconds * f64::from(rate)) as u64)
                .unwrap_or(0),
        };
        if !info.valid() {
            return Err("FFmpeg 返回的采样率或声道数超过宿主支持范围".into());
        }
        Ok(info)
    }
}
