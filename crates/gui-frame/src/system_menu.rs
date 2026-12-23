//! 自前のタイトルバーでWindowsのシステムメニュー（移動・最大化・閉じるなど）を開く。
//!
//! OSのタイトルバーを使わないウィンドウでは、右クリックを `DefWindowProcW` に渡してもメニューが開かない。
//! `show_window_menu` はWindows版のgpuiでは何もしない。対応したら、このモジュールを削除して `show_window_menu` を使う。
#![expect(
    unsafe_code,
    reason = "the Win32 window API is called through unsafe extern"
)]

use gpui_kit::Window;

use crate::hwnd::{self, Bool, Hwnd};

/// `DefWindowProcW` にシステムメニューを開かせるメッセージ。タスクバーの右クリックでも使われる。
/// 公開ヘッダーに定義はない。`TrackPopupMenu` と違い、各項目の有効・無効もOSが決める。
const WM_POPUPSYSTEMMENU: u32 = 0x0313;

#[link(name = "user32")]
unsafe extern "system" {
    fn GetMessagePos() -> u32;
    fn PostMessageW(window: Hwnd, message: u32, wparam: usize, lparam: isize) -> Bool;
}

/// マウス入力の画面座標にシステムメニューを開く。
///
/// メニューは閉じるまで独自のメッセージループを回す。`Window` の借用が終わってから開くようにメッセージをキューへ入れる。
/// 失敗は通知しない。同じメニューをAlt+Spaceで開けるため。
pub(crate) fn open(window: &Window) {
    let Ok(handle) = hwnd::of(window) else {
        return;
    };
    // SAFETY: `handle` は借用中のウィンドウから取得したWin32のハンドル。
    // `PostMessageW` に渡すのはハンドルと整数値だけで、参照先のメモリを渡さない。`GetMessagePos` に引数はない。
    unsafe {
        // 上位16ビットにy、下位16ビットにxの画面座標が入る。メッセージの `lparam` と同じ形式。
        let position = GetMessagePos();
        PostMessageW(
            handle as Hwnd,
            WM_POPUPSYSTEMMENU,
            0,
            position as i32 as isize,
        );
    }
}
