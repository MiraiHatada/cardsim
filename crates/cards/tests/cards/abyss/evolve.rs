//! 進化・超進化で働く効果。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use cardsim_core::{Action, CardId, Evolution, Phase, Pick, Seat};

/// 《文面:10752310》
/// 1つの文で出した3体すべてを「それ」が指す [rule:referent.same-sentence]。
/// 出す組を生成の呼び出しごとに区切ると、最後の1体しか進化しない。
#[test]
fn youth_song_evolves_every_summoned_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &[YOUTH_SONG], 7);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    let cards: Vec<CardId> = me.board.iter().map(|u| u.card).collect();
    assert_eq!(
        cards,
        vec![CardId::new(GHOST), CardId::new(BAT), CardId::new(SKELETON)],
        "cards are summoned in the stated order"
    );
    assert!(
        me.board.iter().all(|u| u.evolution == Evolution::Evolved),
        "all three are evolved by the same sentence: {:?}",
        me.board.iter().map(|u| u.evolution).collect::<Vec<_>>()
    );
}

/// 《文面:10151120》
/// 進化で(card:90051120) が2枚出る。
#[test]
fn nameless_devil_evolve_summons_two_bats() {
    let db = common::card_db();
    let mut g = setup(&db, &[10151120], 2);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).board.len(), 1);
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 3, "the evolved follower and two tokens");
    assert!(me.board[1..].iter().all(|u| u.card == CardId::new(BAT)));
}

/// 《文面:10251110》
/// 2枚を選んで破壊し、自分のリーダーが2ダメージを受ける。
#[test]
fn raven_evolve_destroys_two_and_hurts_leader() {
    let db = common::card_db();
    let mut g = setup(&db, &[10251110], 5);
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 1), unit(701, QUICKBLADER, 1, 1)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(g.phase, Phase::Choosing(Seat::First));
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(1))).unwrap();
    assert!(
        g.player(Seat::Second).board.is_empty(),
        "both followers are destroyed"
    );
    assert_eq!(g.player(Seat::First).life, 18);
}

/// 《文面:11053110》
///
/// 超進化でも、出たときと同じ召喚がもう一度起きる。
#[test]
fn grave_nurse_super_evolve_summons_the_bane_ghost() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![card_on_board(&db, 600, 11053110)];

    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();

    let me = g.player(Seat::First);
    let ghost = me
        .board
        .iter()
        .find(|u| u.card == CardId::new(GHOST))
        .expect("the super evolve summons the ghost");
    assert!(ghost.keywords.contains(Keywords::BANE));
}

/// 《文面:10052120》
/// 【超進化時】の「それ」は、同じ超進化の【進化時】で場に出した2体を指す [rule:referent.evolve-and-super-board]。
#[test]
fn lovers_necromancer_super_evolve_grants_drain_to_the_ghosts() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![card_on_board(&db, 600, 10052120)];

    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();

    let ghosts: Vec<_> = g
        .player(Seat::First)
        .board
        .iter()
        .filter(|u| u.card == CardId::new(GHOST))
        .collect();
    assert_eq!(ghosts.len(), 2, "the evolve puts two ghosts on the board");
    assert!(
        ghosts.iter().all(|u| u.keywords.contains(Keywords::DRAIN)),
        "both ghosts get drain: {:?}",
        ghosts.iter().map(|u| u.keywords).collect::<Vec<_>>()
    );
}

/// (card:10052120) をふつうに進化すると、【超進化時】は働かず、出した(card:90051130) 2体は【ドレイン】を持たない。
#[test]
fn lovers_necromancer_plain_evolve_leaves_the_ghosts_without_drain() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![card_on_board(&db, 600, 10052120)];

    g.step(&db, Action::Evolve { unit: 0 }).unwrap();

    let ghosts: Vec<_> = g
        .player(Seat::First)
        .board
        .iter()
        .filter(|u| u.card == CardId::new(GHOST))
        .collect();
    assert_eq!(ghosts.len(), 2, "the evolve puts two ghosts on the board");
    assert!(
        ghosts.iter().all(|u| !u.keywords.contains(Keywords::DRAIN)),
        "no ghost gets drain: {:?}",
        ghosts.iter().map(|u| u.keywords).collect::<Vec<_>>()
    );
}

/// 《文面:11052110》
///
/// 【進化時】は(card:90001210) を場に出す。
#[test]
fn grave_keeper_summons_evidence_on_evolve() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![card_on_board(&db, 600, 11052110)];

    g.step(&db, Action::Evolve { unit: 0 }).unwrap();

    let me = g.player(Seat::First);
    assert!(
        me.board.iter().any(|u| u.card == CardId::new(CLUE)),
        "the evidence comes to the board"
    );
}

// (card:11154110) の進化は「リーダーすべてに1ダメージ。」を1回、超進化は2回行う。
// 1回ごとにクレストが働き、(card:90051120) が1枚ずつ出る。
#[test]
fn vania_evolve_repeats_the_damage_once_and_super_evolve_twice() {
    let db = common::card_db();
    for (action, hits) in [
        (Action::Evolve { unit: 0 }, 1),
        (Action::SuperEvolve { unit: 0 }, 2),
    ] {
        let mut g = setup(&db, &[VANIA], 5);
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        let bats = |g: &Game| {
            let board = &g.player(Seat::First).board;
            board.iter().filter(|u| u.card == CardId::new(BAT)).count()
        };
        let own = g.player(Seat::First).life;
        let enemy = g.player(Seat::Second).life;
        assert_eq!(bats(&g), 1, "the fanfare damage");
        g.step(&db, action).unwrap();
        assert_eq!(g.player(Seat::First).life, own - hits, "{action:?}");
        assert_eq!(g.player(Seat::Second).life, enemy - hits, "{action:?}");
        assert_eq!(bats(&g), 1 + hits as usize, "{action:?}");
    }
}
