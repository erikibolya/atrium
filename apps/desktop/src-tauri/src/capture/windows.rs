//! Windows native capture backend (GDI) and global hotkey registrar.
//!
//! Screen/region capture uses `BitBlt` from the desktop DC into a compatible bitmap and copies
//! the pixels with `GetDIBits`; window capture uses `PrintWindow` with a `BitBlt` fallback.
//! Bitmaps are converted from BGRA to RGBA and encoded as bounded PNGs (`capture::image`).
//! Global hotkeys use `RegisterHotKey`/`UnregisterHotKey` on a dedicated message-pump thread
//! (conflict-safe; `hotkey_conflict` on `ERROR_HOTKEY_ALREADY_REGISTERED`). Video remains fail
//! closed in `UnavailableVideoBackend`. All errors are static, bounded and value-free.

use std::collections::{HashMap, VecDeque};
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    GetLastError, ERROR_HOTKEY_ALREADY_REGISTERED, ERROR_HOTKEY_NOT_REGISTERED, HWND, LPARAM, RECT,
};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
    EnumDisplayMonitors, GetDC, GetDIBits, GetMonitorInfoW, GetWindowDC, ReleaseDC, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
    HMONITOR, MONITORENUMPROC, MONITORINFO, MONITORINFOEXW, SRCCOPY,
};
use windows_sys::Win32::Storage::Xps::PrintWindow;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForMonitor, GetDpiForSystem, GetDpiForWindow, MDT_EFFECTIVE_DPI,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, MOD_WIN, VIRTUAL_KEY, VK_DELETE, VK_END, VK_ESCAPE, VK_F1, VK_HOME, VK_INSERT,
    VK_NEXT, VK_PRIOR, VK_SNAPSHOT, VK_SPACE, VK_TAB,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetMessageW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, IsIconic,
    IsWindow, IsWindowVisible, PeekMessageW, PostThreadMessageW, MONITORINFOF_PRIMARY, MSG,
    PM_NOREMOVE, PW_RENDERFULLCONTENT, WM_APP, WM_HOTKEY,
};

use super::error::{CaptureCommandError, CaptureResult};
use super::geometry::{self, RectF};
use super::hotkey::{validate_hotkey, HotkeyRegistrar};
use super::image;
use super::media::{
    validate_snapshot_request, validate_source_info, validate_thumbnail_request,
    video_capabilities_unavailable, CaptureBackend, CaptureCapabilities, CaptureSourceInfo,
    CapturedImage, CapturedThumbnail, SnapshotRequest, ThumbnailRequest,
};
use super::plan::{build_plan, PixelRect};

/// Maximum number of enumerated sources returned to the WebView.
pub const MAX_CAPTURE_SOURCES: usize = 512;
const MAX_WINDOW_TITLE_CHARS: usize = 200;
const HOTKEY_HELLO_TIMEOUT: Duration = Duration::from_secs(2);
const HOTKEY_COMMAND_TIMEOUT: Duration = Duration::from_secs(5);

/// Raw native bitmap returned by a capture driver (top-down tightly packed BGRA).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawBitmap {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// Injectable native capture driver (real GDI in production, deterministic fakes in tests).
pub trait WindowsCaptureDriver: Send + Sync {
    fn backend_name(&self) -> &str;
    fn list_sources(&self) -> CaptureResult<Vec<CaptureSourceInfo>>;
    fn capture_rect(&self, rect: PixelRect) -> CaptureResult<RawBitmap>;
    fn capture_window(
        &self,
        source: &CaptureSourceInfo,
        full_rect: PixelRect,
    ) -> CaptureResult<RawBitmap>;
}

fn capture_failed(message: &'static str) -> CaptureCommandError {
    CaptureCommandError::new("capture_failed", message)
}

fn clamp_scale(dpi: u32) -> f64 {
    if dpi == 0 {
        return 1.0;
    }
    let scale = f64::from(dpi) / 96.0;
    if scale.is_finite() && scale > 0.0 && scale <= 8.0 {
        scale
    } else {
        1.0
    }
}

