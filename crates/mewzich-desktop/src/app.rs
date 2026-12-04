use crate::tray::{TrayEvent, TrayService};
use crate::{
    audio::{Audio, AudioEvent},
    input::{Submitted, TextInput},
    storage::Preferences,
    theme::{self, Palette, Theme},
    worker::{Event, Job, Worker},
};
use gpui::{prelude::*, *};
use mewzich_core::{ApiKey, Platform, Quota, Track, lyrics::Lyrics};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Discover,
    Favorites,
    Downloads,
}
pub struct TransferState {
    pub title: String,
    pub received: u64,
    pub total: Option<u64>,
    pub cancel: Arc<AtomicBool>,
}
pub struct Notice {
    pub text: String,
    pub error: bool,
    pub at: Instant,
}
pub struct MusicApp {
    pub prefs: Preferences,
    pub plugins: mewzich_core::plugins::Registry,
    pub catalog: Option<crate::market::Catalog>,
    pub decoder_status: String,
    pub plugin_started: Instant,
    pub focus_settings: bool,
    pub finished: bool,
    pub pending_resolve: bool,
    pub previous_theme: Theme,
    pub theme_started: Instant,
    pub page: Page,
    pub page_started: Instant,
    pub settings: bool,
    pub settings_closing: bool,
    pub settings_started: Instant,
    pub query: Entity<TextInput>,
    pub playlist_input: Entity<TextInput>,
    pub accent_input: Entity<TextInput>,
    /// Latest backdrop verdict, used while `Theme::follow_backdrop` is on.
    pub backdrop_dark: bool,
    #[cfg(target_os = "windows")]
    backdrop_sampler: crate::window_chrome::BackdropSampler,
    pub platform: Platform,
    /// Search every online platform instead of `platform`.
    pub aggregate: bool,
    /// Current results come from more than one platform; rows show the source.
    pub results_mixed: bool,
    pub results: Vec<Track>,
    pub results_title: String,
    pub queue: Vec<Track>,
    pub current: Option<Track>,
    pub lyrics: Lyrics,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub playing: bool,
    pub buffering: bool,
    pub volume: f32,
    pub busy: bool,
    pub ready: bool,
    pub has_key: bool,
    pub quota: Quota,
    pub downloads_directory: PathBuf,
    pub transfers: BTreeMap<String, TransferState>,
    pub notice: Option<Notice>,
    pub focus: FocusHandle,
    pub list_scroll: UniformListScrollHandle,
    pub progress_bounds: Option<Bounds<Pixels>>,
    pub worker: Option<Worker>,
    pub audio: Option<Audio>,
    pub playback_id: u64,
    search_id: u64,
    events: mpsc::Receiver<Event>,
    audio_events: mpsc::Receiver<AudioEvent>,
    _subscriptions: Vec<Subscription>,
    pub tray: TrayService,
    pub close_prompt: bool,
    pub close_remember: bool,
    pub close_exit_pending: bool,
}
impl MusicApp {
    pub fn new(cx: &mut Context<Self>, tray: TrayService) -> Self {
        let theme = Theme::default();
        let p = theme.blend(theme, 1.);
        let query = cx.new(|cx| TextInput::new("搜索歌曲、歌手、专辑…", p, cx));
        let playlist_input = cx.new(|cx| TextInput::new("网易云歌单数字 ID", p, cx));
        let accent_input = cx.new(|cx| TextInput::new("#RRGGBB", p, cx));
        let search_subscription = cx.subscribe(&query, |this: &mut Self, _, _: &Submitted, cx| {
            this.search(cx)
        });
        let playlist_subscription = cx
            .subscribe(&playlist_input, |this: &mut Self, _, _: &Submitted, cx| {
                this.load_playlist(cx)
            });
        let accent_subscription = cx
            .subscribe(&accent_input, |this: &mut Self, _, _: &Submitted, cx| {
                this.apply_accent_input(cx)
            });
        let (sender, events) = mpsc::channel();
        let worker = Worker::start(sender);
        let (sender, audio_events) = mpsc::channel();
        let audio = Audio::start(sender);
        let initial_error = worker
            .as_ref()
            .err()
            .cloned()
            .or_else(|| audio.as_ref().err().cloned());
        cx.spawn(async move |this, cx| {
            loop {
                let Ok(delay) = this.update(cx, |this, cx| {
                    let mut changed = this.poll_backdrop();
                    let events: Vec<_> = this.events.try_iter().take(64).collect();
                    let audio: Vec<_> = this.audio_events.try_iter().take(64).collect();
                    let tray_events: Vec<_> = this
                        .tray
                        .events
                        .lock()
                        .unwrap()
                        .try_iter()
                        .take(8)
                        .collect();
                    for event in events {
                        this.event(event, cx);
                        changed = true;
                    }
                    for event in audio {
                        this.audio_event(event, cx);
                        changed = true;
                    }
                    for event in tray_events {
                        match event {
                            TrayEvent::Restore => this.tray.restore(),
                            TrayEvent::Exit => this.begin_exit(cx),
                            TrayEvent::TrayUnavailable => {
                                this.notify("系统托盘不可用，窗口已恢复。", true, cx)
                            }
                            TrayEvent::WindowStateChanged => {}
                        }
                        changed = true;
                    }
                    if this.settings_closing
                        && this.settings_started.elapsed() >= Duration::from_millis(220)
                    {
                        this.settings = false;
                        this.settings_closing = false;
                        changed = true;
                    }
                    if this
                        .notice
                        .as_ref()
                        .is_some_and(|n| !n.error && n.at.elapsed() > Duration::from_secs(6))
                    {
                        this.notice = None;
                        changed = true;
                    }
                    let animating = !this.prefs.reduce_motion
                        && (this.page_started.elapsed().as_millis() < 230
                            || this.theme_started.elapsed().as_millis() < 230
                            || this.plugin_started.elapsed().as_millis() < 230
                            || this
                                .notice
                                .as_ref()
                                .is_some_and(|n| n.at.elapsed().as_millis() < 230)
                            || (this.settings
                                && this.settings_started.elapsed().as_millis() < 230));
                    if changed || animating {
                        cx.notify();
                    }
                    if animating { 16 } else { 120 }
                }) else {
                    break;
                };
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;
            }
        })
        .detach();
        Self {
            plugins: mewzich_core::plugins::Registry::default(),
            catalog: None,
            decoder_status: "等待音频".into(),
            plugin_started: Instant::now(),
            focus_settings: false,
            finished: false,
            pending_resolve: false,
            prefs: Preferences::default(),
            previous_theme: theme,
            theme_started: Instant::now(),
            page: Page::Discover,
            page_started: Instant::now(),
            settings: false,
            settings_closing: false,
            settings_started: Instant::now(),
            query,
            playlist_input,
            accent_input,
            backdrop_dark: false,
            #[cfg(target_os = "windows")]
            backdrop_sampler: crate::window_chrome::BackdropSampler::new(),
            platform: Platform::Netease,
            aggregate: false,
            results_mixed: false,
            results: Vec::new(),
            results_title: "搜索结果".into(),
            queue: Vec::new(),
            current: None,
            lyrics: Lyrics::default(),
            position_ms: 0,
            duration_ms: 0,
            playing: false,
            buffering: false,
            volume: 0.75,
            busy: false,
            ready: false,
            has_key: false,
            quota: Quota::default(),
            downloads_directory: PathBuf::new(),
            transfers: BTreeMap::new(),
            notice: initial_error.map(|text| Notice {
                text,
                error: true,
                at: Instant::now(),
            }),
            focus: cx.focus_handle(),
            list_scroll: UniformListScrollHandle::new(),
            progress_bounds: None,
            worker: worker.ok(),
            audio: audio.ok(),
            playback_id: 0,
            search_id: 0,
            events,
            audio_events,
            _subscriptions: vec![
                search_subscription,
                playlist_subscription,
                accent_subscription,
            ],
            tray,
            close_prompt: false,
            close_remember: false,
            close_exit_pending: false,
        }
    }
    pub fn request_close(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        if self.close_exit_pending {
            return;
        }
        match self.prefs.close_behavior {
            crate::storage::CloseBehavior::Ask => {
                self.close_prompt = true;
                self.close_remember = false;
                cx.notify();
            }
            behavior => self.apply_close_behavior(behavior, window, cx),
        }
    }

