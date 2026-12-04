use crate::{
    media,
    storage::{self, Download, Preferences, Storage},
};
use mewzich_core::{
    ApiClient, ApiKey, Platform, Quality, Quota, ResolvedTrack, Track, lyrics::Lyrics,
    paths::audio_filename,
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::AtomicBool,
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
};

pub enum Job {
    ImportKey(ApiKey),
    ForgetKey,
    ReloadPlugins,
    RefreshMarket,
    InstallPlugin(crate::market::Entry),
    ImportFfmpeg(PathBuf),
    ImportNativeDecoder(PathBuf),
    ImportLocalAudio(Vec<PathBuf>),
    LocalLyrics(u64, PathBuf),
    Save(Preferences),
    SaveBeforeExit(Preferences),
    Search(u64, Platform, String),
    /// Every online platform; results interleaved and de-duplicated.
    SearchAll(u64, String),
    Playlist(u64, String),
    Resolve(u64, Track, Quality),
    Lyrics(u64, String),
    Download(Track, Quality, Arc<AtomicBool>),
}
pub enum Event {
    Boot(Preferences, bool, PathBuf),
    Auth(bool, String),
    Plugins(mewzich_core::plugins::Registry),
    Market(crate::market::Catalog),
    PluginInstalled(String),
    ImportedDecoder(crate::decoders::Imported),
    LocalAudio(Vec<Download>),
    Results(u64, String, Vec<Track>),
    Resolved(u64, ResolvedTrack),
    Lyrics(u64, Lyrics),
    Quota(Quota),
    Complete,
    Error(String),
    ExitSaved(Result<(), String>),
    DownloadProgress(String, u64, Option<u64>),
    Downloaded(Download),
    DownloadFailed(String, String),
}
struct Transfer {
    resolved: ResolvedTrack,
    cancel: Arc<AtomicBool>,
}
pub struct Worker {
    sender: SyncSender<Job>,
}
impl Worker {
    pub fn start(events: mpsc::Sender<Event>) -> Result<Self, String> {
        let (sender, receive) = mpsc::sync_channel(8);
        thread::Builder::new()
            .name("chksz-api".into())
            .spawn(move || run(receive, events))
            .map_err(|_| "无法启动 API 工作线程")?;
        Ok(Self { sender })
    }
    pub fn send(&self, job: Job) -> Result<(), String> {
        self.sender
            .try_send(job)
            .map_err(|_| "任务队列已满或服务已停止，请稍后再试".into())
    }
}

