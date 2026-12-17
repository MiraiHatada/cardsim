//! `control` のウィンドウの大きさを、前面を取らずに頼む（Windows）。
//!
//! gpui の Windows 版の `resize` は `SetWindowPos` に `SWP_NOACTIVATE` を付けない。
//! 隠したウィンドウでもアクティブになり、呼んだプロセスが前面を取れる立場（前面のターミナルから起こした子孫など）にあれば、ユーザーの入力の途中で前面が移る。
//!
//! 頼っているもの：gpui の `Window` が `raw_window_handle` 0.6の `HasWindowHandle` を実装していること。
//!
//! 降りる条件と降り方：
//! gpui を上げたときに、その版の `gpui_platform_windows`（または後継）の `resize` が `SWP_NOACTIVATE` を付けていれば、このモジュールを消す。
//! `control.rs` の `request_size` を `Window::resize` の2回に戻し、`raw-window-handle` の依存と依存の許可の一覧（`ALLOWED`）の行も消す。
//! gpui が `raw_window_handle` を上げて版が食い違えば、`Cargo.toml` の版を揃える。
#![expect(
    unsafe_code,
    reason = "the Win32 window API is called through unsafe extern"
)]

use std::ffi::c_void;
use std::io;

use gpui_kit::{App, Pixels, Size, Window, px, size};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// Win32 のウィンドウハンドル。
type Hwnd = *mut c_void;
/// Win32 の `BOOL`。
type Bool = i32;

const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;

/// Win32 の `RECT`。
#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn SetWindowPos(
        window: Hwnd,
        insert_after: Hwnd,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> Bool;
    fn GetWindowRect(window: Hwnd, rect: *mut Rect) -> Bool;
    fn GetClientRect(window: Hwnd, rect: *mut Rect) -> Bool;
}

/// ウィンドウに `requested` の大きさを頼む。
/// 同じ大きさの `SetWindowPos` は `WM_SIZE` を送らないことがあるので、一度違う大きさにしてから戻す。
///
/// `SetWindowPos` は `WM_SIZE` をその場でウィンドウプロシージャへ送り、gpui のウィンドウプロシージャは `Window` を借りに来る。
/// この関数は `Window` を借りている間（`update_window` などの中）に呼ばれるので、`SetWindowPos` は executor に載せ、借りを返した後に打つ。
/// ハンドル・倍率・外枠の差は、借りている間に読んでおく。
pub(super) fn request(window: &Window, cx: &App, requested: Size<Pixels>) -> Result<(), String> {
    let handle = window_handle(window)?;
    let border = border_size(handle)?;
    let scale_factor = window.scale_factor();
    let outer = |size: Size<Pixels>| {
        (
            ((size.width.as_f32() * scale_factor).round() as i32).saturating_add(border.0),
            ((size.height.as_f32() * scale_factor).round() as i32).saturating_add(border.1),
        )
    };
    let shifted = outer(size(requested.width + px(64.), requested.height + px(64.)));
    let target = outer(requested);
    cx.foreground_executor()
        .spawn(async move {
            for size in [shifted, target] {
                if let Err(error) = set_size(handle, size) {
                    eprintln!("[gui] control: resize to {}x{}: {error}", size.0, size.1);
                }
            }
        })
        .detach();
    Ok(())
}

/// gpui の `Window` が持つ Win32 のウィンドウハンドル。
/// 取れないときと Win32 以外のハンドルは誤りにする。
fn window_handle(window: &Window) -> Result<isize, String> {
    let handle = HasWindowHandle::window_handle(window)
        .map_err(|error| format!("the window's handle: {error}"))?;
    match handle.as_raw() {
        RawWindowHandle::Win32(handle) => Ok(handle.hwnd.get()),
        other => Err(format!("the window's handle is not Win32: {other:?}")),
    }
}

/// ウィンドウの外枠の大きさからクライアント領域の大きさを引いた `(width, height)`。
/// 外枠は `GetWindowRect`、クライアント領域は `GetClientRect` で読む。
fn border_size(handle: isize) -> Result<(i32, i32), String> {
    let window = rect(handle, GetWindowRect, "GetWindowRect")?;
    let client = rect(handle, GetClientRect, "GetClientRect")?;
    Ok((
        (window.right - window.left) - (client.right - client.left),
        (window.bottom - window.top) - (client.bottom - client.top),
    ))
}

/// `get` でウィンドウの矩形を読む。`name` はエラーメッセージに出す関数の名前。
fn rect(
    handle: isize,
    get: unsafe extern "system" fn(Hwnd, *mut Rect) -> Bool,
    name: &str,
) -> Result<Rect, String> {
    let mut rect = Rect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: `handle` は `window_handle` が返したこのアプリのウィンドウで、`rect` はこの関数の生きたローカル変数。
    // Win32 は `rect` にだけ書き込む。
    let ok = unsafe { get(handle as Hwnd, &raw mut rect) };
    if ok == 0 {
        Err(format!("{name}: {}", io::Error::last_os_error()))
    } else {
        Ok(rect)
    }
}

/// ウィンドウの外枠の大きさを `(width, height)` にする。
/// 位置・Zオーダー・アクティブ状態は変えない。
fn set_size(handle: isize, (width, height): (i32, i32)) -> Result<(), io::Error> {
    // SAFETY: `handle` は `window_handle` が返したこのアプリのウィンドウ。
    // 打つまでに閉じていれば、Win32 は無効なハンドルとして失敗を返す。
    // 引数は Win32 の型に合い、`SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE` なので位置・Zオーダー・アクティブ状態は変えない。
    let ok = unsafe {
        SetWindowPos(
            handle as Hwnd,
            std::ptr::null_mut(),
            0,
            0,
            width,
            height,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
