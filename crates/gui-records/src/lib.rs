//! 記録の画面。保存した対局の一覧を出し、選んだ記録の詳細を出し、対局検証で開く。
//!
//! | 役割                                             | 実装                                           |
//! | ------------------------------------------------ | ---------------------------------------------- |
//! | 一覧・選択・開く・取り込みの状態                 | [`RecordsView`]                                |
//! | 一覧の行と詳細の表示データ                   | [`RecordsScreen`]                              |
//! | 表示データから gpui の要素を作る                 | `impl Render` と各ファイルの `panel`           |
//! | クリック・キーから操作を選ぶ                     | `press_row`・`open_selected`                   |
//! | 枠に渡すもの（メニュー・ステータスバー）         | `in_frame.rs`                                  |
//!
//! 記録を開くのは `cardsim-app` の [`cardsim_app::open_record`] で、成功したら枠の `Shared::requests` に預ける。
//! この画面は対局検証の型を知らない。
//! 席・勝敗・並びの判断は `cardsim-app` が持つ。

use gpui_kit::{App, KeyBinding, NoAction};

mod band;
mod batch;
mod batch_panel;
mod columns;
#[cfg(feature = "control")]
mod control;
mod edit;
mod exporting;
mod fields;
mod filter;
mod filtering;
pub mod ids;
mod importing;
mod in_frame;
mod input;
mod layout;
mod list;
mod screen;
mod selection;
mod summary;
mod table;
mod toolbar;
mod trash;
mod trash_panel;
mod view;

pub use edit::PlayerPick;
pub use screen::{
    BulkDeck, BulkPanel, BulkVersion, FilterField, FilterItem, FilterKind, FilterPanel, FilterSlot,
    FilterValue, RecordDetail, RecordRow, RecordSeatCells, RecordSeatDetail, RecordsScreen,
    ScreenState, Selection, TrashPanel,
};
pub use view::{Band, BandLine, RecordsView};

/// 部品が描くのに使う、画面に共通のもの。`render` の始めに1つ作り、部品へ値で渡す。
#[derive(Clone, Copy)]
pub(crate) struct RecordsUi {
    pub palette: &'static cardsim_gui_parts::palette::Palette,
    pub labels: cardsim_app::Labels,
}

/// 記録の画面のキーコンテキスト。下のキーバインドはこのコンテキストで有効。
pub const RECORDS_KEY_CONTEXT: &str = "Records";

/// 一覧の表のキーコンテキスト。`DataTable` は部品が付ける名前で、`Records` の中に絞ってほかの画面の表には効かせない。
const RECORDS_TABLE_KEY_CONTEXT: &str = "Records > DataTable";

/// 詳細の欄のキーコンテキスト。一覧のキーを詳細の入力欄に効かせない。
pub const RECORDS_DETAIL_KEY_CONTEXT: &str = "RecordsDetail";

gpui_kit::actions!(
    records,
    [
        /// 選んだ記録を対局検証で開く（Enter。一覧にフォーカスがあるときだけ）。
        OpenRecord,
        /// `.kamo` を取り込む。
        ImportKamo,
        /// 選んだ記録を `.kamo` に書き出す。1件なら保存先を、2件以上ならフォルダを選ぶ。
        ExportRecords,
        /// 全部の列の幅を既定に戻し、設定から列の幅の行を消す。
        ResetColumnWidths,
        /// 詳細の欄でEscを押した。書きかけの名前（記録の名前か新しいプレイヤーの名前）を取り消すか、一覧へフォーカスを戻す。
        EscapeDetail,
        /// 絞り込みの欄を開くか畳む。メニューの「表示(V)」の「絞り込みの欄」から。
        ToggleFilter,
        /// 絞り込みに適合する行を全部選ぶ（Ctrl＋A。一覧にフォーカスがあるときだけ）。
        SelectAllRecords,
        /// 修飾なしの↑。動く端から1行上を選ぶ。
        MoveUp,
        /// 修飾なしの↓。動く端から1行下を選ぶ。
        MoveDown,
        /// Shift＋↑。起点はそのままで、動く端を1行上へ動かす。
        ExtendUp,
        /// Shift＋↓。起点はそのままで、動く端を1行下へ動かす。
        ExtendDown,
        /// 選んだ記録をごみ箱へ入れる（Delete。一覧にフォーカスがあるときだけ）。
        TrashRecords,
        /// 直前にごみ箱へ入れたひとまとまりを戻す（Ctrl＋Z。一覧にフォーカスがあるときだけ）。
        UndoTrash,
        /// 「記録(R)」メニューの「ごみ箱…」で、ごみ箱のダイアログを開く。
        OpenTrash,
    ]
);

/// 画面のキーを登録する。ウィンドウを開く前に1回呼ぶ。
pub fn register(cx: &mut App) {
    cx.bind_keys([
        // Enterは一覧の表にフォーカスがあるときだけ。入力欄から流れてきたEnterでは記録を開かない。
        KeyBinding::new("enter", OpenRecord, Some(RECORDS_TABLE_KEY_CONTEXT)),
        // 表は左右のキーで列を選ぶ。一覧では列を選ばないので、表のコンテキストで止める。
        KeyBinding::new("left", NoAction, Some(RECORDS_TABLE_KEY_CONTEXT)),
        KeyBinding::new("right", NoAction, Some(RECORDS_TABLE_KEY_CONTEXT)),
        // 複数の選択のキー。修飾キーつきのクリックはキーの割り当てでなく、行の要素から画面へ送る。
        KeyBinding::new("ctrl-a", SelectAllRecords, Some(RECORDS_TABLE_KEY_CONTEXT)),
        // 表の↑↓は表が選んだ1行から動くので、動く端から動かす画面の操作で置き換える。
        KeyBinding::new("up", MoveUp, Some(RECORDS_TABLE_KEY_CONTEXT)),
        KeyBinding::new("down", MoveDown, Some(RECORDS_TABLE_KEY_CONTEXT)),
        KeyBinding::new("shift-up", ExtendUp, Some(RECORDS_TABLE_KEY_CONTEXT)),
        KeyBinding::new("shift-down", ExtendDown, Some(RECORDS_TABLE_KEY_CONTEXT)),
        // ごみ箱へ入れるキーと元に戻すキーは、一覧にフォーカスがあるときだけ効く。
        // 詳細の入力欄のDeleteとCtrl＋Zは入力欄のもので、記録は変えない。
        KeyBinding::new("delete", TrashRecords, Some(RECORDS_TABLE_KEY_CONTEXT)),
        KeyBinding::new("ctrl-z", UndoTrash, Some(RECORDS_TABLE_KEY_CONTEXT)),
        // 詳細の中のEscは、書きかけの名前を取り消すか、一覧へフォーカスを戻す。
        KeyBinding::new("escape", EscapeDetail, Some(RECORDS_DETAIL_KEY_CONTEXT)),
    ]);
}
