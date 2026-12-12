use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_void};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};

#[repr(C)]
struct AvProcess {
    pid: i32,
    object_id: u32,
    running_output: bool,
    bundle_id: [c_char; 256],
    group_pid: i32,
    group_name: [c_char; 256],
}

#[repr(C)]
struct AvOutput {
    uid: [c_char; 256],
    name: [c_char; 256],
    is_default: bool,
}

#[repr(C)]
struct AvSession {
    _private: [u8; 0],
}

extern "C" {
    fn av_list_processes(out: *mut AvProcess, capacity: i32) -> i32;
    fn av_start(pid: i32, gain: f32, output_uid: *const c_char, out: *mut *mut AvSession) -> i32;
    fn av_set_gain(session: *mut AvSession, gain: f32);
    fn av_stop(session: *mut AvSession);
    fn av_take_peaks(session: *mut AvSession, in_peak: *mut f32, out_peak: *mut f32);
    fn av_app_icon_png(pid: i32, out: *mut *mut u8, len: *mut i32) -> i32;
    fn av_free(p: *mut c_void);
    fn av_list_outputs(out: *mut AvOutput, cap: i32) -> i32;
    fn av_watch_outputs(on_change: extern "C" fn());
}

const CAPACITY: usize = 1024;

pub struct AudioProcess {
    pub pid: i32,
    pub playing: bool,
    pub group_pid: i32,
    pub group_name: String,
}

pub fn list_processes() -> Vec<AudioProcess> {
    let mut raw: Vec<AvProcess> = Vec::with_capacity(CAPACITY);
    let n = unsafe { av_list_processes(raw.as_mut_ptr(), CAPACITY as i32) };
    if n <= 0 {
        return Vec::new();
    }
    unsafe { raw.set_len(n as usize) };
    raw.iter()
        .map(|p| AudioProcess {
            pid: p.pid,
            playing: p.running_output,
            group_pid: p.group_pid,
            group_name: unsafe { CStr::from_ptr(p.group_name.as_ptr()) }
                .to_string_lossy()
                .into_owned(),
        })
        .collect()
}

pub struct Session {
    raw: *mut AvSession,
    pub uid: String,
}

unsafe impl Send for Session {}

impl Session {
    pub fn set_gain(&self, gain: f32) {
        unsafe { av_set_gain(self.raw, gain) };
    }

    pub fn take_peaks(&self) -> (f32, f32) {
        let (mut input, mut output) = (0.0, 0.0);
        unsafe { av_take_peaks(self.raw, &mut input, &mut output) };
        (input, output)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe { av_stop(self.raw) };
    }
}

pub fn start(pid: i32, gain: f32, route: Option<&str>, default_uid: &str) -> Result<Session, i32> {
    let route = route.and_then(|uid| CString::new(uid).ok());
    let uid_ptr = route.as_ref().map_or(ptr::null(), |uid| uid.as_ptr());
    let mut raw: *mut AvSession = ptr::null_mut();
    match unsafe { av_start(pid, gain, uid_ptr, &mut raw) } {
        0 => Ok(Session {
            raw,
            uid: route
                .map_or_else(|| default_uid.to_string(), |uid| uid.to_string_lossy().into_owned()),
        }),
        st => Err(st),
    }
}

pub fn app_icon_png(pid: i32) -> Option<Vec<u8>> {
    let mut buf: *mut u8 = ptr::null_mut();
    let mut len: i32 = 0;
    if unsafe { av_app_icon_png(pid, &mut buf, &mut len) } != 0 || buf.is_null() {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(buf, len as usize) }.to_vec();
    unsafe { av_free(buf.cast()) };
    Some(bytes)
}

#[derive(Clone)]
pub struct Output {
    pub uid: String,
    pub name: String,
    pub is_default: bool,
}

pub fn list_outputs() -> Vec<Output> {
    let mut raw: Vec<AvOutput> = Vec::with_capacity(CAPACITY);
    let n = unsafe { av_list_outputs(raw.as_mut_ptr(), CAPACITY as i32) };
    if n <= 0 {
        return Vec::new();
    }
    unsafe { raw.set_len(n as usize) };
    raw.iter()
        .map(|o| Output {
            uid: unsafe { CStr::from_ptr(o.uid.as_ptr()) }.to_string_lossy().into_owned(),
            name: unsafe { CStr::from_ptr(o.name.as_ptr()) }.to_string_lossy().into_owned(),
            is_default: o.is_default,
        })
        .collect()
}

static OUTPUTS_CHANGED: AtomicBool = AtomicBool::new(false);

extern "C" fn on_outputs_changed() {
    OUTPUTS_CHANGED.store(true, Ordering::SeqCst);
}

pub fn watch_outputs() {
    unsafe { av_watch_outputs(on_outputs_changed) }
}

pub fn take_outputs_changed() -> bool {
    OUTPUTS_CHANGED.swap(false, Ordering::SeqCst)
}
