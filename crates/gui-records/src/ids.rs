//! 記録の画面の要素の `ElementId`。`records-` で始める。

use cardsim_gui_parts::id;
use gpui_kit::ElementId;

/// 画面の中身の全体。キーはここで受ける。
pub const RECORDS: &str = "records";
/// ツールバー。
pub const RECORDS_TOOLBAR: &str = "records-toolbar";
/// ツールバーの「記録を開く」。
pub const RECORDS_OPEN: &str = "records-open";
/// ツールバーの「.kamo を取り込む」。
pub const RECORDS_IMPORT: &str = "records-import";
/// 一覧の箱（スクロールする所）。
pub const RECORDS_LIST: &str = "records-list";
/// 一覧の列の見出しの行。
pub const RECORDS_HEADER: &str = "records-header";
/// 記録が1件も無いときに一覧の所へ出す文。
pub const RECORDS_EMPTY: &str = "records-empty";
/// 詳細の欄。
pub const RECORDS_SUMMARY: &str = "records-summary";
/// 詳細の、記録を選んでいないときの文。
pub const RECORDS_CHOOSE: &str = "records-choose";
/// 帯。
pub const RECORDS_BAND: &str = "records-band";
/// 一覧を読めない帯。
pub const RECORDS_READ_BAND: &str = "records-read-band";
/// 一覧を読めない帯の「もう一度読む」。
pub const RECORDS_RETRY: &str = "records-retry";
/// 帯の閉じるボタン。
pub const RECORDS_BAND_CLOSE: &str = "records-band-close";
/// ステータスバーの記録の件数。
pub const RECORDS_COUNT: &str = "records-count";
/// ステータスバーの取り込みの結果。
pub const RECORDS_IMPORTED: &str = "records-imported";

/// 一覧の `index` 番目の行。
pub fn row(index: usize) -> ElementId {
    id(format!("records-row-{index}"))
}

/// 詳細の `index` 番目の行。
pub fn summary_line(index: usize) -> ElementId {
    id(format!("records-summary-{index}"))
}
