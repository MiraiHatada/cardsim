//! 型の大きさ（盤面をコピーする速さに効く）。

use cardsim_core::{Deck, Game, ReserveCard, ReserveState, Unit};
use std::mem::size_of;

#[test]
fn a_reserve_card_stays_88_bytes() {
    assert_eq!(size_of::<ReserveCard>(), 88);
}

#[test]
fn a_reserve_state_stays_80_bytes() {
    assert_eq!(size_of::<ReserveState>(), 80);
}

#[test]
fn a_unit_stays_96_bytes() {
    assert_eq!(size_of::<Unit>(), 96);
}

#[test]
fn the_game_stays_856_bytes() {
    // 856 = 盤面と、記録の `Option<Arc<Trace>>`・`Option<Box<Vec<Moment>>>`・与えた値の箱のポインタ。
    assert_eq!(size_of::<Game>(), 856);
}

#[test]
fn the_deck_is_a_pointer() {
    // 山札は順の無い集まりで、残りのカードは `Arc` で共有する。
    assert_eq!(size_of::<Deck>(), size_of::<usize>());
}
