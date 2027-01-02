use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use libloading::Library;

use crate::renderer::{FRAME_HEIGHT, FRAME_WIDTH, FrameRenderer, RenderSettings};
use crate::sorter::StyledCard;

pub const DEFAULT_SENDER_NAME: &str = "Beacon Output";
pub const DEFAULT_SENDER_GROUP: &str = "Public";

const NDI_FOURCC_BGRA: u32 = u32::from_le_bytes(*b"BGRA");
const NDI_FRAME_FORMAT_PROGRESSIVE: c_int = 1;

#[repr(C)]
struct NdiSource {
    p_ndi_name: *const c_char,
    p_url_address: *const c_char,
}

#[repr(C)]
struct NdiFindCreate {
    show_local_sources: bool,
    p_groups: *const c_char,
    p_extra_ips: *const c_char,
}

#[repr(C)]
struct NdiSendCreate {
    p_ndi_name: *const c_char,
    p_groups: *const c_char,
    clock_video: bool,
    clock_audio: bool,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct NdiTally {
    on_program: bool,
    on_preview: bool,
}

#[repr(C)]
struct NdiVideoFrameV2 {
    xres: c_int,
    yres: c_int,
    fourcc: u32,
    frame_rate_n: c_int,
    frame_rate_d: c_int,
    picture_aspect_ratio: f32,
    frame_format_type: c_int,
    timecode: i64,
    p_data: *mut u8,
    line_stride_in_bytes: c_int,
    p_metadata: *const c_char,
    timestamp: i64,
}

type FnFindCreateV2 = unsafe extern "C" fn(*const NdiFindCreate) -> *mut c_void;
type FnFindWaitForSources = unsafe extern "C" fn(*mut c_void, u32) -> bool;
type FnFindGetCurrentSources = unsafe extern "C" fn(*mut c_void, *mut u32) -> *const NdiSource;
type FnFindDestroy = unsafe extern "C" fn(*mut c_void);

type FnSendCreate = unsafe extern "C" fn(*const NdiSendCreate) -> *mut c_void;
type FnSendCreateV2 = unsafe extern "C" fn(*const NdiSendCreate, *const c_char) -> *mut c_void;
type FnSendSendVideoV2 = unsafe extern "C" fn(*mut c_void, *const NdiVideoFrameV2);
type FnSendGetTally = unsafe extern "C" fn(*mut c_void, *mut NdiTally, u32) -> bool;
type FnSendGetSourceName = unsafe extern "C" fn(*mut c_void) -> *const NdiSource;
type FnSendDestroy = unsafe extern "C" fn(*mut c_void);

type FnInitialize = unsafe extern "C" fn() -> bool;
type FnDestroy = unsafe extern "C" fn();
type FnVersion = unsafe extern "C" fn() -> *const c_char;

#[derive(Clone, Copy)]
enum SendCreateFn {
    V2(FnSendCreateV2),
    V1(FnSendCreate),
}

impl SendCreateFn {
    unsafe fn create(self, cfg: *const NdiSendCreate) -> *mut c_void {
        match self {
            Self::V2(f) => unsafe { f(cfg, std::ptr::null()) },
            Self::V1(f) => unsafe { f(cfg) },
        }
    }
}

/// Runtime-loaded NDI v2 API binding via `libloading`.
pub struct NdiApi {
    _lib: Library,
    loaded_path: String,
    find_create_v2: FnFindCreateV2,
    find_wait_for_sources: Option<FnFindWaitForSources>,
    find_get_current_sources: Option<FnFindGetCurrentSources>,
    find_destroy: Option<FnFindDestroy>,
    send_create: SendCreateFn,
    send_send_video_v2: FnSendSendVideoV2,
    send_get_tally: FnSendGetTally,
    send_get_source_name: Option<FnSendGetSourceName>,
    send_destroy: FnSendDestroy,
    initialize: Option<FnInitialize>,
    destroy: Option<FnDestroy>,
    version: Option<FnVersion>,
}

// SAFETY: NDI library entry points are thread-safe to resolve/hold across threads; the send
// instance pointer itself stays owned by the dedicated sender thread.
unsafe impl Send for NdiApi {}
unsafe impl Sync for NdiApi {}

#[derive(Debug, Clone)]
pub enum NdiStatus {
    Active {
        library_path: String,
        sender_name: String,
        advertised_name: String,
        group: String,
        version: Option<String>,
    },
    NoNdi {
        tried_paths: Vec<String>,
        reason: String,
    },
}

impl NdiStatus {
    pub fn summary(&self) -> String {
        match self {
            Self::Active {
                library_path,
                sender_name,
                advertised_name,
                group,
                version,
            } => {
                let mut msg = format!("NDI active ({sender_name} [{group}]) via {library_path}");
                if let Some(ver) = version {
                    msg.push_str(&format!(" ({ver})"));
                }
                if advertised_name != sender_name {
                    msg.push_str(&format!(" [advertised as {advertised_name}]"));
                }
                msg
            }
            Self::NoNdi {
                tried_paths,
                reason,
            } => format!(
                "No NDI ({reason}). Probed paths: {}",
                tried_paths.join(", ")
            ),
        }
    }
}

/// Candidate library paths for the current OS, executable-adjacent first.
pub fn candidate_library_paths() -> Vec<String> {
    let mut paths = Vec::new();
    if let Ok(explicit) = std::env::var("NDI_LIB_PATH")
        && !explicit.trim().is_empty()
    {
        paths.push(explicit);
    }

    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from));

    #[cfg(target_os = "macos")]
    {
        if let Some(dir) = &exe_dir {
            paths.push(dir.join("libNDI.dylib").display().to_string());
            paths.push(dir.join("Processing.NDI.Lib.x64.dylib").display().to_string());
            paths.push(dir.join("libndi.dylib").display().to_string());
            paths.push(dir.join("libndi_advanced.dylib").display().to_string());
            if let Some(frameworks) = dir.parent().map(|p| p.join("Frameworks")) {
                paths.push(frameworks.join("libNDI.dylib").display().to_string());
                paths.push(frameworks.join("libndi.dylib").display().to_string());
                paths.push(
                    frameworks
                        .join("libndi_advanced.dylib")
                        .display()
                        .to_string(),
                );
            }
        }
        paths.push("libNDI.dylib".into());
        paths.push("Processing.NDI.Lib.x64.dylib".into());
        paths.push("libndi.dylib".into());
        for var in ["NDI_RUNTIME_DIR_V6", "NDI_RUNTIME_DIR_V5", "NDI_RUNTIME_DIR_V4"] {
            if let Ok(dir) = std::env::var(var)
                && !dir.trim().is_empty()
            {
                paths.push(
                    PathBuf::from(dir)
                        .join("libndi.dylib")
                        .display()
                        .to_string(),
                );
            }
        }
        paths.push("/Library/NDI SDK for Apple/lib/macOS/libndi.dylib".into());
        paths.push("/Library/NDI SDK for Apple/lib/macOS/libndi_advanced.dylib".into());
        paths.push("/usr/local/lib/libndi.dylib".into());
        paths.push("/opt/homebrew/lib/libndi.dylib".into());
        // Installed NDI Tools bundles on macOS (standard libndi.dylib first, then advanced).
        paths.push("/Applications/NDI Scan Converter.app/Contents/Frameworks/libndi.dylib".into());
        paths.push(
            "/Library/CoreMediaIO/Plug-Ins/DAL/NDIVideoOut.plugin/Contents/Frameworks/libndi.dylib"
                .into(),
        );
        paths.push(
            "/Applications/NDI Video Monitor.app/Contents/Frameworks/libndi_advanced.dylib".into(),
        );
        paths.push(
            "/Applications/NDI Virtual Input.app/Contents/Frameworks/libndi_advanced.dylib".into(),
        );
        paths.push(
            "/Applications/NDI Test Patterns.app/Contents/Frameworks/libndi_advanced.dylib".into(),
        );
        paths.push(
            "/Applications/NDI Discovery.app/Contents/Frameworks/libndi_advanced.dylib".into(),
        );
        paths.push(
            "/Library/Audio/Plug-Ins/HAL/NDIAudio.driver/Contents/Frameworks/libndi_advanced.dylib"
                .into(),
        );
    }

    #[cfg(target_os = "windows")]
    {
        if let Some(dir) = &exe_dir {
            paths.push(dir.join("Processing.NDI.Lib.x64.dll").display().to_string());
        }
        paths.push("Processing.NDI.Lib.x64.dll".into());
        for var in ["NDI_RUNTIME_DIR_V6", "NDI_RUNTIME_DIR_V5", "NDI_RUNTIME_DIR_V4"] {
            if let Ok(dir) = std::env::var(var)
                && !dir.trim().is_empty()
            {
                paths.push(
                    PathBuf::from(dir)
                        .join("Processing.NDI.Lib.x64.dll")
                        .display()
                        .to_string(),
                );
            }
        }
        paths.push(r"C:\Program Files\NDI\NDI 6 Runtime\v6\Processing.NDI.Lib.x64.dll".into());
        paths.push(r"C:\Program Files\NDI\NDI 5 Runtime\v5\Processing.NDI.Lib.x64.dll".into());
        paths.push(r"C:\Program Files\NDI\NDI 6 Tools\Studio Monitor\Processing.NDI.Lib.x64.dll".into());
        paths.push(r"C:\Program Files\NDI\NDI 6 Tools\Screen Capture\Processing.NDI.Lib.x64.dll".into());
        paths.push(r"C:\Program Files\NDI\NDI 5 Tools\Studio Monitor\Processing.NDI.Lib.x64.dll".into());
        paths.push(r"C:\Program Files\NDI\NDI 5 Tools\Screen Capture\Processing.NDI.Lib.x64.dll".into());
    }

    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        if let Some(dir) = &exe_dir {
            paths.push(dir.join("libndi.so").display().to_string());
        }
        paths.push("libndi.so".into());
        paths.push("libndi.so.6".into());
        paths.push("libndi.so.5".into());
        paths.push("/usr/local/lib/libndi.so".into());
        paths.push("/usr/lib/libndi.so".into());
    }

    paths
}