fn system_scale() -> f64 {
    clamp_scale(unsafe { GetDpiForSystem() })
}

fn monitor_scale(monitor: HMONITOR) -> f64 {
    let mut dpi_x = 0u32;
    let mut dpi_y = 0u32;
    let result = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
    if result == 0 && dpi_x > 0 {
        clamp_scale(dpi_x)
    } else {
        system_scale()
    }
}

fn window_scale(hwnd: HWND) -> f64 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi > 0 {
        clamp_scale(dpi)
    } else {
        system_scale()
    }
}

struct MonitorCollector {
    sources: Vec<CaptureSourceInfo>,
}

unsafe extern "system" fn enum_monitor_proc(
    monitor: HMONITOR,
    _hdc: HDC,
    _clip: *mut RECT,
    lparam: LPARAM,
) -> windows_sys::core::BOOL {
    if lparam == 0 {
        return 1;
    }
    let collector = unsafe { &mut *(lparam as *mut MonitorCollector) };
    if collector.sources.len() >= MAX_CAPTURE_SOURCES {
        return 0;
    }
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if unsafe { GetMonitorInfoW(monitor, &mut info.monitorInfo as *mut MONITORINFO) } == 0 {
        return 1;
    }
    let rect = info.monitorInfo.rcMonitor;
    let width = rect.right.saturating_sub(rect.left);
    let height = rect.bottom.saturating_sub(rect.top);
    if width <= 0 || height <= 0 {
        return 1;
    }
    let scale = monitor_scale(monitor);
    let bounds = RectF::new(
        f64::from(rect.left) / scale,
        f64::from(rect.top) / scale,
        f64::from(width) / scale,
        f64::from(height) / scale,
    );
    if geometry::validate_rect(bounds, "Monitor bounds").is_err() {
        return 1;
    }
    let index = collector.sources.len();
    collector.sources.push(CaptureSourceInfo {
        id: format!("screen:{index}"),
        kind: "screen".to_string(),
        title: format!("Display {}", index + 1),
        bounds,
        scale_factor: scale,
        primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        preview_data_url: None,
    });
    1
}

fn sanitize_window_title(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bounded: String = trimmed.chars().take(MAX_WINDOW_TITLE_CHARS).collect();
    Some(bounded)
}

fn window_title(hwnd: HWND) -> Option<String> {
    let length = unsafe { GetWindowTextLengthW(hwnd) };
    if length <= 0 {
        return None;
    }
    let capacity = usize::try_from(length).ok()?.min(512) + 1;
    let mut buffer = vec![0u16; capacity];
    let copied = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), capacity as i32) };
    if copied <= 0 {
        return None;
    }
    let count = usize::try_from(copied).ok()?.min(buffer.len());
    sanitize_window_title(&String::from_utf16_lossy(&buffer[..count]))
}

struct WindowCollector {
    sources: Vec<CaptureSourceInfo>,
}

unsafe extern "system" fn enum_window_proc(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
    if lparam == 0 {
        return 1;
    }
    let collector = unsafe { &mut *(lparam as *mut WindowCollector) };
    if collector.sources.len() >= MAX_CAPTURE_SOURCES {
        return 0;
    }
    if unsafe { IsWindowVisible(hwnd) } == 0 || unsafe { IsIconic(hwnd) } != 0 {
        return 1;
    }
    let Some(title) = window_title(hwnd) else {
        return 1;
    };
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return 1;
    }
    let width = rect.right.saturating_sub(rect.left);
    let height = rect.bottom.saturating_sub(rect.top);
    if width <= 0 || height <= 0 {
        return 1;
    }
    let scale = window_scale(hwnd);
    let bounds = RectF::new(
        f64::from(rect.left) / scale,
        f64::from(rect.top) / scale,
        f64::from(width) / scale,
        f64::from(height) / scale,
    );
    if geometry::validate_rect(bounds, "Window bounds").is_err() {
        return 1;
    }
    let handle = hwnd as usize;
    collector.sources.push(CaptureSourceInfo {
        id: format!("window:{handle:x}"),
        kind: "window".to_string(),
        title,
        bounds,
        scale_factor: scale,
        primary: false,
        preview_data_url: None,
    });
    1
}

