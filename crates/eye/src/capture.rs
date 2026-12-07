#![expect(
    unsafe_code,
    reason = "the Windows capture API is called through unsafe extern and every handle is checked"
)]

use std::ffi::c_void;
use std::mem::size_of;
use std::path::Path;
use std::sync::Once;

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, ClientToScreen, CreateCompatibleDC,
    CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, HBITMAP, HDC,
    HGDIOBJ, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PW_CLIENTONLY, PrintWindow};
use windows::Win32::System::Threading::{
    GetCurrentThread, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClientRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    IsIconic, IsWindowVisible, PW_RENDERFULLCONTENT,
};
use windows::core::{BOOL, PWSTR};

pub const DEFAULT_PROCESS: &str = "ShadowverseWB";

static DPI_INIT: Once = Once::new();

pub fn init_dpi() {
    // SAFETY: 引数はこのプロセスのDPIの設定値だけで、値渡しの定数。
    DPI_INIT.call_once(|| unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    });
}

pub fn lower_thread_priority() {
    // SAFETY: このスレッド自身の優先度を下げるだけで、引数は値渡しの定数。
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

#[derive(Debug, Clone)]
pub struct WindowInfo {
    pub hwnd: HWND,
    pub pid: u32,
    pub process_stem: String,
    pub width: u32,
    pub height: u32,
    pub title: String,
    /// 最小化されている。`list_windows` は最小化された窓を返さないので、そこでは常に偽。
    pub minimized: bool,
}

#[derive(Debug, Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// 撮れなかった理由。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GrabError {
    /// 窓が見えない（隠れている）。
    NotVisible,
    /// 窓が最小化されている。
    Minimized,
    /// 撮れない。
    Failed(String),
}

impl GrabError {
    /// 人に出す文。
    pub fn message(&self) -> String {
        match self {
            Self::NotVisible => "the target window is not visible".to_string(),
            Self::Minimized => "the target window is minimized".to_string(),
            Self::Failed(message) => message.clone(),
        }
    }
}

impl std::fmt::Display for GrabError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}

impl From<String> for GrabError {
    fn from(message: String) -> Self {
        Self::Failed(message)
    }
}

/// 窓の状態。撮れる窓が無いときに、見つからないのか最小化されているのかを伝える。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowState {
    /// 撮れる窓が見つかった。
    Found(HWND),
    /// 窓はあるが最小化されている。
    Minimized,
    /// 窓が見つからない。
    Missing,
}

fn process_image_stem(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    // SAFETY: PIDから開いたハンドルはこのブロックで閉じ、QueryFullProcessImageNameW には長さを渡したバッファを渡す。
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &raw mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !ok || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        Path::new(&full)
            .file_stem()
            .and_then(|s| s.to_str())
            .map(ToOwned::to_owned)
    }
}

fn window_title(hwnd: HWND) -> String {
    // SAFETY: hwnd は呼び出し元が渡したウィンドウのハンドルで、バッファは長さ+1を確保して渡す。
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len as usize) + 1];
        let read = GetWindowTextW(hwnd, &mut buf);
        if read <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..read as usize])
    }
}

fn client_size(hwnd: HWND) -> Option<(u32, u32)> {
    // SAFETY: hwnd は渡されたウィンドウのハンドルで、rect はこの関数の書き込み先。
    unsafe {
        let mut rect = RECT::default();
        if GetClientRect(hwnd, &raw mut rect).is_err() {
            return None;
        }
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        if w <= 0 || h <= 0 {
            return None;
        }
        Some((w as u32, h as u32))
    }
}

/// 窓を列挙するときの条件。
struct Scan {
    list: Vec<WindowInfo>,
    /// 最小化された窓も入れる。
    include_minimized: bool,
}

/// 列挙した窓を候補に入れるか。入れるなら記録する大きさ。
///
/// 最小化した窓のクライアント矩形は 0x0 になり、大きさが取れない。
/// それでも候補には入れ、状態 `WindowState::Minimized` を知らせる（撮るのは窓が戻ってから）。
fn scan_entry(
    minimized: bool,
    include_minimized: bool,
    size: Option<(u32, u32)>,
) -> Option<(u32, u32)> {
    if minimized {
        if !include_minimized {
            return None;
        }
        return Some(size.unwrap_or((0, 0)));
    }
    size
}

unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: hwnd は EnumWindows が渡すウィンドウ、lparam は scan_windows が生かしたまま渡した Scan へのポインタ。
    unsafe {
        let scan = &mut *(lparam.0 as *mut Scan);
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let minimized = IsIconic(hwnd).as_bool();
        let Some((width, height)) =
            scan_entry(minimized, scan.include_minimized, client_size(hwnd))
        else {
            return BOOL(1);
        };
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&raw mut pid));
        let process_stem = process_image_stem(pid).unwrap_or_default();
        let title = window_title(hwnd);

        scan.list.push(WindowInfo {
            hwnd,
            pid,
            process_stem,
            width,
            height,
            title,
            minimized,
        });
        BOOL(1)
    }
}

/// 見えている窓を列挙する。`include_minimized` なら最小化された窓も入れる。
fn scan_windows(include_minimized: bool) -> Vec<WindowInfo> {
    init_dpi();
    let mut scan = Scan {
        list: Vec::new(),
        include_minimized,
    };
    // SAFETY: scan はこの関数の間生きたまま。EnumWindows にはそのポインタを渡し、戻るまで解放しない。
    unsafe {
        let ptr = &raw mut scan;
        let _ = EnumWindows(Some(enum_windows_proc), LPARAM(ptr as isize));
    }
    scan.list
}

/// 撮れる窓（最小化されていない窓）の一覧。
pub fn list_windows() -> Vec<WindowInfo> {
    scan_windows(false)
}

/// 窓が `process` か `title` に適合するか。タイトルの部分一致は、タイトルを渡したときだけ照合する。
fn matches_window(window: &WindowInfo, process: &str, title: Option<&str>) -> bool {
    let proc_match =
        !window.process_stem.is_empty() && window.process_stem.eq_ignore_ascii_case(process);
    let title_match = title.is_some_and(|sub| !sub.is_empty() && window.title.contains(sub));
    proc_match || title_match
}

pub fn find_window(process: &str, title: Option<&str>) -> Option<HWND> {
    let windows = list_windows();
    let target_proc = if process.is_empty() {
        DEFAULT_PROCESS
    } else {
        process
    };

    windows
        .iter()
        .find(|window| matches_window(window, target_proc, title))
        .map(|window| window.hwnd)
}

/// 走査した窓から、撮れる窓・最小化された窓・見つからないを決める。
fn window_state(windows: &[WindowInfo], process: &str, title: Option<&str>) -> WindowState {
    let target_proc = if process.is_empty() {
        DEFAULT_PROCESS
    } else {
        process
    };
    if let Some(window) = windows
        .iter()
        .find(|window| !window.minimized && matches_window(window, target_proc, title))
    {
        return WindowState::Found(window.hwnd);
    }
    if windows
        .iter()
        .any(|window| window.minimized && matches_window(window, target_proc, title))
    {
        return WindowState::Minimized;
    }
    WindowState::Missing
}

/// 窓の状態。最小化された窓も探し、見つからないのか最小化されているのかを分けて返す。
pub fn find_window_state(process: &str, title: Option<&str>) -> WindowState {
    window_state(&scan_windows(true), process, title)
}

struct ScreenDcGuard(HDC);

impl ScreenDcGuard {
    fn acquire() -> Result<Self, String> {
        // SAFETY: `GetDC` に `None` を渡すと画面全体のDCを取得する。返ったハンドルはガードが確かめる。
        let dc = unsafe { GetDC(None) };
        if dc.is_invalid() {
            Err("GetDC(None) failed".to_string())
        } else {
            Ok(Self(dc))
        }
    }
}

impl Drop for ScreenDcGuard {
    fn drop(&mut self) {
        // SAFETY: self.0 は GetDC が返したDCで、このガードが1度だけ解放する。
        unsafe {
            let _ = ReleaseDC(None, self.0);
        }
    }
}

struct MemDcGuard(HDC);

impl MemDcGuard {
    fn create(ref_dc: HDC) -> Result<Self, String> {
        // SAFETY: ref_dc は生きたDC。返ったDCはガードが1度だけ解放する。
        let dc = unsafe { CreateCompatibleDC(Some(ref_dc)) };
        if dc.is_invalid() {
            Err("CreateCompatibleDC failed".to_string())
        } else {
            Ok(Self(dc))
        }
    }
}

