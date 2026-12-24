//! リーダーの回復。

use super::*;
use crate::common;
use crate::common::card_db;

// (card:10771110)。
#[test]
fn edgy_master_heal_and_evolve() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    set_turn(&mut game, 5);
    add_follower(&mut game, Seat::First, 1, EDGY_MASTER, 3, 3);
    common::player_mut(&mut game, Seat::First).life = 15;
    common::player_mut(&mut game, Seat::First).ep = 1;

    // 進化で(card:90071150) が出る。
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 2);
    assert_eq!(p1.board[1].card, CardId::new(MYSTIC_ARTIFACT));
    // アーティファクトフォロワーが出たのでリーダーが1回復する。
    assert_eq!(p1.life, 16);
}

// (card:10872310)。
#[test]
fn untainted_days_super_evolve_turn() {
    let db = card_db();

    // 超進化可能ターン: ドロー + 回復
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        set_turn(&mut game, 7);
        common::player_mut(&mut game, Seat::First).life = 15;
        give_hand(&mut game, UNTAINTED_DAYS);

        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let p1 = game.player(Seat::First);
        assert_eq!(p1.hand.len(), 2);
        assert_eq!(p1.life, 17);
    }

    // 超進化可能ターン以外: ドローのみ
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        set_turn(&mut game, 5);
        common::player_mut(&mut game, Seat::First).life = 15;
        give_hand(&mut game, UNTAINTED_DAYS);

        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let p1 = game.player(Seat::First);
        assert_eq!(p1.hand.len(), 2);
        assert_eq!(p1.life, 15);
    }
}

// (card:10972110)。
#[test]
fn polished_bodyguard_highlander() {
    let db = card_db();

    // ハイランダーなら4ダメージと4回復。
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        common::set_deck(&mut game, Seat::First, &[10071120, 10071130]);
        common::player_mut(&mut game, Seat::First).life = 15;
        add_follower(&mut game, Seat::Second, 2, 10041110, 1, 5);
        give_hand(&mut game, POLISHED_BODYGUARD);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        assert_eq!(game.player(Seat::Second).board[0].life, 1); // 5 - 4
        assert_eq!(game.player(Seat::First).life, 19);
    }

    // ハイランダーでないなら効果なし
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        common::set_deck(&mut game, Seat::First, &[10071120, 10071120]);
        common::player_mut(&mut game, Seat::First).life = 15;
        add_follower(&mut game, Seat::Second, 2, 10041110, 1, 5);
        give_hand(&mut game, POLISHED_BODYGUARD);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Main(Seat::First));

        assert_eq!(game.player(Seat::Second).board[0].life, 5);
        assert_eq!(game.player(Seat::First).life, 15);
    }
}

/// 《文面:90074210》
///
/// 次の自分のターン開始時にカウントが0になって働く。
#[test]
fn white_chapter_heals_and_summons_black_chapter() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[], 0));
    let me = common::player_mut(&mut g, Seat::First);
    me.board = vec![board_card(&db, 600, WHITE_CHAPTER)];
    me.life = 15;
    g.step(&db, Action::EndTurn).unwrap(); // 自分のターン終了
    g.step(&db, Action::EndTurn).unwrap(); // 相手のターン終了 → 自分のターン開始
    let me = g.player(Seat::First);
    assert_eq!(me.life, 16, "heals own leader by 1");
    assert_eq!(board_ids(&g, Seat::First), vec![BLACK_CHAPTER]);
    assert_eq!(me.board[0].countdown, Some(1));
}

/// 《文面:11173310》
///
/// 両リーダーの体力が等しければダメージも回復もない 《カードQ&A:11173310》。
#[test]
fn innocent_shopping_damages_or_heals_by_comparing_leader_life() {
    let db = card_db();
    for (mine, theirs, mine_after, theirs_after) in
        [(16, 15, 16, 13), (14, 15, 17, 15), (15, 15, 15, 15)]
    {
        let mut g = setup(&db, &Setup::new(&[SHOPPING], 2));
        common::player_mut(&mut g, Seat::First).life = mine;
        common::player_mut(&mut g, Seat::Second).life = theirs;
        play(&mut g, &db, SHOPPING);

        assert_eq!(
            (g.player(Seat::First).life, g.player(Seat::Second).life),
            (mine_after, theirs_after),
            "life {mine} vs {theirs}"
        );
    }
}