fn list_system_sources() -> CaptureResult<Vec<CaptureSourceInfo>> {
    let mut monitors = MonitorCollector {
        sources: Vec::new(),
    };
    let monitor_param = (&mut monitors as *mut MonitorCollector) as LPARAM;
    let monitor_callback: MONITORENUMPROC = Some(enum_monitor_proc);
    let ok = unsafe { EnumDisplayMonitors(null_mut(), null(), monitor_callback, monitor_param) };
    if ok == 0 || monitors.sources.is_empty() {
        return Err(CaptureCommandError::new(
            "capture_backend_unavailable",
            "Screen capture is unavailable in this session.",
        ));
    }
    let mut windows = WindowCollector {
        sources: Vec::new(),
    };
    let window_param = (&mut windows as *mut WindowCollector) as LPARAM;
    let _ = unsafe { EnumWindows(Some(enum_window_proc), window_param) };
    let mut sources = monitors.sources;
    sources.extend(windows.sources);
    Ok(sources)
}

struct ScreenDc(HDC);

impl ScreenDc {
    fn new() -> CaptureResult<Self> {
        let dc = unsafe { GetDC(null_mut()) };
        if dc.is_null() {
            return Err(capture_failed("Screen capture failed."));
        }
        Ok(Self(dc))
    }
}

impl Drop for ScreenDc {
    fn drop(&mut self) {
        unsafe {
            ReleaseDC(null_mut(), self.0);
        }
    }
}

struct WindowDc {
    hwnd: HWND,
    dc: HDC,
}

impl WindowDc {
    fn new(hwnd: HWND) -> CaptureResult<Self> {
        let dc = unsafe { GetWindowDC(hwnd) };
        if dc.is_null() {
            return Err(capture_failed("Window capture failed."));
        }
        Ok(Self { hwnd, dc })
    }
}

impl Drop for WindowDc {
    fn drop(&mut self) {
        unsafe {
            ReleaseDC(self.hwnd, self.dc);
        }
    }
}

struct MemoryDc(HDC);

impl MemoryDc {
    fn new(source: HDC) -> CaptureResult<Self> {
        let dc = unsafe { CreateCompatibleDC(source) };
        if dc.is_null() {
            return Err(capture_failed("Screen capture failed."));
        }
        Ok(Self(dc))
    }
}

impl Drop for MemoryDc {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.0);
        }
    }
}

struct Bitmap(HBITMAP);

impl Bitmap {
    fn new(source: HDC, width: u32, height: u32) -> CaptureResult<Self> {
        let bitmap = unsafe { CreateCompatibleBitmap(source, width as i32, height as i32) };
        if bitmap.is_null() {
            return Err(capture_failed("Screen capture failed."));
        }
        Ok(Self(bitmap))
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.0);
        }
    }
}

struct SelectedObject {
    dc: HDC,
    previous: HGDIOBJ,
}

impl SelectedObject {
    fn select(dc: HDC, object: HBITMAP) -> CaptureResult<Self> {
        let previous = unsafe { SelectObject(dc, object) };
        if previous.is_null() {
            return Err(capture_failed("Screen capture failed."));
        }
        Ok(Self { dc, previous })
    }
}

impl Drop for SelectedObject {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
        }
    }
}

fn dib_bits(source_dc: HDC, bitmap: HBITMAP, width: u32, height: u32) -> CaptureResult<Vec<u8>> {
    image::validate_dimensions(width, height)?;
    let byte_len = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4))
        .and_then(|bytes| usize::try_from(bytes).ok())
        .ok_or_else(|| {
            CaptureCommandError::new(
                "capture_too_large",
                "Capture dimensions exceed the allowed limit.",
            )
        })?;
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        ..BITMAPINFO::default()
    };
    let mut buffer = vec![0u8; byte_len];
    let lines = unsafe {
        GetDIBits(
            source_dc,
            bitmap,
            0,
            height,
            buffer.as_mut_ptr().cast(),
            &mut info,
            DIB_RGB_COLORS,
        )
    };
    if lines != height as i32 {
        return Err(capture_failed("Screen capture failed."));
    }
    Ok(buffer)
}

