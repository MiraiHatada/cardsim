//! 対戦画面。人間が指す対局と、開いた記録を読むだけの対局（[`cardsim_app::Session::is_read_only`]）を描く。
//!
//! | 役割                                                 | 実装                                 |
//! | ---------------------------------------------------- | ------------------------------------ |
//! | 開いた記録と対局のタブの並び                         | [`PlayTabs`]                         |
//! | 対局の設定・選択・ドラッグ・計測の状態（タブ1つ）    | [`PlayView`]                         |
//! | 盤面・ログ・クリックできる場所・強調する場所などの表示データ | [`PlayScreen`]                       |
//! | 盤面を描く                                           | [`cardsim_gui_board::Board`]         |
//! | 盤面以外の表示データからgpuiの要素を作る             | `impl Render` と `*_panel`           |
//! | クリック・ドラッグ・ボタンから行動を選ぶ             | `press_*`・`dropped`・`apply`        |
//! | 対局を動かす操作を受けてよいか                       | `operable`                           |
//! | 相手のCPUの手を別のスレッドで選ぶ                    | `schedule_agent`・`agent_moved`      |
//! | 手の移動と、CPUの手を対局に入れる時                  | [`cardsim_gui_playback::Director`]   |
//! | まとめ役に時間を渡し、次に起こす時を予約する         | `clock`                              |
//!
//! 合法手、操作の起点と落とし先、強調対象は [`Cards::interaction`](cardsim_app::Cards::interaction) の `Interaction` から取得する。
//! 画面は行動が合法かを判定しない。
//! 手札の公開範囲は [`cardsim_app::Session::visibility`] に従う。

use cardsim_app::{Match, NewGame as NewGameSettings, StoredDeck};
use gpui_kit::{App, KeyBinding};

mod agent;
mod clock;
#[cfg(feature = "control")]
mod control;
mod dock;
pub mod ids;
mod in_frame;
mod input;
mod layout;
mod panels;
mod screen;
mod selection;
mod setup;
mod side;
mod tabs;
mod toolbar;
mod view;

pub use cardsim_gui_playback::Gap;
pub use panels::Panel;
pub use screen::PlayScreen;
pub use selection::{Reading, SelectionState};
pub use tabs::PlayTabs;
pub use view::{Metrics, PlayView, Response};

/// 対戦画面のキーコンテキスト。下のキーバインドはこのコンテキストで有効。
pub const PLAY_KEY_CONTEXT: &str = "Play";

gpui_kit::actions!(
    play,
    [
        /// 最初の盤面へ（Home）。
        FirstStep,
        /// 1手戻る（←）。
        PreviousStep,
        /// 1手進む（→）。
        NextStep,
        /// 最後の盤面へ（End）。
        LastStep,
        /// 非公開情報の表示を切り替える（H）。
        ToggleHidden,
        /// カードの選択を解除する（Esc）。
        CancelSelection,
        /// 新しい対局のタブを足す（Ctrl+N）。
        NewGame,
        /// 前にあるタブの名前を変える（F2）。
        RenameTab,
        /// 前にあるタブを閉じる（Ctrl+W）。
        CloseTab,
        /// 右隣のタブへ移る（Ctrl+Tab）。
        NextTab,
        /// 左隣のタブへ移る（Ctrl+Shift+Tab）。
        PreviousTab,
        /// 記録を保存する（Ctrl+S）。
        SaveRecord,
        /// ターンを終える（Ctrl+E）。
        EndTurn,
        /// 表示している盤面から、新しい乱数で続ける。
        ResumeFromHere,
    ]
);

/// 画面のキーを登録する。ウィンドウを開く前に1回呼ぶ。
pub fn register(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("home", FirstStep, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("left", PreviousStep, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("right", NextStep, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("end", LastStep, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("escape", CancelSelection, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("h", ToggleHidden, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("ctrl-n", NewGame, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("f2", RenameTab, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("ctrl-w", CloseTab, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("ctrl-tab", NextTab, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("ctrl-s", SaveRecord, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("ctrl-e", EndTurn, Some(PLAY_KEY_CONTEXT)),
    ]);
}

/// 時刻から新しい乱数の seed を作る。seed を作るのは画面で、`Session` は渡されたものを使うだけ。
pub fn seed_from_time() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    ((nanos >> 64) as u64) ^ (nanos as u64)
}

/// 対戦画面の始め方。
pub struct PlayOptions {
    /// 選べるデッキ（利用者のDBの `id` の昇順）。
    pub decks: Vec<StoredDeck>,
    /// 最初のタブの対局設定。`None` なら保存した値を使う。
    pub new_game: Option<NewGameSettings>,
    /// 最初のタブのシード。`None` なら乱数を使う。
    pub seed: Option<u64>,
    /// 手と手の間。
    pub gap: Gap,
    /// 開いた記録か、記録から再開する対局。`Some` なら対局の開始画面を省略する。
    pub initial_match: Option<Match>,
    /// 起動時に非公開情報を表示するか。
    pub show_hidden: bool,
    /// 再生用に開いたファイルの名前。それ以外は `None`。
    pub record_file_name: Option<String>,
    /// 開いた記録にDBで付いている名前。
    pub name: Option<String>,
}

/// 単体テスト用のウィンドウを開く。
#[cfg(test)]
mod test_window {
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
}
