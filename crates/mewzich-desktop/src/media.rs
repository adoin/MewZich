use reqwest::blocking::{Client, Response};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
const LIMIT: u64 = 512 * 1024 * 1024;

fn response(url: &str) -> Result<Response, String> {
    // No ChKSz credentials or headers are attached to media-origin requests.
    if url.contains("chksz_") {
        return Err("媒体地址包含 API Key，已拒绝发送".into());
    }
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(300))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 || attempt.url().as_str().contains("chksz_") {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .build()
        .map_err(|_| "无法初始化媒体连接")?;
    let response = client.get(url).send().map_err(|_| "媒体连接失败或超时")?;
    if !response.status().is_success() {
        return Err(format!(
            "媒体服务器返回 HTTP {}",
            response.status().as_u16()
        ));
    }
    if response.content_length().is_some_and(|v| v > LIMIT) {
        return Err("单曲超过 512 MiB 安全上限".into());
    }
    let mime = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if mime.contains("text/html") || mime.contains("application/json") {
        return Err("媒体服务器返回了网页或错误数据".into());
    }
    Ok(response)
}

pub fn download(
    url: &str,
    directory: &Path,
    name: &str,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<PathBuf, String> {
    fs::create_dir_all(directory).map_err(|_| "无法创建音乐下载目录")?;
    let mut source = response(url)?;
    let total = source.content_length();
    let mut file =
        tempfile::NamedTempFile::new_in(directory).map_err(|_| "无法创建下载临时文件")?;
    let mut buffer = [0_u8; 64 * 1024];
    let mut received = 0_u64;
    let mut last_progress = Instant::now();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("下载已取消".into());
        }
        let n = source
            .read(&mut buffer)
            .map_err(|_| "下载中断，请重新下载")?;
        if n == 0 {
            break;
        }
        received += n as u64;
        if received > LIMIT {
            return Err("单曲超过 512 MiB，下载已停止".into());
        }
        file.write_all(&buffer[..n])
            .map_err(|_| "写入失败，请检查磁盘空间")?;
        if last_progress.elapsed() >= Duration::from_millis(350) {
            progress(received, total);
            last_progress = Instant::now();
        }
    }
    if received == 0 || total.is_some_and(|v| v != received) {
        return Err("下载文件不完整，未加入本地曲库".into());
    }
    file.as_file().sync_all().map_err(|_| "无法保存下载文件")?;
    if cancel.load(Ordering::Relaxed) {
        return Err("下载已取消".into());
    }
    let mut destination = directory.join(name);
    let stem = Path::new(name)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy();
    let extension = Path::new(name)
        .extension()
        .unwrap_or_default()
        .to_string_lossy();
    for index in 1..=999 {
        if !destination.exists() {
            break;
        }
        destination = directory.join(format!("{stem} ({index}).{extension}"));
    }
    file.persist_noclobber(&destination)
        .map_err(|_| "目标文件已存在或无法保存；没有覆盖已有音乐")?;
    progress(received, Some(received));
    Ok(destination)
}

