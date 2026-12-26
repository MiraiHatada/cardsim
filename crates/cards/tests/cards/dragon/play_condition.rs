//! プレイ時の条件を満たすと手札の枠が黄色に光る [fact:screen.card-frames]。

use crate::{common, lights_up, turn_holding};
use cardsim_core::{CardKind, Keywords, Seat};

const DRACONIC_PART_TIMER: u32 = 10742120; // (card:10742120)
const DANCE_OF_THE_WATERWYRM: u32 = 11041310; // (card:11041310)
const DRAGONSIGN: u32 = 10042310; // (card:10042310)

fn lights_up_at(card: u32, pp: u8) -> bool {
    let db = common::card_db();
    lights_up(&db, &turn_holding(&db, card, pp))
}

// 《文面:10742120》
#[test]
fn a_fanfare_lights_up_at_the_maximum_play_points_it_names() {
    assert!(lights_up_at(DRACONIC_PART_TIMER, 10));
    assert!(!lights_up_at(DRACONIC_PART_TIMER, 9));
}

// 《文面:11041310》
#[test]
fn a_spell_lights_up_in_overflow() {
    assert!(lights_up_at(DANCE_OF_THE_WATERWYRM, 7));
    assert!(!lights_up_at(DANCE_OF_THE_WATERWYRM, 6));
}

// 《文面:10042310》
#[test]
fn a_condition_after_then_does_not_light_up() {
    assert!(!lights_up_at(DRAGONSIGN, 9));
    assert!(!lights_up_at(DRAGONSIGN, 10));
}

// 《文面:11042310》
#[test]
fn a_card_that_asks_for_evidence_in_hand_lights_up_while_it_is_there() {
    let db = common::card_db();
    let mut g = turn_holding(&db, super::COLLECTION_BLOOM, 10);
    common::player_mut(&mut g, Seat::First).board = vec![common::make_unit(
        1,
        super::CLUE,
        CardKind::Amulet,
        0,
        0,
        Keywords::NONE,
        0,
    )];
    assert!(!lights_up(&db, &g), "the evidence is on the board");

    let me = common::player_mut(&mut g, Seat::First);
    me.board.clear();
    me.hand.push(common::make_hand_card(901, super::CLUE));
    assert!(lights_up(&db, &g), "the evidence is in the hand");
}
