use crate::{
    app::{MusicApp, Page},
    decoder_view::ImportKind,
    theme::{self, Palette},
};
use gpui::{prelude::*, *};
use mewzich_core::{Platform, Track, plugins::Slot};
use std::sync::atomic::Ordering;

#[cfg(target_os = "windows")]
const WINDOW_RADIUS: f32 = crate::window_chrome::RADIUS;
#[cfg(not(target_os = "windows"))]
const WINDOW_RADIUS: f32 = 14.;

/// Brand mark, embedded so the sidebar never depends on the working directory.
fn app_logo() -> std::sync::Arc<Image> {
    static LOGO: std::sync::OnceLock<std::sync::Arc<Image>> = std::sync::OnceLock::new();
    LOGO.get_or_init(|| {
        std::sync::Arc::new(Image::from_bytes(
            ImageFormat::Png,
            include_bytes!("../assets/mewzich-logo.png").to_vec(),
        ))
    })
    .clone()
}

pub fn caption(text: impl Into<SharedString>, p: Palette) -> Div {
    div()
        .text_size(px(12.))
        .text_color(p.muted())
        .child(text.into())
}
pub fn heading(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(20.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}
pub fn time(ms: u64) -> String {
    let seconds = ms / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
impl MusicApp {
    fn sidebar(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let quota = if self.has_key {
            format!(
                "今日额度 {} · 付费 {}",
                self.quota
                    .free
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "—".into()),
                self.quota
                    .paid
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "—".into()),
            )
        } else {
            "未导入 Key".into()
        };
        div()
            .w(px(176.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_1()
            .children(
                [
                    (Page::Discover, "compass", "发现音乐", "discover"),
                    (Page::Favorites, "heart", "我的收藏", "favorites"),
                    (Page::Downloads, "download", "下载与本地", "downloads"),
                ]
                .into_iter()
                .map(|(page, glyph, text, id)| {
                    theme::nav_item(id, glyph, text, p, self.page == page)
                        .on_click(cx.listener(move |this, _, _, cx| this.change_page(page, cx)))
                }),
            )
            .child(div().flex_1())
            .child(caption(quota, p).px_3().pb_2())
            .child(
                theme::nav_item("settings", "settings", "设置与插件", p, false)
                    .on_click(cx.listener(|this, _, _, cx| this.open_settings(cx))),
            )
    }
    fn search_bar(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .items_center()
            .gap_2()
            .flex_shrink_0()
            .child(div().w(px(340.)).min_w_0().child(self.query.clone()))
            .child(
                theme::icon_button(
                    "search",
                    if self.busy { "loader-circle" } else { "search" },
                    p,
                    36.,
                    theme::Tone::Primary,
                )
                .opacity(if self.busy { 0.65 } else { 1. })
                .on_click(cx.listener(|this, _, _, cx| this.search(cx))),
            )
            .child(
                div()
                    .flex()
                    .gap_1()
                    .pl_2()
                    .child(
                        theme::button("aggregate", "聚合", p, self.aggregate)
                            .text_size(px(12.))
                            .py_2()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.busy {
                                    return;
                                }
                                this.aggregate = true;
                                this.results.clear();
                                this.results_title = "搜索结果".into();
                                this.change_page(Page::Discover, cx);
                            })),
                    )
                    .children(Platform::ALL.into_iter().map(|platform| {
                        theme::button(
                            platform.tag(),
                            platform.label(),
                            p,
                            !self.aggregate && self.platform == platform,
                        )
                        .text_size(px(12.))
                        .py_2()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.busy {
                                return;
                            }
                            this.platform = platform;
                            this.aggregate = false;
                            this.results.clear();
                            this.results_title = "搜索结果".into();
                            this.change_page(Page::Discover, cx);
                        }))
                    })),
            )
    }
    /// One virtualised table row. Column widths are fixed so numbers, titles,
    /// album, duration and action icons line up down the list without a header.
    fn row(&self, track: Track, index: usize, p: Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        const INDEX_W: f32 = 36.;
        const DURATION_W: f32 = 52.;
        const ACTIONS_W: f32 = 76.;
        let current = self
            .current
            .as_ref()
            .is_some_and(|t| t.key() == track.key());
        let favorite = self.prefs.favorites.iter().any(|t| t.key() == track.key());
        let download = track.clone();
        let save = track.clone();
        let artist = match (track.singer.is_empty(), self.results_mixed) {
            (true, _) => track.platform.label().to_owned(),
            (false, true) => format!("{} · {}", track.singer, track.platform.label()),
            (false, false) => track.singer.clone(),
        };
        div()
            .id(("track", index))
            .w_full()
            .h(px(56.))
            .px_2()
            .flex()
            .items_center()
            .rounded(px(10.))
            .cursor_pointer()
            .when(current, |row| row.bg(p.accent_tint()))
            .hover(move |s| s.bg(p.hover().opacity(0.5)))
            .on_click(cx.listener(move |this, _, _, cx| this.start_row(index, cx)))
            .child(
                div()
                    .w(px(INDEX_W))
                    .flex_shrink_0()
                    .flex()
                    .justify_center()
                    .text_xs()
                    .text_color(if current { p.accent() } else { p.muted() })
                    .map(|d| {
                        if current && self.playing {
                            d.child(theme::icon("audio-lines", 16., p.accent()))
                        } else {
                            d.child(format!("{:02}", index + 1))
                        }
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pl_2()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if current { p.accent() } else { p.text() })
                            .child(track.name.clone()),
                    )
                    .child(caption(artist, p).truncate()),
            )
            .child(
                caption(track.album.clone(), p)
                    .w(relative(0.3))
                    .flex_shrink_0()
                    .min_w_0()
                    .pl_4()
                    .truncate(),
            )
            .child(
                div()
                    .w(px(DURATION_W))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .text_size(px(12.))
                    .text_color(p.muted())
                    .child(
                        track
                            .duration_secs
                            .map(|s| time(s * 1000))
                            .unwrap_or_else(|| "—".into()),
                    ),
            )
            .child(
                div()
                    .w(px(ACTIONS_W))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_1()
                    .child(
                        theme::icon_button(
                            ("favorite", index),
                            "heart",
                            p,
                            32.,
                            if favorite {
                                theme::Tone::Accent
                            } else {
                                theme::Tone::Ghost
                            },
                        )
                        .when(!favorite, |d| d.opacity(0.55))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.favorite(save.clone(), cx)
                        })),
                    )
                    .child(
                        theme::icon_button(
                            ("download", index),
                            if self.page == Page::Downloads {
                                "play"
                            } else {
                                "download"
                            },
                            p,
                            32.,
                            theme::Tone::Ghost,
                        )
                        .opacity(0.7)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if this.page == Page::Downloads {
                                this.start_row(index, cx);
                            } else {
                                this.download(download.clone(), cx);
                            }
                        })),
                    ),
            )
    }
    fn track_panel(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let count = self.displayed_count();
        let title = match self.page {
            Page::Discover => self.results_title.clone(),
            Page::Favorites => "我的收藏".into(),
            Page::Downloads => "下载与本地".into(),
        };
        let (empty_title, empty_detail, empty_action) = match self.page {
            Page::Discover => (
                if self.busy {
                    "搜索中…"
                } else {
                    "暂无结果"
                },
                if self.has_key {
                    "输入关键词搜索"
                } else {
                    "请先在设置中导入 API Key"
                },
                (!self.has_key).then_some("打开设置"),
            ),
            Page::Favorites => ("暂无收藏", "点按歌曲旁的爱心收藏", None),
            Page::Downloads => ("暂无下载", "可导入本地音频文件", Some("导入本地音乐")),
        };
        let empty_page = self.page;
        let mut panel = theme::raised(p)
            .p_4()
            .min_h_0()
            .when(count > 0, |d| d.flex_1())
            .when(count == 0, |d| d.flex_1().min_h(px(248.)))
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(heading(title).truncate())
                    .child(caption(format!("{count} 首"), p)),
            );
        if count == 0 {
            panel = panel.child(
                div()
                    .flex_1()
                    .min_h(px(190.))
                    .p_4()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(theme::icon("list-music", 34., p.muted()))
                    .child(div().text_center().child(empty_title))
                    .child(caption(empty_detail, p))
                    .when(empty_action.is_some(), move |d| {
                        d.child(
                            theme::button(
                                "empty-action",
                                empty_action.unwrap_or_default(),
                                p,
                                true,
                            )
                            .py_2()
                            .text_sm()
                            .on_click(cx.listener(
                                move |this, _, _, cx| match empty_page {
                                    Page::Discover => this.open_settings(cx),
                                    Page::Downloads => this.pick_import(ImportKind::Audio, cx),
                                    Page::Favorites => {}
                                },
                            )),
                        )
                    }),
            );
        } else {
            panel = panel.child(
                div().flex_1().min_h_0().overflow_hidden().child(
                    uniform_list(
                        "music-tracks",
                        count,
                        cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                            let p = this.palette();
                            range
                                .filter_map(|i| {
                                    this.displayed_track(i)
                                        .map(|track| this.row(track, i, p, cx))
                                })
                                .collect::<Vec<_>>()
                        }),
                    )
                    .track_scroll(&self.list_scroll)
                    .size_full(),
                ),
            );
        }
        panel
    }
    fn now_playing(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let playback = self.plugin_panel(Slot::Playback, p, cx).unwrap_or_else(|| {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    heading(
                        self.current
                            .as_ref()
                            .map(|t| t.name.clone())
                            .unwrap_or_else(|| "未在播放".into()),
                    )
                    .truncate(),
                )
                .child(caption(
                    self.current
                        .as_ref()
                        .map(|t| t.singer.clone())
                        .unwrap_or_default(),
                    p,
                ))
        });
        let lyrics = self
            .plugin_panel(Slot::Lyrics, p, cx)
            .unwrap_or_else(|| self.lyric_content(1., true, 4, p));
        theme::raised(p)
            .w(px(250.))
            .flex_shrink_0()
            .p_4()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_4()
            .when(self.buffering, |d| d.child(caption("缓冲中", p)))
            .child(
                theme::recessed(p)
                    .h(px(164.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(img(app_logo()).size(px(96.)).opacity(0.85)),
            )
            .child(
                div()
                    .opacity(self.transition(self.plugin_started))
                    .child(playback),
            )
            .child(
                div()
                    .id("lyric-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        theme::recessed(p)
                            .p_4()
                            .min_h(px(90.))
                            .opacity(self.transition(self.plugin_started))
                            .child(lyrics),
                    ),
            )
            .child(
                theme::button(
                    "fetch-lyrics",
                    if self.lyrics.word_timed {
                        "YRC 逐字歌词 · 刷新"
                    } else {
                        "读取歌词"
                    },
                    p,
                    false,
                )
                .py_2()
                .text_xs()
                .on_click(cx.listener(|this, _, _, cx| this.fetch_lyrics(cx))),
            )
    }
    fn transfers_view(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .children(self.transfers.iter().map(|(key, state)| {
                let cancel = state.cancel.clone();
                let percent = state
                    .total
                    .filter(|v| *v > 0)
                    .map(|total| state.received as f32 / total as f32);
                theme::recessed(p)
                    .p_3()
                    .flex()
                    .gap_3()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(state.title.clone()))
                            .child(caption(
                                percent
                                    .map(|v| format!("下载中 {:.0}%", v * 100.))
                                    .unwrap_or_else(|| {
                                        if state.received == 0 {
                                            "排队中…".into()
                                        } else {
                                            format!(
                                                "已接收 {:.1} MiB",
                                                state.received as f64 / 1048576.
                                            )
                                        }
                                    }),
                                p,
                            )),
                    )
                    .child(
                        theme::button(
                            SharedString::from(format!("cancel-{key}")),
                            "取消",
                            p,
                            false,
                        )
                        .text_xs()
                        .py_2()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cancel.store(true, Ordering::Relaxed);
                            this.notify("已请求取消下载", false, cx);
                        })),
                    )
            }))
    }
    pub fn transport(&self, prefix: &'static str, p: Palette, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .items_center()
            .justify_center()
            .gap_4()
            .child(
                theme::icon_button((prefix, 0usize), "skip-back", p, 36., theme::Tone::Ghost)
                    .on_click(cx.listener(|this, _, _, cx| this.step(-1, cx))),
            )
            .child(
                theme::icon_button(
                    (prefix, 1usize),
                    if self.buffering {
                        "loader-circle"
                    } else if self.playing {
                        "pause"
                    } else {
                        "play"
                    },
                    p,
                    44.,
                    theme::Tone::Primary,
                )
                .on_click(cx.listener(|this, _, _, cx| this.toggle_playback(cx))),
            )
            .child(
                theme::icon_button((prefix, 2usize), "skip-forward", p, 36., theme::Tone::Ghost)
                    .on_click(cx.listener(|this, _, _, cx| this.step(1, cx))),
            )
    }
    fn player(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let owner = cx.entity();
        let progress = if self.duration_ms > 0 {
            (self.position_ms as f32 / self.duration_ms as f32).clamp(0., 1.)
        } else {
            0.
        };
        theme::raised(p)
            .h(px(96.))
            .flex_shrink_0()
            .px_5()
            .py_3()
            .flex()
            .items_center()
            .gap_5()
            .child(
                div()
                    .w(px(178.))
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div().truncate().font_weight(FontWeight::MEDIUM).child(
                            self.current
                                .as_ref()
                                .map(|t| t.name.clone())
                                .unwrap_or_else(|| "未在播放".into()),
                        ),
                    )
                    .child(
                        caption(
                            self.current
                                .as_ref()
                                .map(|t| t.singer.clone())
                                .unwrap_or_default(),
                            p,
                        )
                        .truncate(),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(self.transport("bottom-transport", p, cx))
                    .child(
                        div()
                            .flex()
                            .gap_3()
                            .items_center()
                            .child(caption(time(self.position_ms), p).w(px(40.)))
                            .child(
                                div()
                                    .id("seek-bar")
                                    .flex_1()
                                    .h(px(16.))
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .relative()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, event: &MouseDownEvent, _, _| {
                                            if let Some(bounds) = this.progress_bounds
                                                && this.duration_ms > 0
                                                && !this.buffering
                                                && !this.finished
                                            {
                                                let fraction = ((event.position.x - bounds.left())
                                                    / bounds.size.width)
                                                    .clamp(0., 0.999);
                                                if let Some(audio) = &this.audio {
                                                    audio.seek(
                                                        (this.duration_ms as f32 * fraction) as u64,
                                                    );
                                                }
                                            }
                                        }),
                                    )
                                    .child(
                                        canvas(
                                            move |bounds, _, cx| {
                                                owner.update(cx, |this, _| {
                                                    this.progress_bounds = Some(bounds)
                                                })
                                            },
                                            |_, _, _, _| {},
                                        )
                                        .absolute()
                                        .size_full(),
                                    )
                                    .child(
                                        theme::recessed(p).h(px(6.)).w_full().rounded_full().child(
                                            div()
                                                .h_full()
                                                .w(relative(progress))
                                                .rounded_full()
                                                .bg(p.accent()),
                                        ),
                                    ),
                            )
                            .child(
                                caption(
                                    if self.duration_ms == 0 {
                                        "—:—".into()
                                    } else {
                                        time(self.duration_ms)
                                    },
                                    p,
                                )
                                .w(px(40.)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        theme::icon_button("quieter", "volume-1", p, 32., theme::Tone::Ghost)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.volume = (this.volume - 0.1).max(0.);
                                if let Some(audio) = &this.audio {
                                    audio.volume(this.volume);
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        caption(format!("{:.0}%", self.volume * 100.), p)
                            .w(px(34.))
                            .text_center(),
                    )
                    .child(
                        theme::icon_button("louder", "volume-2", p, 32., theme::Tone::Ghost)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.volume = (this.volume + 0.1).min(1.);
                                if let Some(audio) = &this.audio {
                                    audio.volume(this.volume);
                                }
                                cx.notify();
                            })),
                    ),
            )
    }
}
impl Render for MusicApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette();
        let maximized = window.is_maximized();
        let page_alpha = self.transition(self.page_started);
        if self.focus_settings {
            self.focus.focus(window, cx);
            self.focus_settings = false;
        }
        self.query.update(cx, |input, _| input.palette = p);
        self.playlist_input.update(cx, |input, _| input.palette = p);
        self.accent_input.update(cx, |input, _| input.palette = p);
        let mut root = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(p.veil())
            .when(!maximized, |root| {
                root.rounded(px(WINDOW_RADIUS))
                    .border_1()
                    .border_color(p.rim())
            })
            .text_color(p.text())
            .text_size(px(14.))
            .font_family(if cfg!(target_os = "windows") {
                "Microsoft YaHei UI"
            } else {
                ".AppleSystemUIFont"
            })
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .gap_4()
            .px_5()
            .pt_3()
            .pb_5()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    if this.settings {
                        this.close_settings(cx);
                    } else if this.close_prompt {
                        this.close_prompt = false;
                        cx.notify();
                    }
                }
            }))
            .child(
                div()
                    .flex()
                    .h(px(44.))
                    .flex_shrink_0()
                    .items_center()
                    .gap_5()
                    .child(
                        div()
                            .id("brand-drag")
                            .w(px(176.))
                            .h_full()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_2()
                            .when(cfg!(target_os = "macos"), |d| d.pl(px(70.)))
                            .window_control_area(WindowControlArea::Drag)
                            .child(img(app_logo()).size(px(30.)).flex_shrink_0())
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::BOLD)
                                    .child("MewZich"),
                            ),
                    )
                    .child(self.search_bar(p, cx))
                    .child(
                        div()
                            .id("window-drag")
                            .flex_1()
                            .h_full()
                            // GPUI's Windows backend has no start_window_move; HTCAPTION
                            // gives native drag, snap and double-click maximise.
                            .window_control_area(WindowControlArea::Drag)
                            .when(cfg!(not(target_os = "windows")), |d| {
                                d.on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move())
                            }),
                    )
                    .when(cfg!(target_os = "windows"), |d| {
                        d.child(
                            div()
                                .id("minimize")
                                .size(px(32.))
                                .rounded(px(9.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |style| style.bg(p.hover()))
                                .child(theme::icon("minus", 15., p.text()))
                                .on_click(|_, w, _| w.minimize_window()),
                        )
                        .child(
                            div()
                                .id("maximize")
                                .size(px(32.))
                                .rounded(px(9.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |style| style.bg(p.hover()))
                                .child(theme::icon(
                                    if window.is_maximized() {
                                        "copy"
                                    } else {
                                        "square"
                                    },
                                    13.,
                                    p.text(),
                                ))
                                .on_click(cx.listener(|this, _, _, _| this.tray.toggle_maximize())),
                        )
                        .child(
                            div()
                                .id("quit")
                                .size(px(32.))
                                .rounded(px(9.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |style| style.bg(p.danger()))
                                .child(theme::icon("x", 16., p.text()))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.request_close(Some(window), cx)
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap_5()
                    .child(self.sidebar(p, cx))
                    .child(
                        div()
                            .relative()
                            .top(px(8. * (1. - page_alpha)))
                            .opacity(page_alpha)
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .when(
                                self.page == Page::Downloads && !self.transfers.is_empty(),
                                |d| d.child(self.transfers_view(p, cx)),
                            )
                            .child(self.track_panel(p, cx)),
                    )
                    .child(self.now_playing(p, cx)),
            )
            .child(self.player(p, cx));
        if self.settings {
            root = root.child(self.settings_panel(p, cx));
        }
        if self.close_prompt {
            root = root.child(
                div()
                    .id("close-dialog-backdrop")
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p_5()
                    .bg(p.overlay())
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        theme::dialog_surface(p)
                            .w(px(430.))
                            .p_6()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(heading("关闭 MewZich"))
                            .child(caption("选择关闭窗口后要执行的操作", p))
                            .child(
                                theme::icon_label_button(
                                    "close-to-tray",
                                    "arrow-down-to-line",
                                    "最小化到系统托盘",
                                    p,
                                    false,
                                )
                                .w_full()
                                .on_click(cx.listener(
                                    |this, _, window, cx| {
                                        this.apply_close_behavior(
                                            crate::storage::CloseBehavior::Tray,
                                            Some(window),
                                            cx,
                                        )
                                    },
                                )),
                            )
                            .child(
                                theme::icon_label_button(
                                    "close-to-exit",
                                    "power",
                                    "退出程序",
                                    p,
                                    false,
                                )
                                .w_full()
                                .on_click(cx.listener(
                                    |this, _, window, cx| {
                                        this.apply_close_behavior(
                                            crate::storage::CloseBehavior::Exit,
                                            Some(window),
                                            cx,
                                        )
                                    },
                                )),
                            )
                            .child(
                                div()
                                    .id("close-remember")
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .cursor_pointer()
                                    .text_sm()
                                    .text_color(p.muted())
                                    .child(theme::icon(
                                        if self.close_remember {
                                            "square-check"
                                        } else {
                                            "square"
                                        },
                                        16.,
                                        if self.close_remember {
                                            p.accent()
                                        } else {
                                            p.muted()
                                        },
                                    ))
                                    .child("记住我的选择")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.close_remember = !this.close_remember;
                                        cx.notify();
                                    })),
                            )
                            .child(div().w_full().flex().justify_end().child(
                                theme::button("cancel-close", "取消", p, false).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        this.close_prompt = false;
                                        cx.notify();
                                    }),
                                ),
                            )),
                    ),
            );
        }
        if let Some(notice) = &self.notice {
            root = root.child(
                theme::glass_surface(p, 16.)
                    .absolute()
                    .bottom(px(136.))
                    .left(px(208.))
                    .right(px(32.))
                    .p_4()
                    .rounded(px(16.))
                    .flex()
                    .gap_4()
                    .items_center()
                    .text_color(if notice.error { p.danger() } else { p.accent() })
                    .opacity(self.transition(notice.at))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .child(notice.text.clone()),
                    )
                    .child(
                        div()
                            .id("dismiss-notice")
                            .cursor_pointer()
                            .text_sm()
                            .child("关闭")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.notice = None;
                                cx.notify();
                            })),
                    ),
            );
        }
        root
    }
}
