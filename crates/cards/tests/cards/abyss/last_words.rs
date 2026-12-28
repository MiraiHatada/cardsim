//! 【ラストワード】の効果。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use cardsim_core::{Action, CardId, CardKind, Keywords, Pick, Seat};

/// 《文面:10151130》
/// 破壊されると(card:90051110) が2枚出る。
#[test]
fn bone_girl_last_words_summons_two_skeletons() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, 10151130, 1, 2)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 5, 5)];
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2);
    assert!(me.board.iter().all(|u| u.card == CardId::new(SKELETON)));
}

/// 《文面:10152110》
/// エンハンスでプレイしたときだけキーワードを得る。
#[test]
fn mino_enhance_keywords_and_last_words() {
    let db = common::card_db();

    let mut g = setup(&db, &[10152110], 4);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let k = g.player(Seat::First).board[0].keywords;
    assert!(
        k.contains(Keywords::RUSH) && k.contains(Keywords::BANE),
        "enhance 4"
    );

    let mut g = setup(&db, &[10152110], 2);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let k = g.player(Seat::First).board[0].keywords;
    assert!(
        !k.contains(Keywords::RUSH) && !k.contains(Keywords::BANE),
        "no enhance"
    );

    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, 10152110, 2, 1)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 5, 5)];
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 1);
    assert_eq!(
        me.hand[0].card(),
        CardId::new(SKELETON),
        "the last words effect adds the token"
    );
}

/// 《文面:10152130》
/// 守護はデータが持ち、破壊されると2枚が手札に加わる。
#[test]
fn yuna_ward_and_last_words_add_two() {
    let db = common::card_db();
    assert!(
        db.get(CardId::new(10152130))
            .keywords
            .contains(Keywords::WARD)
    );
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 10152130)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 10, 10)];
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();
    let hand: Vec<u32> = g
        .player(Seat::First)
        .hand
        .iter()
        .map(|h| h.card().raw())
        .collect();
    assert_eq!(hand, vec![GHOST, BAT], "added in the stated order");
}

/// 《文面:10251120》
/// 破壊されると(card:90051130) が手札に加わる。
#[test]
fn grudge_cultivator_last_words_adds_a_ghost() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, 10251120, 1, 1)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 5, 5)];
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 1);
    assert_eq!(me.hand[0].card(), CardId::new(GHOST));
}

/// 《文面:90054110》
/// 破壊されると相手のリーダーが2ダメージを受ける。
#[test]
fn mimi_last_words_damages_the_enemy_leader() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, MIMI, 2, 1)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 5, 5)];
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();
    assert_eq!(g.player(Seat::Second).life, 18);
}

/// 《文面:90054120》
/// 破壊されると自分のリーダーが2回復する。
#[test]
fn coco_last_words_heals_the_own_leader() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    let me = common::player_mut(&mut g, Seat::First);
    me.life = 15;
    me.board = vec![unit(600, COCO, 1, 2)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 5, 5)];
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();
    assert_eq!(g.player(Seat::First).life, 17);
}

/// 《文面:90054130》
/// 破壊されると、自分の場の(card:10254110) が+1/+0される。
#[test]
fn hitotsuo_last_words_buffs_ginsetsu() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![
        board_card(&db, GINSETSU),
        common::make_unit(601, HITOTSUO, CardKind::Follower, 2, 3, Keywords::NONE, 0),
    ];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 10, 10)];
    g.step(
        &db,
        Action::Attack {
            attacker: 1,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(
        (me.board[0].atk, me.board[0].life),
        (6, 9),
        "the 5/9 follower gains +1/+0"
    );
}

/// 《文面:11051110》
#[test]
fn farewell_undertaker_leaves_evidence_on_board_and_hand() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![card_on_board(&db, 600, 11051110)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 5, 5)];

    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();

    let me = g.player(Seat::First);
    assert!(
        me.board.iter().any(|u| u.card == CardId::new(CLUE)),
        "the evidence is summoned"
    );
    assert_eq!(hand_ids(&g, Seat::First), vec![CLUE], "and added to hand");
}

/// 《文面:11051120》
#[test]
fn revenge_goat_hurts_my_leader_on_death() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![card_on_board(&db, 600, 11051120)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 9, 9)];

    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();

    assert_eq!(g.player(Seat::First).life, 18, "2 damage to my leader");
}

/// 《文面:11054120》
/// 破壊されて墓場が1から2に増えた後、墓場を2消費する 《カードQ&A:11054120》 《FAQ:6a55y6-pl》。
/// 墓場が1から2になり、その2を消費して1枚引く。
#[test]
fn doomsday_change_gremory_draws_with_the_cemetery_it_made() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    let me = common::player_mut(&mut g, Seat::First);
    me.board = vec![card_on_board(&db, 600, 11054120)];
    me.cemetery = 1;
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 5]);
    let hand_before = g.player(Seat::First).hand.len();
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 9, 9)];

    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();

    let me = g.player(Seat::First);
    assert_eq!(me.cemetery, 0, "the cemetery went from 2 to 0");
    assert_eq!(me.hand.len(), hand_before + 1, "one card drawn");
}

/// 《文面:90073130》
/// 1枚目のγが(card:90051140) を破壊する。
/// 2枚目のγの能力が働いた後に、【ラストワード】を持たない同名のフォロワーが出る 《カードQ&A:90051140》。
#[test]
fn putrid_zombie_replacement_is_not_hit_by_the_second_artifact_of_the_same_turn_end() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, PUTRID_ZOMBIE)];
    common::player_mut(&mut g, Seat::Second).board = vec![
        card_on_board(&db, 700, 90073130),
        card_on_board(&db, 701, 90073130),
    ];
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(PUTRID_ZOMBIE));
    assert_ne!(me.board[0].id, common::test_id(600), "a new follower");
    assert_eq!(me.board[0].life, 2, "untouched by the second artifact");
    // 次の相手のターン終了時に破壊されると、【ラストワード】が無いので自分の場は空になる。
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    assert!(g.player(Seat::First).board.is_empty());
}

/// 両方のリーダーの体力が1で超進化フォロワーが相手の(card:90054110) を攻撃で破壊すると、自分の勝ち 《カードQ&A:90054110》。
#[test]
fn super_evolved_attacker_wins_before_mimi_last_words_land() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 5, 5)];
    common::player_mut(&mut g, Seat::Second).board = vec![card_on_board(&db, 700, MIMI)];
    common::player_mut(&mut g, Seat::First).life = 1;
    common::player_mut(&mut g, Seat::Second).life = 1;
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();
    assert_eq!(
        g.phase,
        cardsim_core::Phase::Over(cardsim_core::Outcome::Win(Seat::First))
    );
}

/// 《文面:10052310》
/// 【ラストワード】の番が来るのはスペルの処理が終わって墓場が2になってからなので、【ネクロマンス】を払える 《FAQ:8vmpcexgbi39》 [rule:resolve.payment-at-start]。
#[test]
fn a_queued_last_words_pays_with_the_cemetery_at_its_own_turn() {
    let db = common::card_db();
    let mut g = setup(&db, &[10052310], 2);
    common::player_mut(&mut g, Seat::First).board = vec![card_on_board(&db, 600, 11054120)];
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 5]);

    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();

    let me = g.player(Seat::First);
    assert!(me.board.is_empty(), "the follower is destroyed");
    assert_eq!(
        me.hand.len(),
        3,
        "2 cards by the spell and 1 by the last words"
    );
    assert_eq!(
        me.cemetery, 0,
        "the follower and the spell, then 2 are paid"
    );
}
