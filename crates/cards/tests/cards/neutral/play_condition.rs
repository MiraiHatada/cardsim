//! プレイ時の条件を満たすと手札の枠が黄色に光る [fact:screen.card-frames]。

use cardsim_core::state::Faith;

use super::*;
use crate::{lights_up, turn_holding};

const SANDALPHON: u32 = 10404110; // (card:10404110)

// 《文面:10614120》
#[test]
fn a_faith_payment_lights_up_once_the_faith_is_enough() {
    let db = common::card_db();
    let with_faith = |value| {
        let mut g = turn_holding(&db, ASSAILANT, 10);
        common::player_mut(&mut g, Seat::First).leader_area.faiths = vec![Faith {
            source: CardId::new(ASSAILANT),
            value,
            granted: Vec::new(),
        }];
        lights_up(&db, &g)
    };
    assert!(with_faith(10));
    assert!(!with_faith(9));
}

// 《文面:10404110》
/// 同じカードでも奥義ゲージは手札の1枚ごとに数える [rule:ougi.gauge]。
#[test]
fn copies_of_one_card_light_up_by_their_own_gauge() {
    let db = common::card_db();
    let mut g = turn_holding(&db, SANDALPHON, 10);
    let me = common::player_mut(&mut g, Seat::First);
    me.turns_taken = 10;
    me.hand.push(common::make_hand_card(901, SANDALPHON));
    me.hand[0].state_mut().evolutions_seen = 5;
    me.hand[1].state_mut().evolutions_seen = 4;
    let lit = [0, 1].map(|hand| g.meets_play_condition(&db, Seat::First, hand));
    assert_eq!(lit, [Ok(true), Ok(false)]);
}

// 《文面:10403110》
#[test]
fn a_condition_written_after_a_mode_lights_up() {
    let db = common::card_db();
    let at_turn = |turns| {
        let mut g = turn_holding(&db, GRAN_DJEETA, 10);
        common::player_mut(&mut g, Seat::First).turns_taken = turns;
        lights_up(&db, &g)
    };
    assert!(at_turn(10));
    assert!(!at_turn(9));
}
