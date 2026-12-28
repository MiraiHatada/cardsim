//! 【進化時】・【超進化時】と、進化を起こす効果。

use super::*;
use crate::common;
use crate::common::test_id;
use cardsim_core::Evolution;

#[test]
fn priest_of_the_iron_fist_evolve_and_super_evolve() {
    let db = common::card_db();

    // 通常進化: 体力3以下を1枚選んで消滅。
    let mut g = setup(&db, &[], 0);
    let me = common::player_mut(&mut g, Seat::First);
    me.board = vec![unit(600, PRIEST_OF_THE_IRON_FIST, 5, 4)];
    me.turns_taken = 5;
    me.ep = 1;
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, QUICKBLADER, 1, 3),
        unit(701, QUICKBLADER, 1, 3),
        unit(702, QUICKBLADER, 1, 4),
    ];
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 2);
    assert_eq!(opp.board[0].id, test_id(701));
    assert_eq!(opp.board[1].id, test_id(702));

    // 超進化: 選ばずに体力3以下すべてが消滅（体力4は残る）。
    let mut g = setup(&db, &[], 0);
    let me = common::player_mut(&mut g, Seat::First);
    me.board = vec![unit(600, PRIEST_OF_THE_IRON_FIST, 5, 4)];
    me.turns_taken = 7;
    me.sep = 1;
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, QUICKBLADER, 1, 3),
        unit(701, QUICKBLADER, 1, 3),
        unit(702, QUICKBLADER, 1, 4),
    ];
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1, "only life 4 follower remains");
    assert_eq!(opp.board[0].life, 4);
}

#[test]
fn galleon_turn_end_evolve_only_unattacked() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    let me = common::player_mut(&mut g, Seat::First);
    me.turns_taken = 7;
    let mut galleon = unit(600, GALLEON, 5, 5);
    galleon.evolution = Evolution::Evolved;

    let mut unattacked = unit(601, QUICKBLADER, 1, 1);
    unattacked.attacks = 0;

    let mut attacked = unit(602, QUICKBLADER, 1, 1);
    attacked.attacks = 1;

    me.board = vec![galleon, unattacked, attacked];

    g.step(&db, Action::EndTurn).unwrap();

    let me = g.player(Seat::First);
    assert_eq!(
        me.board[1].evolution,
        Evolution::Evolved,
        "unattacked follower evolved"
    );
    assert_eq!(
        me.board[2].evolution,
        Evolution::None,
        "attacked follower did not evolve"
    );
}

/// 《文面:10163120》
///
/// 【潜伏】を持ち、進化で1枚破壊。
#[test]
fn ronavero_evolve_destroys_a_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &[10163120], 4);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 5, 5)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::AMBUSH),
        "stealth"
    );
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert!(g.player(Seat::Second).board.is_empty());
}

/// 《文面:10164110》
///
/// 攻撃力が最大の1枚が消え、残りに1ダメージ。
#[test]
fn rodeo_super_evolve_destroys_the_biggest_and_damages_all() {
    let db = common::card_db();
    let mut g = setup(&db, &[10164110], 7);
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 5, 10), unit(701, QUICKBLADER, 2, 3)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(
        opp.board.len(),
        1,
        "the follower with the highest attack (5) is destroyed"
    );
    assert_eq!(opp.board[0].id, test_id(701));
    assert_eq!(opp.board[0].life, 2, "1 damage");
}

/// 攻撃力が最大のフォロワーは解決時の攻撃力で選ぶ [rule:random.highest-attack]。
/// (card:10021110) の攻撃力を1から5に上げると、攻撃力2の(card:10041110) ではなく前者が破壊される。
#[test]
fn rodeo_super_evolve_uses_the_current_attack_not_the_printed_attack() {
    let db = common::card_db();
    let mut g = setup(&db, &[10164110], 7);
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 5, 10), unit(701, 10041110, 2, 5)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1);
    assert_eq!(
        opp.board[0].id,
        test_id(701),
        "the follower with printed attack 2 stays because its current attack is only 2"
    );
    assert_eq!(opp.board[0].life, 4, "1 damage");
}

/// 《文面:10261110》
///
/// 超進化後のフォロワーだけが候補になる。
#[test]
fn pulverizing_priest_evolve_destroys_a_super_evolved_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &[10261110], 3);
    let mut super_evolved = unit(700, QUICKBLADER, 5, 5);
    super_evolved.evolution = Evolution::SuperEvolved;
    common::player_mut(&mut g, Seat::Second).board =
        vec![super_evolved, unit(701, QUICKBLADER, 1, 1)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1);
    assert_eq!(
        opp.board[0].id,
        test_id(701),
        "the follower that is not super evolved remains"
    );
}

