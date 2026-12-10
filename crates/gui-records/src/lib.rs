//! 記録の画面。保存した対局の一覧を出し、選んだ記録の詳細を出し、盤面検証で開く。
//!
//! | 役割                                             | 実装                                           |
//! | ------------------------------------------------ | ---------------------------------------------- |
//! | 一覧・選択・開く・取り込みの状態                 | [`RecordsView`]                                |
//! | 一覧の行と詳細の表示データ                   | [`RecordsScreen`]                              |
//! | 表示データから gpui の要素を作る                 | `impl Render` と各ファイルの `panel`           |
//! | クリック・キーから操作を選ぶ                     | `press_row`・`move_selection`・`open_selected` |
//! | 枠に渡すもの（メニュー・ステータスバー）         | `in_frame.rs`                                  |
//!
//! 記録を開くのは `cardsim-app` の [`cardsim_app::open_record`] で、成功したら枠の `Shared::requests` に預ける。
//! この画面は盤面検証の型を知らない。
//! 席・勝敗・並びの判断は `cardsim-app` が持つ。

use gpui_kit::{App, KeyBinding};

mod band;
#[cfg(feature = "control")]
mod control;
pub mod ids;
mod in_frame;
mod input;
mod layout;
mod list;
mod screen;
mod summary;
mod toolbar;
mod view;

pub use screen::{RecordRow, RecordSeatCells, RecordsScreen};
pub use view::{Band, RecordsView};

/// 部品が描くのに使う、画面に共通のもの。`render` の始めに1つ作り、部品へ値で渡す。
#[derive(Clone, Copy)]
pub(crate) struct RecordsUi {
    pub palette: &'static cardsim_gui_parts::palette::Palette,
    pub labels: cardsim_app::Labels,
}

/// 記録の画面のキーコンテキスト。下のキーバインドはこのコンテキストで有効。
pub const RECORDS_KEY_CONTEXT: &str = "Records";

gpui_kit::actions!(
    records,
    [
        /// 一覧の次の行を選ぶ（↓）。
        NextRow,
        /// 一覧の前の行を選ぶ（↑）。
        PreviousRow,
        /// 一覧の先頭の行を選ぶ（Home）。
        FirstRow,
        /// 一覧の末尾の行を選ぶ（End）。
        LastRow,
        /// 選んだ記録を盤面検証で開く（Enter）。
        OpenRecord,
        /// `.kamo` を取り込む。
        ImportKamo,
    ]
);

/// 画面のキーを登録する。ウィンドウを開く前に1回呼ぶ。
pub fn register(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("down", NextRow, Some(RECORDS_KEY_CONTEXT)),
        KeyBinding::new("up", PreviousRow, Some(RECORDS_KEY_CONTEXT)),
        KeyBinding::new("home", FirstRow, Some(RECORDS_KEY_CONTEXT)),
        KeyBinding::new("end", LastRow, Some(RECORDS_KEY_CONTEXT)),
        KeyBinding::new("enter", OpenRecord, Some(RECORDS_KEY_CONTEXT)),
    ]);
}
