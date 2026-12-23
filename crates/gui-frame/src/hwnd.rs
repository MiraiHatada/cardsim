//! gpui の `Window` が持つ Win32 のウィンドウハンドル。
//!
//! gpui の `Window` が実装する `HasWindowHandle` を使う。
//! `raw-window-handle` の版は gpui と揃える。

use std::ffi::c_void;

use gpui_kit::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// Win32 のウィンドウハンドル。
pub(crate) type Hwnd = *mut c_void;
/// Win32 の `BOOL`。
pub(crate) type Bool = i32;

/// Win32 のウィンドウハンドルを取得する。取得に失敗した場合や Win32 以外のハンドルはエラー。
pub(crate) fn of(window: &Window) -> Result<isize, String> {
    let handle = HasWindowHandle::window_handle(window)
        .map_err(|error| format!("the window's handle: {error}"))?;
    match handle.as_raw() {
        RawWindowHandle::Win32(handle) => Ok(handle.hwnd.get()),
        other => Err(format!("the window's handle is not Win32: {other:?}")),
    }
}