fn capture_screen_rect(rect: PixelRect) -> CaptureResult<RawBitmap> {
    image::validate_dimensions(rect.width, rect.height)?;
    let screen = ScreenDc::new()?;
    let memory = MemoryDc::new(screen.0)?;
    let bitmap = Bitmap::new(screen.0, rect.width, rect.height)?;
    let selected = SelectedObject::select(memory.0, bitmap.0)?;
    let copied = unsafe {
        BitBlt(
            memory.0,
            0,
            0,
            rect.width as i32,
            rect.height as i32,
            screen.0,
            rect.x,
            rect.y,
            SRCCOPY | CAPTUREBLT,
        )
    };
    if copied == 0 {
        return Err(capture_failed("Screen capture failed."));
    }
    drop(selected);
    let bgra = dib_bits(screen.0, bitmap.0, rect.width, rect.height)?;
    Ok(RawBitmap {
        width: rect.width,
        height: rect.height,
        bgra,
    })
}

fn capture_window_bitmap(hwnd: HWND, width: u32, height: u32) -> CaptureResult<RawBitmap> {
    image::validate_dimensions(width, height)?;
    if unsafe { IsWindow(hwnd) } == 0 {
        return Err(CaptureCommandError::new(
            "invalid_source",
            "Capture source is no longer available.",
        ));
    }
    let screen = ScreenDc::new()?;
    let memory = MemoryDc::new(screen.0)?;
    let bitmap = Bitmap::new(screen.0, width, height)?;
    let selected = SelectedObject::select(memory.0, bitmap.0)?;
    let mut captured = unsafe { PrintWindow(hwnd, memory.0, PW_RENDERFULLCONTENT) };
    if captured == 0 {
        captured = unsafe { PrintWindow(hwnd, memory.0, 0) };
    }
    if captured == 0 {
        let window = WindowDc::new(hwnd)?;
        captured = unsafe {
            BitBlt(
                memory.0,
                0,
                0,
                width as i32,
                height as i32,
                window.dc,
                0,
                0,
                SRCCOPY | CAPTUREBLT,
            )
        };
    }
    if captured == 0 {
        return Err(capture_failed("Window capture failed."));
    }
    drop(selected);
    let bgra = dib_bits(screen.0, bitmap.0, width, height)?;
    Ok(RawBitmap {
        width,
        height,
        bgra,
    })
}

fn window_hwnd_from_source(source: &CaptureSourceInfo) -> CaptureResult<HWND> {
    let Some(hex) = source.id.strip_prefix("window:") else {
        return Err(CaptureCommandError::new(
            "invalid_source",
            "Capture source was not found.",
        ));
    };
    let raw = u64::from_str_radix(hex, 16)
        .map_err(|_| CaptureCommandError::new("invalid_source", "Capture source was not found."))?;
    if raw == 0 || raw > usize::MAX as u64 {
        return Err(CaptureCommandError::new(
            "invalid_source",
            "Capture source was not found.",
        ));
    }
    Ok(raw as usize as HWND)
}

/// Production Windows GDI driver.
pub struct WindowsGdiDriver;

impl WindowsCaptureDriver for WindowsGdiDriver {
    fn backend_name(&self) -> &str {
        "windows-gdi"
    }

    fn list_sources(&self) -> CaptureResult<Vec<CaptureSourceInfo>> {
        list_system_sources()
    }

    fn capture_rect(&self, rect: PixelRect) -> CaptureResult<RawBitmap> {
        capture_screen_rect(rect)
    }

