//! gpui の対戦画面。人間が指す対局と、開いた記録を読むだけの対局を同じ画面で描く。
//!
//! [`PlayView`] が `cardsim-app` から盤面・ログ・合法手の表示データを取得する。
//! ボタンやキーの操作は `Session` に渡す。
//! GUIから `Game` やカードカタログを直接参照しない。
//!
//! | module      | 役割                                                                  |
//! | ----------- | --------------------------------------------------------------------- |
//! | [`play`]    | 対戦画面。状態（`PlayView`）、描くもの（`PlayScreen`）、描画          |
//! | [`art`]     | カード画像の読み込みと縮小（`ArtStore`）                              |
//! | `widgets`   | 画面の部品（観測対象の要素・カード画像・ツールチップ）                |
//! | [`ids`]     | テストと `gui-ctl` が選ぶ ASCII の `ElementId`                        |
//! | `palette`   | 明と暗の配色と、いまのテーマ                                          |
//! | `control`   | （機能 `control`）`gui-ctl` がウィンドウを操作する localhost のポート |
//!
//! 再生位置などの状態は `PlayView`、描画に渡すデータは `PlayScreen` が保持する。
//! 画面に出す文言は `cardsim_app` の [`cardsim_app::Labels`] から取る。

pub mod art;
pub mod ids;
mod palette;
pub mod play;
mod widgets;

/// 外部のプロセスがウィンドウを操作するポート（開発用）。
#[cfg(feature = "control")]
pub mod control;

pub use play::{PlayConfig, PlayOptions, PlayScreen, PlayView};

use cardsim_app::Theme;
use gpui_kit::component::{Theme as ComponentTheme, ThemeMode};
use gpui_kit::{App, KeyBinding};

/// ウィンドウの内側の大きさ（論理ピクセル）。
pub const WINDOW_SIZE: (f32, f32) = (1600., 1000.);

/// `--control` の既定のポート（開発用。`gui-ctl` は指定が無ければこれを使う）。
pub const DEFAULT_CONTROL_PORT: u16 = 7351;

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
        /// 始める前の画面へ戻る（Ctrl+N）。
        NewGame,
        /// 記録を保存する（Ctrl+S）。
        SaveRecord,
        /// ターンを終える（Ctrl+E）。
        EndTurn,
        /// 表示している盤面から、新しい乱数で続ける。
        ResumeFromHere,
        /// ウィンドウを閉じる（Alt+F4）。
        Quit,
        /// バージョン情報を通知欄に表示する。
        About,
        /// 明るいテーマにする。
        ThemeLight,
        /// 暗いテーマにする。
        ThemeDark,
        /// メニューを開く（Alt+F・Alt+G・Alt+V・Alt+H）。
        OpenFileMenu,
        OpenGameMenu,
        OpenViewMenu,
        OpenHelpMenu,
    ]
);

/// 画面のテーマを変える。配色と gpui-component の部品の色を揃える。
pub fn set_theme(theme: Theme, cx: &mut App) {
    cx.set_global(palette::CurrentTheme(theme));
    let mode = match theme {
        Theme::Light => ThemeMode::Light,
        Theme::Dark => ThemeMode::Dark,
    };
    ComponentTheme::change(mode, None, cx);
}

/// いまのテーマ。
pub fn theme(cx: &App) -> Theme {
    cx.global::<palette::CurrentTheme>().0
}

/// ウィンドウを開く前に1回呼ぶ。
/// gpui-component のテーマ・配色のグローバル状態・画面のキーバインドを設定する。
pub fn init(cx: &mut App) {
    gpui_kit::init(cx);
    set_theme(Theme::Light, cx);
    cx.bind_keys([
        KeyBinding::new("home", FirstStep, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("left", PreviousStep, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("right", NextStep, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("end", LastStep, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("escape", CancelSelection, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("h", ToggleHidden, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("ctrl-n", NewGame, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("ctrl-s", SaveRecord, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("ctrl-e", EndTurn, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("alt-f4", Quit, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("alt-f", OpenFileMenu, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("alt-g", OpenGameMenu, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("alt-v", OpenViewMenu, Some(PLAY_KEY_CONTEXT)),
        KeyBinding::new("alt-h", OpenHelpMenu, Some(PLAY_KEY_CONTEXT)),
    ]);
}
