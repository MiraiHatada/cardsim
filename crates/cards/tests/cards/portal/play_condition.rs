//! プレイ時の条件を満たすと手札の枠が黄色に光る [fact:screen.card-frames]。

use crate::{common, lights_up, turn_holding};
use cardsim_core::{Action, Phase, Pick, Seat};

const HAND_OF_EXTINCTION: u32 = 11072310; // (card:11072310)
const CLUE: u32 = 90001210; // (card:90001210)

// 《文面:11072310》
#[test]
fn a_replacing_sentence_lights_up_only_after_the_fusion() {
    let db = common::card_db();
    let mut g = turn_holding(&db, HAND_OF_EXTINCTION, 10);
    common::player_mut(&mut g, Seat::First)
        .hand
        .push(common::make_hand_card(901, CLUE));
    assert!(!lights_up(&db, &g));

    g.step(&db, Action::Fuse { hand: 0 }).expect("a fusion");
    g.step(&db, Action::Choose(Pick::Hand(1)))
        .expect("the only material");
    if g.phase == Phase::Choosing(Seat::First) {
        g.step(&db, Action::Choose(Pick::Done))
            .expect("the end of the choice");
    }
    assert_eq!(g.player(Seat::First).hand.len(), 1, "the material is gone");
    assert!(lights_up(&db, &g));
}