    fn capture_window(
        &self,
        source: &CaptureSourceInfo,
        full_rect: PixelRect,
    ) -> CaptureResult<RawBitmap> {
        let hwnd = window_hwnd_from_source(source)?;
        capture_window_bitmap(hwnd, full_rect.width, full_rect.height)
    }
}

/// Capture backend over an injectable native driver.
pub struct WindowsCaptureBackend<D: WindowsCaptureDriver> {
    driver: D,
}

impl WindowsCaptureBackend<WindowsGdiDriver> {
    #[must_use]
    pub fn new() -> Self {
        Self {
            driver: WindowsGdiDriver,
        }
    }
}

impl Default for WindowsCaptureBackend<WindowsGdiDriver> {
    fn default() -> Self {
        Self::new()
    }
}

impl<D: WindowsCaptureDriver> WindowsCaptureBackend<D> {
    /// Injects a custom driver (tests/future platform backends).
    #[must_use]
    pub fn with_driver(driver: D) -> Self {
        Self { driver }
    }
}

impl<D: WindowsCaptureDriver> CaptureBackend for WindowsCaptureBackend<D> {
    fn backend_name(&self) -> &str {
        self.driver.backend_name()
    }

    fn platform(&self) -> &str {
        std::env::consts::OS
    }

    fn capabilities(&self) -> CaptureCapabilities {
        CaptureCapabilities {
            screenshots: true,
            regions: true,
            windows: true,
            video: video_capabilities_unavailable(),
            backend: self.driver.backend_name().to_string(),
            platform: std::env::consts::OS.to_string(),
            unavailable_reason: None,
        }
    }

    fn list_sources(&self) -> CaptureResult<Vec<CaptureSourceInfo>> {
        let sources = self.driver.list_sources()?;
        if sources.len() > MAX_CAPTURE_SOURCES {
            return Err(CaptureCommandError::new(
                "invalid_source",
                "Capture source list is too large.",
            ));
        }
        for source in &sources {
            validate_source_info(source)?;
        }
        Ok(sources)
    }

    fn capture_snapshot(&self, request: &SnapshotRequest) -> CaptureResult<CapturedImage> {
        validate_snapshot_request(request)?;
        let sources = self.list_sources()?;
        let plan = build_plan(request, &sources)?;
        let raw = if plan.mode == "window" {
            self.driver.capture_window(&plan.source, plan.target)?
        } else {
            self.driver.capture_rect(plan.target)?
        };
        if raw.width != plan.target.width || raw.height != plan.target.height {
            return Err(capture_failed("Capture returned unexpected dimensions."));
        }
        let bgra = match plan.crop {
            Some(crop) => image::crop_bgra(
                raw.width,
                raw.height,
                &raw.bgra,
                crop.x as u32,
                crop.y as u32,
                crop.width,
                crop.height,
            )?,
            None => raw.bgra,
        };
        let bytes = image::encode_png_bgra(plan.width, plan.height, &bgra)?;
        Ok(CapturedImage {
            mime: "image/png".to_string(),
            bytes,
            width: plan.width,
            height: plan.height,
            logical_width: plan.logical_width,
            logical_height: plan.logical_height,
            scale_factor: plan.scale_factor,
            mode: plan.mode,
            source_id: Some(plan.source.id),
            source_name: plan.source.title,
        })
    }

    fn capture_thumbnail(&self, request: &ThumbnailRequest) -> CaptureResult<CapturedThumbnail> {
        validate_thumbnail_request(request)?;
        let sources = self.list_sources()?;
        let source = sources
            .iter()
            .find(|source| source.id == request.source_id)
            .cloned()
            .ok_or_else(|| {
                CaptureCommandError::new("invalid_source", "Capture source was not found.")
            })?;
        if source.kind != "screen" && source.kind != "window" {
            return Err(CaptureCommandError::new(
                "invalid_source",
                "Capture source kind is invalid.",
            ));
        }
        let mode = source.kind.clone();
        let snapshot_request = SnapshotRequest {
            mode: mode.clone(),
            source_id: Some(source.id.clone()),
            region: None,
        };
        let plan = build_plan(&snapshot_request, &sources)?;
        let raw = if plan.mode == "window" {
            self.driver.capture_window(&plan.source, plan.target)?
        } else {
            self.driver.capture_rect(plan.target)?
        };
        if raw.width != plan.target.width || raw.height != plan.target.height {
            return Err(capture_failed("Capture returned unexpected dimensions."));
        }
        let (width, height, bytes) =
            image::encode_thumbnail_bgra(raw.width, raw.height, &raw.bgra)?;
        Ok(CapturedThumbnail {
            mime: "image/png".to_string(),
            bytes,
            width,
            height,
            source_id: plan.source.id,
            source_name: plan.source.title,
            kind: plan.source.kind,
        })
    }
}

