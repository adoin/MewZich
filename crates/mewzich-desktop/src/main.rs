#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod app;
mod audio;
mod codec_process;
mod decoder_stream;
mod decoder_view;
mod decoders;
mod external_decoder;
mod input;
mod local_audio;
mod market;
mod media;
mod plugin_loader;
mod plugin_view;
mod settings;
mod storage;
mod theme;
mod tray;
mod view;
#[cfg(target_os = "windows")]
mod window_chrome;
mod worker;

use gpui::{prelude::*, *};

fn main() {
    // Frosted glass is DWM blur-behind of the real desktop. That needs per-pixel
    // alpha, which only the D3D11 DirectComposition renderer provides: the WGPU
    // HWND surface is opaque-only.
    #[cfg(target_os = "windows")]
    unsafe {
        std::env::set_var("GPUI_FORCE_DIRECTX_RENDERER", "1");
    }
    gpui_platform::application()
        .with_assets(gpui_icons::IconAssets::new())
        .run(|cx: &mut App| {
            input::bind_keys(cx);
            cx.on_window_closed(|cx, _window_id| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            let bounds = Bounds::centered(None, size(px(1260.), px(840.)), cx);
            let tray = tray::TrayService::new();
            let tray_for_window = tray.clone();
            let result = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(1080.), px(740.))),
                    titlebar: Some(TitlebarOptions {
                        title: Some("MewZich".into()),
                        appears_transparent: true,
                        traffic_light_position: Some(point(px(14.), px(20.))),
                    }),
                    window_background: if cfg!(target_os = "windows") {
                        // Blur is applied by window_chrome; GPUI only needs to keep alpha.
                        WindowBackgroundAppearance::Transparent
                    } else {
                        WindowBackgroundAppearance::Blurred
                    },
                    app_id: Some("com.mewzich.desktop".into()),
                    ..Default::default()
                },
                move |window, cx| {
                    let app = cx.new(|cx| app::MusicApp::new(cx, tray_for_window.clone()));
                    let weak = app.downgrade();
                    window.on_window_should_close(cx, move |window, cx| {
                        let _ = weak.update(cx, |this, cx| this.request_close(Some(window), cx));
                        false
                    });
                    #[cfg(target_os = "windows")]
                    if let Ok(handle) = raw_window_handle::HasWindowHandle::window_handle(window) {
                        if let raw_window_handle::RawWindowHandle::Win32(handle) = handle.as_raw() {
                            // Deferred: SetWindowPos re-enters GPUI's window proc, which
                            // is still borrowed while this open_window callback runs.
                            let hwnd = handle.hwnd.get();
                            cx.defer(move |_| window_chrome::install(hwnd));
                            tray_for_window.set_main_window(handle.hwnd.get());
                        }
                    }
                    app
                },
            );
            if result.is_err() {
                cx.quit();
                return;
            }
            cx.activate(true);
        });
}
