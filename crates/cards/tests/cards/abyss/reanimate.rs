//! 【リアニメイト】。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use cardsim_core::{Action, CardId, Evolution, Keywords, Seat, Tribes};

#[test]
fn crimson_soul_user_reanimates_the_destroyed_follower() {
    let db = common::card_db();

    // 破壊されたフォロワーにコスト1と2がいれば、コスト2の(card:10451110) が出る。死者タイプが付く。
    let mut g = setup(&db, &[CRIMSON_SOUL_USER], 4);
    common::player_mut(&mut g, Seat::First)
        .tally
        .destroyed_followers = vec![CardId::new(QUICKBLADER), CardId::new(ALMEIDA)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2);
    assert_eq!(me.board[0].card, CardId::new(CRIMSON_SOUL_USER));
    assert_eq!(me.board[1].card, CardId::new(ALMEIDA));
    assert!(me.board[1].tribes.matches(Tribes::DEPARTED));

    // 破壊されたフォロワーが無ければ何も出ない。
    let mut g = setup(&db, &[CRIMSON_SOUL_USER], 4);
    common::player_mut(&mut g, Seat::First)
        .tally
        .destroyed_followers = vec![];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).board.len(), 1);

    // 場が埋まっていれば、リアニメイトのフォロワーは一度現れてすぐ消滅する [rule:zones.board-overflow-created]。
    let mut g = setup(&db, &[CRIMSON_SOUL_USER], 4);
    common::player_mut(&mut g, Seat::First)
        .tally
        .destroyed_followers = vec![CardId::new(ALMEIDA)];
    common::player_mut(&mut g, Seat::First).board =
        (0..4).map(|i| unit(600 + i, QUICKBLADER, 1, 1)).collect();
    let banished = g.player(Seat::First).banished.len();
    let created = g.player(Seat::First).cards_created;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 5, "the reanimated follower does not stay");
    assert_eq!(me.banished.len(), banished + 1);
    assert_eq!(me.banished.last(), Some(&CardId::new(ALMEIDA)));
    assert_eq!(
        me.cards_created,
        created + 1,
        "the banished card is created"
    );

    // 候補が無ければ、場が埋まっていても何も増えない。
    let mut g = setup(&db, &[CRIMSON_SOUL_USER], 4);
    common::player_mut(&mut g, Seat::First)
        .tally
        .destroyed_followers = vec![];
    common::player_mut(&mut g, Seat::First).board =
        (0..4).map(|i| unit(600 + i, QUICKBLADER, 1, 1)).collect();
    let banished = g.player(Seat::First).banished.len();
    let created = g.player(Seat::First).cards_created;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 5);
    assert_eq!(me.banished.len(), banished);
    assert_eq!(me.cards_created, created);
}

#[test]
fn tamer_skeleton_grants_storm_to_the_reanimated_follower() {
    let db = common::card_db();

    let mut g = setup(&db, &[CRIMSON_SOUL_USER], 4);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, TAMER_SKELETON, 3, 4)];
    // (card:10451110) は死者タイプを持たない。
    // リアニメイトで出たフォロワーは死者タイプを得る [rule:reanimate.pick]。
    assert!(
        !db.get(CardId::new(ALMEIDA))
            .tribes
            .matches(Tribes::DEPARTED)
    );
    common::player_mut(&mut g, Seat::First)
        .tally
        .destroyed_followers = vec![CardId::new(ALMEIDA)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 3);
    let reanimated = &me.board[2];
    assert_eq!(reanimated.card, CardId::new(ALMEIDA));
    assert!(reanimated.keywords.contains(Keywords::STORM));
}

