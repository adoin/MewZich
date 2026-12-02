use crate::{
    codec_process::ChildPipe,
    decoder_stream::{ChunkDecoder, Input},
    decoders::{self, DecoderChoice, DecoderSettings, FfmpegBundle, NativeDecoder},
    media,
};
use mewzich_decoder_sdk::{HEADER_SIZE, StreamInfo};
use std::{
    io::Read,
    path::PathBuf,
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

struct MediaFile {
    path: PathBuf,
    _temporary: Option<tempfile::TempDir>,
}
impl MediaFile {
    fn obtain(input: Input, cancel: &AtomicBool) -> Result<Arc<Self>, String> {
        match input {
            Input::Local(path) => Ok(Arc::new(Self {
                path: path.canonicalize().map_err(|_| "本地音频文件不存在")?,
                _temporary: None,
            })),
            Input::Remote(url) => {
                let directory = tempfile::TempDir::new().map_err(|_| "无法创建外部解码缓存")?;
                let path =
                    media::download(&url, directory.path(), "source.audio", cancel, |_, _| {})?;
                Ok(Arc::new(Self {
                    path,
                    _temporary: Some(directory),
                }))
            }
        }
    }
}
#[derive(Clone)]
enum Provider {
    Ffmpeg(FfmpegBundle),
    Native(NativeDecoder),
}
struct External {
    provider: Provider,
    input: Arc<MediaFile>,
    cancel: Arc<AtomicBool>,
    pipe: ChildPipe,
    info: StreamInfo,
    bytes: Vec<u8>,
}
impl External {
    fn start(
        provider: Provider,
        input: Arc<MediaFile>,
        cancel: Arc<AtomicBool>,
        position: u64,
    ) -> Result<Self, String> {
        let (pipe, info) = match &provider {
            Provider::Native(decoder) => {
                decoder.library.verify()?;
                let mut command = Command::new(decoders::helper_path()?);
                command
                    .arg("--decode")
                    .arg(&decoder.library.path)
                    .arg(&input.path)
                    .arg(position.to_string());
                let mut pipe = ChildPipe::spawn(command, cancel.clone(), Duration::from_secs(15))?;
                let mut header = [0; HEADER_SIZE];
                pipe.read_exact(&mut header)
                    .map_err(|_| "原生解码器无法打开音频、已退出或超时")?;
                let info =
                    StreamInfo::from_header(header).map_err(|_| "原生解码器 PCM 协议不兼容")?;
                (pipe, info)
            }
            Provider::Ffmpeg(bundle) => {
                bundle.ffmpeg.verify()?;
                let info = bundle.stream_info(&input.path)?;
                let mut command = Command::new(&bundle.ffmpeg.path);
                command.args([
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-nostdin",
                    "-threads",
                    "1",
                    "-filter_threads",
                    "1",
                    "-protocol_whitelist",
                    "file,pipe",
                ]);
                if position > 0 {
                    command
                        .arg("-ss")
                        .arg(format!("{:.3}", position as f64 / 1000.));
                }
                command.arg("-i").arg(&input.path).args([
                    "-map",
                    "0:a:0",
                    "-vn",
                    "-sn",
                    "-dn",
                    "-threads",
                    "1",
                    "-acodec",
                    "pcm_f32le",
                    "-f",
                    "f32le",
                    "pipe:1",
                ]);
                (
                    ChildPipe::spawn(command, cancel.clone(), Duration::from_secs(30))?,
                    info,
                )
            }
        };
        Ok(Self {
            provider,
            input,
            cancel,
            pipe,
            info,
            bytes: vec![0; info.chunk_samples() * 4],
        })
    }
}
impl ChunkDecoder for External {
    fn channels(&self) -> u16 {
        self.info.channels
    }
    fn sample_rate(&self) -> u32 {
        self.info.sample_rate
    }
    fn duration_ms(&self) -> Option<u64> {
        self.info.duration_ms()
    }
    fn label(&self) -> String {
        match &self.provider {
            Provider::Ffmpeg(_) => "FFmpeg 扩展".into(),
            Provider::Native(p) => p.name.clone(),
        }
    }
    fn read_chunk(&mut self) -> Result<Vec<f32>, String> {
        let mut length = 0;
        while length < self.bytes.len() {
            let n = self
                .pipe
                .read(&mut self.bytes[length..])
                .map_err(|_| "外部解码器失败、崩溃、超时或已取消")?;
            if n == 0 {
                break;
            }
            length += n;
        }
        if length % (4 * usize::from(self.info.channels)) != 0 {
            return Err("外部解码器输出了截断的 PCM 帧".into());
        }
        let mut samples = Vec::with_capacity(length / 4);
        for bytes in self.bytes[..length].chunks_exact(4) {
            let sample = f32::from_le_bytes(bytes.try_into().map_err(|_| "PCM 数据无效")?);
            if !sample.is_finite() {
                return Err("外部解码器输出无效数值".into());
            }
            samples.push(sample);
        }
        Ok(samples)
    }
    fn seek(&mut self, milliseconds: u64) -> Result<(), String> {
        let next = Self::start(
            self.provider.clone(),
            self.input.clone(),
            self.cancel.clone(),
            milliseconds,
        )?;
        if next.info.sample_rate != self.info.sample_rate
            || next.info.channels != self.info.channels
        {
            return Err("定位后音频格式变化，保留原播放位置".into());
        }
        *self = next;
        Ok(())
    }
}
pub fn open(
    input: Input,
    settings: &DecoderSettings,
    cancel: Arc<AtomicBool>,
) -> Result<Box<dyn ChunkDecoder>, String> {
    let providers: Vec<_> = match &settings.choice {
        DecoderChoice::Builtin => Vec::new(),
        DecoderChoice::Ffmpeg => vec![Provider::Ffmpeg(
            settings.ffmpeg.clone().ok_or("请先导入 FFmpeg 文件夹")?,
        )],
        DecoderChoice::Native(id) => vec![Provider::Native(
            settings
                .native
                .iter()
                .find(|p| &p.id == id)
                .cloned()
                .ok_or("所选原生解码器不存在，请重新导入")?,
        )],
        DecoderChoice::Auto => settings
            .ffmpeg
            .iter()
            .cloned()
            .map(Provider::Ffmpeg)
            .chain(
                settings
                    .native
                    .iter()
                    .take(16)
                    .cloned()
                    .map(Provider::Native),
            )
            .collect(),
    };
    if providers.is_empty() {
        return Err("内置解码器无法识别此文件，请导入 FFmpeg 或兼容原生解码器".into());
    }
    let input = MediaFile::obtain(input, &cancel)?;
    let mut last = String::from("没有可用解码器");
    for provider in providers {
        if cancel.load(Ordering::Relaxed) {
            return Err("播放已取消".into());
        }
        match External::start(provider, input.clone(), cancel.clone(), 0) {
            Ok(mut decoder) => match decoder.read_chunk() {
                Ok(first) if !first.is_empty() => {
                    return Ok(Box::new(Prefetched {
                        first: Some(first),
                        decoder,
                    }));
                }
                Ok(_) => last = "外部解码器没有输出音频".into(),
                Err(error) => last = error,
            },
            Err(error) => last = error,
        }
    }
    Err(last)
}
struct Prefetched {
    first: Option<Vec<f32>>,
    decoder: External,
}
impl ChunkDecoder for Prefetched {
    fn channels(&self) -> u16 {
        self.decoder.channels()
    }
    fn sample_rate(&self) -> u32 {
        self.decoder.sample_rate()
    }
    fn duration_ms(&self) -> Option<u64> {
        self.decoder.duration_ms()
    }
    fn label(&self) -> String {
        self.decoder.label()
    }
    fn read_chunk(&mut self) -> Result<Vec<f32>, String> {
        if let Some(first) = self.first.take() {
            Ok(first)
        } else {
            self.decoder.read_chunk()
        }
    }
    fn seek(&mut self, position: u64) -> Result<(), String> {
        self.decoder.seek(position)?;
        self.first = None;
        Ok(())
    }
}