impl NdiApi {
    /// Probe known dynamic library locations and bind the core NDI functions.
    pub fn probe() -> Result<Self, (Vec<String>, String)> {
        let candidates = candidate_library_paths();
        Self::probe_paths(&candidates)
    }

    /// Probe an explicit list of library paths and bind the core NDI functions.
    pub fn probe_paths(candidates: &[String]) -> Result<Self, (Vec<String>, String)> {
        let mut last_err = String::from("no candidates probed");

        for path in candidates {
            let lib = unsafe { Library::new(path) };
            let Ok(lib) = lib else {
                if let Err(e) = lib {
                    last_err = e.to_string();
                }
                continue;
            };

            unsafe {
                let Ok(find_create_v2) = lib.get::<FnFindCreateV2>(b"NDIlib_find_create_v2\0")
                else {
                    last_err = format!("{path}: missing NDIlib_find_create_v2");
                    continue;
                };
                // Standard libndi.dylib / Processing.NDI.Lib.x64.dll exports NDIlib_send_create;
                // libndi_advanced.dylib also exports NDIlib_send_create_v2.
                let send_create = if let Ok(f) =
                    lib.get::<FnSendCreateV2>(b"NDIlib_send_create_v2\0")
                {
                    SendCreateFn::V2(*f)
                } else if let Ok(f) = lib.get::<FnSendCreate>(b"NDIlib_send_create\0") {
                    SendCreateFn::V1(*f)
                } else {
                    last_err =
                        format!("{path}: missing NDIlib_send_create_v2 and NDIlib_send_create");
                    continue;
                };
                let Ok(send_send_video_v2) =
                    lib.get::<FnSendSendVideoV2>(b"NDIlib_send_send_video_v2\0")
                else {
                    last_err = format!("{path}: missing NDIlib_send_send_video_v2");
                    continue;
                };
                let Ok(send_get_tally) = lib.get::<FnSendGetTally>(b"NDIlib_send_get_tally\0")
                else {
                    last_err = format!("{path}: missing NDIlib_send_get_tally");
                    continue;
                };
                let Ok(send_destroy) = lib.get::<FnSendDestroy>(b"NDIlib_send_destroy\0") else {
                    last_err = format!("{path}: missing NDIlib_send_destroy");
                    continue;
                };

                let find_wait_for_sources = lib
                    .get::<FnFindWaitForSources>(b"NDIlib_find_wait_for_sources\0")
                    .ok()
                    .map(|f| *f);
                let find_get_current_sources = lib
                    .get::<FnFindGetCurrentSources>(b"NDIlib_find_get_current_sources\0")
                    .ok()
                    .map(|f| *f);
                let find_destroy = lib
                    .get::<FnFindDestroy>(b"NDIlib_find_destroy\0")
                    .ok()
                    .map(|f| *f);
                let send_get_source_name = lib
                    .get::<FnSendGetSourceName>(b"NDIlib_send_get_source_name\0")
                    .ok()
                    .map(|f| *f);
                let initialize = lib.get::<FnInitialize>(b"NDIlib_initialize\0").ok().map(|f| *f);
                let destroy = lib.get::<FnDestroy>(b"NDIlib_destroy\0").ok().map(|f| *f);
                let version = lib.get::<FnVersion>(b"NDIlib_version\0").ok().map(|f| *f);

                let api = Self {
                    find_create_v2: *find_create_v2,
                    find_wait_for_sources,
                    find_get_current_sources,
                    find_destroy,
                    send_create,
                    send_send_video_v2: *send_send_video_v2,
                    send_get_tally: *send_get_tally,
                    send_get_source_name,
                    send_destroy: *send_destroy,
                    initialize,
                    destroy,
                    version,
                    _lib: lib,
                    loaded_path: path.clone(),
                };
                return Ok(api);
            }
        }

        Err((candidates.to_vec(), last_err))
    }