/// Production capabilities wrapper used by `SystemCaptureBackend`.
pub fn capabilities() -> CaptureCapabilities {
    WindowsCaptureBackend::new().capabilities()
}

/// Production source listing wrapper used by `SystemCaptureBackend`.
pub fn list_sources() -> CaptureResult<Vec<CaptureSourceInfo>> {
    WindowsCaptureBackend::new().list_sources()
}

/// Production capture wrapper used by `SystemCaptureBackend`.
pub fn capture_snapshot(request: &SnapshotRequest) -> CaptureResult<CapturedImage> {
    WindowsCaptureBackend::new().capture_snapshot(request)
}

/// Production bounded thumbnail wrapper used by `SystemCaptureBackend`.
pub fn capture_thumbnail(request: &ThumbnailRequest) -> CaptureResult<CapturedThumbnail> {
    WindowsCaptureBackend::new().capture_thumbnail(request)
}

// ---------------------------------------------------------------------------
// Global hotkey registration (dedicated message-pump thread)
// ---------------------------------------------------------------------------

fn parse_canonical_accelerator(accelerator: &str) -> CaptureResult<(HOT_KEY_MODIFIERS, u32)> {
    let canonical = validate_hotkey(accelerator)?;
    let mut parts = canonical.split('+');
    let key = parts.next_back().unwrap_or_default();
    let mut modifiers: HOT_KEY_MODIFIERS = MOD_NOREPEAT;
    for modifier in parts {
        let bit = match modifier {
            "Ctrl" => MOD_CONTROL,
            "Alt" => MOD_ALT,
            "Shift" => MOD_SHIFT,
            "Super" => MOD_WIN,
            _ => {
                return Err(CaptureCommandError::new(
                    "invalid_hotkey",
                    "Hotkey contains an unknown modifier.",
                ));
            }
        };
        modifiers |= bit;
    }
    let vk: VIRTUAL_KEY = match key {
        "PrintScreen" => VK_SNAPSHOT,
        "Space" => VK_SPACE,
        "Insert" => VK_INSERT,
        "Home" => VK_HOME,
        "Delete" => VK_DELETE,
        "End" => VK_END,
        "PageUp" => VK_PRIOR,
        "PageDown" => VK_NEXT,
        "Escape" => VK_ESCAPE,
        "Tab" => VK_TAB,
        "F1" => VK_F1,
        "F2" => VK_F1 + 1,
        "F3" => VK_F1 + 2,
        "F4" => VK_F1 + 3,
        "F5" => VK_F1 + 4,
        "F6" => VK_F1 + 5,
        "F7" => VK_F1 + 6,
        "F8" => VK_F1 + 7,
        "F9" => VK_F1 + 8,
        "F10" => VK_F1 + 9,
        "F11" => VK_F1 + 10,
        "F12" => VK_F1 + 11,
        single if single.chars().count() == 1 => {
            let ch = single.chars().next().unwrap_or_default();
            if !ch.is_ascii_alphanumeric() {
                return Err(CaptureCommandError::new(
                    "invalid_hotkey",
                    "Unsupported hotkey key.",
                ));
            }
            ch.to_ascii_uppercase() as u16
        }
        _ => {
            return Err(CaptureCommandError::new(
                "invalid_hotkey",
                "Unsupported hotkey key.",
            ));
        }
    };
    Ok((modifiers, u32::from(vk)))
}

