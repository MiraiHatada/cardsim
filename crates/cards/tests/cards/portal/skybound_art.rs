//! 【奥義】と奥義ゲージ。

use super::*;
use crate::common;
use crate::common::card_db;

// (card:10471120)。
#[test]
fn tsubasa_adds_gauge() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    give_hand(&mut game, TSUBASA);
    give_hand(&mut game, EUSTACE);
    assert_eq!(game.player(Seat::First).hand[1].state().evolutions_seen, 0);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let p1 = game.player(Seat::First);
    assert_eq!(p1.hand[0].state().evolutions_seen, 1);
}

// (card:10472110)。
#[test]
fn eustace_skybound_art_and_clash() {
    let db = card_db();

    // 奥義10以上: 他の進化前フォロワーを選んで進化
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        common::player_mut(&mut game, Seat::First).turns_taken = 10;
        add_follower(&mut game, Seat::First, 1, 10071120, 2, 1);
        give_hand(&mut game, EUSTACE);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Ally(0))).unwrap();

        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].evolution, Evolution::Evolved);
        assert_eq!(p1.board[1].evolution, Evolution::Evolved);
    }

    // 奥義10未満: 進化しない
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        set_turn(&mut game, 5);
        add_follower(&mut game, Seat::First, 1, 10071120, 2, 1);
        give_hand(&mut game, EUSTACE);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Main(Seat::First));
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].evolution, Evolution::None);
        assert_eq!(p1.board[1].evolution, Evolution::None);
    }

    // 交戦時: 交戦相手に3ダメージ
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        add_follower(&mut game, Seat::First, 1, EUSTACE, 5, 4);
        add_follower(&mut game, Seat::Second, 2, 10041110, 1, 10);

        game.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Follower(0),
            },
        )
        .unwrap();

        let p2 = game.player(Seat::Second);
        // 交戦時3ダメージ + 攻撃の5ダメージ = 計8ダメージ、残り体力2
        assert_eq!(p2.board[0].life, 2);
    }
}

// (card:10473310)。
#[test]
fn chaos_legion_super_skybound_art() {
    let db = card_db();

    // 解放奥義15以上: 6ダメージ
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        common::player_mut(&mut game, Seat::First).turns_taken = 15;
        add_follower(&mut game, Seat::Second, 2, 10041110, 1, 10);
        give_hand(&mut game, CHAOS_LEGION);

        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let p2 = game.player(Seat::Second);
        assert_eq!(p2.board[0].life, 4); // 10 - 6
        assert_eq!(p2.life, 14); // 20 - 6
    }

    // 解放奥義15未満: 3ダメージ
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        set_turn(&mut game, 6);
        add_follower(&mut game, Seat::Second, 2, 10041110, 1, 10);
        give_hand(&mut game, CHAOS_LEGION);

        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let p2 = game.player(Seat::Second);
        assert_eq!(p2.board[0].life, 7); // 10 - 3
        assert_eq!(p2.life, 17); // 20 - 3
    }
}

/// 《文面:10474110》
///
/// 1ダメージを6回。相手プレイヤーの手札のフォロワーは+1/+0。ゲージ9では【奥義】が働かず、ゲージ10でクレストを持つ。
#[test]
fn luo_damages_six_times_and_buffs_enemy_hand_followers() {
    let db = card_db();
    let mut g = setup(&db, &Setup::with_deck(&[LO], common::QUICKBLADER, 42));
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.turns_taken = 9;
        me.max_pp = 9;
        me.pp = me.pp.min(9);
        common::player_mut(&mut g, Seat::Second).board = vec![
            unit(9003, common::QUICKBLADER, 1, 10, 1),
            unit(9004, common::QUICKBLADER, 1, 10, 1),
        ];
        common::player_mut(&mut g, Seat::Second).hand = vec![
            common::make_hand_card(700, common::QUICKBLADER),
            common::make_hand_card(701, common::QUICKBLADER),
        ];
    }
    play(&mut g, &db, LO);
    let total: i32 = g.player(Seat::Second).board.iter().map(|u| u.life).sum();
    assert_eq!(total, 14, "1 damage six times");
    assert!(
        g.player(Seat::Second)
            .hand
            .iter()
            .all(|h| h.state().atk_mod == 1 && h.state().life_mod == 0),
        "every enemy hand follower gets +1/+0"
    );
    assert!(
        g.player(Seat::First).leader_area.crests.is_empty(),
        "skybound art does not work at gauge 9"
    );

    // ゲージ10で【奥義】。
    let mut g = setup(&db, &Setup::with_deck(&[LO], common::QUICKBLADER, 42));
    common::player_mut(&mut g, Seat::First).turns_taken = 10;
    play(&mut g, &db, LO);
    assert_eq!(
        g.player(Seat::First).leader_area.crests[0].card,
        CardId::new(LO_CREST),
        "skybound art grants the crest"
    );
}
