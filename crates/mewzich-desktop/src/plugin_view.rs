use crate::{
    app::MusicApp,
    theme::{self, Palette},
    view::{caption, time},
    worker::Job,
};
use gpui::{prelude::*, *};
use mewzich_core::plugins::{Slot, Widget};
use std::time::Instant;

impl MusicApp {
    pub fn apply_plugin_effects(&mut self) {
        let effects = self.plugins.effects(&self.prefs.enabled_plugins);
        if let Some(audio) = &mut self.audio {
            audio.set_effects(effects);
        }
    }
    pub fn toggle_plugin(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(plugin) = self.plugins.plugins.iter().find(|p| p.id == id) else {
            return;
        };
        let mut enabled = self.prefs.enabled_plugins.clone();
        if enabled.iter().any(|p| p == id) {
            enabled.retain(|p| p != id);
        } else {
            if let Some(panel) = &plugin.panel {
                enabled.retain(|existing| {
                    !self.plugins.plugins.iter().any(|p| {
                        &p.id == existing && p.panel.as_ref().is_some_and(|p| p.slot == panel.slot)
                    })
                });
            }
            enabled.push(id.to_owned());
        }
        let count: usize = enabled
            .iter()
            .filter_map(|id| self.plugins.plugins.iter().find(|p| &p.id == id))
            .map(|p| p.dsp.len())
            .sum();
        if count > 16 {
            self.notify("DSP 总级数最多为 16，请先关闭其他效果插件", true, cx);
            return;
        }
        self.prefs.enabled_plugins = enabled;
        self.plugin_started = Instant::now();
        self.apply_plugin_effects();
        self.save(cx);
        self.notify("面板已切换；DSP 配置从下一首开始生效", false, cx);
    }
    pub fn lyric_content(&self, scale: f32, translation: bool, count: usize, p: Palette) -> Div {
        let active = self.lyrics.active_index(self.position_ms);
        let start = active.unwrap_or(0).saturating_sub(1);
        div()
            .flex()
            .flex_col()
            .gap_2()
            .when(self.lyrics.lines.is_empty(), |d| {
                d.child(caption("歌词将在这里轻轻展开。", p))
            })
            .children(
                self.lyrics
                    .lines
                    .iter()
                    .enumerate()
                    .skip(start)
                    .take(count)
                    .map(|(index, line)| {
                        let is_active = Some(index) == active;
                        let words = if is_active && self.lyrics.word_timed {
                            div()
                                .flex()
                                .flex_wrap()
                                .children(line.words.iter().map(|word| {
                                    div()
                                        .text_color(if self.position_ms >= word.start_ms {
                                            p.accent()
                                        } else {
                                            p.muted()
                                        })
                                        .child(word.text.clone())
                                }))
                                .into_any_element()
                        } else {
                            div()
                                .text_color(if is_active { p.accent() } else { p.muted() })
                                .child(line.text.clone())
                                .into_any_element()
                        };
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .py_2()
                            .text_size(px((if is_active { 17. } else { 13. }) * scale))
                            .child(words)
                            .when(translation, |d| {
                                d.children(
                                    self.lyrics
                                        .translation_for(line)
                                        .map(|text| caption(text.to_owned(), p)),
                                )
                            })
                    }),
            )
    }
    pub fn plugin_panel(&self, slot: Slot, p: Palette, cx: &mut Context<Self>) -> Option<Div> {
        let plugin = self.plugins.panel(&self.prefs.enabled_plugins, slot)?;
        let panel = plugin.panel.as_ref()?;
        let widgets = panel
            .widgets
            .iter()
            .map(|widget| match widget {
                Widget::Title => div()
                    .text_size(px(19. * panel.font_scale))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(
                        self.current
                            .as_ref()
                            .map(|t| t.name.clone())
                            .unwrap_or_else(|| "音乐尚未开始".into()),
                    )
                    .into_any_element(),
                Widget::Artist => caption(
                    self.current
                        .as_ref()
                        .map(|t| t.singer.clone())
                        .unwrap_or_default(),
                    p,
                )
                .into_any_element(),
                Widget::Album => caption(
                    self.current
                        .as_ref()
                        .map(|t| t.album.clone())
                        .unwrap_or_default(),
                    p,
                )
                .into_any_element(),
                Widget::Status => caption(
                    if self.buffering {
                        "正在缓冲"
                    } else if self.playing {
                        "正在播放"
                    } else {
                        "等待声音"
                    },
                    p,
                )
                .into_any_element(),
                Widget::Controls => div()
                    .flex()
                    .gap_2()
                    .justify_center()
                    .child(
                        theme::button("plugin-prev", "上首", p, false)
                            .px_2()
                            .py_2()
                            .text_xs()
                            .on_click(cx.listener(|this, _, _, cx| this.step(-1, cx))),
                    )
                    .child(
                        theme::button(
                            "plugin-play",
                            if self.playing { "暂停" } else { "播放" },
                            p,
                            true,
                        )
                        .px_3()
                        .py_2()
                        .text_xs()
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_playback(cx))),
                    )
                    .child(
                        theme::button("plugin-next", "下首", p, false)
                            .px_2()
                            .py_2()
                            .text_xs()
                            .on_click(cx.listener(|this, _, _, cx| this.step(1, cx))),
                    )
                    .into_any_element(),
                Widget::Progress => caption(
                    format!("{} / {}", time(self.position_ms), time(self.duration_ms)),
                    p,
                )
                .into_any_element(),
                Widget::Lyrics => self
                    .lyric_content(panel.font_scale, panel.translation, panel.lyric_lines, p)
                    .into_any_element(),
            })
            .collect::<Vec<_>>();
        Some(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(caption(plugin.name.clone(), p))
                .children(widgets),
        )
    }
    pub fn plugin_manager(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        theme::recessed(p)
            .p_4()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("MewZich 插件空间 · API v1"),
                    )
                    .child(
                        theme::button("reload-plugins", "重新加载", p, false)
                            .text_xs()
                            .py_2()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.request(Job::ReloadPlugins, false, cx);
                            })),
                    ),
            )
            .child(caption(
                "面板随主题变化；DSP 在下一首生效；无需编译插件。",
                p,
            ))
            .children(
                self.plugins
                    .plugins
                    .iter()
                    .enumerate()
                    .map(|(index, plugin)| {
                        let id = plugin.id.clone();
                        let enabled = self.prefs.enabled_plugins.contains(&id);
                        theme::raised(p)
                            .p_3()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .child(format!("{} · {}", plugin.name, plugin.version)),
                                    )
                                    .child(caption(plugin.description.clone(), p)),
                            )
                            .child(
                                theme::button(
                                    ("plugin-toggle", index),
                                    if enabled { "已启用" } else { "启用" },
                                    p,
                                    enabled,
                                )
                                .py_2()
                                .text_xs()
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.toggle_plugin(&id, cx)),
                                ),
                            )
                    }),
            )
            .children(
                self.plugins
                    .errors
                    .iter()
                    .map(|error| caption(error.clone(), p).text_color(p.danger())),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("官方插件市场"),
                            )
                            .child(
                                theme::button("refresh-plugin-market", "刷新市场", p, false)
                                    .py_2()
                                    .text_xs()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.request(Job::RefreshMarket, false, cx);
                                    })),
                            ),
                    )
                    .when(self.catalog.is_none(), |d| {
                        d.child(caption("点击刷新获取官方目录，无需 API Key。", p))
                    })
                    .when(
                        self.catalog.as_ref().is_some_and(|c| c.plugins.is_empty()),
                        |d| d.child(caption("市场目录暂无插件。", p)),
                    )
                    .children(
                        self.catalog
                            .iter()
                            .flat_map(|catalog| catalog.plugins.iter())
                            .enumerate()
                            .map(|(index, entry)| {
                                let entry = entry.clone();
                                theme::raised(p)
                                    .p_3()
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap_1()
                                            .child(format!("{} · {}", entry.name, entry.version))
                                            .child(caption(entry.description.clone(), p)),
                                    )
                                    .child(
                                        theme::button(("market-install", index), "安装", p, false)
                                            .py_2()
                                            .text_xs()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.request(
                                                    Job::InstallPlugin(entry.clone()),
                                                    false,
                                                    cx,
                                                );
                                            })),
                                    )
                            }),
                    ),
            )
            .child(
                theme::button("copy-plugin-directory", "复制用户插件目录", p, false)
                    .py_2()
                    .text_xs()
                    .on_click(cx.listener(
                        |this, _, _, cx| match crate::plugin_loader::directory() {
                            Ok(path) => {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    path.to_string_lossy().into_owned(),
                                ));
                                this.notify("插件目录已复制，放入清单后点击重新加载", false, cx);
                            }
                            Err(error) => this.notify(error, true, cx),
                        },
                    )),
            )
    }
}