/// Pure accelerator mapping used by the Windows registrar and unit tests.
pub fn accelerator_to_win32(accelerator: &str) -> CaptureResult<(u32, u32)> {
    let (modifiers, vk) = parse_canonical_accelerator(accelerator)?;
    Ok((modifiers, vk))
}

fn hotkey_unavailable() -> CaptureCommandError {
    CaptureCommandError::new(
        "hotkey_unavailable",
        "Global hotkey registration is unavailable on this build.",
    )
}

fn register_on_worker(
    accelerator: &str,
    active: &mut HashMap<i32, String>,
    next_id: &mut i32,
) -> CaptureResult<()> {
    let canonical = validate_hotkey(accelerator)?;
    if active.values().any(|value| value == &canonical) {
        return Ok(());
    }
    let (modifiers, vk) = parse_canonical_accelerator(&canonical)?;
    let mut id = *next_id;
    let mut attempts = 0;
    while active.contains_key(&id) {
        id += 1;
        if id > 0xBFFF {
            id = 0x4154;
        }
        attempts += 1;
        if attempts > 4096 {
            return Err(hotkey_unavailable());
        }
    }
    *next_id = if id >= 0xBFFF { 0x4154 } else { id + 1 };
    let registered = unsafe { RegisterHotKey(null_mut(), id, modifiers, vk) };
    if registered == 0 {
        let error = unsafe { GetLastError() };
        if error == ERROR_HOTKEY_ALREADY_REGISTERED {
            return Err(CaptureCommandError::new(
                "hotkey_conflict",
                "Hotkey is already registered.",
            ));
        }
        return Err(hotkey_unavailable());
    }
    active.insert(id, canonical);
    Ok(())
}

fn unregister_on_worker(accelerator: &str, active: &mut HashMap<i32, String>) -> CaptureResult<()> {
    let canonical = validate_hotkey(accelerator)?;
    let Some(id) = active
        .iter()
        .find(|(_, value)| **value == canonical)
        .map(|(id, _)| *id)
    else {
        return Ok(());
    };
    let unregistered = unsafe { UnregisterHotKey(null_mut(), id) };
    if unregistered == 0 {
        let error = unsafe { GetLastError() };
        if error != ERROR_HOTKEY_NOT_REGISTERED {
            return Err(hotkey_unavailable());
        }
    }
    active.remove(&id);
    Ok(())
}

enum HotkeyCommand {
    Register {
        accelerator: String,
        reply: mpsc::Sender<CaptureResult<()>>,
    },
    Unregister {
        accelerator: String,
        reply: mpsc::Sender<CaptureResult<()>>,
    },
    Shutdown,
}

fn hotkey_thread(queue: Arc<Mutex<VecDeque<HotkeyCommand>>>, ready: mpsc::SyncSender<u32>) {
    let mut message: MSG = unsafe { std::mem::zeroed() };
    unsafe {
        PeekMessageW(&mut message, null_mut(), 0, 0, PM_NOREMOVE);
    }
    let thread_id = unsafe { GetCurrentThreadId() };
    let _ = ready.send(thread_id);
    let mut active: HashMap<i32, String> = HashMap::new();
    let mut next_id: i32 = 0x4154;
    loop {
        let mut message: MSG = unsafe { std::mem::zeroed() };
        let result = unsafe { GetMessageW(&mut message, null_mut(), 0, 0) };
        if result <= 0 {
            break;
        }
        match message.message {
            WM_APP => loop {
                let command = queue.lock().ok().and_then(|mut guard| guard.pop_front());
                let Some(command) = command else {
                    break;
                };
                match command {
                    HotkeyCommand::Register { accelerator, reply } => {
                        let outcome = register_on_worker(&accelerator, &mut active, &mut next_id);
                        let _ = reply.send(outcome);
                    }
                    HotkeyCommand::Unregister { accelerator, reply } => {
                        let outcome = unregister_on_worker(&accelerator, &mut active);
                        let _ = reply.send(outcome);
                    }
                    HotkeyCommand::Shutdown => {
                        let ids: Vec<i32> = active.keys().copied().collect();
                        for id in ids {
                            unsafe {
                                UnregisterHotKey(null_mut(), id);
                            }
                        }
                        return;
                    }
                }
            },
            WM_HOTKEY => {
                // The registration is live and consumed by this message pump.
            }
            _ => {}
        }
    }
}