    pub fn loaded_path(&self) -> &str {
        &self.loaded_path
    }

    pub fn version(&self) -> Option<String> {
        let ver_fn = self.version?;
        unsafe {
            let ptr = ver_fn();
            if ptr.is_null() {
                None
            } else {
                Some(CStr::from_ptr(ptr).to_string_lossy().into_owned())
            }
        }
    }

    /// Reference `find_create_v2` so callers can create an NDI source finder.
    pub fn create_finder(&self, show_local_sources: bool) -> *mut c_void {
        let cfg = NdiFindCreate {
            show_local_sources,
            p_groups: std::ptr::null(),
            p_extra_ips: std::ptr::null(),
        };
        unsafe { (self.find_create_v2)(&cfg) }
    }

    /// Discover visible NDI sources (optionally scoped to `groups`) within `timeout`.
    pub fn discover_sources(&self, groups: Option<&str>, timeout: Duration) -> Vec<(String, String)> {
        let (Some(wait_fn), Some(get_fn), Some(destroy_find_fn)) = (
            self.find_wait_for_sources,
            self.find_get_current_sources,
            self.find_destroy,
        ) else {
            return Vec::new();
        };

        if let Some(init_fn) = self.initialize
            && !unsafe { init_fn() }
        {
            return Vec::new();
        }

        let groups_c = groups.and_then(|g| CString::new(g).ok());
        let cfg = NdiFindCreate {
            show_local_sources: true,
            p_groups: groups_c
                .as_ref()
                .map_or(std::ptr::null(), |s| s.as_ptr()),
            p_extra_ips: std::ptr::null(),
        };

        let finder = unsafe { (self.find_create_v2)(&cfg) };
        let mut results = Vec::new();

        if !finder.is_null() {
            let deadline = Instant::now() + timeout;
            loop {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    break;
                }
                let slice_ms = remaining.as_millis().min(250) as u32;
                unsafe {
                    wait_fn(finder, slice_ms);
                    let mut count: u32 = 0;
                    let ptr = get_fn(finder, &mut count);
                    if !ptr.is_null() && count > 0 {
                        results.clear();
                        let slice = std::slice::from_raw_parts(ptr, count as usize);
                        for src in slice {
                            let name = if src.p_ndi_name.is_null() {
                                String::new()
                            } else {
                                CStr::from_ptr(src.p_ndi_name)
                                    .to_string_lossy()
                                    .into_owned()
                            };
                            let url = if src.p_url_address.is_null() {
                                String::new()
                            } else {
                                CStr::from_ptr(src.p_url_address)
                                    .to_string_lossy()
                                    .into_owned()
                            };
                            results.push((name, url));
                        }
                    }
                }
            }
            unsafe {
                destroy_find_fn(finder);
            }
        }

