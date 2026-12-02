use crate::{
    app::{MusicApp, Page},
    decoder_view::ImportKind,
    theme::{self, Palette},
};
use gpui::{prelude::*, *};
use mewzich_core::{Platform, Track, plugins::Slot};
use std::sync::atomic::Ordering;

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
fn disc(p: Palette, diameter: f32) -> Div {
    theme::raised(p)
        .size(px(diameter))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            theme::recessed(p)
                .size(px(diameter * 0.82))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    theme::raised(p)
                        .size(px(diameter * 0.62))
                        .rounded_full()
                        .bg(p.accent_soft())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .size(px(diameter * 0.36))
                                .rounded_full()
                                .bg(p.accent())
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    div()
                                        .size(px(diameter * 0.07))
                                        .rounded_full()
                                        .bg(p.surface())
                                        .shadow(p.small_shadow()),
                                ),
                        ),
                ),
        )
}
impl MusicApp {
    fn sidebar(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        theme::raised(p)
            .w(px(176.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_6()
            .px_3()
            .py_3()
            .child(
                div()
                    .flex()
                    .gap_3()
                    .items_center()
                    .child(
                        div()
                            .size(px(34.))
                            .rounded(px(12.))
                            .bg(p.accent())
                            .text_color(p.on_accent())
                            .text_xl()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child("m"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::BOLD)
                                    .child("MewZich"),
                            )
                            .child(caption("为喜欢留白", p)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(caption("你的音乐空间", p))
                    .children(
                        [
                            (Page::Discover, "发现音乐", "discover"),
                            (Page::Favorites, "我的收藏", "favorites"),
                            (Page::Downloads, "下载与本地", "downloads"),
                        ]
                        .into_iter()
                        .map(|(page, text, id)| {
                            theme::button(id, text, p, self.page == page)
                                .justify_start()
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.change_page(page, cx)),
                                )
                        }),
                    ),
            )
            .child(div().flex_1())
            .child(
                theme::recessed(p)
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(caption("CHKSZ · 今日额度", p))
                    .child(
                        div().text_size(px(28.)).child(
                            self.quota
                                .free
                                .map(|v| v.to_string())
                                .unwrap_or_else(|| "—".into()),
                        ),
                    )
                    .child(caption(
                        if self.has_key {
                            format!(
                                "付费剩余 {}",
                                self.quota
                                    .paid
                                    .map(|v| v.to_string())
                                    .unwrap_or_else(|| "待更新".into())
                            )
                        } else {
                            "导入 Key 后显示额度".into()
                        },
                        p,
                    ))
                    .child(caption(
                        if self.has_key {
                            "发起请求后更新 · UTC+8"
                        } else {
                            "额度只在需要时查询"
                        },
                        p,
                    )),
            )
            .child(
                theme::button("settings", "设置与插件", p, false)
                    .on_click(cx.listener(|this, _, _, cx| this.open_settings(cx))),
            )
            .child(caption("GPUI  /  0.1", p))
    }
    fn hero(&self, p: Palette) -> Div {
        theme::raised(p)
            .p_5()
            .h(px(148.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(caption("安静听一会儿", p))
                    .child(
                        div()
                            .text_size(px(27.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("让音乐，轻轻发生。"),
                    )
                    .child(caption("跨越平台，听见此刻。", p)),
            )
            .child(disc(p, 100.))
    }
    fn search_bar(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .flex_shrink_0()
            .child(
                div()
                    .flex()
                    .gap_3()
                    .items_center()
                    .child(div().flex_1().min_w_0().child(self.query.clone()))
                    .child(
                        theme::button("search", if self.busy { "处理中" } else { "搜索" }, p, true)
                            .opacity(if self.busy { 0.65 } else { 1. })
                            .on_click(cx.listener(|this, _, _, cx| this.search(cx))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_3()
                    .children(Platform::ALL.into_iter().map(|platform| {
                        theme::button(
                            platform.tag(),
                            platform.label(),
                            p,
                            self.platform == platform,
                        )
                        .text_size(px(12.))
                        .py_2()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.busy {
                                return;
                            }
                            this.platform = platform;
                            this.results.clear();
                            this.results_title = "从一首喜欢的歌开始".into();
                            this.change_page(Page::Discover, cx);
                        }))
                    })),
            )
    }
    fn row(&self, track: Track, index: usize, p: Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let current = self
            .current
            .as_ref()
            .is_some_and(|t| t.key() == track.key());
        let favorite = self.prefs.favorites.iter().any(|t| t.key() == track.key());
        let download = track.clone();
        let save = track.clone();
        div()
            .id(("track", index))
            .h(px(68.))
            .px_2()
            .py_1()
            .flex()
            .items_center()
            .gap_2()
            .rounded(px(16.))
            .bg(if current {
                p.accent_soft()
            } else {
                p.surface()
            })
            .hover(move |s| s.bg(p.hover()))
            .child(div().w(px(23.)).text_xs().text_color(p.muted()).child(
                if current && self.playing {
                    "♪".into()
                } else {
                    format!("{:02}", index + 1)
                },
            ))
            .child(
                div()
                    .id(("play-row", index))
                    .flex_1()
                    .min_w_0()
                    .cursor_pointer()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(track.name.clone()),
                    )
                    .child(
                        caption(
                            format!(
                                "{} · {}",
                                track.singer,
                                if track.album.is_empty() {
                                    track.platform.label()
                                } else {
                                    &track.album
                                }
                            ),
                            p,
                        )
                        .truncate(),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.start_row(index, cx))),
            )
            .child(
                caption(
                    track
                        .duration_secs
                        .map(|s| time(s * 1000))
                        .unwrap_or_else(|| "—".into()),
                    p,
                )
                .w(px(38.)),
            )
            .child(
                theme::button(
                    ("favorite", index),
                    if favorite { "\u{E735}" } else { "\u{E734}" },
                    p,
                    false,
                )
                .font_family("Segoe MDL2 Assets")
                .w(px(34.))
                .h(px(34.))
                .px_0()
                .py_0()
                .text_size(px(15.))
                .text_color(if favorite { p.accent() } else { p.muted() })
                .on_click(cx.listener(move |this, _, _, cx| this.favorite(save.clone(), cx))),
            )
            .child(
                theme::button(
                    ("download", index),
                    if self.page == Page::Downloads {
                        "\u{E768}"
                    } else {
                        "\u{E896}"
                    },
                    p,
                    false,
                )
                .font_family("Segoe MDL2 Assets")
                .w(px(34.))
                .h(px(34.))
                .px_0()
                .py_0()
                .text_size(px(15.))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.page == Page::Downloads {
                        this.start_row(index, cx);
                    } else {
                        this.download(download.clone(), cx);
                    }
                })),
            )
    }
    fn track_panel(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let count = self.displayed_count();
        let title = match self.page {
            Page::Discover => self.results_title.clone(),
            Page::Favorites => "反复喜欢的声音".into(),
            Page::Downloads => "随时听，不必联网".into(),
        };
        let (empty_title, empty_detail, empty_action) = match self.page {
            Page::Discover => (
                if self.busy {
                    "正在寻找你的音乐…"
                } else {
                    "下一首喜欢，等你发现"
                },
                if self.has_key {
                    "输入关键词并搜索，结果会出现在这里"
                } else {
                    "先在设置中导入个人 API Key"
                },
                (!self.has_key).then_some("打开设置"),
            ),
            Page::Favorites => (
                "把心动的歌曲加入收藏",
                "在搜索结果或播放列表中点按 ♡，喜欢会留在这里",
                None,
            ),
            Page::Downloads => (
                "下载后，在这里离线收听",
                "也可以导入电脑上的本地音频",
                Some("导入本地音乐"),
            ),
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
                theme::recessed(p)
                    .flex_1()
                    .min_h(px(190.))
                    .p_4()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(div().text_size(px(28.)).text_color(p.accent()).child("♫"))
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
                            .unwrap_or_else(|| "音乐尚未开始".into()),
                    )
                    .truncate(),
                )
                .child(caption(
                    self.current
                        .as_ref()
                        .map(|t| t.singer.clone())
                        .unwrap_or_else(|| "把世界调低一点。".into()),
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
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(caption("正在播放", p))
                    .child(caption(
                        if self.buffering {
                            "缓冲中"
                        } else if self.playing {
                            "正在播放"
                        } else {
                            "慢慢听"
                        },
                        p,
                    )),
            )
            .child(
                theme::recessed(p)
                    .h(px(164.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(disc(p, 122.)),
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
            .gap_3()
            .child(
                theme::button((prefix, 0usize), "上一首", p, false)
                    .text_xs()
                    .py_2()
                    .on_click(cx.listener(|this, _, _, cx| this.step(-1, cx))),
            )
            .child(
                theme::button(
                    (prefix, 1usize),
                    if self.buffering {
                        "缓冲"
                    } else if self.playing {
                        "暂停"
                    } else {
                        "播放"
                    },
                    p,
                    true,
                )
                .py_2()
                .on_click(cx.listener(|this, _, _, cx| this.toggle_playback(cx))),
            )
            .child(
                theme::button((prefix, 2usize), "下一首", p, false)
                    .text_xs()
                    .py_2()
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
            .h(px(108.))
            .flex_shrink_0()
            .px_5()
            .py_4()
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
                                .unwrap_or_else(|| "此刻，听点什么？".into()),
                        ),
                    )
                    .child(
                        caption(
                            self.current
                                .as_ref()
                                .map(|t| t.singer.clone())
                                .unwrap_or_else(|| "MewZich / 为喜欢留白".into()),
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
                    .gap_3()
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
                        theme::button("quieter", "−", p, false)
                            .px_3()
                            .py_2()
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
                        theme::button("louder", "+", p, false)
                            .px_3()
                            .py_2()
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
        window.set_background_appearance(WindowBackgroundAppearance::Blurred);
        let page_alpha = self.transition(self.page_started);
        if self.focus_settings {
            self.focus.focus(window, cx);
            self.focus_settings = false;
        }
        self.query.update(cx, |input, _| input.palette = p);
        self.playlist_input.update(cx, |input, _| input.palette = p);
        let mut root = div()
            .relative()
            .size_full()
            .rounded(px(22.))
            .overflow_hidden()
            .bg(p.background().opacity(0.12))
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
            .p_5()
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
                    .h(px(30.))
                    .flex_shrink_0()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id("window-drag")
                            .flex_1()
                            .h_full()
                            .when(cfg!(target_os = "macos"), |d| d.pl(px(70.)))
                            .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move())
                            .child(caption("MEWZICH  /  YOUR QUIET MUSIC SPACE", p)),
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
                                .font_family("Segoe MDL2 Assets")
                                .text_size(px(14.))
                                .text_color(p.muted())
                                .hover(move |style| style.bg(p.hover()))
                                .child("\u{E921}")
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
                                .font_family("Segoe MDL2 Assets")
                                .text_size(px(14.))
                                .text_color(p.muted())
                                .hover(move |style| style.bg(p.hover()))
                                .child(if window.is_maximized() {
                                    "\u{E923}"
                                } else {
                                    "\u{E922}"
                                })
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
                                .font_family("Segoe MDL2 Assets")
                                .text_size(px(14.))
                                .text_color(p.muted())
                                .hover(move |style| style.bg(p.danger()))
                                .child("\u{E8BB}")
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
                            .when(self.page == Page::Discover, |d| {
                                d.child(self.hero(p)).child(self.search_bar(p, cx))
                            })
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
                        theme::glass_surface(p, 18.)
                            .w(px(430.))
                            .p_6()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(heading("关闭 MewZich"))
                            .child(caption("选择关闭窗口后要执行的操作", p))
                            .child(
                                theme::button("close-to-tray", "▣  最小化到系统托盘", p, false)
                                    .w_full()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.apply_close_behavior(
                                            crate::storage::CloseBehavior::Tray,
                                            Some(window),
                                            cx,
                                        )
                                    })),
                            )
                            .child(
                                theme::button("close-to-exit", "⏻  退出程序", p, false)
                                    .w_full()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.apply_close_behavior(
                                            crate::storage::CloseBehavior::Exit,
                                            Some(window),
                                            cx,
                                        )
                                    })),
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
                                    .child(if self.close_remember { "☑" } else { "□" })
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
                div()
                    .absolute()
                    .bottom(px(136.))
                    .left(px(208.))
                    .right(px(32.))
                    .p_4()
                    .rounded(px(16.))
                    .bg(p.surface())
                    .shadow(p.raised())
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