impl Drop for MemDcGuard {
    fn drop(&mut self) {
        // SAFETY: self.0 は CreateCompatibleDC が返したDCで、このガードが1度だけ削除する。
        unsafe {
            let _ = DeleteDC(self.0);
        }
    }
}

struct DibGuard(HBITMAP);

impl Drop for DibGuard {
    fn drop(&mut self) {
        // SAFETY: self.0 は CreateDIBSection が返したビットマップで、このガードが1度だけ削除する。
        unsafe {
            let _ = DeleteObject(self.0.into());
        }
    }
}

struct SelectGuard {
    dc: HDC,
    old: HGDIOBJ,
}

impl SelectGuard {
    fn select(dc: HDC, obj: HGDIOBJ) -> Result<Self, String> {
        // SAFETY: `dc` は生きたDC、`obj` はそのDCに選べるビットマップ。
        let old = unsafe { SelectObject(dc, obj) };
        if old.is_invalid() {
            Err("SelectObject failed".to_string())
        } else {
            Ok(Self { dc, old })
        }
    }
}

impl Drop for SelectGuard {
    fn drop(&mut self) {
        // SAFETY: self.dc は生きたDC、self.old は選ぶ前のオブジェクト。
        unsafe {
            let _ = SelectObject(self.dc, self.old);
        }
    }
}

fn make_top_down_bmi(width: u32, height: u32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: Default::default(),
    }
}

fn is_all_black_bgra(buf: &[u8]) -> bool {
    buf.as_chunks::<4>()
        .0
        .iter()
        .all(|px| px[0] == 0 && px[1] == 0 && px[2] == 0)
}

pub fn grab(hwnd: HWND) -> Result<Frame, GrabError> {
    grab_with_fallback(hwnd).map(|grabbed| grabbed.frame)
}

/// 撮った1枚と、`PrintWindow` がだめで画面コピー（`BitBlt`）に落ちたか。
///
/// 画面コピーはほかのウィンドウに覆われた所を写しうる。
/// 落ちたことを状態として出すために、撮り方を返す。
pub struct Grabbed {
    pub frame: Frame,
    pub screen_copied: bool,
}

