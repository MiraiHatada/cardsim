//! 場から消滅したカードを見張る能力と、場の証拠を消滅させる効果。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use cardsim_core::{Action, CardId, Keywords, Pick, Seat};

/// 《文面:11052110》
/// 証拠の合算で自分のアミュレットが消滅したときにも働く。
#[test]
fn grave_keeper_buffs_an_undead_follower_when_my_card_is_banished() {
    let db = common::card_db();
    let mut g = setup(&db, &[CLUE], 3);
    let me = common::player_mut(&mut g, Seat::First);
    me.board = vec![
        card_on_board(&db, 600, 11052110),
        card_on_board(&db, 601, GHOST),
        evidence(602),
    ];

    // 手札の証拠をプレイすると、場の証拠と合算されて場の証拠が消滅する。
    g.step(&db, Action::Play { hand: 0 }).unwrap();

    let me = g.player(Seat::First);
    let ghost = me
        .board
        .iter()
        .find(|u| u.card == CardId::new(GHOST))
        .expect("the ghost stays");
    assert_eq!(
        (ghost.atk, ghost.life),
        (3, 3),
        "the undead follower gets +2/+2"
    );
    assert!(ghost.keywords.contains(Keywords::RUSH), "and rush");
    assert_eq!(
        me.banished,
        vec![CardId::new(CLUE)],
        "the merged evidence is banished"
    );
}

/// 《文面:11052110》
///
/// 死者・フォロワーがいなければ何も起きない。
#[test]
fn grave_keeper_does_nothing_without_an_undead_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &[CLUE], 3);
    let me = common::player_mut(&mut g, Seat::First);
    me.board = vec![
        card_on_board(&db, 600, 11052110),
        unit(601, QUICKBLADER, 1, 3),
        evidence(602),
    ];

    g.step(&db, Action::Play { hand: 0 }).unwrap();

    let watcher = &g.player(Seat::First).board[0];
    assert_eq!(
        (watcher.atk, watcher.life),
        (4, 4),
        "the watcher is unchanged"
    );
    assert_eq!(
        g.player(Seat::First).board[1].atk,
        1,
        "a non-undead follower is not buffed"
    );
}

/// 《文面:11053110》
#[test]
fn grave_nurse_heals_when_my_card_is_banished() {
    let db = common::card_db();
    let mut g = setup(&db, &[CLUE], 3);
    let me = common::player_mut(&mut g, Seat::First);
    me.board = vec![card_on_board(&db, 600, 11053110), evidence(601)];
    me.life = 10;

    g.step(&db, Action::Play { hand: 0 }).unwrap();

    assert_eq!(
        g.player(Seat::First).life,
        12,
        "healed 2 when the evidence was banished"
    );
}

/// 《文面:11053110》
/// 場の上限であふれて場に出られなかったカードでは、「場で消滅したとき」の能力は働かない [rule:zones.board-overflow-no-banish-trigger]。
/// リアニメイトのあふれと、効果で場に出すカードのあふれのどちらでも回復しない。
#[test]
fn grave_nurse_does_not_heal_when_a_card_overflows_the_board() {
    let db = common::card_db();

    // 【リアニメイト_2】があふれる：看護師を入れて場を5枚にし、破壊されたフォロワーを出す。
    let mut g = setup(&db, &[CHAOTIC_CURSE], 2);
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.board = vec![
            card_on_board(&db, 600, 11053110),
            unit(601, QUICKBLADER, 1, 1),
            unit(602, QUICKBLADER, 1, 1),
            unit(603, QUICKBLADER, 1, 1),
            unit(604, QUICKBLADER, 1, 1),
        ];
        me.destroyed_followers = vec![CardId::new(ALMEIDA)];
        me.life = 10;
    }
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(
        me.banished.last(),
        Some(&CardId::new(ALMEIDA)),
        "the reanimated follower is banished instead of entering"
    );
    assert_eq!(
        me.life, 10,
        "the reanimated follower never entered the board, so the nurse does not heal"
    );

    // 効果で場に出すカードがあふれる：(card:90051120) 2枚はどちらも場に出られない。
    let mut g = setup(&db, &[BAT_SUMMON], 2);
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.board = vec![
            card_on_board(&db, 600, 11053110),
            unit(601, QUICKBLADER, 1, 1),
            unit(602, QUICKBLADER, 1, 1),
            unit(603, QUICKBLADER, 1, 1),
            unit(604, QUICKBLADER, 1, 1),
        ];
        me.life = 10;
    }
    let banished = g.player(Seat::First).banished.len();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(
        me.banished.len(),
        banished + 2,
        "both bats are banished instead of entering"
    );
    assert_eq!(
        me.life, 10,
        "the summoned bats never entered the board, so the nurse does not heal"
    );
}

/// 《文面:11054110》
/// 《カードQ&A:11054110》 場の証拠と(card:11054110) がある状態で証拠をプレイすると働く。
#[test]
fn detective_nocturn_summons_a_skeleton_when_evidence_merges() {
    let db = common::card_db();
    let mut g = setup(&db, &[CLUE], 3);
    let me = common::player_mut(&mut g, Seat::First);
    me.board = vec![card_on_board(&db, 600, 11054110), evidence(601)];

    g.step(&db, Action::Play { hand: 0 }).unwrap();

    let me = g.player(Seat::First);
    let skeleton = me
        .board
        .iter()
        .find(|u| u.card == CardId::new(SKELETON))
        .expect("the skeleton is summoned");
    assert_eq!(
        (skeleton.atk, skeleton.life),
        (3, 5),
        "+2/+4 on the printed 1/1"
    );
    assert!(skeleton.keywords.contains(Keywords::WARD), "and ward");
}

/// 《文面:11053310》
#[test]
fn nocturns_interrogation_damages_by_evidence_and_banishes_my_evidence() {
    let db = common::card_db();
    let mut g = setup(&db, &[11053310], 3);
    let me = common::player_mut(&mut g, Seat::First);
    me.board = vec![evidence(600)];
    me.board[0].sigils = 3;
    // 証拠ではない自分のアミュレットは消滅しない。
    me.board.push(card_on_board(&db, 602, 10152210));
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 5), unit(701, QUICKBLADER, 1, 5)];

    g.step(&db, Action::Play { hand: 0 }).unwrap();

    let opp = g.player(Seat::Second);
    assert_eq!(
        (opp.board[0].life, opp.board[1].life),
        (2, 2),
        "3 evidence, 3 damage"
    );
    let me = g.player(Seat::First);
    assert_eq!(
        me.board.len(),
        1,
        "my evidence amulet is banished, the other amulet stays"
    );
    assert_eq!(me.board[0].card, CardId::new(10152210));
    assert_eq!(me.banished, vec![CardId::new(CLUE)]);
}
