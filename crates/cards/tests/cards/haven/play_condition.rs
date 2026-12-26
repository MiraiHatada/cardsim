//! プレイ時の条件を満たすと手札の枠が黄色に光る [fact:screen.card-frames]。

use crate::{common, lights_up, turn_holding};
use cardsim_core::{CardKind, Keywords, Seat};

const INITIA: u32 = 10764120; // (card:10764120)
const WINGED_STATUE: u32 = 10062210; // (card:10062210)
const LINGERING_THREAT: u32 = 10862310; // (card:10862310)

// 《文面:10764120》
#[test]
fn a_fanfare_lights_up_with_enough_amulets_on_the_board() {
    let db = common::card_db();
    let with_amulets = |count| {
        let mut g = turn_holding(&db, INITIA, 10);
        common::player_mut(&mut g, Seat::First).board = (0..count)
            .map(|i| common::make_unit(i, WINGED_STATUE, CardKind::Amulet, 0, 0, Keywords::NONE, 0))
            .collect();
        lights_up(&db, &g)
    };
    assert!(with_amulets(4));
    assert!(!with_amulets(2));
}

// 《文面:10862310》
#[test]
fn an_enhance_that_replaces_the_target_lights_up_only_when_it_applies() {
    let db = common::card_db();
    let with_pp = |pp| {
        let mut g = turn_holding(&db, LINGERING_THREAT, pp);
        common::player_mut(&mut g, Seat::Second).board = vec![common::make_unit(
            1,
            common::QUICKBLADER,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            0,
        )];
        lights_up(&db, &g)
    };
    assert!(with_pp(5));
    assert!(!with_pp(4));
}
