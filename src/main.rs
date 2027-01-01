#![windows_subsystem = "windows"]

mod bluetooth;
mod dock;
mod i18n;
mod look;
mod protocol;
mod settings;
mod ui;

use std::env;

use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, LPARAM, WPARAM};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};
use windows::core::PCWSTR;

use crate::look::ThemeKind;
use crate::ui::{CONTROLLER_CLASS_NAME, WM_APP_QUIT, WM_APP_SHOW_FLYOUT, WM_APP_SHOW_SETTINGS};

fn find_running_controller() -> Option<windows::Win32::Foundation::HWND> {
    let cls: Vec<u16> = format!("{CONTROLLER_CLASS_NAME}\0").encode_utf16().collect();
    let hwnd = unsafe { FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()).ok()? };
    if hwnd.0.is_null() {
        None
    } else {
        Some(hwnd)
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();

    let mut uninstall = false;
    let mut quit = false;
    let mut open_settings = false;
    let mut initial_theme = ThemeKind::Dark;
    let mut initial_lang: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--uninstall" => uninstall = true,
            "--quit" => quit = true,
            "--settings" => open_settings = true,
            "--theme" => {
                if let Some(val) = args.get(i + 1) {
                    initial_theme = ThemeKind::parse(val);
                    i += 1;
                }
            }
            "--lang" => {
                if let Some(val) = args.get(i + 1) {
                    initial_lang = Some(val.clone());
                    i += 1;
                }
            }
            _ => {
                // Ignore unknown arguments per docs/addons.md
            }
        }
        i += 1;
    }

    if uninstall {
        if let Some(hwnd) = find_running_controller() {
            unsafe {
                let _ = PostMessageW(hwnd, WM_APP_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        settings::cleanup_on_uninstall();
        return;
    }

    if quit {
        if let Some(hwnd) = find_running_controller() {
            unsafe {
                let _ = PostMessageW(hwnd, WM_APP_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        return;
    }

    // Single-instance guard: second launch opens the existing flyout and exits
    let mutex_name: Vec<u16> = "Local\\SoundcoreBudsRustyFilesAddonMutex\0"
        .encode_utf16()
        .collect();
    let mutex = unsafe { CreateMutexW(None, false, PCWSTR(mutex_name.as_ptr())).ok() };
    let already_running = unsafe { GetLastError() == ERROR_ALREADY_EXISTS };
    if already_running {
        if let Some(hwnd) = find_running_controller() {
            let msg = if open_settings {
                WM_APP_SHOW_SETTINGS
            } else {
                WM_APP_SHOW_FLYOUT
            };
            unsafe {
                let _ = PostMessageW(hwnd, msg, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(m) = mutex {
            unsafe {
                let _ = CloseHandle(m);
            }
        }
        return;
    }

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    ui::run(initial_theme, initial_lang, open_settings);

    if let Some(m) = mutex {
        unsafe {
            let _ = CloseHandle(m);
        }
    }
}
