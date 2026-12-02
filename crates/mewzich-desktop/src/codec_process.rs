//! Bounded pipe IO and cancellation for explicitly trusted external decoders.
use std::{
    io::{self, Read},
    process::{Child, ChildStdout, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub struct ChildPipe {
    child: Arc<Mutex<Child>>,
    output: ChildStdout,
    cancel: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    deadline: Arc<Mutex<Option<Instant>>>,
    timeout: Duration,
    hard_deadline: Option<Instant>,
    watcher: Option<JoinHandle<()>>,
    finished: bool,
}
impl ChildPipe {
    pub fn spawn(
        mut command: Command,
        cancel: Arc<AtomicBool>,
        timeout: Duration,
    ) -> Result<Self, String> {
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000 | 0x00004000);
        }
        let mut child = command
            .spawn()
            .map_err(|_| "无法启动解码器；请检查架构、执行权限和依赖文件")?;
        let output = match child.stdout.take() {
            Some(output) => output,
            None => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("无法创建解码器输出管道".into());
            }
        };
        let child = Arc::new(Mutex::new(child));
        let stop = Arc::new(AtomicBool::new(false));
        let deadline = Arc::new(Mutex::new(None::<Instant>));
        let watcher = {
            let child = child.clone();
            let stop = stop.clone();
            let cancel = cancel.clone();
            let deadline = deadline.clone();
            thread::Builder::new()
                .name("codec-watchdog".into())
                .spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        let expired = deadline
                            .lock()
                            .map(|d| d.is_some_and(|d| Instant::now() >= d))
                            .unwrap_or(true);
                        if cancel.load(Ordering::Relaxed) || expired {
                            if let Ok(mut child) = child.lock() {
                                let _ = child.kill();
                            }
                            break;
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                })
        };
        let watcher = match watcher {
            Ok(w) => w,
            Err(_) => {
                if let Ok(mut c) = child.lock() {
                    let _ = c.kill();
                    let _ = c.wait();
                }
                return Err("无法启动解码器超时保护".into());
            }
        };
        Ok(Self {
            child,
            output,
            cancel,
            stop,
            deadline,
            timeout,
            hard_deadline: None,
            watcher: Some(watcher),
            finished: false,
        })
    }
    fn arm_deadline(&self) -> io::Result<()> {
        let idle = Instant::now() + self.timeout;
        let deadline = self.hard_deadline.map_or(idle, |hard| hard.min(idle));
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "codec deadline exceeded",
            ));
        }
        *self
            .deadline
            .lock()
            .map_err(|_| io::Error::other("codec state unavailable"))? = Some(deadline);
        Ok(())
    }
    pub fn finish(&mut self) -> io::Result<()> {
        if self.finished {
            return Ok(());
        }
        self.arm_deadline()?;
        loop {
            if self.cancel.load(Ordering::Relaxed) {
                return Err(io::Error::new(
                    io::ErrorKind::ConnectionAborted,
                    "decode cancelled",
                ));
            }
            let status = self
                .child
                .lock()
                .map_err(|_| io::Error::other("codec state unavailable"))?
                .try_wait()?;
            if let Some(status) = status {
                self.finished = true;
                *self
                    .deadline
                    .lock()
                    .map_err(|_| io::Error::other("codec state unavailable"))? = None;
                return if status.success() {
                    Ok(())
                } else {
                    Err(io::Error::other(
                        "external decoder failed, crashed, or timed out",
                    ))
                };
            }
            thread::sleep(Duration::from_millis(15));
        }
    }
    pub fn capture(command: Command, limit: usize, timeout: Duration) -> Result<Vec<u8>, String> {
        let mut pipe = Self::spawn(command, Arc::new(AtomicBool::new(false)), timeout)?;
        pipe.hard_deadline = Some(Instant::now() + timeout);
        pipe.arm_deadline().map_err(|_| "解码器探测超时")?;
        let mut bytes = Vec::new();
        (&mut pipe)
            .take(limit as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "解码器探测失败、超时或输出管道中断")?;
        if bytes.len() > limit {
            return Err("解码器探测输出超过上限".into());
        }
        pipe.finish().map_err(|_| "解码器探测返回失败状态")?;
        Ok(bytes)
    }
}
impl Read for ChildPipe {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        if bytes.is_empty() || self.finished {
            return Ok(0);
        }
        if self.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::new(
                io::ErrorKind::ConnectionAborted,
                "decode cancelled",
            ));
        }
        self.arm_deadline()?;
        let result = self.output.read(bytes);
        *self
            .deadline
            .lock()
            .map_err(|_| io::Error::other("codec state unavailable"))? = self.hard_deadline;
        if matches!(result, Ok(0)) {
            self.finish()?;
        }
        result
    }
}
impl Drop for ChildPipe {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(mut child) = self.child.lock() {
            if child.try_wait().ok().flatten().is_none() {
                let _ = child.kill();
            }
            let _ = child.wait();
        }
        if let Some(watcher) = self.watcher.take() {
            let _ = watcher.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn fixture(mode: &str) -> Command {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command.args([
            "--ignored",
            "--exact",
            "tests::child_fixture",
            "--nocapture",
        ]);
        command.env("MEWZICH_CODEC_TEST", mode);
        command
    }

    #[test]
    #[ignore]
    fn child_fixture() {
        match std::env::var("MEWZICH_CODEC_TEST").as_deref() {
            Ok("drip") => loop {
                if std::io::stdout()
                    .write_all(b"x")
                    .and_then(|_| std::io::stdout().flush())
                    .is_err()
                {
                    break;
                }
                thread::sleep(Duration::from_millis(20));
            },
            Ok("flood") => {
                let _ = std::io::stdout().write_all(&[b'x'; 4096]);
            }
            Ok("sleep") => thread::sleep(Duration::from_secs(30)),
            _ => panic!("fixture mode required"),
        }
    }

    #[test]
    fn capture_enforces_total_deadline() {
        let start = Instant::now();
        assert!(ChildPipe::capture(fixture("drip"), 65536, Duration::from_millis(400)).is_err());
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn capture_enforces_output_limit() {
        assert!(ChildPipe::capture(fixture("flood"), 128, Duration::from_secs(5)).is_err());
    }

    #[test]
    fn cancellation_interrupts_blocked_read() {
        let cancel = Arc::new(AtomicBool::new(false));
        let mut pipe =
            ChildPipe::spawn(fixture("sleep"), cancel.clone(), Duration::from_secs(10)).unwrap();
        let trigger = thread::spawn(move || {
            thread::sleep(Duration::from_millis(200));
            cancel.store(true, Ordering::Relaxed);
        });
        let start = Instant::now();
        let mut bytes = Vec::new();
        assert!(pipe.read_to_end(&mut bytes).is_err());
        trigger.join().unwrap();
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
