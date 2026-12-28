//! 画面の `ElementId`。テストと `gui-ctl` が選ぶ名前。
//!
//! 決まり：
//! - ASCIIの小文字で、語を `-` でつなぐ：`play-next`、`board-first-2`。
//! - 画面自身の操作は画面の名前で始める（`play-…`）。盤面の場所の名前は [`cardsim_gui_board::ids`] が持つ。
//! - 繰り返す要素は番号を名前の最後に入れる（`play-step-12`）。下の関数が作る。
//!   関数は `ElementId` を返す（`window.find` が文字列で受けるのは `'static` なときだけ）。画面に出す日本語の文字で選ばない。
//!   部品が付ける id（`("table-row", n)` は表の見出しと本体で重なる）も使わない。
//! - ここに並ぶ id は1フレームの中で一意。重複すると `window.find` がパニックする。

use cardsim_app::DeckId;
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
/// 左の列のカード情報の欄。
pub const PLAY_INFO: &str = "play-info";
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
/// 左右の枠に対応するIDの末尾（0が左）。
const SIDES: [&str; 2] = ["own", "opponent"];
/// 枠 `side` のデッキの名前。押すと一覧が開く。
pub fn play_change(side: usize) -> ElementId {
    id(format!("play-change-{}", SIDES[side]))
}
/// 枠 `side` のCPUの名前。押すと一覧が開く。
pub fn play_cpu(side: usize) -> ElementId {
    id(format!("play-cpu-{}", SIDES[side]))
}
/// 枠 `side` のデッキで始められない理由を示す帯。
pub fn play_trouble(side: usize) -> ElementId {
    id(format!("play-trouble-{}", SIDES[side]))
}
/// 枠 `side` のコスト曲線。`value` は段ごとの枚数。
pub fn play_curve(side: usize) -> ElementId {
    id(format!("play-curve-{}", SIDES[side]))
}
/// 枠 `side` に出す、デッキ `deck` のカードの一覧。
pub fn play_cards(side: usize, deck: DeckId) -> ElementId {
    id(format!("play-cards-{}-{deck}", SIDES[side]))
}
/// 枠 `side` のカードの行。
pub fn play_card(side: usize, index: usize) -> String {
    format!("play-card-{}-{index}", SIDES[side])
}
/// 枠 `side` の席の呼び名。`value` は表示文字列。
pub fn play_seat(side: usize) -> ElementId {
    id(format!("play-seat-{}", SIDES[side]))
}
/// 枠 `side` のクラス・判定・枚数の行。`value` は表示文字列。
pub fn play_judgment(side: usize) -> ElementId {
    id(format!("play-judgment-{}", SIDES[side]))
}
/// デッキの一覧。
pub const PLAY_DECK_PICKER: &str = "play-deck-picker";
/// CPUの一覧。
pub const PLAY_CPU_PICKER: &str = "play-cpu-picker";
/// デッキ一覧の検索欄。
pub const PLAY_DECK_SEARCH: &str = "play-deck-search";
/// 使用不可のデッキをまとめて畳んだ行。
pub const PLAY_DECK_UNUSABLE: &str = "play-deck-unusable";
/// 左右のデッキを入れ替える。
pub const PLAY_SWAP: &str = "play-swap";
/// 対戦の形：CPUと対戦。
pub const PLAY_HUMAN_ONE: &str = "play-human-one";
/// 対戦の形：全て手動。
pub const PLAY_HUMAN_BOTH: &str = "play-human-both";
/// 対戦の形：CPU同士。
pub const PLAY_HUMAN_NONE: &str = "play-human-none";
/// 自分の手番：ランダム。
pub const PLAY_ORDER_RANDOM: &str = "play-order-random";
/// 自分の手番：先攻。
pub const PLAY_ORDER_FIRST: &str = "play-order-first";
/// 自分の手番：後攻。
pub const PLAY_ORDER_SECOND: &str = "play-order-second";
/// シードの入力欄。
pub const PLAY_SEED: &str = "play-seed";
/// シードを振り直す。
pub const PLAY_SEED_RANDOM: &str = "play-seed-random";
/// 形式の欄。
pub const PLAY_FORMAT: &str = "play-format";
/// 環境の欄。
pub const PLAY_ENVIRONMENT: &str = "play-environment-choice";
/// デッキが1つも無いときの画面。
pub const PLAY_SETUP_EMPTY: &str = "play-setup-empty";
/// デッキを読み込む。
pub const PLAY_EMPTY_IMPORT: &str = "play-empty-import";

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
/// 非公開情報を表示している間だけ、ステータスバーに出る。
pub const PLAY_HIDDEN_SHOWN: &str = "play-hidden-shown";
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
/// マリガンの間、対戦ログの代わりに出すデッキの残り。
pub const PLAY_DECK_LEFT: &str = "play-deck-left";

/// デッキの一覧の行。
pub fn play_deck(deck: DeckId) -> ElementId {
    id(format!("play-deck-{deck}"))
}

/// 相手のCPUの選択（`greedy`・`random`）。
pub fn play_agent(name: &str) -> ElementId {
    id(format!("play-agent-{name}"))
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

/// デッキの残りの行。並びの番号で指す。
pub fn deck_left(index: usize) -> ElementId {
    id(format!("play-deck-left-{index}"))
}

/// 左のプレイ・墓場の一覧の行。一覧の並びの番号で指す（同じ名前とコストのカードが並んでも重ならない）。
pub fn play_list_row(index: usize) -> ElementId {
    id(format!("play-list-row-{index}"))
}
