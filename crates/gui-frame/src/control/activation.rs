//! 見えないウィンドウにアクティブ状態を通知する（Windows）。
//!
//! gpui は `GetForegroundWindow` ではなく `WM_ACTIVATE` でアクティブ状態を更新する。
//! `PostMessageW` で通知を送れば、ウィンドウを表示せずに状態を切り替えられる。
//!
//! アクティブ化の通知を受けた `DefWindowProcW` は `SetFocus` を呼ぶ。
//! 見えないウィンドウでも、前面のアプリから起動した場合などはOSの前面に移り、キー入力を奪う。
//! 無効なウィンドウはフォーカスを受けないので、通知の処理が済むまで [`set_enabled`] で無効にしておく。
//!
//! 呼び出し側は通知の前後で [`Desktop`] が [`HIDDEN`] のままか確かめる。
#![expect(
    unsafe_code,
    reason = "the Win32 window API is called through unsafe extern"
)]

use std::io;

use crate::hwnd::{Bool, Hwnd};

const WM_ACTIVATE: u32 = 0x0006;
const WA_INACTIVE: usize = 0;
const WA_ACTIVE: usize = 1;

#[link(name = "user32")]
unsafe extern "system" {
    fn PostMessageW(window: Hwnd, message: u32, wparam: usize, lparam: isize) -> Bool;
    fn GetForegroundWindow() -> Hwnd;
    fn GetActiveWindow() -> Hwnd;
    fn EnableWindow(window: Hwnd, enable: Bool) -> Bool;
    fn IsWindowVisible(window: Hwnd) -> Bool;
}

/// 通知の前後で変えてはいけないウィンドウの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Desktop {
    /// 自分のウィンドウがOSの前面にあるか。ほかのウィンドウ間で前面が移っても変わらない。
    pub foreground: bool,
    /// 呼び出し元のスレッドでアクティブか。OSの前面を取れない場合も、自分のウィンドウがアクティブになれば検出できる。
    pub active: bool,
    /// ウィンドウが表示されているか。
    pub visible: bool,
}

/// 見えず、前にも無いウィンドウの状態。
pub(super) const HIDDEN: Desktop = Desktop {
    foreground: false,
    active: false,
    visible: false,
};

/// ウィンドウの現在の状態を取得する。
pub(super) fn desktop(handle: isize) -> Desktop {
    // SAFETY: 引数が無いか、ハンドルを値として渡すだけ。無効なハンドルには0を返す。
    let (foreground, active, visible) = unsafe {
        (
            GetForegroundWindow() as isize == handle,
            GetActiveWindow() as isize == handle,
            IsWindowVisible(handle as Hwnd) != 0,
        )
    };
    Desktop {
        foreground,
        active,
        visible,
    }
}

/// ウィンドウを有効または無効にする。`Window` の借用を終えてから、ウィンドウを作ったスレッドで呼ぶ。
pub(super) fn set_enabled(handle: isize, enabled: bool) {
    // SAFETY: `handle` はこのアプリのウィンドウで、無効なハンドルなら何も起きない。
    unsafe { EnableWindow(handle as Hwnd, Bool::from(enabled)) };
}

/// ウィンドウのメッセージキューに `WM_ACTIVATE` を追加する。`Window` の借用を終えてから呼ぶ。
pub(super) fn post(handle: isize, active: bool) -> Result<(), String> {
    let state = if active { WA_ACTIVE } else { WA_INACTIVE };
    // SAFETY: `handle` はこのアプリのウィンドウで、閉じていればWin32は失敗を返す。
    // `WM_ACTIVATE` の引数は値で、ポインターを渡さない。
    let ok = unsafe { PostMessageW(handle as Hwnd, WM_ACTIVATE, state, 0) };
    if ok == 0 {
        Err(format!("PostMessageW: {}", io::Error::last_os_error()))
    } else {
        Ok(())
    }
}
