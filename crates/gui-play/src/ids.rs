//! 画面の `ElementId`。テストと `gui-ctl` が選ぶ名前。
//!
//! 決まり：
//! - ASCIIの小文字で、語を `-` でつなぐ：`play-next`、`board-first-2`。
//! - 画面自身の操作は画面の名前で始める（`play-…`）。盤面の場所は席とスロットの名前で書く（`leader-first`、`board-second-0`、`hand-first-3`）。
//! - 繰り返す要素は番号を名前の最後に入れる（`play-step-12`）。下の関数が作る。
//!   関数は `ElementId` を返す（`window.find` が文字列で受けるのは `'static` なときだけ）。画面に出す日本語の文字で選ばない。
//!   部品が付ける id（`("table-row", n)` は表の見出しと本体で重なる）も使わない。
//! - ここに並ぶ id は1フレームの中で一意。重複すると `window.find` がパニックする。

use cardsim_app::Seat;
pub use cardsim_gui_parts::id;
use gpui_kit::ElementId;

/// ツールバーの再生の操作：最初の手へ・1手戻る・1手進む・最後の手へ。
pub const PLAY_FIRST: &str = "play-first";
pub const PLAY_PREVIOUS: &str = "play-prev";
pub const PLAY_NEXT: &str = "play-next";
pub const PLAY_LAST: &str = "play-last";
/// 対戦ログの欄の下の再生の操作（ツールバーと同じ働き）。
pub const PLAY_LOG_FIRST: &str = "play-log-first";
pub const PLAY_LOG_PREVIOUS: &str = "play-log-prev";
pub const PLAY_LOG_NEXT: &str = "play-log-next";
pub const PLAY_LOG_LAST: &str = "play-log-last";
/// ツールバーのターン終了。
pub const PLAY_TOOL_END_TURN: &str = "play-tool-end-turn";
/// 右のカード情報の欄。
pub const PLAY_INFO: &str = "play-info";
/// 中央の盤面の欄。場の行とカードの外をクリックすると選択を解く。
pub const PLAY_FIELD: &str = "play-field";
/// 盤面の欄の行と行の間の空いた所。
pub const PLAY_FIELD_GAP: &str = "play-field-gap";
/// ツールバーの手の位置。`value` は表示文字列。
pub const PLAY_POSITION: &str = "play-position";
/// 下の思考の候補の欄。
pub const PLAY_THINK: &str = "play-think";
/// 思考の候補の並び。候補が多ければスクロールする。
pub const PLAY_THOUGHT: &str = "play-thought";
/// 左のプレイ・墓場の一覧。
pub const PLAY_LIST: &str = "play-list";

/// 左のタブ。0＝自分のプレイ、1＝自分の墓場、2＝相手のプレイ、3＝相手の墓場。
pub fn play_tab(index: usize) -> ElementId {
    id(format!("play-tab-{index}"))
}

/// `first` / `second`。
pub fn seat(seat: Seat) -> &'static str {
    match seat {
        Seat::First => "first",
        Seat::Second => "second",
    }
}

/// プレイヤーのリーダー情報の表示領域（ライフ・PP・EP・クレスト・信仰）。
pub fn leader(of: Seat) -> ElementId {
    id(format!("leader-{}", seat(of)))
}

/// 場のカード。スロットで指す（0は最も古い）。
pub fn board(of: Seat, slot: usize) -> ElementId {
    id(format!("board-{}-{slot}", seat(of)))
}

/// 手札のカード。場所で指す（0は左端）。
pub fn hand(of: Seat, slot: usize) -> ElementId {
    id(format!("hand-{}-{slot}", seat(of)))
}

/// 場全体（対戦画面で手札のカードを落としてプレイする所）。
pub fn field(of: Seat) -> ElementId {
    id(format!("field-{}", seat(of)))
}

/// 手札の段（枚数の表示とカードの並び）。裏と表で高さを変えない。
pub fn hand_row(of: Seat) -> ElementId {
    id(format!("hand-row-{}", seat(of)))
}

/// 盤面の場所の要素（リーダー・場のカード・手札・場全体）。
pub fn zone(zone: cardsim_app::Zone) -> ElementId {
    use cardsim_app::Place;
    match zone.place {
        Place::Leader => leader(zone.seat),
        Place::Board(slot) => board(zone.seat, slot),
        Place::Hand(slot) => hand(zone.seat, slot),
        Place::Field => field(zone.seat),
    }
}

