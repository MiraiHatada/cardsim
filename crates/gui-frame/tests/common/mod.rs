//! テスト用のウィンドウを開く。

use gpui_kit::base::Root;
use gpui_kit::{AnyWindowHandle, App, Entity, Render, TestAppContext, Window, WindowOptions};

/// ウィンドウを開くタスクが完了するまでテスト用の実行器を進める。
pub(crate) fn open<V: Render>(
    cx: &mut TestAppContext,
    options: WindowOptions,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> (AnyWindowHandle, Entity<V>) {
    let task = cx.update(|cx| gpui_kit::open_window(options, cx, build));
    let (window, view) = cx
        .foreground_executor()
        .block_test(task)
        .expect("open the test window");
    (window.downcast::<Root>().expect("a Base Root").into(), view)
}