        if let Some(destroy_fn) = self.destroy {
            unsafe {
                destroy_fn();
            }
        }

        results
    }
}

struct SharedState {
    card: Option<StyledCard>,
    render_settings: RenderSettings,
    dirty: bool,
    stop: bool,
}

/// Asynchronous NDI sender handle that redraws only on card/settings changes and sends a 1 Hz
/// keep-alive frame with synthesized timecodes while tracking tally state.
pub struct NdiSender {
    shared: Arc<(Mutex<SharedState>, Condvar)>,
    tally_live: Arc<AtomicBool>,
    status: NdiStatus,
    worker: Option<JoinHandle<()>>,
}

impl NdiSender {
    pub fn start(initial_settings: RenderSettings) -> Self {
        Self::start_with_name(DEFAULT_SENDER_NAME, DEFAULT_SENDER_GROUP, initial_settings)
    }

    pub fn start_with_name(
        sender_name: impl Into<String>,
        group: impl Into<String>,
        initial_settings: RenderSettings,
    ) -> Self {
        let sender_name = {
            let s = sender_name.into();
            if s.trim().is_empty() {
                DEFAULT_SENDER_NAME.to_string()
            } else {
                s.trim().to_string()
            }
        };
        let group = {
            let g = group.into();
            if g.trim().is_empty() {
                DEFAULT_SENDER_GROUP.to_string()
            } else {
                g.trim().to_string()
            }
        };
        let shared = Arc::new((
            Mutex::new(SharedState {
                card: None,
                render_settings: initial_settings,
                dirty: true,
                stop: false,
            }),
            Condvar::new(),
        ));
        let tally_live = Arc::new(AtomicBool::new(false));

        match NdiApi::probe() {
            Ok(api) => {
                let library_path = api.loaded_path().to_string();
                let version = api.version();
                let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<String, String>>(1);

                let shared_bg = Arc::clone(&shared);
                let tally_bg = Arc::clone(&tally_live);
                let name_bg = sender_name.clone();
                let group_bg = group.clone();
                let handle = match thread::Builder::new()
                    .name("ndi-sender".into())
                    .spawn(move || {
                        run_sender_loop(api, name_bg, group_bg, shared_bg, tally_bg, ready_tx)
                    })
                {
                    Ok(h) => h,
                    Err(e) => {
                        let status = NdiStatus::NoNdi {
                            tried_paths: vec![library_path],
                            reason: format!("failed to spawn sender thread: {e}"),
                        };
                        eprintln!("[ndi] {}", status.summary());
                        return Self {
                            shared,
                            tally_live,
                            status,
                            worker: None,
                        };
                    }
                };

                match ready_rx.recv() {
                    Ok(Ok(advertised_name)) => {
                        let status = NdiStatus::Active {
                            library_path,
                            sender_name,
                            advertised_name,
                            group,
                            version,
                        };
                        eprintln!("[ndi] {}", status.summary());
                        Self {
                            shared,
                            tally_live,
                            status,
                            worker: Some(handle),
                        }
                    }
                    Ok(Err(reason)) => {
                        let _ = handle.join();
                        let status = NdiStatus::NoNdi {
                            tried_paths: vec![library_path],
                            reason,
                        };
                        eprintln!("[ndi] {}", status.summary());
                        Self {
                            shared,
                            tally_live,
                            status,
                            worker: None,
                        }
                    }
                    Err(_) => {
                        let _ = handle.join();
                        let status = NdiStatus::NoNdi {
                            tried_paths: vec![library_path],
                            reason: "sender thread exited before initializing".into(),
                        };
                        eprintln!("[ndi] {}", status.summary());
                        Self {
                            shared,
                            tally_live,
                            status,
                            worker: None,
                        }
                    }
                }
            }
            Err((tried_paths, reason)) => {
                let status = NdiStatus::NoNdi {
                    tried_paths,
                    reason,
                };
                eprintln!("[ndi] {}", status.summary());
                Self {
                    shared,
                    tally_live,
                    status,
                    worker: None,
                }
            }
        }
    }