/// 対戦画面のルート要素。キーボードフォーカスを持つ。
pub const PLAY: &str = "play";
/// タブの並びとタブの中身を入れる所。
pub const PLAY_TABS: &str = "play-tabs";
/// タブの並びの要素のIDの接頭辞。部品が `play-doc-tab-0` のようなIDを作る。
pub const TAB_PREFIX: &str = "play-doc";
/// 並びの `index` 番目のタブ。
pub fn play_doc_tab(index: usize) -> ElementId {
    id(format!("{TAB_PREFIX}-tab-{index}"))
}
/// 並びの `index` 番目のタブの、閉じるボタン。
pub fn play_doc_tab_close(index: usize) -> ElementId {
    id(format!("{TAB_PREFIX}-tab-close-{index}"))
}
/// 並びの `index` 番目のタブの、保存していない印。
pub fn play_doc_tab_unsaved(index: usize) -> ElementId {
    id(format!("{TAB_PREFIX}-tab-unsaved-{index}"))
}
/// タブを足すボタン。
pub const PLAY_DOC_ADD: &str = "play-doc-add";
/// 名前を編集しているタブの入力欄。
pub const TAB_EDIT: &str = "play-doc-tab-edit";
/// 対局を始める。
pub const PLAY_START: &str = "play-start";
/// 人間が先攻を操作する。
pub const PLAY_HUMAN_FIRST: &str = "play-human-first";
/// 人間が後攻を操作する。
pub const PLAY_HUMAN_SECOND: &str = "play-human-second";
/// 人間が両方の席を操作する。
pub const PLAY_HUMAN_BOTH: &str = "play-human-both";
/// seed を1減らす。
pub const PLAY_SEED_DOWN: &str = "play-seed-down";
/// seed を1増やす。
pub const PLAY_SEED_UP: &str = "play-seed-up";
/// seed の表示。`value` は表示文字列。
pub const PLAY_SEED: &str = "play-seed";
/// 対局画面のステータスバーの seed。
pub const PLAY_SEED_VALUE: &str = "play-seed-value";
/// 手番または対局結果の表示。`value` は表示文字列。
pub const PLAY_PHASE: &str = "play-phase";
/// 保存結果・エラーの通知。`value` は表示文字列。
pub const PLAY_NOTICE: &str = "play-notice";
/// 相手のCPUの思考状況の表示。`value` は表示文字列。
pub const PLAY_STATUS: &str = "play-status";
/// 対局画面のステータスバーに出す相手のCPUの呼び名。`value` は表示文字列。
pub const PLAY_OPPONENT: &str = "play-opponent";
/// 新しい対局（始める前の画面へ）。
pub const PLAY_NEW: &str = "play-new";
/// 記録を保存する。
pub const PLAY_SAVE: &str = "play-save";
/// 非公開情報を表示（両方の手札を表にする開発用の切り替え）。
pub const PLAY_TOGGLE_HIDDEN: &str = "play-toggle-hidden";
/// 選んだカードの行動の一覧。
pub const PLAY_ACTIONS: &str = "play-actions";
/// 対戦ログ。
pub const PLAY_LOG: &str = "play-log";

/// デッキの選択。席と、利用者のDBのデッキの一覧（`id` の昇順）の中の位置。
pub fn play_deck(of: Seat, index: usize) -> ElementId {
    id(format!("play-deck-{}-{index}", seat(of)))
}

/// 相手のCPUの選択（`greedy`・`random`）。
pub fn play_agent(name: &str) -> ElementId {
    id(format!("play-agent-{name}"))
}

/// 相手の着手間隔の選択（ミリ秒）。
pub fn play_delay(ms: u64) -> ElementId {
    id(format!("play-delay-{ms}"))
}

/// 選んだカードの行動。`Interaction::actions_from` の順。
pub fn play_action(index: usize) -> ElementId {
    id(format!("play-action-{index}"))
}

/// 盤面の外のボタン（`Interaction::buttons`）。
pub fn play_button(button: cardsim_app::Button) -> ElementId {
    use cardsim_app::Button;
    match button {
        Button::EndTurn => id("play-end-turn"),
        Button::ArmExtraPp => id("play-arm-extra-pp"),
        Button::DisarmExtraPp => id("play-disarm-extra-pp"),
        Button::Mode(index) => id(format!("play-mode-{index}")),
        Button::FuseDone => id("play-fuse-done"),
        Button::Mulligan => id("play-mulligan"),
    }
}

/// 思考の候補の行。表示の順。
pub fn play_candidate(index: usize) -> ElementId {
    id(format!("play-candidate-{index}"))
}

/// 対戦ログの、表示の行の添え字が `index` の行。0は対戦開始。
pub fn play_step(index: usize) -> ElementId {
    id(format!("play-step-{index}"))
}

/// 左のプレイ・墓場の一覧の行。一覧の並びの番号で指す（同じ名前とコストのカードが並んでも重ならない）。
pub fn play_list_row(index: usize) -> ElementId {
    id(format!("play-list-row-{index}"))
}
