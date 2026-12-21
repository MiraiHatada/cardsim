//! 味方のフォロワーを強化する効果。

use super::*;
use crate::common;
use crate::common::card_db;

// 《文面:10913110》
#[test]
fn branch_boss_draws_and_buffs_on_evolve() {
    let db = card_db();

    // 【コンボ_3】に届かなければ引かない。
    {
        let mut game = setup_game(&db);
        give_hand(&mut game, Seat::First, BRANCH_BOSS);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.player(Seat::First).hand.len(), 0);
    }

    // 【コンボ_3】を満たすと2枚引き、進化時に他の味方フォロワーへ+1/+1と【突進】を与える。
    {
        let mut game = setup_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.combo = 2;
        p1.turns_taken = 5;
        p1.ep = 1;
        // 他の味方フォロワーとして(card:90011110) を置く。
        add_follower_with_tribes(
            &mut game,
            Seat::First,
            101,
            FAIRY,
            1,
            1,
            cardsim_core::Tribes::PIXIE,
        );

        give_hand(&mut game, Seat::First, BRANCH_BOSS);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        // 2枚引く。
        assert_eq!(game.player(Seat::First).hand.len(), 2);

        // 添え字1の(card:10913110) を進化させる。
        game.step(&db, Action::Evolve { unit: 1 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        // 他の味方フォロワー（添え字0）を選ぶ。
        game.step(&db, Action::Choose(Pick::Ally(0))).unwrap();

        let board = &game.player(Seat::First).board;
        assert_eq!((board[0].atk, board[0].life), (2, 2));
        assert!(board[0].keywords.contains(Keywords::RUSH));
    }
}

// 《文面:10814110》
#[test]
fn setus_and_maisia_destroys_and_buffs_others() {
    let db = card_db();
    let mut game = setup_game(&db);
    add_follower(&mut game, Seat::First, 101, QUICKBLADER, 1, 1);
    add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 2, 2);

    give_hand(&mut game, Seat::First, SETUS_AND_MAISIA);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    assert!(game.player(Seat::Second).board.is_empty());
    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 2);
    assert_eq!((p1.board[0].atk, p1.board[0].life), (2, 2));
    assert_eq!((p1.board[1].atk, p1.board[1].life), (4, 6));
}

/// 《文面:10213110》
///
/// 進化で(card:90011110) だけが+1/+0。
#[test]
fn forest_chivalry_cynthia_buffs_fairies_on_evolve() {
    let db = card_db();
    let mut g = setup_hand(&db, &[FOREST_CHIVALRY_CYNTHIA], 4);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).board.len(), 3);
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert!(
        me.board[1..].iter().all(|u| (u.atk, u.life) == (2, 1)),
        "the fairies get +1/+0"
    );
    assert_eq!(
        me.board[0].atk, 6,
        "Cynthia is not a fairy, so only the evolve bonus"
    );
    assert_eq!(me.board[0].evolution, Evolution::Evolved);
}

// 《文面:11012110》
#[test]
fn curious_rat_buffs_itself_with_two_other_original_cost_one_cards() {
    let db = card_db();

    // 他のコスト1のカードが1枚だけなら能力は働かない。
    {
        let mut game = setup_game(&db);
        add_follower_with_tribes(
            &mut game,
            Seat::First,
            101,
            FAIRY,
            1,
            1,
            cardsim_core::Tribes::PIXIE,
        );
        give_hand(&mut game, Seat::First, CURIOUS_RAT);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let rat = game.player(Seat::First).board.last().expect("the rat");
        assert_eq!((rat.atk, rat.life), (1, 1));
        assert!(rat.keywords.contains(Keywords::RUSH));
    }

    // 他のコスト1のカードが2枚なら+2/+1する。
    {
        let mut game = setup_game(&db);
        add_follower_with_tribes(
            &mut game,
            Seat::First,
            101,
            FAIRY,
            1,
            1,
            cardsim_core::Tribes::PIXIE,
        );
        add_follower_with_tribes(
            &mut game,
            Seat::First,
            102,
            FAIRY,
            1,
            1,
            cardsim_core::Tribes::PIXIE,
        );
        give_hand(&mut game, Seat::First, CURIOUS_RAT);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let rat = game.player(Seat::First).board.last().expect("the rat");
        assert_eq!((rat.atk, rat.life), (3, 2));
    }
}

// 《文面:11014110》
#[test]
fn detective_noshe_buffs_the_other_followers_on_super_evolve() {
    let db = card_db();
    let mut game = setup_game(&db);
    add_follower(&mut game, Seat::First, 101, DETECTIVE_NOSHE, 5, 4);
    add_follower(&mut game, Seat::First, 102, QUICKBLADER, 2, 2);
    add_follower(&mut game, Seat::First, 103, QUICKBLADER, 2, 2);

    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();

    let board = &game.player(Seat::First).board;
    assert_eq!(
        (board[0].atk, board[0].life),
        (8, 7),
        "super evolve gives +3/+3 to itself"
    );
    assert_eq!((board[1].atk, board[1].life), (4, 2), "+2/+0");
    assert_eq!((board[2].atk, board[2].life), (4, 2), "+2/+0");
}