fn client(api: &mut Option<ApiClient>) -> Result<&mut ApiClient, String> {
    api.as_mut().ok_or("请先在设置中导入个人 API Key".into())
}
fn run(jobs: Receiver<Job>, events: mpsc::Sender<Event>) {
    let store = match Storage::new() {
        Ok(store) => store,
        Err(error) => {
            let _ = events.send(Event::Error(error));
            return;
        }
    };
    let preferences = match store.load() {
        Ok(p) => p,
        Err(error) => {
            let _ = events.send(Event::Error(error));
            Preferences::default()
        }
    };
    let mut api = match storage::load_key() {
        Ok(Some(key)) => ApiClient::new(key).ok(),
        Ok(None) => None,
        Err(error) => {
            let _ = events.send(Event::Error(error));
            None
        }
    };
    let _ = events.send(Event::Boot(
        preferences,
        api.is_some(),
        store.downloads.clone(),
    ));
    let _ = events.send(Event::Plugins(crate::plugin_loader::load()));
    let (transfers, receive) = mpsc::sync_channel::<Transfer>(3);
    let transfer_events = events.clone();
    let directory = store.downloads.clone();
    let download_thread = thread::Builder::new()
        .name("music-download".into())
        .spawn(move || download_loop(receive, directory, transfer_events));
    if download_thread.is_err() {
        let _ = events.send(Event::Error("无法启动下载线程".into()));
    }
    while let Ok(job) = jobs.recv() {
        let exit_after_save = matches!(&job, Job::SaveBeforeExit(_));
        let completes_request = !matches!(&job, Job::Save(_) | Job::SaveBeforeExit(_));
        let download_key = if let Job::Download(track, _, _) = &job {
            Some(track.key())
        } else {
            None
        };
        let result = (|| -> Result<(), String> {
            match job {
                Job::ImportKey(key) => {
                    let new_client = ApiClient::new(key.clone()).map_err(|e| e.to_string())?;
                    let saved = storage::save_key(&key);
                    api = Some(new_client);
                    let message = saved
                        .err()
                        .unwrap_or_else(|| "API Key 已保存到系统凭据库（尚未联网验证）".into());
                    let _ = events.send(Event::Auth(true, message));
                }
                Job::ForgetKey => {
                    api = None;
                    let deleted = storage::delete_key();
                    let _ = events.send(Event::Auth(false, "本次会话中的 Key 已移除".into()));
                    deleted?;
                }
                Job::ReloadPlugins => {
                    let _ = events.send(Event::Plugins(crate::plugin_loader::load()));
                }
                Job::RefreshMarket => {
                    let _ = events.send(Event::Market(crate::market::refresh()?));
                }
                Job::InstallPlugin(entry) => {
                    crate::market::install(&entry)?;
                    let _ = events.send(Event::Plugins(crate::plugin_loader::load()));
                    let _ = events.send(Event::PluginInstalled(entry.name));
                }
                Job::ImportFfmpeg(path) => {
                    let _ = events.send(Event::ImportedDecoder(crate::decoders::Imported::Ffmpeg(
                        crate::decoders::import_ffmpeg(&path)?,
                    )));
                }
                Job::ImportNativeDecoder(path) => {
                    let _ = events.send(Event::ImportedDecoder(crate::decoders::Imported::Native(
                        crate::decoders::import_native(&path)?,
                    )));
                }
                Job::ImportLocalAudio(paths) => {
                    let _ = events.send(Event::LocalAudio(crate::local_audio::import(paths)?));
                }
                Job::LocalLyrics(sequence, path) => {
                    let _ =
                        events.send(Event::Lyrics(sequence, crate::local_audio::lyrics(&path)?));
                }
                Job::Save(preferences) => store.save(&preferences)?,
                Job::SaveBeforeExit(preferences) => {
                    let result = store.save(&preferences);
                    let _ = events.send(Event::ExitSaved(result.clone()));
                    result?;
                }
                Job::Search(sequence, platform, keyword) => {
                    let tracks = client(&mut api)?
                        .search(platform, &keyword)
                        .map_err(|e| e.to_string())?;
                    let _ = events.send(Event::Results(
                        sequence,
                        format!("“{keyword}” 的搜索结果"),
                        tracks,
                    ));
                }
                Job::SearchAll(sequence, keyword) => {
                    let api = client(&mut api)?;
                    let mut lists = Vec::new();
                    let mut failed = Vec::new();
                    for platform in Platform::ALL {
                        match api.search(platform, &keyword) {
                            Ok(tracks) => lists.push(tracks),
                            Err(_) => failed.push(platform.label()),
                        }
                    }
                    if lists.is_empty() {
                        return Err("所有平台搜索均失败，请稍后重试".into());
                    }
                    let mut title = format!("“{keyword}” 的聚合搜索结果");
                    if !failed.is_empty() {
                        title.push_str(&format!("（{} 失败）", failed.join("、")));
                    }
                    let _ = events.send(Event::Results(sequence, title, interleave(lists)));
                }
                Job::Playlist(sequence, id) => {
                    let (title, tracks) =
                        client(&mut api)?.playlist(&id).map_err(|e| e.to_string())?;
                    let _ = events.send(Event::Results(sequence, title, tracks));
                }
                Job::Resolve(sequence, track, quality) => {
                    let resolved = client(&mut api)?
                        .resolve(&track, quality)
                        .map_err(|e| e.to_string())?;
                    let _ = events.send(Event::Resolved(sequence, resolved));
                }
                Job::Lyrics(sequence, id) => {
                    let lyrics = client(&mut api)?.lyrics(&id).map_err(|e| e.to_string())?;
                    let _ = events.send(Event::Lyrics(sequence, lyrics));
                }
                Job::Download(track, quality, cancel) => {
                    if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                        return Err("下载已取消".into());
                    }
                    let resolved = client(&mut api)?
                        .resolve(&track, quality)
                        .map_err(|e| e.to_string())?;
                    transfers
                        .try_send(Transfer { resolved, cancel })
                        .map_err(|_| "下载队列已满，请稍后再试")?;
                }
            }
            Ok(())
        })();
        if let Some(api) = &api {
            let _ = events.send(Event::Quota(api.quota.clone()));
        }
        if let Err(error) = result
            && !exit_after_save
        {
            let _ = events.send(if let Some(key) = download_key {
                Event::DownloadFailed(key, error)
            } else {
                Event::Error(error)
            });
        }
        if completes_request {
            let _ = events.send(Event::Complete);
        }
    }
}
fn download_loop(transfers: Receiver<Transfer>, directory: PathBuf, events: mpsc::Sender<Event>) {
    while let Ok(Transfer { resolved, cancel }) = transfers.recv() {
        let track = resolved.track;
        let key = track.key();
        let name = audio_filename(
            &track.singer,
            &track.name,
            track.platform.tag(),
            &track.id,
            &resolved.format,
        );
        let result = media::download(
            &resolved.url,
            &directory,
            &name,
            &cancel,
            |received, total| {
                let _ = events.send(Event::DownloadProgress(key.clone(), received, total));
            },
        );
        match result {
            Ok(path) => {
                let _ = events.send(Event::Downloaded(Download { track, path }));
            }
            Err(error) => {
                let _ = events.send(Event::DownloadFailed(key, error));
            }
        }
    }
}

/// Round-robin merge so each platform's best matches lead, dropping repeats of
/// the same title and artist (first platform in `Platform::ALL` order wins).
fn interleave(lists: Vec<Vec<Track>>) -> Vec<Track> {
    let normalize = |text: &str| {
        text.chars()
            .filter(|c| !c.is_whitespace())
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    let mut seen = std::collections::HashSet::new();
    let mut lists: Vec<_> = lists.into_iter().map(Vec::into_iter).collect();
    let mut merged = Vec::new();
    loop {
        let mut progressed = false;
        for list in &mut lists {
            if let Some(track) = list.next() {
                progressed = true;
                if seen.insert((normalize(&track.name), normalize(&track.singer))) {
                    merged.push(track);
                }
            }
        }
        if !progressed {
            return merged;
        }
    }
}
