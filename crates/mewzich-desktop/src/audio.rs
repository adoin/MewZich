use crate::{
    decoder_stream::{self, Input},
    decoders::DecoderSettings,
};
use mewzich_core::dsp::{Effect, Processor};
use rodio::{OutputStream, Sink, Source, buffer::SamplesBuffer};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::Duration,
};

pub enum AudioEvent {
    Ready(u64, Option<u64>),
    Position(u64, u64),
    Paused(u64, bool),
    Ended(u64),
    Error(u64, String),
    Warning(u64, String),
    DecoderInfo(u64, String),
}
enum Command {
    Play(u64, Input, Arc<AtomicBool>, Vec<Effect>, DecoderSettings),
    Toggle,
    Volume(f32),
    Seek(u64),
    Stop,
}
pub struct Audio {
    commands: SyncSender<Command>,
    cancellation: Option<Arc<AtomicBool>>,
    effects: Vec<Effect>,
    decoders: DecoderSettings,
}
impl Audio {
    pub fn start(events: mpsc::Sender<AudioEvent>) -> Result<Self, String> {
        let (commands, receive) = mpsc::sync_channel(8);
        thread::Builder::new()
            .name("audio-control".into())
            .spawn(move || run(receive, events))
            .map_err(|_| "无法启动播放器线程")?;
        Ok(Self {
            commands,
            cancellation: None,
            effects: Vec::new(),
            decoders: DecoderSettings::default(),
        })
    }
    pub fn set_effects(&mut self, effects: Vec<Effect>) {
        self.effects = effects;
    }
    pub fn set_decoders(&mut self, settings: DecoderSettings) {
        self.decoders = settings;
    }
    pub fn remote(&mut self, id: u64, url: String) -> Result<(), String> {
        self.play(id, Input::Remote(url))
    }
    pub fn local(&mut self, id: u64, path: PathBuf) -> Result<(), String> {
        self.play(id, Input::Local(path))
    }
    fn play(&mut self, id: u64, input: Input) -> Result<(), String> {
        self.cancel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.commands
            .try_send(Command::Play(
                id,
                input,
                cancel.clone(),
                self.effects.clone(),
                self.decoders.clone(),
            ))
            .map_err(|_| "播放器忙，请稍后再试")?;
        self.cancellation = Some(cancel);
        Ok(())
    }
    fn cancel(&mut self) {
        if let Some(cancel) = self.cancellation.take() {
            cancel.store(true, Ordering::Relaxed);
        }
    }
    pub fn toggle(&self) {
        let _ = self.commands.try_send(Command::Toggle);
    }
    pub fn volume(&self, level: f32) {
        let _ = self.commands.try_send(Command::Volume(level.clamp(0., 1.)));
    }
    pub fn seek(&self, milliseconds: u64) {
        let _ = self.commands.try_send(Command::Seek(milliseconds));
    }
    pub fn stop(&mut self) {
        self.cancel();
        let _ = self.commands.try_send(Command::Stop);
    }
}
impl Drop for Audio {
    fn drop(&mut self) {
        self.stop();
    }
}

// Only these small, already-decoded chunks enter the audio callback. Network IO
// and codec work stay on a separate feeder. At most four 8192-sample chunks queue.
struct Counted {
    source: SamplesBuffer<f32>,
    position: Arc<AtomicU64>,
}
impl Iterator for Counted {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let sample = self.source.next()?;
        self.position.fetch_add(1, Ordering::Relaxed);
        Some(sample)
    }
}
impl Source for Counted {
    fn current_frame_len(&self) -> Option<usize> {
        self.source.current_frame_len()
    }
    fn channels(&self) -> u16 {
        self.source.channels()
    }
    fn sample_rate(&self) -> u32 {
        self.source.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.source.total_duration()
    }
}

