//! 【信仰】の値と、信仰を条件にするカード。

use super::*;
use crate::common;
use crate::common::card_db;
use cardsim_core::{Gained, Rewrite, SeatSet, ViewEvent};

// 信仰値はどれも0から始まる [rule:faith.start-zero]。
// 【エンハンス】でプレイするたびに信仰値が+1される [rule:faith.increase]。
#[test]
fn idometa_faith_starts_at_zero_and_rises_on_enhanced_plays() {
    let db = card_db();
    let g = faith_game(&db, &[]);
    let faiths = &g.player(Seat::First).leader_area.faiths;
    assert_eq!(faiths.len(), 1);
    assert_eq!(faiths[0].value, 0);
    assert!(
        g.player(Seat::Second).leader_area.faiths.is_empty(),
        "no faith card in that deck"
    );

    let mut g = faith_game(&db, &[ABYSS]);
    common::player_mut(&mut g, Seat::Second).board = vec![follower(700, DRAGON_FOLLOWER, 1, 1)];
    common::player_mut(&mut g, Seat::Second).board[0].life = 5;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        2,
        "Enhance 1: 3 damage"
    );
    assert_eq!(g.player(Seat::First).leader_area.faiths[0].value, 1);
}

// 【エンハンス】でプレイすると、信仰が得た+1/+1の能力はクレストがフォロワーを出す前に働く [rule:faith.enhanced-play-before-crest]。
// 《文面:10624120》
// 《文面:10622312》
#[test]
fn idometa_faith_buffs_before_the_march_crest_summons() {
    let db = card_db();
    let mut game = faith_game(&db, &[REIKINKA]);
    {
        let me = common::player_mut(&mut game, Seat::First);
        // 進化で得た能力を信仰に持たせる。
        me.leader_area.faiths[0].granted = vec![Gained::Text(CardId::new(IDOMETA), 2)];
        me.board = vec![follower(600, QUICKBLADER, 1, 1)];
        me.leader_area.crests.push(cardsim_core::Crest {
            id: common::test_id(800),
            card: CardId::new(MARCH_CREST),
            countdown: Some(2),
            once_used: false,
            options_used: 0,
            seq_step: 0,
        });
    }
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(
        (me.board[0].atk, me.board[0].life),
        (2, 2),
        "the follower from before the play takes the faith's +1/+1"
    );
    let soldier = me
        .board
        .iter()
        .find(|u| u.card == CardId::new(VALIANT_SOLDIER))
        .expect("the crest summons the valiant soldier");
    assert_eq!(
        (soldier.atk, soldier.life),
        (2, 2),
        "the soldier enters after the faith's buff, so it stays 2/2"
    );
    assert_eq!(
        me.leader_area.faiths[0].value, 1,
        "the enhanced play raises the faith value"
    );
}