    pub fn status(&self) -> &NdiStatus {
        &self.status
    }

    /// True when the NDI receiver reports this source is live on program tally.
    pub fn tally(&self) -> bool {
        self.tally_live.load(Ordering::Relaxed)
    }

    /// Push a new active card or render settings; wakes the sender thread immediately.
    pub fn update(&self, card: Option<StyledCard>, render_settings: RenderSettings) {
        let (lock, cv) = &*self.shared;
        if let Ok(mut state) = lock.lock()
            && (state.card != card || state.render_settings != render_settings)
        {
            state.card = card;
            state.render_settings = render_settings;
            state.dirty = true;
            cv.notify_one();
        }
    }
}

impl Drop for NdiSender {
    fn drop(&mut self) {
        let (lock, cv) = &*self.shared;
        if let Ok(mut state) = lock.lock() {
            state.stop = true;
            cv.notify_one();
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

fn run_sender_loop(
    api: NdiApi,
    sender_name: String,
    sender_group: String,
    shared: Arc<(Mutex<SharedState>, Condvar)>,
    tally_live: Arc<AtomicBool>,
    ready_tx: mpsc::SyncSender<Result<String, String>>,
) {
    if let Some(init_fn) = api.initialize
        && !unsafe { init_fn() }
    {
        let _ = ready_tx.send(Err("NDIlib_initialize returned false".into()));
        return;
    }

    let name_c = CString::new(sender_name.as_str()).unwrap_or_else(|_| CString::new(DEFAULT_SENDER_NAME).unwrap());
    let group_c = CString::new(sender_group.as_str()).unwrap_or_else(|_| CString::new(DEFAULT_SENDER_GROUP).unwrap());

    let send_cfg = NdiSendCreate {
        p_ndi_name: name_c.as_ptr(),
        p_groups: group_c.as_ptr(),
        clock_video: false,
        clock_audio: false,
    };

    let sender = unsafe { api.send_create.create(&send_cfg) };
    if sender.is_null() {
        if let Some(destroy_fn) = api.destroy {
            unsafe {
                destroy_fn();
            }
        }
        let _ = ready_tx.send(Err("NDIlib_send_create returned null".into()));
        return;
    }

    let advertised_name = api
        .send_get_source_name
        .and_then(|get_name| unsafe {
            let src = get_name(sender);
            if src.is_null() || (*src).p_ndi_name.is_null() {
                None
            } else {
                Some(
                    CStr::from_ptr((*src).p_ndi_name)
                        .to_string_lossy()
                        .into_owned(),
                )
            }
        })
        .unwrap_or_else(|| sender_name.clone());

    let _ = ready_tx.send(Ok(advertised_name));

    let mut renderer = FrameRenderer::new();
    let mut frame_buf: Vec<u8> = vec![0; FRAME_WIDTH * FRAME_HEIGHT * 4];
    let start_time = Instant::now();
    let keepalive = Duration::from_secs(1);

    loop {
        let (card_snapshot, settings_snapshot, needs_redraw, should_stop) = {
            let (lock, cv) = &*shared;
            let mut state = match lock.lock() {
                Ok(g) => g,
                Err(_) => break,
            };
            if !state.dirty && !state.stop {
                let (g, _) = cv.wait_timeout(state, keepalive).unwrap_or_else(|e| e.into_inner());
                state = g;
            }
            let stop = state.stop;
            let dirty = state.dirty;
            state.dirty = false;
            (state.card.clone(), state.render_settings.clone(), dirty, stop)
        };

        if should_stop {
            break;
        }

        if needs_redraw {
            renderer.render_styled_card(card_snapshot.as_ref(), &settings_snapshot, &mut frame_buf);
        }

        // Synthesized 100ns timecode since sender creation.
        let timecode = (start_time.elapsed().as_nanos() / 100) as i64;
        let video_frame = NdiVideoFrameV2 {
            xres: FRAME_WIDTH as c_int,
            yres: FRAME_HEIGHT as c_int,
            fourcc: NDI_FOURCC_BGRA,
            frame_rate_n: 30000,
            frame_rate_d: 1001,
            picture_aspect_ratio: 16.0 / 9.0,
            frame_format_type: NDI_FRAME_FORMAT_PROGRESSIVE,
            timecode,
            // `frame_buf` remains owned and untouched for the entire synchronous send_video_v2 call.
            p_data: frame_buf.as_mut_ptr(),
            line_stride_in_bytes: (FRAME_WIDTH * 4) as c_int,
            p_metadata: std::ptr::null(),
            timestamp: 0,
        };

        unsafe {
            (api.send_send_video_v2)(sender, &video_frame);
            let mut tally = NdiTally::default();
            // NDIlib_send_get_tally writes the current tally into `tally` even when returning false
            // (false only means the tally did not change since the previous call).
            let _ = (api.send_get_tally)(sender, &mut tally, 0);
            tally_live.store(tally.on_program, Ordering::Relaxed);
        }
    }

    unsafe {
        (api.send_destroy)(sender);
        if let Some(destroy_fn) = api.destroy {
            destroy_fn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_missing_paths_returns_err() {
        let missing = vec!["/nonexistent/path/libndi.dylib".to_string()];
        let err = NdiApi::probe_paths(&missing).err().expect("must fail for missing path");
        assert_eq!(err.0, missing);
        assert!(!err.1.is_empty());
    }

    #[test]
    fn probe_and_sender_gracefully_handle_missing_sdk() {
        let sender = NdiSender::start(RenderSettings::default());
        // On a machine without the NDI SDK, this must fall back cleanly to NoNdi and never panic.
        match sender.status() {
            NdiStatus::NoNdi { tried_paths, .. } => {
                assert!(!tried_paths.is_empty());
                assert!(!sender.tally());
            }
            NdiStatus::Active {
                sender_name, group, ..
            } => {
                assert_eq!(sender_name, DEFAULT_SENDER_NAME);
                assert_eq!(group, DEFAULT_SENDER_GROUP);
            }
        }
        sender.update(
            Some(StyledCard::plain(crate::sorter::Card {
                label: Some("Verse 1".into()),
                lines: vec!["Test card".into()],
            })),
            RenderSettings::default(),
        );
        if matches!(sender.status(), NdiStatus::Active { .. }) {
            thread::sleep(Duration::from_millis(150));
        }
    }

    #[test]
    fn default_sender_group_is_public() {
        assert_eq!(DEFAULT_SENDER_GROUP, "Public");
    }

    #[test]
    fn fourcc_bgra_matches_little_endian_bytes() {
        assert_eq!(NDI_FOURCC_BGRA.to_le_bytes(), *b"BGRA");
    }
}