/// 《文面:10454110》
/// リアニメイトした2体も、同じ文の「それ」として進化する [rule:referent.same-sentence]。
#[test]
fn fediel_reanimates_two_and_evolves_both() {
    let db = common::card_db();
    let mut g = setup(&db, &[FEDIEL], 7);
    let me = common::player_mut(&mut g, Seat::First);
    me.cemetery = 6; // 【ネクロマンス_6】で6枚使う。
    me.tally.destroyed_followers = vec![CardId::new(QUICKBLADER), CardId::new(QUICKBLADER)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(
        me.board.len(),
        3,
        "the played follower and two reanimated followers"
    );
    assert!(
        me.board[1..]
            .iter()
            .all(|u| u.evolution == Evolution::Evolved),
        "both reanimated followers are evolved: {:?}",
        me.board.iter().map(|u| u.evolution).collect::<Vec<_>>()
    );
}

/// 《文面:10151140》
/// リアニメイトはこのバトルで破壊された元のコスト4以下のフォロワーから選ぶ [rule:reanimate.pick]。
/// コスト7の(card:10154120) は出ない。
#[test]
fn juggling_ghost_reanimates_up_to_cost_four() {
    let db = common::card_db();
    let mut g = setup(&db, &[10151140], 6);
    common::player_mut(&mut g, Seat::First)
        .tally
        .destroyed_followers = vec![CardId::new(10151110), CardId::new(10154120)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2);
    assert_eq!(me.board[1].card, CardId::new(10151110));
    assert!(
        me.board[1].tribes.matches(Tribes::DEPARTED),
        "reanimated followers enter as undead"
    );
}

/// リアニメイトで出た(card:10153130) 自身が【死者】として【必殺】を持つ《カードQ&A:10153130》 [rule:play.tribe-enters]。
#[test]
fn mukan_reanimated_by_juggling_ghost_gives_itself_bane() {
    let db = common::card_db();
    let mut g = setup(&db, &[10151140], 6);
    common::player_mut(&mut g, Seat::First)
        .tally
        .destroyed_followers = vec![CardId::new(10153130)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2);
    let mukan = &me.board[1];
    assert_eq!(mukan.card, CardId::new(10153130));
    assert!(mukan.tribes.matches(Tribes::DEPARTED));
    assert!(
        mukan.keywords.contains(Keywords::BANE),
        "the reanimated Mukan gives itself bane"
    );
}

/// 《文面:10254120》
/// 2体が死者として出て守護を持ち、超進化でクレストを得る。
#[test]
fn karon_reanimates_with_ward_and_gains_crest() {
    let db = common::card_db();
    let mut g = setup(&db, &[10254120], 5);
    common::player_mut(&mut g, Seat::First)
        .tally
        .destroyed_followers = vec![CardId::new(QUICKBLADER), CardId::new(ALMEIDA)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 3);
    assert_eq!(me.board[1].card, CardId::new(ALMEIDA), "reanimate 2");
    assert_eq!(me.board[2].card, CardId::new(QUICKBLADER), "reanimate 1");
    assert!(
        me.board[1..]
            .iter()
            .all(|u| u.keywords.contains(Keywords::WARD)),
        "the undead followers have ward"
    );
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(me.leader_area.crests[0].card, CardId::new(KARON_CREST));
    assert_eq!(me.leader_area.crests[0].countdown, Some(2));
}

/// 《文面:10352120》
/// エンハンスで2体出て、通常のコストでは何も出ない。
#[test]
fn fresh_gravekeeper_enhance_reanimates_two() {
    let db = common::card_db();

    let mut g = setup(&db, &[10352120], 7);
    common::player_mut(&mut g, Seat::First)
        .tally
        .destroyed_followers = vec![CardId::new(ALMEIDA), CardId::new(10153110)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(
        me.board.len(),
        3,
        "the played follower and two reanimated followers"
    );
    assert_eq!(
        me.board[1].card,
        CardId::new(10153110),
        "reanimate 5 picks the original cost 4 follower"
    );
    assert_eq!(
        me.board[2].card,
        CardId::new(ALMEIDA),
        "reanimate 3 picks the original cost 2 follower"
    );

    let mut g = setup(&db, &[10352120], 2);
    common::player_mut(&mut g, Seat::First)
        .tally
        .destroyed_followers = vec![CardId::new(ALMEIDA)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).board.len(), 1);
}

// (card:11152310) は【リアニメイト_7】をしてから自分のリーダーに3ダメージ。
#[test]
fn monstrous_resurrection_reanimates_up_to_cost_7_and_hurts_the_caster() {
    let db = common::card_db();
    let mut g = setup(&db, &[MONSTROUS_RESURRECTION], 3);
    common::player_mut(&mut g, Seat::First)
        .tally
        .destroyed_followers = vec![CardId::new(SNOWBALL_SCAMPS), CardId::new(FATAL_TAKER)];
    let own = g.player(Seat::First).life;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(SNOWBALL_SCAMPS));
    assert_eq!(me.life, own - 3);
}

/// 《文面:10051310》
/// 【リアニメイト】で場に出せるフォロワーがいなくても（2）を選べる。その場合は何も起きない 《カードQ&A:10051310》。
#[test]
fn chaotic_curse_reanimate_is_selectable_without_a_destroyed_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &[CHAOTIC_CURSE], 2);
    common::player_mut(&mut g, Seat::First)
        .tally
        .destroyed_followers = vec![];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(
        g.legal_actions(&db)
            .contains(&Action::Choose(cardsim_core::Pick::Mode(1))),
        "the reanimate mode is offered"
    );
    g.step(&db, Action::Choose(cardsim_core::Pick::Mode(1)))
        .unwrap();
    let me = g.player(Seat::First);
    assert!(me.board.is_empty());
    assert!(me.hand.is_empty());
}
