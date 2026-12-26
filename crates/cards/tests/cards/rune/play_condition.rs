//! プレイ時の条件を満たすと手札の枠が黄色に光る [fact:screen.card-frames]。

use super::*;
use crate::{lights_up, turn_holding};

const SAGELIGHT_TEACHINGS: u32 = 10132310; // (card:10132310)
const SWEET_ABOMINATION: u32 = 10733110; // (card:10733110)

// 《文面:10833310》
#[test]
fn a_spell_lights_up_once_it_has_been_boosted_enough() {
    let db = common::card_db();
    let boosted = |times| {
        let mut g = turn_holding(&db, DROWSY, 10);
        hand_card_mut(&mut g, DROWSY).state_mut().spellboosts = times;
        lights_up(&db, &g)
    };
    assert!(boosted(5));
    assert!(!boosted(4));
}

// 《文面:10931110》
#[test]
fn a_condition_of_an_entering_ability_lights_up() {
    let db = common::card_db();
    let entered_before = |count| {
        let mut g = turn_holding(&db, IMMERSIVE_SUBJECT, 10);
        common::player_mut(&mut g, Seat::First)
            .tally
            .entered_by_card = vec![(CardId::new(IMMERSIVE_SUBJECT), count)];
        lights_up(&db, &g)
    };
    assert!(entered_before(5));
    assert!(!entered_before(4));
}

// 《文面:11032120》
#[test]
fn an_earth_rite_lights_up_while_there_is_a_sigil_to_pay_with() {
    let db = common::card_db();
    let mut g = turn_holding(&db, TEMPEST_RULER, 10);
    assert!(!lights_up(&db, &g));
    common::player_mut(&mut g, Seat::First)
        .board
        .push(earth_sigil_amulet(1, 1));
    assert!(lights_up(&db, &g));
}

/// 自分の場に土の印が8つあるとき、手札の `card` の枠が黄色に光るか。
fn lights_up_with_eight_sigils(card: u32) -> bool {
    let db = common::card_db();
    let mut g = turn_holding(&db, card, 10);
    common::player_mut(&mut g, Seat::First)
        .board
        .push(earth_sigil_amulet(1, 8));
    lights_up(&db, &g)
}

// 《文面:10031110》
// 《文面:10132310》
#[test]
fn an_earth_rite_inside_a_mode_does_not_light_up() {
    assert!(!lights_up_with_eight_sigils(FLASH));
    assert!(!lights_up_with_eight_sigils(SAGELIGHT_TEACHINGS));
}

// 《文面:10733110》
#[test]
fn an_earth_rite_before_a_mode_lights_up() {
    assert!(lights_up_with_eight_sigils(SWEET_ABOMINATION));
}
