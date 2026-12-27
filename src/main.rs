#![cfg_attr(not(test), windows_subsystem = "windows")]

mod capture;
mod formatter;
mod history;
mod ocr;
mod onnx_ocr;
mod preprocess;
mod sample_image;
mod sendto;
mod settings;
mod ui;
#[cfg(not(feature = "offline"))]
mod updater;
#[cfg(feature = "offline")]
mod updater {
    use std::time::{SystemTime, UNIX_EPOCH};

    pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

    pub fn current_epoch_secs() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    pub fn open_url_in_browser(url: &str) -> Result<(), String> {
        if !url.starts_with("https://") && !url.starts_with("http://") {
            return Err("Only https:// or http:// URLs can be opened.".into());
        }
        #[cfg(target_os = "windows")]
        {
            #[link(name = "shell32")]
            unsafe extern "system" {
                fn ShellExecuteW(
                    hwnd: isize,
                    lp_operation: *const u16,
                    lp_file: *const u16,
                    lp_parameters: *const u16,
                    lp_directory: *const u16,
                    n_show_cmd: i32,
                ) -> isize;
            }
            const SW_SHOWNORMAL: i32 = 1;
            let op: Vec<u16> = "open\0".encode_utf16().collect();
            let target: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
            let res = unsafe {
                ShellExecuteW(
                    0,
                    op.as_ptr(),
                    target.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    SW_SHOWNORMAL,
                )
            };
            if res <= 32 {
                return Err(format!("Failed to open browser (code {res})"));
            }
            Ok(())
        }
        #[cfg(not(target_os = "windows"))]
        {
            std::process::Command::new("xdg-open")
                .arg(url)
                .spawn()
                .map(|_| ())
                .map_err(|e| format!("Failed to open browser: {e}"))
        }
    }
}
mod ux_logic;
mod win32;

use std::path::PathBuf;

use gpui::{
    App, Bounds, TitlebarOptions, Window, WindowBounds, WindowOptions, point, prelude::*, px, size,
};
use gpui_platform::application;

use crate::settings::{
    DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH,
    StoredWindowBounds, load_settings, resolve_window_bounds,
};
use crate::ui::main_view::{self, MainView};
use crate::ui::{command_palette, text_area, text_input};

fn capture_window_bounds(window: &Window) -> StoredWindowBounds {
    let (b, maximized) = match window.window_bounds() {
        WindowBounds::Maximized(b) => (b, true),
        WindowBounds::Windowed(b) | WindowBounds::Fullscreen(b) => (b, false),
    };
    StoredWindowBounds {
        x: f32::from(b.origin.x),
        y: f32::from(b.origin.y),
        width: f32::from(b.size.width),
        height: f32::from(b.size.height),
        maximized,
    }
}

fn initial_cli_image() -> Option<PathBuf> {
    std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .find(|path| path.is_file() && capture::is_supported_image_path(path))
}

fn main() {
    #[cfg(not(feature = "offline"))]
    updater::cleanup_old_binary();
    let initial_settings = load_settings();
    let initial_image = initial_cli_image();

    application().run(move |cx: &mut App| {
        text_input::register_key_bindings(cx);
        text_area::register_key_bindings(cx);
        command_palette::register_key_bindings(cx);
        main_view::register_key_bindings(cx);

        let displays: Vec<(f32, f32, f32, f32)> = cx
            .displays()
            .into_iter()
            .map(|d| {
                let b = d.bounds();
                (
                    f32::from(b.origin.x),
                    f32::from(b.origin.y),
                    f32::from(b.size.width),
                    f32::from(b.size.height),
                )
            })
            .collect();

        let window_bounds =
            if let Some(sb) = resolve_window_bounds(initial_settings.window_bounds, &displays) {
                let rect = Bounds::new(
                    point(px(sb.x), px(sb.y)),
                    size(px(sb.width), px(sb.height)),
                );
                if sb.maximized {
                    WindowBounds::Maximized(rect)
                } else {
                    WindowBounds::Windowed(rect)
                }
            } else {
                WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(DEFAULT_WINDOW_WIDTH), px(DEFAULT_WINDOW_HEIGHT)),
                    cx,
                ))
            };

        let settings_for_view = initial_settings.clone();
        cx.open_window(
            WindowOptions {
                window_bounds: Some(window_bounds),
                window_min_size: Some(size(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT))),
                titlebar: Some(TitlebarOptions {
                    title: Some("KiriOCR".into()),
                    ..Default::default()
                }),
                is_resizable: true,
                is_minimizable: true,
                ..Default::default()
            },
            move |window, cx| {
                let view =
                    cx.new(|cx| MainView::new(window, cx, settings_for_view, initial_image));
                let view_for_close = view.clone();
                window.on_window_should_close(cx, move |window, cx| {
                    let bounds = capture_window_bounds(window);
                    view_for_close.update(cx, |v, cx| v.handle_window_close_request(bounds, cx))
                });
                view
            },
        )
        .detach_and_log_err(cx);

        cx.activate(true);
    });
}
