use std::os::raw::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};

extern "C" {
    fn av_status_item_install(on_click: extern "C" fn());
    fn av_present_popup(ns_view: *mut c_void);
    fn av_login_item_status() -> i32;
    fn av_login_item_set(enabled: bool) -> i32;
    fn av_login_item_open_settings();
}

static CLICKED: AtomicBool = AtomicBool::new(false);

extern "C" fn on_click() {
    CLICKED.store(true, Ordering::SeqCst);
}

pub fn install_status_item() {
    unsafe { av_status_item_install(on_click) }
}

pub fn take_click() -> bool {
    CLICKED.swap(false, Ordering::SeqCst)
}

pub fn present_popup(window: &impl HasWindowHandle) {
    let Ok(handle) = window.window_handle() else {
        return;
    };
    if let RawWindowHandle::AppKit(h) = handle.as_raw() {
        unsafe { av_present_popup(h.ns_view.as_ptr()) }
    }
}

pub const LOGIN_ENABLED: i32 = 1;
pub const LOGIN_REQUIRES_APPROVAL: i32 = 2;

pub fn login_item_status() -> i32 {
    unsafe { av_login_item_status() }
}

pub fn set_login_item(enabled: bool) -> Result<(), i32> {
    match unsafe { av_login_item_set(enabled) } {
        0 => Ok(()),
        code => Err(code),
    }
}

pub fn open_login_settings() {
    unsafe { av_login_item_open_settings() }
}
