//! 【ラストワード】の効果。

use super::*;
use crate::common;

/// 《文面:10162130》
///
/// コストが最大のアミュレットだけが戻る。
#[test]
fn mieve_summons_the_highest_cost_destroyed_amulet() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    let me = common::player_mut(&mut g, Seat::First);
    me.board = vec![board_card(&db, 600, 10162130)];
    me.tally.destroyed_amulets = vec![
        CardId::new(GENTLE_CHURCH),
        CardId::new(RADIANT_DISAPPOINTMENT),
    ];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 10, 10)];
    attack(&mut g, &db, 0, cardsim_core::Target::Follower(0));
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(
        me.board[0].card,
        CardId::new(RADIANT_DISAPPOINTMENT),
        "the destroyed amulet with the highest original cost (4)"
    );
}

/// 《文面:10264120》
///
/// 破壊で(card:90064110) 2枚が出る。
#[test]
fn wilbert_last_words_summons_two_paladins() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 600, WILBERT)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 10, 10)];
    attack(&mut g, &db, 0, cardsim_core::Target::Follower(0));
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2);
    assert!(
        me.board
            .iter()
            .all(|u| u.card == CardId::new(PALADIN) && u.keywords.contains(Keywords::WARD)),
        "two tokens with ward"
    );
    assert!(
        db.get(CardId::new(PALADIN))
            .keywords
            .contains(Keywords::WARD),
        "the token has ward itself"
    );
}

/// 《文面:10362210》
///
/// 2回復してリーダーが【バリア】を持つ。
#[test]
fn temple_last_words_heals_and_grants_leader_barrier() {
    let db = common::card_db();
    let mut g = setup(&db, &[TEMPLE], 3);
    common::player_mut(&mut g, Seat::First).life = 15;
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![crest(AFFIRM_CREST, Some(4))];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    common::player_mut(&mut g, Seat::First).board[0].countdown = Some(1);
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert!(me.board.is_empty(), "destroyed at count 0");
    assert_eq!(me.life, 17, "heals 2");
    assert!(
        me.leader_marks
            .current(cardsim_core::LeaderMarks::NONE)
            .contains(cardsim_core::LeaderMarks::BARRIER),
        "the leader gains barrier"
    );
}

/// 《文面:10363210》
///
/// 4ダメージをフォロワーに割りふり、余りだけリーダーに与える（余りが0ならリーダーには与えない） [rule:damage.distribute-zero]。
#[test]
fn radiant_disappointment_splits_four_and_heals() {
    let db = common::card_db();
    let mut g = setup(&db, &[RADIANT_DISAPPOINTMENT], 4);
    common::player_mut(&mut g, Seat::First).life = 15;
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![crest(AFFIRM_CREST, Some(4))];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 2), unit(701, QUICKBLADER, 1, 2)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    common::player_mut(&mut g, Seat::First).board[0].countdown = Some(1);
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    let opp = g.player(Seat::Second);
    assert!(opp.board.is_empty(), "2 + 2 uses all 4 damage");
    assert_eq!(opp.life, 20, "the remaining 0 is not dealt to the leader");
    assert_eq!(g.player(Seat::First).life, 19, "heals the leader by 4");
}

/// 《文面:11061110》
#[test]
fn earth_bane_processor_adds_two_evidence() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 600, 11061110)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 5, 5)];

    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    )
    .unwrap();

    let hand: Vec<u32> = g
        .player(Seat::First)
        .hand
        .iter()
        .map(|h| h.card().raw())
        .collect();
    assert_eq!(hand, vec![90001210, 90001210], "two pieces of evidence");
}

/// 《文面:90061140》
///
/// 破壊されると、相手のリーダーの体力が2減る。
#[test]
fn earth_bane_rabbit_hits_the_enemy_leader_on_death() {
    let db = common::card_db();
    let mut g = setup(&db, &[90061140], 2);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    // 相手のフォロワーに攻撃して破壊される（兎は3/3、相手は5/5）。前のターンに出した兎として扱う。
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 5, 5)];
    common::player_mut(&mut g, Seat::First).board[0].entered_turn = 0;
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    )
    .unwrap();

    assert_eq!(g.player(Seat::Second).life, 18, "2 damage to the leader");
}
