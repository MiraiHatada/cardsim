//! 【信仰】の値と、信仰が得る能力。

use super::*;
use crate::common;
use crate::common::card_db;
use cardsim_core::state::Faith;
use cardsim_core::{Gained, SeatSet, ViewEvent};

// 信仰値が10未満なら何も起きず、10以上なら10減って、続く効果（手札に加える・信仰に能力を持たせる）が働く [rule:faith.spend]。
#[test]
fn sasanido_pays_ten_faith() {
    let db = card_db();

    let mut g = setup_with(&db, &[SASANID], QUICKBLADER, 42);
    common::player_mut(&mut g, Seat::First).leader_area.faiths = vec![Faith {
        source: CardId::new(SASANID),
        value: 9,
        granted: Vec::new(),
    }];
    play(&mut g, &db, SASANID);
    assert!(
        !hand_ids(&g, Seat::First).contains(&HEAVENLY_SPEAR_ABYSS),
        "faith 9 does not add the heavenly spear abyss"
    );
    assert_eq!(
        g.player(Seat::First).leader_area.faiths[0].value,
        9,
        "the faith value is not spent"
    );
    assert!(
        g.player(Seat::First).leader_area.faiths[0]
            .granted
            .is_empty(),
        "the faith gains no ability"
    );

    let mut g = setup_with(&db, &[SASANID], QUICKBLADER, 42);
    common::player_mut(&mut g, Seat::First).leader_area.faiths = vec![Faith {
        source: CardId::new(SASANID),
        value: 10,
        granted: Vec::new(),
    }];
    play(&mut g, &db, SASANID);
    assert!(
        hand_ids(&g, Seat::First).contains(&HEAVENLY_SPEAR_ABYSS),
        "faith 10 adds the heavenly spear abyss"
    );
    let p = g.player(Seat::First);
    assert_eq!(
        p.leader_area.faiths[0].value, 0,
        "the faith value is spent by 10"
    );
    assert_eq!(
        p.leader_area.faiths[0].granted,
        vec![Gained::Text(CardId::new(SASANID), 1)],
        "the faith gains the ability to deal 1 damage when an own follower evolves"
    );
}

// 信仰が得た能力はリーダーエリアから働く [rule:faith.granted-stack] [rule:faith.granted-only-from-faith]。
#[test]
fn sasanido_faith_damages_the_enemy_leader_when_a_follower_evolves() {
    let db = card_db();
    let mut g = setup_with(&db, &[QUICKBLADER], QUICKBLADER, 42);
    {
        let p = common::player_mut(&mut g, Seat::First);
        p.board = vec![unit(9001, QUICKBLADER, 1, 1)];
        p.leader_area.faiths = vec![Faith {
            source: CardId::new(SASANID),
            value: 0,
            granted: vec![Gained::Text(CardId::new(SASANID), 1)],
        }];
    }
    step(&mut g, &db, Action::Evolve { unit: 0 });
    assert_eq!(
        g.player(Seat::Second).life,
        19,
        "an own follower's evolve deals 1 damage to the enemy leader"
    );
}

// 《文面:10612310》
// 《文面:10614120》
// 《文面:10613110》
// 進化で信仰値が1増えるのは、手札の能力の後、信仰が得た能力や場のカードの能力の前 [rule:faith.evolve-step] [rule:faith.step-order] [rule:faith.increase]。
// 信仰値の変化は両方の席に見える。
#[test]
fn an_evolve_raises_the_faith_between_the_hand_and_the_faith_ability() {
    let db = card_db();
    let mut g = setup_game(&db);
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.board = vec![unit(9001, ATTENDANT, 5, 5), unit(9002, QUICKBLADER, 1, 1)];
        me.hand = vec![common::make_hand_card(9003, FLOWER_DEDICATION)];
        me.leader_area.faiths = vec![Faith {
            source: CardId::new(SASANID),
            value: 0,
            granted: vec![Gained::Text(CardId::new(SASANID), 1)],
        }];
    }
    let moments = g
        .step_recording(&db, Action::Evolve { unit: 1 })
        .expect("the follower evolves");
    let steps: Vec<String> = moments
        .iter()
        .filter_map(|m| match m.event {
            ViewEvent::AbilityFired { card, .. } => Some(format!("fired {}", card.raw())),
            ViewEvent::FaithChanged { seat, faith, value } => {
                Some(format!("faith {seat:?} {} {value}", faith.raw()))
            }
            ViewEvent::LeaderDamaged { seat, amount } => Some(format!("damage {seat:?} {amount}")),
            _ => None,
        })
        .collect();
    assert_eq!(
        steps,
        vec![
            format!("fired {FLOWER_DEDICATION}"),
            format!("faith First {SASANID} 1"),
            format!("fired {SASANID}"),
            "damage Second 1".to_string(),
            format!("fired {ATTENDANT}"),
        ],
        "the hand card, the faith value, the faith's damage, then the board card"
    );
    let faith = moments
        .iter()
        .find(|m| matches!(m.event, ViewEvent::FaithChanged { .. }))
        .expect("the faith value changes");
    assert_eq!(
        faith.known_to,
        SeatSet::ALL,
        "both seats see the faith value"
    );
    assert_eq!(g.player(Seat::First).leader_area.faiths[0].value, 1);
}

// (card:10614120) の `AbilityHome::Faith` の能力は、場からは働かない [rule:faith.granted-only-from-faith]。
#[test]
fn sasanido_on_the_board_does_not_work_the_faith_ability() {
    let db = card_db();
    let mut g = setup_with(&db, &[QUICKBLADER], QUICKBLADER, 42);
    common::player_mut(&mut g, Seat::First).board = vec![
        unit_with_tribes(9001, SASANID, 1, 1, cardsim_core::Tribes::ENCROACHER),
        unit(9002, QUICKBLADER, 1, 1),
    ];
    step(&mut g, &db, Action::Evolve { unit: 1 });
    assert_eq!(
        g.player(Seat::Second).life,
        20,
        "Sasanid on the board does not work this ability"
    );
}