// 【エンハンス】のプレイの+1は信仰の段の先頭の1項目。
// プレイしたカードの能力の後、信仰が得た能力とクレストの能力の前に出る [rule:faith.enhanced-after-played] [rule:faith.enhanced-play-before-crest] [rule:faith.step-order] [rule:faith.same-trigger]。
// 《文面:10523310》
#[test]
fn an_enhanced_play_raises_the_faith_after_the_card_and_before_the_faith_and_crest() {
    let db = card_db();
    let mut game = faith_game(&db, &[REIKINKA]);
    {
        let me = common::player_mut(&mut game, Seat::First);
        me.leader_area.faiths[0].granted = vec![Gained::Text(CardId::new(IDOMETA), 2)];
        me.board = vec![follower(600, QUICKBLADER, 1, 1)];
        me.leader_area.crests.push(cardsim_core::Crest {
            id: common::test_id(800),
            card: CardId::new(MARCH_CREST),
            countdown: Some(2),
            once_used: false,
            options_used: 0,
            seq_step: 0,
        });
    }
    let moments = game
        .step_recording(&db, Action::Play { hand: 0 })
        .expect("the spell is played");
    let steps: Vec<String> = moments
        .iter()
        .filter_map(|m| match m.event {
            ViewEvent::Played { card, .. } => Some(format!("played {}", card.raw())),
            // プレイしたスペルの能力は `AbilityFired` を出さないので、手札に加えた金貨で見る。
            ViewEvent::AddedToHand { seat, .. } => Some(format!("added {seat:?}")),
            ViewEvent::AbilityFired { card, .. } => Some(format!("fired {}", card.raw())),
            ViewEvent::FaithChanged { seat, faith, value } => {
                Some(format!("faith {seat:?} {} {value}", faith.raw()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        steps,
        vec![
            format!("played {REIKINKA}"),
            // 【エンハンス_5】で(card:90021350) 4枚。
            "added First".to_string(),
            "added First".to_string(),
            "added First".to_string(),
            "added First".to_string(),
            format!("faith First {IDOMETA} 1"),
            format!("fired {IDOMETA}"),
            format!("fired {MARCH_CREST}"),
        ],
        "the card, the faith value, the faith's buff, then the crest"
    );
    let me = game.player(Seat::First);
    assert_eq!((me.board[0].atk, me.board[0].life), (2, 2));
    let soldier = me
        .board
        .iter()
        .find(|u| u.card == CardId::new(VALIANT_SOLDIER))
        .expect("the crest summons the valiant soldier");
    assert_eq!((soldier.atk, soldier.life), (2, 2));
    assert_eq!(me.leader_area.faiths[0].value, 1);
}

// 「信仰値を-5」の支払いも信仰値の変化として出て、両方の席に見える。
// 《文面:10624120》
#[test]
fn idometa_evolve_shows_the_faith_paid_down_by_five() {
    let db = card_db();
    let mut g = faith_game(&db, &[]);
    common::player_mut(&mut g, Seat::First).leader_area.faiths[0].value = 7;
    common::player_mut(&mut g, Seat::First).board = vec![follower_with_tribes(
        600,
        IDOMETA,
        1,
        1,
        cardsim_core::Tribes::ENCROACHER,
    )];
    let moments = g
        .step_recording(&db, Action::Evolve { unit: 0 })
        .expect("the follower evolves");
    let faith: Vec<_> = moments
        .iter()
        .filter_map(|m| match m.event {
            ViewEvent::FaithChanged { seat, faith, value } => {
                Some((seat, faith.raw(), value, m.known_to))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        faith,
        vec![(Seat::First, IDOMETA, 2, SeatSet::ALL)],
        "7 - 5 = 2, seen by both seats"
    );
}

// 信仰値を5ずつ2回消費すると、1回の【エンハンス】で+1/+1する能力が2回働く 《FAQ:iwip48z6s9kh》。
#[test]
fn idometa_evolve_pays_five_and_the_faith_buffs_on_enhanced_plays_stacking() {
    let db = card_db();
    // 信仰値が足りない：何も働かず、信仰値はそのまま。
    let mut g = faith_game(&db, &[]);
    common::player_mut(&mut g, Seat::First).leader_area.faiths[0].value = 4;
    common::player_mut(&mut g, Seat::First).board = vec![follower_with_tribes(
        600,
        IDOMETA,
        1,
        1,
        cardsim_core::Tribes::ENCROACHER,
    )];
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let f = &g.player(Seat::First).leader_area.faiths[0];
    assert_eq!((f.value, f.granted.len()), (4, 0));

    // (card:10624120) 2体を信仰10で進化させると信仰値が0になり、以後の強化プレイでは場のフォロワーが+2/+2、信仰値が+1。
    let mut g = faith_game(&db, &[ABYSS]);
    let me = common::player_mut(&mut g, Seat::First);
    me.leader_area.faiths[0].value = 10;
    me.board = vec![
        follower_with_tribes(600, IDOMETA, 1, 1, cardsim_core::Tribes::ENCROACHER),
        follower_with_tribes(601, IDOMETA, 1, 1, cardsim_core::Tribes::ENCROACHER),
        follower(602, QUICKBLADER, 1, 1),
    ];
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    common::player_mut(&mut g, Seat::First).evolved_this_turn = false;
    g.step(&db, Action::Evolve { unit: 1 }).unwrap();
    let f = &g.player(Seat::First).leader_area.faiths[0];
    assert_eq!((f.value, f.granted.len()), (0, 2));
    let before = g.player(Seat::First).board[2].atk;
    common::player_mut(&mut g, Seat::Second).board = vec![follower(700, DRAGON_FOLLOWER, 1, 1)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(g.player(Seat::First).board[2].atk, before + 2);
    assert_eq!(
        g.player(Seat::First).leader_area.faiths[0].value,
        1,
        "the play itself raised it"
    );
}

// 【エンハンス】のプレイで、そのカードの能力が場に出したフォロワーも、信仰が与えた+1/+1を受ける [rule:faith.enhanced-after-played]。
// 《文面:10624120》
// 《文面:10522310》
#[test]
fn idometa_faith_buffs_the_knights_from_an_enhanced_reinforcements() {
    let db = card_db();
    let mut game = faith_game(&db, &[REINFORCEMENTS]);
    common::player_mut(&mut game, Seat::First)
        .leader_area
        .faiths[0]
        .granted = vec![
        Gained::Rewrite(Rewrite::ModeCountPlus(1)),
        Gained::Text(CardId::new(IDOMETA), 2),
        Gained::Rewrite(Rewrite::ModeCountPlus(1)),
    ];

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let me = game.player(Seat::First);
    assert_eq!(me.board.len(), 4, "Enhance 4 summons four knights");
    for knight in &me.board {
        assert_eq!(knight.card, CardId::new(KNIGHT));
        assert_eq!(
            (knight.atk, knight.life),
            (2, 2),
            "the knights summoned by the played card also take the faith's +1/+1"
        );
    }
}

// 信仰が同じ能力を2回得ていれば重なり、場に出した(card:90021110) も+2/+2で3/3になる [rule:faith.granted-stack] [rule:faith.enhanced-after-played]。
#[test]
fn idometa_faith_granted_twice_buffs_the_knights_twice() {
    let db = card_db();
    let mut game = faith_game(&db, &[REINFORCEMENTS]);
    common::player_mut(&mut game, Seat::First)
        .leader_area
        .faiths[0]
        .granted = vec![
        Gained::Text(CardId::new(IDOMETA), 2),
        Gained::Text(CardId::new(IDOMETA), 2),
    ];

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let me = game.player(Seat::First);
    assert_eq!(me.board.len(), 4, "Enhance 4 summons four knights");
    for knight in &me.board {
        assert_eq!(knight.card, CardId::new(KNIGHT));
        assert_eq!(
            (knight.atk, knight.life),
            (3, 3),
            "the two grants each give +1/+1"
        );
    }
}

// 【エンハンス】とフォロワーのプレイは同じ段で扱う [rule:play.stage]。信仰が得た能力はクレストより先 [rule:resolve.same-trigger-order]。
// 実機：(card:10624120) の信仰が+1/+1の能力を持ち、プレイヤーは(card:11004112) を持つ。
// (card:10621110) を【エンハンス_3】でプレイすると、兵士の+1/+1、信仰の+1/+1、クレストの順に働いた。
#[test]
fn idometa_faith_buffs_before_the_rezeal_crest() {
    let db = card_db();
    let mut game = faith_game(&db, &[VALIANT_SOLDIER]);
    let me = common::player_mut(&mut game, Seat::First);
    me.leader_area.faiths[0].granted = vec![Gained::Text(CardId::new(IDOMETA), 2)];
    me.board = vec![card_unit(&db, 600, REZEAL)];
    me.leader_area.crests.push(cardsim_core::Crest {
        id: common::test_id(800),
        card: CardId::new(REZEAL_CREST),
        countdown: None,
        once_used: false,
        options_used: 0,
        seq_step: 0,
    });

    let moments = game
        .step_recording(&db, Action::Play { hand: 0 })
        .expect("the soldier is played");
    let fired: Vec<u32> = moments
        .iter()
        .filter_map(|m| match m.event {
            ViewEvent::AbilityFired { card, .. } => Some(card.raw()),
            _ => None,
        })
        .collect();
    assert_eq!(fired, vec![IDOMETA, REZEAL_CREST]);
    let me = game.player(Seat::First);
    assert_eq!((me.board[0].atk, me.board[0].life), (10, 10));
    assert_eq!((me.board[1].atk, me.board[1].life), (4, 4));
}

/// 【進化時】には自身の信仰値だけを参照する。
/// 別の信仰の信仰値が5でも(card:10624120) の【進化時】は働かない 《FAQ:3magt62y9n》。
#[test]
fn idometa_evolve_ignores_the_value_of_another_faith() {
    let db = card_db();
    let sham = 10354110;
    let mut g = faith_game(&db, &[]);
    let me = common::player_mut(&mut g, Seat::First);
    me.leader_area.faiths.push(cardsim_core::Faith {
        source: CardId::new(sham),
        value: 5,
        granted: Vec::new(),
    });
    me.board = vec![follower_with_tribes(
        600,
        IDOMETA,
        1,
        1,
        cardsim_core::Tribes::ENCROACHER,
    )];
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let faiths = &g.player(Seat::First).leader_area.faiths;
    assert_eq!((faiths[0].value, faiths[0].granted.len()), (0, 0));
    assert_eq!((faiths[1].value, faiths[1].granted.len()), (5, 0));
}
