use crate::{
    decoders::{DecoderChoice, DecoderSettings},
    media::ProgressiveReader,
};
use rodio::{Decoder, Source};
use std::{
    fs::File,
    io::{BufReader, Read, Seek},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

#[derive(Clone)]
pub enum Input {
    Remote(String),
    Local(PathBuf),
}
pub trait ChunkDecoder: Send {
    fn channels(&self) -> u16;
    fn sample_rate(&self) -> u32;
    fn duration_ms(&self) -> Option<u64>;
    fn read_chunk(&mut self) -> Result<Vec<f32>, String>;
    fn seek(&mut self, milliseconds: u64) -> Result<(), String>;
    fn label(&self) -> String;
}
trait ReadSeek: Read + Seek + Send + Sync {}
impl<T: Read + Seek + Send + Sync> ReadSeek for T {}
struct Builtin {
    source: Box<dyn Source<Item = f32> + Send>,
    failure: Option<Arc<AtomicBool>>,
    duration: Option<u64>,
}
impl ChunkDecoder for Builtin {
    fn channels(&self) -> u16 {
        self.source.channels()
    }
    fn sample_rate(&self) -> u32 {
        self.source.sample_rate()
    }
    fn duration_ms(&self) -> Option<u64> {
        self.duration
    }
    fn label(&self) -> String {
        "内置 Symphonia".into()
    }
    fn read_chunk(&mut self) -> Result<Vec<f32>, String> {
        let channels = usize::from(self.channels()).max(1);
        let samples = self
            .source
            .by_ref()
            .take((8192 / channels) * channels)
            .collect::<Vec<_>>();
        if self
            .failure
            .as_ref()
            .is_some_and(|f| f.load(Ordering::Relaxed))
        {
            return Err("音频传输中断或缓存不完整".into());
        }
        if samples.len() % channels != 0 || samples.iter().any(|s| !s.is_finite()) {
            return Err("内置解码器返回了无效音频帧".into());
        }
        Ok(samples)
    }
    fn seek(&mut self, milliseconds: u64) -> Result<(), String> {
        self.source
            .try_seek(Duration::from_millis(milliseconds))
            .map_err(|_| "此音频暂不支持定位".into())
    }
}
fn builtin(input: &Input, cancel: Arc<AtomicBool>) -> Result<Box<dyn ChunkDecoder>, String> {
    let mut failure = None;
    let reader: Box<dyn ReadSeek> = match input {
        Input::Remote(url) => {
            let reader = ProgressiveReader::start(url.clone(), cancel)?;
            failure = Some(reader.failure_flag());
            Box::new(reader)
        }
        Input::Local(path) => Box::new(File::open(path).map_err(|_| "无法读取本地音频文件")?),
    };
    let decoder = Decoder::new(BufReader::with_capacity(64 * 1024, reader))
        .map_err(|_| "内置解码器无法识别此音频")?;
    let duration = decoder.total_duration().map(|d| d.as_millis() as u64);
    Ok(Box::new(Builtin {
        source: Box::new(decoder.convert_samples::<f32>()),
        failure,
        duration,
    }))
}
pub fn open(
    input: Input,
    settings: &DecoderSettings,
    cancel: Arc<AtomicBool>,
) -> Result<Box<dyn ChunkDecoder>, String> {
    if matches!(
        settings.choice,
        DecoderChoice::Auto | DecoderChoice::Builtin
    ) {
        match builtin(&input, cancel.clone()) {
            Ok(decoder) => return Ok(decoder),
            Err(error) if settings.choice == DecoderChoice::Builtin => return Err(error),
            Err(_) => {}
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("播放已取消".into());
    }
    crate::external_decoder::open(input, settings, cancel)
}
