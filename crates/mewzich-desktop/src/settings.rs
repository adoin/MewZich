use crate::{
    app::MusicApp,
    storage::CloseBehavior,
    theme::{self, Palette, Theme},
    view::{caption, heading},
    worker::Job,
};
use gpui::{prelude::*, *};
use mewzich_core::Quality;

impl MusicApp {
    pub fn settings_panel(&self, p: Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let amount = self.transition(self.settings_started);
        let alpha = if self.settings_closing {
            1. - amount
        } else {
            amount
        };
        div().id("modal-backdrop").absolute().inset_0().flex().items_center().justify_center().p_5().bg(p.overlay()).opacity(alpha)
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.close_settings(cx)))
            .child(theme::dialog_surface(p).id("settings-dialog").relative().top(px(14. * (1. - alpha))).w(px(680.)).max_h(relative(0.94)).p_6().flex().flex_col().gap_4()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(div().flex().items_center().justify_between().flex_shrink_0().child(heading("设置"))
                    .child(theme::button("close-settings", "完成", p, false).py_2().on_click(cx.listener(|this, _, _, cx| this.close_settings(cx)))))
                .child(div().id("settings-scroll").overflow_y_scroll().min_h_0().flex().flex_col().gap_5().p_2()
                    .child(theme::recessed(p).p_4().flex().flex_col().gap_3()
                        .child(div().flex().justify_between().child(div().font_weight(FontWeight::MEDIUM).child("ChKSz 个人连接")).child(caption(if self.has_key { "已导入" } else { "未导入" }, p)))
                        .child(caption("Key 保存在系统凭据库，导入后清空剪贴板。首次业务请求会验证有效性。", p))
                        .child(div().flex().flex_wrap().gap_3()
                            .child(theme::button("import-key", "从剪贴板导入 Key", p, true).text_sm().on_click(cx.listener(|this, _, _, cx| this.import_key(cx))))
                            .child(theme::button("forget-key", "移除 Key", p, false).text_sm().on_click(cx.listener(|this, _, _, cx| { this.request(Job::ForgetKey, false, cx); })))
                            .child(theme::button("get-key", "获取 Key", p, false).text_sm().on_click(|_, _, cx| cx.open_url("https://api.chksz.com/login")))))
                    .child(self.theme_settings(p, cx))
                    .child(theme::recessed(p).p_4().flex().flex_col().gap_3().child(caption("播放与下载音质（不自动降级）", p))
                        .child(div().flex().flex_wrap().gap_3().children(Quality::ALL.into_iter().enumerate().map(|(index, quality)| {
                            theme::button(("quality", index), quality.label(), p, self.prefs.quality == quality).text_sm().py_2().on_click(cx.listener(move |this, _, _, cx| { this.prefs.quality = quality; this.save(cx); cx.notify(); }))
                        })))
                        .child(caption("用于下一次解析；实际可用性取决于音乐源。", p)))
                    .child(theme::recessed(p).p_4().flex().flex_col().gap_3()
                        .child(caption("关闭窗口时", p))
                        .child(div().flex().flex_wrap().gap_2().children([
                            (CloseBehavior::Ask, "每次询问"),
                            (CloseBehavior::Tray, "最小化到托盘"),
                            (CloseBehavior::Exit, "退出程序"),
                        ].into_iter().enumerate().map(|(index, (behavior, label))| {
                            theme::button(("close-behavior", index), label, p, self.prefs.close_behavior == behavior)
                                .text_sm()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.prefs.close_behavior = behavior;
                                    this.save(cx);
                                    cx.notify();
                                }))
                        })))
                        .child(caption("关闭窗口按钮按此方式处理；托盘菜单也可退出程序。", p)))
                    .child(self.decoder_manager(p, cx))
                    .child(self.plugin_manager(p, cx))
                    .child(div().flex().flex_col().gap_3().child(caption("打开网易云歌单", p))
                        .child(div().flex().gap_3().child(div().flex_1().min_w_0().child(self.playlist_input.clone())).child(theme::button("open-playlist", "读取", p, false).on_click(cx.listener(|this, _, _, cx| this.load_playlist(cx))))))
                    .child(caption(format!("音乐保存至：{}", self.downloads_directory.display()), p))
                    .child(caption("Windows / macOS 桌面工程。iOS / Android 的 GPUI 后端尚未接入，当前没有移动端安装包。", p))))
    }

    fn theme_settings(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        const PRESETS: [(&str, f32, f32, f32); 7] = [
            ("青苔", 164., 0.53, 0.29),
            ("雾蓝", 215., 0.53, 0.32),
            ("鸢尾", 275., 0.45, 0.38),
            ("陶土", 18., 0.55, 0.40),
            ("樱粉", 340., 0.55, 0.44),
            ("琥珀", 36., 0.80, 0.40),
            ("石墨", 220., 0.08, 0.26),
        ];
        let current = self.prefs.theme;
        let accent_hex = theme::to_hex(hsla(
            current.hue / 360.,
            current.saturation,
            current.lightness,
            1.,
        ));
        let brightness = [
            (
                "light-theme",
                "浅色",
                !current.follow_backdrop && !current.dark,
                Some(false),
            ),
            (
                "dark-theme",
                "深色",
                !current.follow_backdrop && current.dark,
                Some(true),
            ),
            ("auto-theme", "跟随背景", current.follow_backdrop, None),
        ];
        theme::recessed(p)
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .child(caption("主色", p))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .children(PRESETS.into_iter().enumerate().map(
                        |(index, (name, hue, saturation, lightness))| {
                            let selected = (current.hue - hue).abs() < 1.
                                && (current.saturation - saturation).abs() < 0.01
                                && (current.lightness - lightness).abs() < 0.01;
                            let swatch = Theme {
                                hue,
                                saturation,
                                lightness,
                                ..current
                            }
                            .blend(
                                Theme {
                                    hue,
                                    saturation,
                                    lightness,
                                    ..current
                                },
                                1.,
                            );
                            div()
                                .id(("accent-preset", index))
                                .flex()
                                .items_center()
                                .gap_2()
                                .pl_1()
                                .pr_3()
                                .py_1()
                                .rounded_full()
                                .cursor_pointer()
                                .bg(if selected {
                                    p.accent_tint()
                                } else {
                                    p.control()
                                })
                                .hover(move |style| style.bg(p.hover().opacity(0.62)))
                                .child(
                                    div()
                                        .size(px(22.))
                                        .rounded_full()
                                        .bg(swatch.accent())
                                        .border_2()
                                        .border_color(if selected {
                                            p.text()
                                        } else {
                                            hsla(0., 0., 1., 0.0)
                                        }),
                                )
                                .child(div().text_sm().child(name))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let next = Theme {
                                        hue,
                                        saturation,
                                        lightness,
                                        ..this.prefs.theme
                                    };
                                    this.change_theme(next, cx)
                                }))
                        },
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(div().w(px(150.)).child(self.accent_input.clone()))
                    .child(
                        theme::button("apply-accent", "应用自定义色", p, false)
                            .text_sm()
                            .on_click(cx.listener(|this, _, _, cx| this.apply_accent_input(cx))),
                    )
                    .child(div().size(px(18.)).rounded_full().bg(p.accent()))
                    .child(caption(format!("当前 {accent_hex}"), p)),
            )
            .child(caption("悬停、按下与选中态由主色的饱和度和亮度推导。", p))
            .child(caption("明暗", p))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_3()
                    .children(
                        brightness
                            .into_iter()
                            .filter(|(id, ..)| *id != "auto-theme" || cfg!(target_os = "windows"))
                            .map(|(id, label, selected, dark)| {
                                theme::button(id, label, p, selected).text_sm().on_click(
                                    cx.listener(move |this, _, _, cx| {
                                        let theme = match dark {
                                            Some(dark) => Theme {
                                                dark,
                                                follow_backdrop: false,
                                                ..this.prefs.theme
                                            },
                                            None => Theme {
                                                follow_backdrop: true,
                                                ..this.prefs.theme
                                            },
                                        };
                                        this.change_theme(theme, cx)
                                    }),
                                )
                            }),
                    )
                    .child(
                        theme::button(
                            "motion",
                            if self.prefs.reduce_motion {
                                "动态效果：减少"
                            } else {
                                "动态效果：开启"
                            },
                            p,
                            false,
                        )
                        .text_sm()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.prefs.reduce_motion = !this.prefs.reduce_motion;
                            this.save(cx);
                            cx.notify();
                        })),
                    ),
            )
            .when(current.follow_backdrop, |d| {
                d.child(caption(
                    "每隔几秒采样窗口背后的亮度；拖动或缩放窗口时暂停采样。",
                    p,
                ))
            })
    }
}
