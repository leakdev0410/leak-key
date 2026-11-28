#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod foreground;
mod hook;
mod native_ui;
mod startup;
mod state;
mod tray;

use crate::foreground::{install_foreground_tracker, uninstall_foreground_tracker};
use crate::hook::{post_hook_command, spawn_hook_thread, WM_APP_QUIT};
use crate::state::AppState;
use crate::tray::run_tray_loop;
use config::Config;
use std::sync::Arc;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    // Enforce single instance per user session.
    let mutex_name: Vec<u16> = "Local\\leak-key-singleton\0".encode_utf16().collect();
    let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, mutex_name.as_ptr()) };
    if mutex != 0 && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            CloseHandle(mutex);
        }
        return;
    }

    let cfg = Config::load_or_create().unwrap_or_default();
    let state = Arc::new(AppState::new(cfg));

    let hook_thread = spawn_hook_thread(state.clone());
    let fg_hook = install_foreground_tracker(state.clone());
    let open_ui_on_start = std::env::args().any(|a| a == "--ui");

    run_tray_loop(state.clone(), open_ui_on_start);

    native_ui::close_window_if_open(&state);
    uninstall_foreground_tracker(fg_hook);
    post_hook_command(&state, WM_APP_QUIT, 0);
    let _ = hook_thread.join();

    if mutex != 0 {
        unsafe {
            CloseHandle(mutex);
        }
    }
}
