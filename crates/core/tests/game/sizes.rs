//! 型の大きさ（盤面をコピーする速さに効く）。

use cardsim_core::{Deck, Game, ReserveCard, ReserveState, Unit};
use std::mem::size_of;

#[test]
fn a_reserve_card_stays_80_bytes() {
    assert_eq!(size_of::<ReserveCard>(), 80);
}

/// コスト変更の永続の分と席ごとの分は `Timed<i32>` にまとめて持つ。
#[test]
fn a_reserve_state_stays_72_bytes() {
    assert_eq!(size_of::<ReserveState>(), 72);
}

/// 攻撃力とキーワードはそれぞれ正と現在の値の写しを持つ。
#[test]
fn a_unit_stays_104_bytes() {
    assert_eq!(size_of::<Unit>(), 104);
}

#[test]
fn the_game_stays_864_bytes() {
    // 盤面に加え、知識と経過の記録へのポインタと、手の間だけ預かる進行役へのポインタを含む。
    assert_eq!(size_of::<Game>(), 864);
}

#[test]
fn the_deck_is_a_pointer() {
    // 山札は順の無い集まりで、残りのカードは `Arc` で共有する。
    assert_eq!(size_of::<Deck>(), size_of::<usize>());
}