struct HotkeyWorker {
    queue: Arc<Mutex<VecDeque<HotkeyCommand>>>,
    thread_id: u32,
    join: Option<JoinHandle<()>>,
}

/// Production Windows global hotkey registrar.
pub struct WindowsHotkeyRegistrar {
    worker: Mutex<HotkeyWorker>,
}

impl WindowsHotkeyRegistrar {
    #[must_use]
    pub fn new() -> Self {
        let queue = Arc::new(Mutex::new(VecDeque::new()));
        let queue_for_thread = Arc::clone(&queue);
        let (ready_sender, ready_receiver) = mpsc::sync_channel::<u32>(1);
        match thread::Builder::new()
            .name("atrium-capture-hotkey".to_string())
            .spawn(move || hotkey_thread(queue_for_thread, ready_sender))
        {
            Ok(join) => {
                let thread_id = ready_receiver
                    .recv_timeout(HOTKEY_HELLO_TIMEOUT)
                    .unwrap_or(0);
                Self {
                    worker: Mutex::new(HotkeyWorker {
                        queue,
                        thread_id,
                        join: Some(join),
                    }),
                }
            }
            Err(_) => Self {
                worker: Mutex::new(HotkeyWorker {
                    queue,
                    thread_id: 0,
                    join: None,
                }),
            },
        }
    }

    fn dispatch(
        &self,
        make_command: impl FnOnce(mpsc::Sender<CaptureResult<()>>) -> HotkeyCommand,
    ) -> CaptureResult<()> {
        let worker = self.worker.lock().map_err(|_| hotkey_unavailable())?;
        if worker.thread_id == 0 {
            return Err(hotkey_unavailable());
        }
        let (reply_sender, reply_receiver) = mpsc::channel();
        {
            let mut queue = worker.queue.lock().map_err(|_| hotkey_unavailable())?;
            queue.push_back(make_command(reply_sender));
        }
        let posted = unsafe { PostThreadMessageW(worker.thread_id, WM_APP, 0, 0) };
        if posted == 0 {
            return Err(hotkey_unavailable());
        }
        match reply_receiver.recv_timeout(HOTKEY_COMMAND_TIMEOUT) {
            Ok(result) => result,
            Err(_) => Err(hotkey_unavailable()),
        }
    }
}

impl Default for WindowsHotkeyRegistrar {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for WindowsHotkeyRegistrar {
    fn drop(&mut self) {
        let Ok(mut worker) = self.worker.lock() else {
            return;
        };
        if worker.thread_id != 0 {
            if let Ok(mut queue) = worker.queue.lock() {
                queue.push_back(HotkeyCommand::Shutdown);
            }
            unsafe {
                PostThreadMessageW(worker.thread_id, WM_APP, 0, 0);
            }
            if let Some(join) = worker.join.take() {
                let _ = join.join();
            }
            worker.thread_id = 0;
        }
    }
}

impl HotkeyRegistrar for WindowsHotkeyRegistrar {
    fn backend_name(&self) -> &str {
        "windows"
    }

    fn supported(&self) -> bool {
        true
    }

    fn register(&self, accelerator: &str) -> CaptureResult<()> {
        self.dispatch(|reply| HotkeyCommand::Register {
            accelerator: accelerator.to_string(),
            reply,
        })
    }

    fn unregister(&self, accelerator: &str) -> CaptureResult<()> {
        self.dispatch(|reply| HotkeyCommand::Unregister {
            accelerator: accelerator.to_string(),
            reply,
        })
    }
}
