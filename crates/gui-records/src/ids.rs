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
/// 記録が1件も無いときに一覧の所へ出す文。
pub const RECORDS_EMPTY: &str = "records-empty";
/// 詳細の欄（キーの割り当てと、マウスの伝播を止める範囲）。
pub const RECORDS_DETAIL: &str = "records-detail";
/// 詳細の、記録を選んでいないときの文。
pub const RECORDS_CHOOSE: &str = "records-choose";
/// 詳細のスクロールする中身。
pub const RECORDS_SUMMARY: &str = "records-summary";
/// 詳細の名前の入力欄。
pub const RECORDS_NAME_INPUT: &str = "records-name";
/// 詳細のタグを足す入力欄。
pub const RECORDS_TAG_INPUT: &str = "records-tag";
/// 詳細のメモの入力欄。
pub const RECORDS_MEMO_INPUT: &str = "records-memo";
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
/// ステータスバーの、絞り込んだ後の件数。条件が効いているときだけ出す。
pub const RECORDS_FILTERED: &str = "records-filtered";
/// ステータスバーの取り込みの結果。
pub const RECORDS_IMPORTED: &str = "records-imported";
/// 絞り込みの欄の、見出しより下の中身。欄を開いているときだけ描く。
pub const RECORDS_FILTER: &str = "records-filter";
/// 絞り込みの欄の、畳むボタン。
pub const RECORDS_FILTER_FOLD: &str = "records-filter-fold";
/// 畳んだ絞り込みの帯。
pub const RECORDS_FILTER_STRIP: &str = "records-filter-strip";
/// 効いている条件をすべて外す。
pub const RECORDS_FILTER_CLEAR: &str = "records-filter-clear";
/// 絞り込みのプレイヤーの欄。
pub const RECORDS_FILTER_PLAYER: &str = "records-filter-player";
/// 絞り込みの自分のデッキの欄。
pub const RECORDS_FILTER_DECK: &str = "records-filter-deck";
/// 絞り込みの環境の欄。
pub const RECORDS_FILTER_ENVIRONMENT: &str = "records-filter-environment";
/// 絞り込みの期間の欄。
pub const RECORDS_FILTER_PERIOD: &str = "records-filter-period";
/// 絞り込みの「自分が未設定」の行。
pub const RECORDS_FILTER_NEEDS_SELF: &str = "records-filter-needs-self";
/// 条件に適合する記録が無いときに一覧に出す文。
pub const RECORDS_NO_MATCHES: &str = "records-no-matches";

/// 絞り込みの対戦の種類の `index` 番目の札。
pub fn filter_kind(index: usize) -> ElementId {
    id(format!("records-filter-kind-{index}"))
}

/// 絞り込みの相手のクラスの `index` 番目の札。
pub fn filter_class(index: usize) -> ElementId {
    id(format!("records-filter-class-{index}"))
}

/// 絞り込みのタグの一覧の `index` 番目の行。最後は「タグなし」。
pub fn filter_tag(index: usize) -> ElementId {
    id(format!("records-filter-tag-{index}"))
}

/// 新しいプレイヤーの入力欄（先攻・後攻の順）。
pub const NEW_PLAYER_INPUTS: [&str; 2] = ["records-new-player-0", "records-new-player-1"];

/// 一覧の `index` 番目の行。
pub fn row(index: usize) -> ElementId {
    id(format!("records-row-{index}"))
}

/// 詳細の `index` 番目の事実。
pub fn summary_line(index: usize) -> ElementId {
    id(format!("records-summary-{index}"))
}

/// 詳細の `seat` 番目の席の、プレイヤーの選ぶ欄。
pub fn seat_player(seat: usize) -> String {
    format!("records-seat-{seat}-player")
}

/// 詳細の `seat` 番目の席の、デッキの選ぶ欄。
pub fn seat_deck(seat: usize) -> String {
    format!("records-seat-{seat}-deck")
}

/// 詳細の `seat` 番目の席の、デッキの版の選ぶ欄。
pub fn seat_version(seat: usize) -> String {
    format!("records-seat-{seat}-version")
}

/// 詳細の対戦の種類の選ぶ欄。
pub const RECORDS_KIND: &str = "records-kind";

/// 詳細の新しいプレイヤーの入力欄。
pub fn new_player_input(seat: usize) -> &'static str {
    NEW_PLAYER_INPUTS[seat]
}

/// 詳細の `index` 番目のタグの、外すボタン。
pub fn tag_remove(index: usize) -> String {
    format!("records-tag-remove-{index}")
}

/// 詳細の `index` 番目のタグの候補。
pub fn tag_suggestion(index: usize) -> ElementId {
    id(format!("records-tag-suggestion-{index}"))
}