pub fn grab_with_fallback(hwnd: HWND) -> Result<Grabbed, GrabError> {
    init_dpi();
    // SAFETY: hwnd は呼び出し元が渡したウィンドウのハンドルで、状態を読むだけ。
    if unsafe { IsIconic(hwnd).as_bool() } {
        return Err(GrabError::Minimized);
    }
    // SAFETY: 同上。見えているかだけを読む。
    if unsafe { !IsWindowVisible(hwnd).as_bool() } {
        return Err(GrabError::NotVisible);
    }
    let (width, height) = client_size(hwnd)
        .ok_or_else(|| GrabError::Failed("invalid client area dimensions".to_string()))?;

    let screen_dc = ScreenDcGuard::acquire()?;
    let mem_dc = MemDcGuard::create(screen_dc.0)?;

    let bmi = make_top_down_bmi(width, height);
    let mut bits_ptr: *mut c_void = std::ptr::null_mut();
    let hbitmap =
        // SAFETY: `mem_dc.0` は生きたDC、`bmi` はこの関数の値、`bits_ptr` は書き込み先。ビットマップはガードが解放する。
        unsafe { CreateDIBSection(Some(mem_dc.0), &raw const bmi, DIB_RGB_COLORS, &raw mut bits_ptr, None, 0) }
            .map_err(|e| format!("CreateDIBSection failed: {e}"))?;
    if hbitmap.is_invalid() || bits_ptr.is_null() {
        return Err(GrabError::Failed(
            "CreateDIBSection returned invalid bitmap".to_string(),
        ));
    }
    let dib = DibGuard(hbitmap);

    let byte_len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| GrabError::Failed("frame dimensions overflow".to_string()))?;
    let mut buf = vec![0u8; byte_len];

    let print_ok = {
        let _sel = SelectGuard::select(mem_dc.0, dib.0.into())?;
        let flags = PRINT_WINDOW_FLAGS(PW_CLIENTONLY.0 | PW_RENDERFULLCONTENT);
        // SAFETY: hwnd は渡されたウィンドウ、mem_dc.0 は生きたDC。
        unsafe { PrintWindow(hwnd, mem_dc.0, flags).as_bool() }
    };

    let mut read_ok = false;
    if print_ok {
        let mut query_bmi = make_top_down_bmi(width, height);
        // SAFETY: mem_dc.0 と dib.0 は生きたまま、buf は width*height*4バイトを確保している。
        let lines = unsafe {
            GetDIBits(
                mem_dc.0,
                dib.0,
                0,
                height,
                Some(buf.as_mut_ptr().cast::<c_void>()),
                &raw mut query_bmi,
                DIB_RGB_COLORS,
            )
        };
        if lines == height as i32 && !is_all_black_bgra(&buf) {
            read_ok = true;
        }
    }

    let screen_copied = !read_ok;
    if !read_ok {
        let mut origin = POINT { x: 0, y: 0 };
        // SAFETY: hwnd は渡されたウィンドウ、origin はこの関数の書き込み先。
        if unsafe { !ClientToScreen(hwnd, &raw mut origin).as_bool() } {
            return Err(GrabError::Failed("ClientToScreen failed".to_string()));
        }
        {
            let _sel = SelectGuard::select(mem_dc.0, dib.0.into())?;
            // SAFETY: mem_dc.0 と screen_dc.0 は生きたDC、dib.0 は選択済み。コピー先は width*height*4バイト。
            unsafe {
                BitBlt(
                    mem_dc.0,
                    0,
                    0,
                    width as i32,
                    height as i32,
                    Some(screen_dc.0),
                    origin.x,
                    origin.y,
                    SRCCOPY,
                )
            }
            .map_err(|e| format!("BitBlt fallback failed: {e}"))?;
        }
        let mut query_bmi = make_top_down_bmi(width, height);
        // SAFETY: mem_dc.0 と dib.0 は生きたまま、buf は width*height*4バイトを確保している。
        let lines = unsafe {
            GetDIBits(
                mem_dc.0,
                dib.0,
                0,
                height,
                Some(buf.as_mut_ptr().cast::<c_void>()),
                &raw mut query_bmi,
                DIB_RGB_COLORS,
            )
        };
        if lines != height as i32 {
            return Err(GrabError::Failed(format!(
                "GetDIBits after BitBlt failed (got {lines} of {height} lines)"
            )));
        }
    }

    for px in buf.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
        px[3] = 255;
    }

    Ok(Grabbed {
        frame: Frame {
            width,
            height,
            rgba: buf,
        },
        screen_copied,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(hwnd: usize, minimized: bool) -> WindowInfo {
        WindowInfo {
            hwnd: HWND(hwnd as *mut core::ffi::c_void),
            pid: 1,
            process_stem: DEFAULT_PROCESS.to_string(),
            width: if minimized { 0 } else { 640 },
            height: if minimized { 0 } else { 480 },
            title: String::new(),
            minimized,
        }
    }

    /// 最小化した窓は、クライアント矩形が 0x0 でも走査の候補に入る。
    #[test]
    fn a_minimized_window_is_kept_in_the_scan_without_a_client_rect() {
        assert_eq!(scan_entry(true, true, None), Some((0, 0)));
        assert_eq!(scan_entry(true, true, Some((640, 480))), Some((640, 480)));
        // 最小化された窓を入れない走査と、大きさの取れない見えている窓は捨てる。
        assert_eq!(scan_entry(true, false, Some((640, 480))), None);
        assert_eq!(scan_entry(false, true, None), None);
        assert_eq!(scan_entry(false, true, Some((640, 480))), Some((640, 480)));
    }

    /// 起動の時から最小化されていても `Minimized` になり、戻れば `Found` になる。
    #[test]
    fn a_minimized_window_is_reported_and_a_restored_one_is_found() {
        let hwnd = 7;
        let minimized = [window(hwnd, true)];
        assert_eq!(
            window_state(&minimized, DEFAULT_PROCESS, None),
            WindowState::Minimized
        );
        let restored = [window(hwnd, false)];
        assert_eq!(
            window_state(&restored, DEFAULT_PROCESS, None),
            WindowState::Found(HWND(hwnd as *mut core::ffi::c_void))
        );
        // 最小化した窓と戻した窓が同じ走査に混ざっても、撮れる窓を先に選ぶ。
        let both = [window(8, true), window(hwnd, false)];
        assert_eq!(
            window_state(&both, DEFAULT_PROCESS, None),
            WindowState::Found(HWND(hwnd as *mut core::ffi::c_void))
        );
        assert_eq!(
            window_state(&[window(9, false)], "other-process.exe", None),
            WindowState::Missing
        );
    }
}