#[derive(Default)]
struct Progress {
    available: u64,
    total: Option<u64>,
    finished: bool,
    error: bool,
}
struct Spool {
    _path: tempfile::TempPath,
    progress: Mutex<Progress>,
    ready: Condvar,
    cancel: Arc<AtomicBool>,
    stopped: AtomicBool,
    failed: Arc<AtomicBool>,
}
/// The file grows on disk; reads wait for arrived bytes, rather than returning
/// premature EOF. Seeking never creates an in-memory full-song buffer.
pub struct ProgressiveReader {
    file: File,
    spool: Arc<Spool>,
    position: u64,
}
impl ProgressiveReader {
    pub fn start(url: String, cancel: Arc<AtomicBool>) -> Result<Self, String> {
        let temporary = tempfile::NamedTempFile::new().map_err(|_| "无法创建播放缓存")?;
        let path = temporary.into_temp_path();
        let file = File::open(&path).map_err(|_| "无法读取播放缓存")?;
        let mut writer = OpenOptions::new()
            .write(true)
            .open(&path)
            .map_err(|_| "无法写入播放缓存")?;
        let spool = Arc::new(Spool {
            _path: path,
            progress: Mutex::new(Progress::default()),
            ready: Condvar::new(),
            cancel,
            stopped: AtomicBool::new(false),
            failed: Arc::new(AtomicBool::new(false)),
        });
        let producer = spool.clone();
        thread::Builder::new()
            .name("media-spool".into())
            .spawn(move || {
                let result = (|| -> Result<(), String> {
                    let mut source = response(&url)?;
                    let total = source.content_length();
                    producer.progress.lock().map_err(|_| "缓存状态错误")?.total = total;
                    producer.ready.notify_all();
                    let mut buffer = [0_u8; 64 * 1024];
                    let mut count = 0_u64;
                    loop {
                        if producer.cancel.load(Ordering::Relaxed)
                            || producer.stopped.load(Ordering::Relaxed)
                        {
                            return Err("播放已取消".into());
                        }
                        let n = source.read(&mut buffer).map_err(|_| "媒体传输中断")?;
                        if n == 0 {
                            break;
                        }
                        count += n as u64;
                        if count > LIMIT {
                            return Err("播放缓存超过上限".into());
                        }
                        writer.write_all(&buffer[..n]).map_err(|_| "缓存写入失败")?;
                        producer
                            .progress
                            .lock()
                            .map_err(|_| "缓存状态错误")?
                            .available = count;
                        producer.ready.notify_all();
                    }
                    if count == 0 || total.is_some_and(|n| n != count) {
                        return Err("音频不完整".into());
                    }
                    Ok(())
                })();
                producer.failed.store(result.is_err(), Ordering::Relaxed);
                if let Ok(mut progress) = producer.progress.lock() {
                    progress.finished = true;
                    progress.error = result.is_err();
                }
                producer.ready.notify_all();
            })
            .map_err(|_| "无法启动媒体线程")?;
        Ok(Self {
            file,
            spool,
            position: 0,
        })
    }
    pub fn failure_flag(&self) -> Arc<AtomicBool> {
        self.spool.failed.clone()
    }
    fn wait<'a>(
        &'a self,
        progress: std::sync::MutexGuard<'a, Progress>,
    ) -> io::Result<std::sync::MutexGuard<'a, Progress>> {
        let (progress, timeout) = self
            .spool
            .ready
            .wait_timeout(progress, Duration::from_secs(20))
            .map_err(|_| io::Error::other("缓存状态错误"))?;
        if timeout.timed_out() {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "播放缓冲超时"));
        }
        Ok(progress)
    }
}
impl Read for ProgressiveReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let mut progress = self
            .spool
            .progress
            .lock()
            .map_err(|_| io::Error::other("缓存状态错误"))?;
        while self.position >= progress.available && !progress.finished {
            if self.spool.cancel.load(Ordering::Relaxed) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "播放已取消"));
            }
            progress = self.wait(progress)?;
        }
        if self.position >= progress.available {
            if progress.error {
                return Err(io::Error::other("音频缓存传输失败"));
            }
            return Ok(0);
        }
        let length = (progress.available - self.position).min(buffer.len() as u64) as usize;
        drop(progress);
        let n = self.file.read(&mut buffer[..length])?;
        self.position += n as u64;
        Ok(n)
    }
}
impl Seek for ProgressiveReader {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let target = match from {
            SeekFrom::Start(n) => i128::from(n),
            SeekFrom::Current(n) => i128::from(self.position) + i128::from(n),
            SeekFrom::End(n) => {
                let mut progress = self
                    .spool
                    .progress
                    .lock()
                    .map_err(|_| io::Error::other("缓存状态错误"))?;
                while progress.total.is_none() && !progress.finished {
                    progress = self.wait(progress)?;
                }
                i128::from(progress.total.unwrap_or(progress.available)) + i128::from(n)
            }
        };
        if target < 0 || target > i128::from(LIMIT) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "无效的播放位置",
            ));
        }
        self.position = self.file.seek(SeekFrom::Start(target as u64))?;
        Ok(self.position)
    }
}
impl Drop for ProgressiveReader {
    fn drop(&mut self) {
        self.spool.stopped.store(true, Ordering::Relaxed);
        self.spool.ready.notify_all();
    }
}