fn run(commands: Receiver<Command>, events: mpsc::Sender<AudioEvent>) {
    let mut output = None;
    let mut current: Option<(u64, Arc<Sink>, Arc<AtomicBool>, mpsc::Sender<u64>)> = None;
    let mut volume = 0.75;
    while let Ok(command) = commands.recv() {
        match command {
            Command::Play(id, input, cancel, effects, settings) => {
                if let Some((_, sink, old, _)) = current.take() {
                    old.store(true, Ordering::Relaxed);
                    sink.stop();
                }
                if cancel.load(Ordering::Relaxed) {
                    continue;
                }
                if output.is_none() {
                    match OutputStream::try_default() {
                        Ok(device) => output = Some(device),
                        Err(_) => {
                            let _ = events.send(AudioEvent::Error(
                                id,
                                "无法打开音频输出，请检查扬声器或耳机".into(),
                            ));
                            continue;
                        }
                    }
                }
                let Some((_, handle)) = output.as_ref() else {
                    continue;
                };
                let sink = match Sink::try_new(handle) {
                    Ok(sink) => Arc::new(sink),
                    Err(_) => {
                        let _ = events.send(AudioEvent::Error(id, "无法创建音频播放通道".into()));
                        continue;
                    }
                };
                sink.set_volume(volume);
                let (seek, seeks) = mpsc::channel();
                current = Some((id, sink.clone(), cancel.clone(), seek));
                let events_for_thread = events.clone();
                let result = thread::Builder::new()
                    .name("audio-decode".into())
                    .spawn(move || {
                        let failed_sink = sink.clone();
                        if let Err(message) = feed(
                            id,
                            input,
                            sink,
                            cancel.clone(),
                            seeks,
                            &events_for_thread,
                            effects,
                            settings,
                        ) && !cancel.load(Ordering::Relaxed)
                        {
                            failed_sink.stop();
                            let _ = events_for_thread.send(AudioEvent::Error(id, message));
                        }
                    });
                if result.is_err() {
                    let _ = events.send(AudioEvent::Error(id, "无法启动音频解码线程".into()));
                }
            }
            Command::Toggle => {
                if let Some((id, sink, _, _)) = &current {
                    if sink.is_paused() {
                        sink.play();
                    } else {
                        sink.pause();
                    }
                    let _ = events.send(AudioEvent::Paused(*id, sink.is_paused()));
                }
            }
            Command::Volume(level) => {
                volume = level;
                if let Some((_, sink, _, _)) = &current {
                    sink.set_volume(level);
                }
            }
            Command::Seek(ms) => {
                if let Some((_, _, _, seek)) = &current {
                    let _ = seek.send(ms);
                }
            }
            Command::Stop => {
                if let Some((_, sink, cancel, _)) = current.take() {
                    cancel.store(true, Ordering::Relaxed);
                    sink.stop();
                }
            }
        }
    }
    if let Some((_, sink, cancel, _)) = current {
        cancel.store(true, Ordering::Relaxed);
        sink.stop();
    }
}

fn feed(
    id: u64,
    input: Input,
    sink: Arc<Sink>,
    cancel: Arc<AtomicBool>,
    seeks: Receiver<u64>,
    events: &mpsc::Sender<AudioEvent>,
    effects: Vec<Effect>,
    settings: DecoderSettings,
) -> Result<(), String> {
    let mut decoder = decoder_stream::open(input, &settings, cancel.clone())?;
    let duration = decoder.duration_ms();
    let channels = decoder.channels();
    let rate = decoder.sample_rate();
    if channels == 0 || channels > 32 || !(8000..=768000).contains(&rate) {
        return Err("解码器返回了不支持的音频参数".into());
    }
    let _ = events.send(AudioEvent::DecoderInfo(
        id,
        format!("{} · {} Hz · {} 声道", decoder.label(), rate, channels),
    ));
    let mut processor = Processor::new(rate, channels, &effects);
    let position = Arc::new(AtomicU64::new(0));
    let mut ready = false;
    let mut done = false;
    let mut last_report = std::time::Instant::now();
    loop {
        if cancel.load(Ordering::Relaxed) {
            sink.stop();
            return Ok(());
        }
        if let Some(target) = seeks.try_iter().last() {
            let was_paused = sink.is_paused();
            // Seek the decoder, not a queued sample chunk. On failure keep the queue.
            if decoder.seek(target).is_err() {
                let _ = events.send(AudioEvent::Warning(
                    id,
                    "此音频暂不支持定位，请继续播放或重新打开".into(),
                ));
            } else {
                sink.clear();
                processor = Processor::new(rate, channels, &effects);
                position.store(
                    target
                        .saturating_mul(u64::from(rate))
                        .saturating_mul(u64::from(channels))
                        / 1000,
                    Ordering::Relaxed,
                );
                if !was_paused {
                    sink.play();
                }
                done = false;
            }
        }
        if last_report.elapsed() >= Duration::from_millis(200) && ready {
            let samples = position.load(Ordering::Relaxed);
            let ms = samples.saturating_mul(1000) / (u64::from(rate) * u64::from(channels)).max(1);
            let _ = events.send(AudioEvent::Position(id, ms));
            last_report = std::time::Instant::now();
        }
        if done {
            if !ready {
                return Err("此音频没有可解码的音频帧".into());
            }
            if sink.empty() {
                let _ = events.send(AudioEvent::Ended(id));
                return Ok(());
            }
        } else if sink.len() < 4 {
            let mut samples = decoder.read_chunk()?;
            processor.process(&mut samples);
            if samples.is_empty() {
                done = true;
                continue;
            }
            sink.append(Counted {
                source: SamplesBuffer::new(channels, rate, samples),
                position: position.clone(),
            });
            if !ready {
                let _ = events.send(AudioEvent::Ready(id, duration));
                ready = true;
            }
            continue;
        }
        thread::sleep(Duration::from_millis(25));
    }
}
