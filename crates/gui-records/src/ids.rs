//! 記録の画面の要素の `ElementId`。`records-` で始める。

use cardsim_app::{FilterPeriod, PlayerFilter, PlayerId};
use cardsim_gui_parts::id;
use gpui_kit::ElementId;

use crate::{FilterValue, PlayerPick};

/// 画面の中身の全体。キーはここで受ける。
pub const RECORDS: &str = "records";
/// ツールバー。
pub const RECORDS_TOOLBAR: &str = "records-toolbar";
/// ツールバーの「記録を開く」。
pub const RECORDS_OPEN: &str = "records-open";
/// ツールバーの「.kamo を取り込む」。
pub const RECORDS_IMPORT: &str = "records-import";
/// ツールバーの「書き出す」。
pub const RECORDS_EXPORT: &str = "records-export";
/// ツールバーの「ごみ箱へ」。
pub const RECORDS_TRASH: &str = "records-trash";
/// ごみ箱のダイアログ。`widgets::modal` が暗い覆いをこのIDで作る。
pub const RECORDS_TRASH_DIALOG: &str = "records-trash-dialog";
/// ごみ箱のダイアログの箱。`widgets::modal` がダイアログのIDに `-box` を付けて作る。
pub const RECORDS_TRASH_BOX: &str = "records-trash-dialog-box";
/// ごみ箱のダイアログの✕。`widgets::modal` がダイアログのIDに `-close` を付けて作る。
pub const RECORDS_TRASH_CLOSE: &str = "records-trash-dialog-close";
/// ごみ箱のダイアログの「元に戻す」。
pub const RECORDS_TRASH_RESTORE: &str = "records-trash-restore";
/// ごみ箱のダイアログの「完全に削除…」。
pub const RECORDS_TRASH_DELETE: &str = "records-trash-delete";
/// ごみ箱のダイアログの「ごみ箱を空にする…」。
pub const RECORDS_TRASH_EMPTY: &str = "records-trash-empty";
/// ごみ箱のダイアログの「閉じる」。
pub const RECORDS_TRASH_DONE: &str = "records-trash-done";
/// ごみ箱のダイアログの、誤りの帯。ごみ箱を読めなかった理由と、操作の失敗をまとめる。
pub const RECORDS_TRASH_BAND: &str = "records-trash-band";
/// ごみ箱が空のときにダイアログに出す文。
pub const RECORDS_TRASH_EMPTY_LIST: &str = "records-trash-empty-list";
/// ごみ箱の表。見出しと行を一緒に横にスクロールする。
pub const RECORDS_TRASH_TABLE: &str = "records-trash-table";
/// ごみ箱の表の見出し行。縦には流れない。
pub const RECORDS_TRASH_HEAD: &str = "records-trash-head";
/// ごみ箱の表で記録の行を縦にスクロールする領域。
pub const RECORDS_TRASH_ROWS: &str = "records-trash-rows";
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
/// ステータスバーの、選んでいる記録の数。
pub const RECORDS_SELECTION: &str = "records-selection";
/// ステータスバーの取り込みの結果。
pub const RECORDS_IMPORTED: &str = "records-imported";
/// ステータスバーの書き出しの結果。
pub const RECORDS_EXPORTED: &str = "records-exported";
/// ステータスバーの、ごみ箱へ入れた結果。
pub const RECORDS_TRASHED: &str = "records-trashed";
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
/// まとめて直す欄の、対戦の種類の選ぶ欄。
pub const RECORDS_BULK_KIND: &str = "records-bulk-kind";
/// まとめて直す欄の、自分のデッキの選ぶ欄。
pub const RECORDS_BULK_DECK: &str = "records-bulk-deck";
/// まとめて直す欄の、自分のデッキの版の選ぶ欄。
pub const RECORDS_BULK_VERSION: &str = "records-bulk-version";
/// まとめて直す欄の、タグを足す入力欄。
pub const RECORDS_BULK_TAG_INPUT: &str = "records-bulk-tag";
/// まとめて直す欄の「書き出す」。
pub const RECORDS_BULK_EXPORT: &str = "records-bulk-export";
/// まとめて直す欄の「ごみ箱へ」。
pub const RECORDS_BULK_TRASH: &str = "records-bulk-trash";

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

/// ごみ箱のダイアログの `index` 番目の行。
pub fn trash_row(index: usize) -> ElementId {
    id(format!("records-trash-row-{index}"))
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

/// 選択欄 `field` の値 `value` を指すメニュー項目のID。
/// 値の名前には種類の語や値のIDを使い、ラベルや並び順は使わない。
pub fn select_item(field: &str, value: &str) -> ElementId {
    id(format!("{field}-item-{value}"))
}

/// 記録の詳細でプレイヤーを選ぶときの値の名前。
pub fn player_pick_value(pick: PlayerPick) -> String {
    match pick {
        PlayerPick::None => "none".to_string(),
        PlayerPick::SelfSeat => "self".to_string(),
        PlayerPick::Player(PlayerId::UNKNOWN) => "unknown".to_string(),
        PlayerPick::Player(player) => player.raw().to_string(),
        PlayerPick::NewName => "new".to_string(),
    }
}

/// 絞り込みメニューの値の名前。「すべて」は `none`。
/// メニューに出ない条件（札・タグ・「自分が未設定」）は `None`。
pub fn filter_value(value: &FilterValue) -> Option<String> {
    let name = match value {
        FilterValue::Player(player) => match player {
            None => "none".to_string(),
            Some(PlayerFilter::SelfSeat) => "self".to_string(),
            Some(PlayerFilter::Unknown) => "unknown".to_string(),
            Some(PlayerFilter::Named(player)) => player.raw().to_string(),
        },
        FilterValue::Deck(deck) => {
            deck.map_or_else(|| "none".to_string(), |deck| deck.raw().to_string())
        }
        FilterValue::Environment(environment) => {
            environment.map_or_else(|| "none".to_string(), |environment| environment.to_string())
        }
        FilterValue::Period(period) => match period {
            None => "none",
            Some(FilterPeriod::Week) => "week",
            Some(FilterPeriod::Month) => "month",
            Some(FilterPeriod::Quarter) => "quarter",
        }
        .to_string(),
        FilterValue::Kind(_)
        | FilterValue::OpponentClass(_)
        | FilterValue::Tag(_)
        | FilterValue::NeedsSelf => return None,
    };
    Some(name)
}

/// 詳細の `index` 番目のタグの、外すボタン。
pub fn tag_remove(index: usize) -> String {
    format!("records-tag-remove-{index}")
}

/// 詳細の `index` 番目のタグの候補。
pub fn tag_suggestion(index: usize) -> ElementId {
    id(format!("records-tag-suggestion-{index}"))
}

/// まとめて直す欄の、`index` 番目の事実。
pub fn bulk_fact(index: usize) -> ElementId {
    id(format!("records-bulk-fact-{index}"))
}

/// まとめて直す欄の、`index` 番目のタグを外すボタン。
pub fn bulk_tag_remove(index: usize) -> String {
    format!("records-bulk-tag-remove-{index}")
}
