//! ダメージ・破壊・消滅：フォロワーとリーダーの体力を減らす効果。

use super::*;
use crate::common;

/// 《文面:10332110》
/// これ自身はダメージを受けず、コスト5のままなら引かない。
#[test]
fn truth_prayer_damages_the_others_and_draws_only_when_the_cost_differs() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![TRUTH_PRAYER], 5, 10));
    common::player_mut(&mut g, Seat::First).board =
        vec![unit(600, QUICKBLADER, 2, 2, Keywords::NONE, 0)];
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, QUICKBLADER, 3, 3, Keywords::NONE, 0),
        unit(701, QUICKBLADER, 3, 5, Keywords::NONE, 0),
    ];
    step(&mut g, &db, Action::Play { hand: 0 });
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1, "own 2/2 dies from 3 damage");
    assert_eq!(
        (me.board[0].atk, me.board[0].life),
        (3, 2),
        "this one is unharmed"
    );
    assert_eq!(me.hand.len(), 0, "cost 5, so no draw");
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1, "the 3/3 dies");
    assert_eq!(opp.board[0].life, 2, "the 3/5 survives with 2");

    let mut g = setup(&db, &Setup::evolve(vec![TRUTH_PRAYER], 6, 10));
    common::player_mut(&mut g, Seat::First).hand[0]
        .state_mut()
        .cost = cardsim_core::Timed::settled(1); // コスト6
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(
        g.player(Seat::First).hand.len(),
        2,
        "cost is not 5, so draw two"
    );
}

/// 《文面:10334110》
/// 選んだ1枚と同名が消え、別のカードは残る。消滅なので墓場にも行かない。
#[test]
fn vehariya_banishes_the_chosen_and_the_same_named() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![VEHARIYA], 2, 10));
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, QUON, 3, 3, Keywords::NONE, 0),
        unit(701, QUON, 3, 3, Keywords::NONE, 0),
        unit(702, QUICKBLADER, 1, 1, Keywords::NONE, 0),
    ];
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::SuperEvolve { unit: 0 });
    step(&mut g, &db, Action::Choose(Pick::Enemy(0)));
    let opp = g.player(Seat::Second);
    assert_eq!(
        opp.board.len(),
        1,
        "the two same-named followers are banished"
    );
    assert_eq!(
        opp.board[0].card,
        CardId::new(QUICKBLADER),
        "the other card remains"
    );
    assert_eq!(opp.cemetery, 0, "banish does not go to the cemetery");
}

/// 《文面:90033310》
/// 2枚引いて相手のフォロワー1枚に2ダメージ。
#[test]
fn grown_desu_draws_two_and_damages_one() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![GROWN_DESU], 1, 10));
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 3, 5, Keywords::NONE, 0)];
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(g.player(Seat::First).hand.len(), 2, "draw two");
    assert_eq!(g.player(Seat::Second).board[0].life, 3, "2 damage");
}

// 《文面:10431310》
// 相手のフォロワーそれぞれに6ダメージを与え、自分のリーダーの体力を3回復する。
#[test]
fn rune_ritual_damages_the_enemy_board_and_heals() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![RUNE_RITUAL], 7, 7));
    common::player_mut(&mut g, Seat::First).life = 15;
    let opp = common::player_mut(&mut g, Seat::Second);
    opp.board
        .push(unit(501, QUICKBLADER, 1, 5, Keywords::NONE, 0));
    opp.board
        .push(unit(502, QUICKBLADER, 1, 7, Keywords::NONE, 0));
    step(&mut g, &db, Action::Play { hand: 0 });
    let me = g.player(Seat::First);
    let opp = g.player(Seat::Second);
    assert_eq!(me.life, 18);
    assert_eq!(opp.board.len(), 1);
    assert_eq!(opp.board[0].life, 1);
}

// (card:10933310)：(card:10931110) を出し、相手のフォロワー1枚に7ダメージを2回行う（1回ごとに引き直す） [rule:random.repeat-redraw]。
#[test]
fn raven_nirvana_summons_a_subject_and_damages_twice() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![RAVEN_NIRVANA], 5, 7));
    let opp = common::player_mut(&mut g, Seat::Second);
    opp.board
        .push(unit(501, QUICKBLADER, 1, 5, Keywords::NONE, 0));
    opp.board
        .push(unit(502, QUICKBLADER, 1, 5, Keywords::NONE, 0));

    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    let opp = g.player(Seat::Second);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(IMMERSIVE_SUBJECT));
    assert_eq!(opp.board.len(), 0);
}

// 《文面:90031310》
// 相手のフォロワー1枚に3ダメージ。
#[test]
fn manaria_missile_damages_a_random_enemy() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![MANARIA_MISSILE], 1, 7));
    let opp = common::player_mut(&mut g, Seat::Second);
    opp.board
        .push(unit(501, QUICKBLADER, 1, 3, Keywords::NONE, 0));

    step(&mut g, &db, Action::Play { hand: 0 });

    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 0);
}

// 《文面:90034340》
// 相手のフォロワー全体に5ダメージ。
#[test]
fn sonic_four_damages_every_enemy_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![SONIC_FOUR], 1, 7));
    let opp = common::player_mut(&mut g, Seat::Second);
    opp.board
        .push(unit(501, QUICKBLADER, 1, 5, Keywords::NONE, 0));
    opp.board
        .push(unit(502, QUICKBLADER, 1, 6, Keywords::NONE, 0));

    step(&mut g, &db, Action::Play { hand: 0 });

    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1);
    assert_eq!(opp.board[0].life, 1);
}

// 《文面:11034120》
// 土の印5個なら、古い順に体力の分だけ割りふり、余りをリーダーに与える [rule:damage.distribute-with-leader]。
#[test]
fn chimera_splits_its_damage_by_the_earth_sigils() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![CHIMERA], 8));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 5)];
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, QUICKBLADER, 1, 2, Keywords::NONE, 0),
        unit(701, QUICKBLADER, 1, 2, Keywords::NONE, 0),
    ];

    step(&mut g, &db, Action::Play { hand: 0 });

    let opp = g.player(Seat::Second);
    assert!(opp.board.is_empty(), "each 1/2 takes its 2");
    assert_eq!(opp.life, 19, "the remaining 1 goes to the leader");
    assert_eq!(
        g.player(Seat::First).board[1].atk,
        8,
        "the chimera itself is printed 8/8"
    );
}

// (card:11034120) のXが0なら、何も割りふらない《カードQ&A:11034120》 [rule:damage.distribute-zero]。
#[test]
fn chimera_does_nothing_without_earth_sigils() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![CHIMERA], 8));
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 5, Keywords::NONE, 0)];

    step(&mut g, &db, Action::Play { hand: 0 });

    assert_eq!(g.player(Seat::Second).board[0].life, 5);
    assert_eq!(g.player(Seat::Second).life, 20);
}