/// 《文面:10264110》
///
/// 他のフォロワーが+0/+2と【オーラ】。自身はどちらも受けない。
#[test]
fn aether_super_evolve_buffs_others_and_grants_aura() {
    let db = common::card_db();
    let mut g = setup(&db, &[AETHER], 7);
    common::player_mut(&mut g, Seat::First).board =
        vec![unit(600, QUICKBLADER, 1, 1), unit(601, QUICKBLADER, 1, 1)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::SuperEvolve { unit: 2 }).unwrap();
    let me = g.player(Seat::First);
    for other in &me.board[..2] {
        assert_eq!(other.life, 3, "+0/+2");
        assert!(other.keywords.contains(Keywords::AURA), "gains aura");
    }
    // 自身は2/4が超進化の+3/+3だけで5/7。他のフォロワーの+0/+2は受けない。
    assert_eq!(me.board[2].life, 7, "4 + 3, without the +0/+2");
    assert!(
        !me.board[2].keywords.contains(Keywords::AURA),
        "the other followers only: Aether itself does not gain aura"
    );
}

// (card:11163110) は【エンハンス_6】で超進化し、自分のターン終了時の回復が1から2になる。
#[test]
fn unica_super_evolves_when_enhanced_and_heals_2_after_that() {
    let db = common::card_db();
    for (pp, evolution, healed) in [(2, Evolution::None, 1), (6, Evolution::SuperEvolved, 2)] {
        let mut g = setup(&db, &[UNICA], pp);
        common::player_mut(&mut g, Seat::First).life = 10;
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(
            g.player(Seat::First).board[0].evolution,
            evolution,
            "PP {pp}"
        );
        g.step(&db, Action::EndTurn).unwrap();
        assert_eq!(g.player(Seat::First).life, 10 + healed, "PP {pp}");
    }
}

// (card:11164110) は進化で(card:90064220) を出す。超進化では続く3回復に祈祷が反応する。
#[test]
fn elana_winter_prayer_summons_her_prayer_and_heals_on_super_evolve() {
    let db = common::card_db();
    let mut g = setup(&db, &[ELANA_WINTER], 5);
    common::player_mut(&mut g, Seat::First).life = 10;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![ELANA_WINTER, ELANAS_PRAYER]
    );
    let me = g.player(Seat::First);
    assert_eq!(me.life, 13);
    // 超進化で5/5から8/8、祈祷で9/9。
    assert_eq!((me.board[0].atk, me.board[0].life), (9, 9));
}

#[test]
fn elana_winter_prayer_evolve_summons_the_prayer_without_healing() {
    let db = common::card_db();
    let mut g = setup(&db, &[ELANA_WINTER], 5);
    common::player_mut(&mut g, Seat::First).life = 10;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![ELANA_WINTER, ELANAS_PRAYER]
    );
    assert_eq!(g.player(Seat::First).life, 10);
}

/// 超進化したフォロワーが相手のフォロワーを攻撃すると、受けるダメージが0でも【バリア】を失う 《カードQ&A:10161120》 《カードQ&A:10162110》。
/// (card:10161120) は印刷された【バリア】、(card:10162110) は【進化時】で得た【バリア】。
#[test]
fn super_evolved_haven_attackers_lose_the_barrier_on_attacking() {
    let db = common::card_db();
    for card in [10161120, 10162110] {
        let mut g = setup(&db, &[], 0);
        common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 600, card)];
        common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 30)];
        g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
        let barrier = |g: &Game| {
            g.player(Seat::First).board[0]
                .keywords
                .contains(Keywords::BARRIER)
        };
        assert!(barrier(&g), "card {card}");
        attack(&mut g, &db, 0, cardsim_core::Target::Follower(0));
        assert!(!barrier(&g), "card {card}");
    }
}

/// (card:10464110) がターン終了時に進化させた(card:10461120) の「進化後なら」の能力は、そのターン終了時には働かない 《カードQ&A:10461120》。
#[test]
fn lamretta_evolved_by_galleon_does_not_hit_at_the_same_turn_end() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    let mut galleon = board_card(&db, 600, GALLEON);
    galleon.evolution = Evolution::Evolved;
    common::player_mut(&mut g, Seat::First).board = vec![galleon, board_card(&db, 601, 10461120)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 5)];
    g.step(&db, Action::EndTurn).unwrap();
    let mine = &g.player(Seat::First).board;
    assert_eq!(mine[1].evolution, Evolution::Evolved);
    assert_eq!((mine[0].life, mine[1].life), (5, 6));
    assert_eq!(g.player(Seat::Second).board[0].life, 5);
}
