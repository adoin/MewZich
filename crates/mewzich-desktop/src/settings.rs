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
            .child(theme::glass_surface(p, 18.).id("settings-dialog").relative().top(px(14. * (1. - alpha))).w(px(680.)).max_h(relative(0.94)).p_6().flex().flex_col().gap_4()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(div().flex().items_center().justify_between().flex_shrink_0().child(heading("把空间调成你的样子"))
                    .child(theme::button("close-settings", "完成", p, false).py_2().on_click(cx.listener(|this, _, _, cx| this.close_settings(cx)))))
                .child(div().id("settings-scroll").overflow_y_scroll().min_h_0().flex().flex_col().gap_5().p_2()
                    .child(theme::recessed(p).p_4().flex().flex_col().gap_3()
                        .child(div().flex().justify_between().child(div().font_weight(FontWeight::MEDIUM).child("ChKSz 个人连接")).child(caption(if self.has_key { "已导入" } else { "未导入" }, p)))
                        .child(caption("Key 保存在系统凭据库，导入后清空剪贴板。首次业务请求会验证有效性。", p))
                        .child(div().flex().flex_wrap().gap_3()
                            .child(theme::button("import-key", "从剪贴板导入 Key", p, true).text_sm().on_click(cx.listener(|this, _, _, cx| this.import_key(cx))))
                            .child(theme::button("forget-key", "移除 Key", p, false).text_sm().on_click(cx.listener(|this, _, _, cx| { this.request(Job::ForgetKey, false, cx); })))
                            .child(theme::button("get-key", "获取 Key", p, false).text_sm().on_click(|_, _, cx| cx.open_url("https://api.chksz.com/login")))))
                    .child(div().flex().flex_col().gap_3().child(caption("色彩与明暗", p))
                        .child(div().flex().flex_wrap().gap_3().children([(164., "青苔"), (215., "雾蓝"), (275., "鸢尾"), (25., "陶土")].into_iter().enumerate().map(|(index, (hue, name))| {
                            let selected = (self.prefs.theme.hue - hue).abs() < 1.;
                            let color = Theme { hue, dark: self.prefs.theme.dark }.blend(Theme { hue, dark: self.prefs.theme.dark }, 1.);
                            theme::button(("theme", index), name, color, selected).on_click(cx.listener(move |this, _, _, cx| this.change_theme(Theme { hue, dark: this.prefs.theme.dark }, cx)))
                        })))
                        .child(div().flex().gap_3()
                            .child(theme::button("light-theme", "浅色", p, !self.prefs.theme.dark).on_click(cx.listener(|this, _, _, cx| this.change_theme(Theme { dark: false, ..this.prefs.theme }, cx))))
                            .child(theme::button("dark-theme", "深色", p, self.prefs.theme.dark).on_click(cx.listener(|this, _, _, cx| this.change_theme(Theme { dark: true, ..this.prefs.theme }, cx))))
                            .child(theme::button("motion", if self.prefs.reduce_motion { "动态效果：减少" } else { "动态效果：开启" }, p, false).text_sm().on_click(cx.listener(|this, _, _, cx| { this.prefs.reduce_motion = !this.prefs.reduce_motion; this.save(cx); cx.notify(); })))))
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
}
