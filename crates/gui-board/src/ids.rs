//! 盤面の `ElementId`。テストと `gui-ctl` が選ぶ名前。
//!
//! 盤面の場所は席とスロットの名前で書く（`leader-first`、`board-second-0`、`hand-first-3`）。
//! 盤面は1フレームに1つだけ描く。2つ描くとIDが重複し、`window.find` がパニックする。

use cardsim_app::{Place, Seat, Zone};
use cardsim_gui_parts::id;
use gpui_kit::ElementId;

/// 盤面全体。余白をクリックすると選択を解除する。
pub const PLAY_FIELD: &str = "play-field";
/// 自分の場と相手の場の間の余白。
pub const PLAY_FIELD_GAP: &str = "play-field-gap";

/// 席の名前（`first` / `second`）。
pub fn seat(seat: Seat) -> &'static str {
    match seat {
        Seat::First => "first",
        Seat::Second => "second",
    }
}

/// 右の列の丸。「ターン終了」など、いま指せるかを示す。
pub const TURN_DISC: &str = "board-turn-disc";
/// 終局の勝敗と理由の札。
pub const RESULT: &str = "board-result";

/// リーダーに掛かっている効果の札。1つも無ければ出さない。
pub fn leader_tags(of: Seat) -> ElementId {
    id(format!("leader-tags-{}", seat(of)))
}

/// PPの箱。
pub fn pp(of: Seat) -> ElementId {
    id(format!("pp-{}", seat(of)))
}

/// 「PP+1」のボタン。
pub fn extra_pp(of: Seat) -> ElementId {
    id(format!("extra-pp-{}", seat(of)))
}

/// デッキの山。
pub fn deck(of: Seat) -> ElementId {
    id(format!("deck-{}", seat(of)))
}

/// 手札・デッキ・墓場の枚数の箱と、クラスの要の数。
pub fn counts(of: Seat) -> ElementId {
    id(format!("counts-{}", seat(of)))
}

/// 低い窓で `counts` の代わりに出すまとめ。
pub fn compact_counts(of: Seat) -> ElementId {
    id(format!("counts-compact-{}", seat(of)))
}

/// クレストか【信仰】の丸。番号は付いた順。
pub fn crest(of: Seat, slot: usize) -> ElementId {
    id(format!("crest-{}-{slot}", seat(of)))
}

/// 手札の札の元の場所。隠れた札が下へ出ても動かない。
pub(crate) fn hand_slot(of: Seat, slot: usize) -> ElementId {
    id(format!("hand-slot-{}-{slot}", seat(of)))
}

/// リーダーの体力の帯。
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

/// 場全体（手札のカードを落としてプレイする所）。
pub fn field(of: Seat) -> ElementId {
    id(format!("field-{}", seat(of)))
}

/// 手札の段（カードを並べる所）。裏と表で高さを変えない。
pub fn hand_row(of: Seat) -> ElementId {
    id(format!("hand-row-{}", seat(of)))
}

/// 盤面の場所の要素（リーダー・場のカード・手札・場全体）。
pub fn zone(zone: Zone) -> ElementId {
    match zone.place {
        Place::Leader => leader(zone.seat),
        Place::Board(slot) => board(zone.seat, slot),
        Place::Hand(slot) => hand(zone.seat, slot),
        Place::Field => field(zone.seat),
    }
}