    pub fn apply_close_behavior(
        &mut self,
        behavior: crate::storage::CloseBehavior,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        self.close_prompt = false;
        let remember = self.close_remember;
        if remember {
            self.prefs.close_behavior = behavior;
        }
        self.close_remember = false;
        match behavior {
            crate::storage::CloseBehavior::Ask => {}
            crate::storage::CloseBehavior::Tray => {
                if remember {
                    self.save(cx);
                }
                #[cfg(target_os = "windows")]
                if self.tray.hide() {
                    cx.notify();
                    return;
                }
                if let Some(window) = window {
                    window.minimize_window();
                }
            }
            crate::storage::CloseBehavior::Exit => self.begin_exit(cx),
        }
        cx.notify();
    }

    pub fn begin_exit(&mut self, cx: &mut Context<Self>) {
        if self.close_exit_pending {
            return;
        }
        if !self.ready {
            cx.quit();
            return;
        }
        if let Some(worker) = &self.worker {
            self.close_exit_pending = true;
            if let Err(error) = worker.send(Job::SaveBeforeExit(self.prefs.clone())) {
                self.close_exit_pending = false;
                self.notify(error, true, cx);
            } else {
                self.notify("正在保存设置并退出…", false, cx);
            }
        } else {
            cx.quit();
        }
    }
    /// Theme after resolving `follow_backdrop` against the sampled desktop.
    pub fn effective_theme(&self) -> Theme {
        let theme = self.prefs.theme;
        if theme.follow_backdrop && cfg!(target_os = "windows") {
            Theme {
                dark: self.backdrop_dark,
                ..theme
            }
        } else {
            theme
        }
    }
    pub fn palette(&self) -> Palette {
        self.previous_theme
            .blend(self.effective_theme(), self.transition(self.theme_started))
    }
    /// Samples the desktop behind the window when due; true if brightness flipped.
    fn poll_backdrop(&mut self) -> bool {
        #[cfg(target_os = "windows")]
        if self.prefs.theme.follow_backdrop
            && let Some(luminance) = self.backdrop_sampler.poll()
        {
            // Hysteresis keeps a mid-grey desktop from flickering the theme.
            let dark = if self.backdrop_dark {
                luminance <= 0.58
            } else {
                luminance < 0.42
            };
            if dark != self.backdrop_dark {
                self.previous_theme = self.effective_theme();
                self.backdrop_dark = dark;
                self.theme_started = Instant::now();
                return true;
            }
        }
        false
    }
    pub fn apply_accent_input(&mut self, cx: &mut Context<Self>) {
        let text = self.accent_input.read(cx).value().to_owned();
        match theme::parse_hex(&text) {
            Some(color) => {
                let next = self.prefs.theme.with_accent(color);
                self.change_theme(next, cx);
            }
            None => self.notify("颜色格式应为 #RRGGBB", true, cx),
        }
    }
    pub fn transition(&self, start: Instant) -> f32 {
        if self.prefs.reduce_motion {
            1.
        } else {
            theme::ease(start.elapsed().as_secs_f32() / 0.22)
        }
    }
    pub fn notify(&mut self, text: impl Into<String>, error: bool, cx: &mut Context<Self>) {
        self.notice = Some(Notice {
            text: mewzich_core::api::redact_keys(&text.into()),
            error,
            at: Instant::now(),
        });
        cx.notify();
    }
    pub fn save(&mut self, cx: &mut Context<Self>) {
        if !self.ready {
            return;
        }
        if let Some(worker) = &self.worker
            && let Err(error) = worker.send(Job::Save(self.prefs.clone()))
        {
            self.notify(error, true, cx);
        }
    }
    pub fn request(&mut self, job: Job, needs_key: bool, cx: &mut Context<Self>) -> bool {
        if !self.ready {
            self.notify("应用正在初始化，请稍候", false, cx);
            return false;
        }
        if self.busy {
            self.notify("正在处理请求，请稍候", false, cx);
            return false;
        }
        if needs_key && !self.has_key {
            self.open_settings(cx);
            self.notify("请从剪贴板导入个人 API Key", false, cx);
            return false;
        }
        match self
            .worker
            .as_ref()
            .ok_or_else(|| "API 工作线程不可用".to_string())
            .and_then(|w| w.send(job))
        {
            Ok(()) => {
                self.busy = true;
                cx.notify();
                true
            }
            Err(error) => {
                self.notify(error, true, cx);
                false
            }
        }
    }
    pub fn search(&mut self, cx: &mut Context<Self>) {
        if self.settings && !self.settings_closing {
            return;
        }
        let keyword = self.query.read(cx).value().trim().to_owned();
        if keyword.is_empty() {
            self.notify("请输入搜索关键词", false, cx);
            return;
        }
        let next_id = self.search_id + 1;
        let job = if self.aggregate {
            Job::SearchAll(next_id, keyword)
        } else {
            Job::Search(next_id, self.platform, keyword)
        };
        if self.request(job, true, cx) {
            self.search_id = next_id;
            self.change_page(Page::Discover, cx);
        }
    }
    pub fn load_playlist(&mut self, cx: &mut Context<Self>) {
        let id = self.playlist_input.read(cx).value().trim().to_owned();
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            self.notify("请输入网易云歌单数字 ID", false, cx);
            return;
        }
        let next_id = self.search_id + 1;
        if self.request(Job::Playlist(next_id, id), true, cx) {
            self.search_id = next_id;
            self.change_page(Page::Discover, cx);
            self.close_settings(cx);
        }
    }
    pub fn change_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        self.page_started = Instant::now();
        self.list_scroll = UniformListScrollHandle::new();
        cx.notify();
    }
    pub fn open_settings(&mut self, cx: &mut Context<Self>) {
        self.settings = true;
        self.focus_settings = true;
        self.settings_closing = false;
        self.settings_started = Instant::now();
        cx.notify();
    }
    pub fn close_settings(&mut self, cx: &mut Context<Self>) {
        if self.prefs.reduce_motion {
            self.settings = false;
        } else {
            self.settings_closing = true;
            self.settings_started = Instant::now();
        }
        cx.notify();
    }
    pub fn change_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.previous_theme = self.effective_theme();
        self.prefs.theme = theme;
        self.theme_started = Instant::now();
        self.save(cx);
        cx.notify();
    }
    pub fn import_key(&mut self, cx: &mut Context<Self>) {
        let key = cx
            .read_from_clipboard()
            .and_then(|c| c.text())
            .ok_or_else(|| "剪贴板中没有文本".to_owned())
            .and_then(|s| ApiKey::parse(&s).map_err(|e| e.to_string()));
        match key {
            Ok(key) => {
                if self.request(Job::ImportKey(key), false, cx) {
                    cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
                }
            }
            Err(error) => self.notify(error, true, cx),
        }
    }
    pub fn displayed_count(&self) -> usize {
        match self.page {
            Page::Discover => self.results.len(),
            Page::Favorites => self.prefs.favorites.len(),
            Page::Downloads => self.prefs.downloads.len(),
        }
    }
    pub fn displayed_track(&self, index: usize) -> Option<Track> {
        match self.page {
            Page::Discover => self.results.get(index).cloned(),
            Page::Favorites => self.prefs.favorites.get(index).cloned(),
            Page::Downloads => self.prefs.downloads.get(index).map(|d| d.track.clone()),
        }
    }
    pub fn start_row(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(track) = self.displayed_track(index) {
            self.queue = (0..self.displayed_count())
                .filter_map(|i| self.displayed_track(i))
                .collect();
            self.play(track, cx);
        }
    }
    pub fn play(&mut self, track: Track, cx: &mut Context<Self>) {
        let id = self.playback_id + 1;
        if let Some(path) = self
            .prefs
            .downloads
            .iter()
            .find(|d| d.track.key() == track.key())
            .map(|d| d.path.clone())
        {
            match self
                .audio
                .as_mut()
                .ok_or_else(|| "播放器不可用".to_owned())
                .and_then(|a| a.local(id, path))
            {
                Ok(()) => {
                    self.playback_id = id;
                    self.prepare_track(track);
                    cx.notify();
                }
                Err(error) => self.notify(error, true, cx),
            }
        } else if self.request(
            Job::Resolve(id, track.clone(), self.prefs.quality),
            true,
            cx,
        ) {
            if let Some(audio) = &mut self.audio {
                audio.stop();
            }
            self.playback_id = id;
            self.prepare_track(track);
            self.pending_resolve = true;
        }
    }
    fn prepare_track(&mut self, track: Track) {
        self.decoder_status = "正在打开音频…".into();
        self.finished = false;
        self.duration_ms = track.duration_secs.unwrap_or(0) * 1000;
        self.current = Some(track);
        self.position_ms = 0;
        self.playing = false;
        self.buffering = true;
        self.lyrics = Lyrics::default();
    }
    pub fn toggle_playback(&mut self, cx: &mut Context<Self>) {
        if self.buffering {
            return;
        }
        if self.finished {
            if let Some(track) = self.current.clone() {
                self.play(track, cx);
            }
        } else if self.current.is_some() {
            if let Some(audio) = &self.audio {
                audio.toggle();
            }
        } else {
            self.notify("请先选择一首歌曲", false, cx);
        }
    }
    pub fn step(&mut self, direction: i32, cx: &mut Context<Self>) {
        let Some(current) = &self.current else { return };
        if self.busy || self.queue.is_empty() {
            return;
        }
        let index = self
            .queue
            .iter()
            .position(|t| t.key() == current.key())
            .unwrap_or(0);
        let next = if direction < 0 {
            index.checked_sub(1)
        } else {
            (index + 1 < self.queue.len()).then_some(index + 1)
        };
        if let Some(track) = next.and_then(|i| self.queue.get(i)).cloned() {
            self.play(track, cx);
        }
    }
    pub fn favorite(&mut self, track: Track, cx: &mut Context<Self>) {
        let key = track.key();
        if let Some(index) = self.prefs.favorites.iter().position(|t| t.key() == key) {
            self.prefs.favorites.remove(index);
        } else {
            self.prefs.favorites.push(track);
        }
        self.save(cx);
        cx.notify();
    }
    pub fn download(&mut self, track: Track, cx: &mut Context<Self>) {
        let key = track.key();
        if self.transfers.contains_key(&key) {
            self.notify("这首歌已在下载队列", false, cx);
            return;
        }
        if self.prefs.downloads.iter().any(|d| d.track.key() == key) {
            self.notify("这首歌已下载，可在本地曲库播放", false, cx);
            return;
        }
        if self.transfers.len() >= 4 {
            self.notify("下载队列已满，最多保留 4 个任务", false, cx);
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        if self.request(
            Job::Download(track.clone(), self.prefs.quality, cancel.clone()),
            true,
            cx,
        ) {
            self.transfers.insert(
                key,
                TransferState {
                    title: track.name,
                    received: 0,
                    total: None,
                    cancel,
                },
            );
            cx.notify();
        }
    }
    pub fn fetch_lyrics(&mut self, cx: &mut Context<Self>) {
        if let Some(track) = &self.current {
            if track.platform == Platform::Local {
                if let Some(path) = self
                    .prefs
                    .downloads
                    .iter()
                    .find(|item| item.track.key() == track.key())
                    .map(|item| item.path.clone())
                {
                    self.request(Job::LocalLyrics(self.playback_id, path), false, cx);
                } else {
                    self.notify("本地音频路径不存在，请重新导入", true, cx);
                }
                return;
            }
            if track.platform != Platform::Netease {
                self.notify("此平台使用歌曲详情中返回的歌词", false, cx);
                return;
            }
            self.request(Job::Lyrics(self.playback_id, track.id.clone()), true, cx);
        }
    }
    fn event(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Boot(prefs, key, directory) => {
                self.previous_theme = prefs.theme;
                self.prefs = prefs;
                self.has_key = key;
                self.downloads_directory = directory;
                self.ready = true;
                self.apply_decoder_settings();
            }
            Event::Auth(key, message) => {
                self.has_key = key;
                self.notify(message, false, cx);
            }
            Event::Plugins(registry) => {
                self.plugins = registry;
                self.apply_plugin_effects();
                self.plugin_started = Instant::now();
            }
            Event::Results(id, title, tracks) if id == self.search_id => {
                self.results_mixed = tracks
                    .first()
                    .is_some_and(|first| tracks.iter().any(|t| t.platform != first.platform));
                self.results = tracks;
                self.results_title = title;
                self.change_page(Page::Discover, cx);
            }
            Event::Resolved(id, resolved) if id == self.playback_id => {
                self.pending_resolve = false;
                let lyrics = Lyrics::select("", &resolved.lrc, "", "");
                match self
                    .audio
                    .as_mut()
                    .ok_or_else(|| "播放器不可用".to_owned())
                    .and_then(|a| a.remote(id, resolved.url))
                {
                    Ok(()) => {
                        self.prepare_track(resolved.track);
                        self.lyrics = lyrics;
                    }
                    Err(error) => self.notify(error, true, cx),
                }
            }
            Event::Lyrics(id, lyrics) if id == self.playback_id => {
                if lyrics.lines.is_empty() {
                    self.notify("上游未提供有效歌词，无法据此判断是否为纯音乐", false, cx);
                }
                self.lyrics = lyrics;
            }
            Event::ImportedDecoder(imported) => self.imported_decoder(imported, cx),
            Event::LocalAudio(imports) => {
                for imported in imports {
                    if !self
                        .prefs
                        .downloads
                        .iter()
                        .any(|item| item.track.key() == imported.track.key())
                    {
                        self.prefs.downloads.push(imported);
                    }
                }
                self.save(cx);
                self.change_page(Page::Downloads, cx);
                self.notify("本地音乐已导入，点击歌名播放", false, cx);
            }
            Event::Market(catalog) => {
                self.catalog = Some(catalog);
                self.notify("插件目录已更新", false, cx);
            }
            Event::PluginInstalled(name) => {
                self.notify(format!("已安装 {name}，可在插件列表启用"), false, cx)
            }
            Event::Quota(quota) => self.quota = quota,
            Event::Complete => self.busy = false,
            Event::ExitSaved(Ok(())) => {
                self.close_exit_pending = false;
                cx.quit();
            }
            Event::ExitSaved(Err(error)) => {
                self.close_exit_pending = false;
                self.notify(format!("保存设置失败，已取消退出：{error}"), true, cx);
            }
            Event::Error(error) => {
                if self.pending_resolve {
                    self.buffering = false;
                    self.pending_resolve = false;
                    self.finished = true;
                }
                self.notify(error, true, cx);
            }
            Event::DownloadProgress(key, bytes, total) => {
                if let Some(t) = self.transfers.get_mut(&key) {
                    t.received = bytes;
                    t.total = total;
                }
            }
            Event::Downloaded(download) => {
                self.transfers.remove(&download.track.key());
                self.notify(format!("已下载：{}", download.track.name), false, cx);
                self.prefs.downloads.push(download);
                self.save(cx);
            }
            Event::DownloadFailed(key, message) => {
                self.transfers.remove(&key);
                self.notify(message, true, cx);
            }
            _ => {}
        }
    }
    fn audio_event(&mut self, event: AudioEvent, cx: &mut Context<Self>) {
        match event {
            AudioEvent::DecoderInfo(id, label) if id == self.playback_id => {
                self.decoder_status = label
            }
            AudioEvent::Ready(id, duration) if id == self.playback_id => {
                self.buffering = false;
                self.playing = true;
                if let Some(ms) = duration {
                    self.duration_ms = ms;
                }
            }
            AudioEvent::Position(id, ms) if id == self.playback_id => self.position_ms = ms,
            AudioEvent::Paused(id, paused) if id == self.playback_id => self.playing = !paused,
            AudioEvent::Ended(id) if id == self.playback_id => {
                self.playing = false;
                self.buffering = false;
                self.finished = true;
                self.step(1, cx);
            }
            AudioEvent::Error(id, error) if id == self.playback_id => {
                self.playing = false;
                self.buffering = false;
                self.finished = true;
                self.notify(error, true, cx);
            }
            AudioEvent::Warning(id, message) if id == self.playback_id => {
                self.notify(message, false, cx)
            }
            _ => {}
        }
    }
}
impl Drop for MusicApp {
    fn drop(&mut self) {
        for transfer in self.transfers.values() {
            transfer.cancel.store(true, Ordering::Relaxed);
        }
    }
}
