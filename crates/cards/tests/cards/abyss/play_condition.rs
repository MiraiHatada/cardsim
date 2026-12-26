//! プレイ時の条件を満たすと手札の枠が黄色に光る [fact:screen.card-frames]。

use crate::{common, lights_up, turn_holding};
use cardsim_core::Seat;

const MACMILLAN: u32 = 10754120; // (card:10754120)

// 《文面:10754120》
#[test]
fn a_necromancy_lights_up_while_the_cemetery_can_pay_it() {
    let db = common::card_db();
    let with_cemetery = |count| {
        let mut g = turn_holding(&db, MACMILLAN, 10);
        common::player_mut(&mut g, Seat::First).cemetery = count;
        lights_up(&db, &g)
    };
    assert!(with_cemetery(10));
    assert!(!with_cemetery(9));
}
