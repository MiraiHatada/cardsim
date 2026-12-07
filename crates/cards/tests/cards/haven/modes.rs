//! 【モード】の選択と、選んだ能力が働く順番。

use super::*;
use crate::common;
use cardsim_core::{Outcome, Phase};

// 《文面:10962310》
//
// 元のコストが6以上のカードが場にあると、選ばずに両方が働く。
#[test]
fn carved_promise_modes_both_with_cost_6_card() {
    let db = common::card_db();

    // 元のコストが6以上のカードが場にある場合。
    let mut g = setup(&db, &[CARVED_PROMISE], 1);
    let me = common::player_mut(&mut g, Seat::First);
    me.life = 15;
    me.board = vec![unit(600, HEALING_SISTER, 3, 5)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 5)];

    g.step(&db, Action::Play { hand: 0 }).unwrap();

    let me = g.player(Seat::First);
    assert_eq!(me.life, 17, "healed 2");
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board[0].life, 2, "3 damage dealt");

    // 元のコストが6以上のカードが場にない場合は1つ選ぶ。
    let mut g = setup(&db, &[CARVED_PROMISE], 1);
    let me = common::player_mut(&mut g, Seat::First);
    me.life = 15;
    me.board = vec![unit(600, ORDINANCE_MEMBER, 2, 2)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 5)];

    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(0))).unwrap();

    let me = g.player(Seat::First);
    assert_eq!(me.life, 15, "heal did not trigger");
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board[0].life, 2, "3 damage dealt");
}

// 《文面:10864120》
//
// モード（2）が「これに3ダメージ」より先に働く [rule:mode.at-trigger-sentence]。
// 相手のリーダーを倒すと、その後の自傷は起きない。
#[test]
fn the_lethal_mode_happens_before_the_self_damage() {
    let db = common::card_db();
    let mut game = setup(&db, &[10864120], 5);
    common::player_mut(&mut game, Seat::Second).life = 3;
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(modes(&game, &db), vec![0, 1, 2]);
    game.step(&db, Action::Choose(Pick::Mode(1))).unwrap();

    assert_eq!(game.phase, Phase::Over(Outcome::Win(Seat::First)));
    let lithel = &game.player(Seat::First).board[0];
    assert_eq!(
        lithel.life, 4,
        "the self-damage does not happen after the game ends"
    );
}

/// 《文面:11063310》
#[test]
fn barren_testimony_damages_and_gains_the_crest_or_summons_a_rabbit() {
    let db = common::card_db();
    let mut g = setup(&db, &[11063310], 3);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 6)];

    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(modes(&g, &db), vec![0, 1], "phase {:?}", g.phase);
    g.step(&db, Action::Choose(Pick::Mode(0))).unwrap();

    assert_eq!(g.player(Seat::Second).board[0].life, 2, "4 damage");
    assert_eq!(
        g.player(Seat::First).leader_area.crests[0].card,
        CardId::new(11063312),
        "the crest"
    );

    let mut g = setup(&db, &[11063310], 3);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    let me = g.player(Seat::First);
    assert!(
        me.board.iter().any(|u| u.card == CardId::new(90061140)),
        "the rabbit is summoned"
    );
}
