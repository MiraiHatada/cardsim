//! 【奥義】と【解放奥義】。

use super::*;
use crate::common;
use crate::common::card_db;

// 《文面:10413110》
#[test]
fn cupitan_evolves_and_damages_by_turns_taken() {
    let db = card_db();

    // 5ターン目。奥義も解放奥義も働かない。
    {
        let mut game = setup_game(&db);
        common::player_mut(&mut game, Seat::First).turns_taken = 5;
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 1, 10);
        give_hand(&mut game, Seat::First, CUPITAN);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let cupitan = &game.player(Seat::First).board[0];
        assert_eq!(cupitan.evolution, Evolution::None);
        assert_eq!(game.player(Seat::Second).board[0].life, 10);
        assert_eq!(game.player(Seat::Second).life, 20);
    }

    // 10ターン目。奥義だけが働き、進化して7回ダメージを与える。解放奥義は働かない。
    {
        let mut game = setup_game(&db);
        common::player_mut(&mut game, Seat::First).turns_taken = 10;
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 1, 10);
        give_hand(&mut game, Seat::First, CUPITAN);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let cupitan = &game.player(Seat::First).board[0];
        assert_eq!(cupitan.evolution, Evolution::Evolved);
        assert_eq!(game.player(Seat::Second).board[0].life, 3); // 10 - 7 = 3
        assert_eq!(game.player(Seat::Second).life, 20);
    }

    // 15ターン目。奥義と解放奥義の両方が働く。
    {
        let mut game = setup_game(&db);
        common::player_mut(&mut game, Seat::First).turns_taken = 15;
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 1, 10);
        give_hand(&mut game, Seat::First, CUPITAN);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let cupitan = &game.player(Seat::First).board[0];
        assert_eq!(cupitan.evolution, Evolution::Evolved);
        assert_eq!(game.player(Seat::Second).board[0].life, 3);
        assert_eq!(game.player(Seat::Second).life, 17); // 20 - 3 = 17
    }
}

// EPの回復は最初のEPの2を超えない。
// EP 1は2になり、EP 2は2のまま [rule:zones.ep-recover-cap]。
// 【奥義】は奥義ゲージ10以上で働く [rule:ougi.gauge]。
#[test]
fn ewiya_recovers_ep_but_never_above_two() {
    let db = card_db();

    // ゲージ10・EP 1 → 2になる。
    let mut g = setup_with(&db, &[EWIYA], QUICKBLADER, 42);
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.turns_taken = 10;
        me.ep = 1;
    }
    play(&mut g, &db, EWIYA);
    assert_eq!(g.player(Seat::First).ep, 2, "EP 1 is recovered to 2");

    // EP 2からは回復しない（最初のEPを超えない）。
    let mut g = setup_with(&db, &[EWIYA], QUICKBLADER, 42);
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.turns_taken = 10;
        me.ep = 2;
    }
    play(&mut g, &db, EWIYA);
    assert_eq!(g.player(Seat::First).ep, 2, "EP never exceeds 2");

    // ゲージ9では働かない。
    let mut g = setup_with(&db, &[EWIYA], QUICKBLADER, 42);
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.turns_taken = 9;
        me.ep = 1;
    }
    play(&mut g, &db, EWIYA);
    assert_eq!(
        g.player(Seat::First).ep,
        1,
        "the skybound art does not work below 10"
    );
}
