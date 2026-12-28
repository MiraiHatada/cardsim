//! ダメージを与える効果と、選び方・回数。

use super::*;
use crate::common;
use crate::common::card_db;

// (card:10221110)：【ファンファーレ】で相手フォロワーのうち2枚を無作為に選び、それぞれに1点。
#[test]
fn serie_fanfare_damages_two_random_enemy_followers() {
    let db = card_db();
    let mut game = common::init_game(&db);

    put_in_hand(&mut game, Seat::First, &[SERIE], 2);
    common::player_mut(&mut game, Seat::Second).board = vec![
        common::make_unit(
            2,
            DRAGON_FOLLOWER,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            1,
        ),
        common::make_unit(
            3,
            DRAGON_FOLLOWER,
            CardKind::Follower,
            3,
            3,
            Keywords::NONE,
            1,
        ),
    ];

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p2 = game.player(Seat::Second);
    assert_eq!(p2.board.len(), 2);
    assert_eq!(p2.board[0].life, 1);
    assert_eq!(p2.board[1].life, 2);

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 1);
    assert_eq!(p1.board[0].card, CardId::new(SERIE));
}

// (card:10222310)：相手フォロワー1枚に4点。【エンハンス_4】では3枚。
#[test]
fn three_princesses_strike_hits_one_or_three_followers() {
    let db = card_db();

    // 1. 2 PPでは強化されず、ランダムなフォロワー1枚に4ダメージ。
    {
        let mut game = common::init_game(&db);
        put_in_hand(&mut game, Seat::First, &[THREE_PRINCESSES_STRIKE], 2);
        common::player_mut(&mut game, Seat::Second).board.clear();
        for i in 0..3 {
            common::player_mut(&mut game, Seat::Second)
                .board
                .push(common::make_unit(
                    i + 2,
                    DRAGON_FOLLOWER,
                    CardKind::Follower,
                    5,
                    5,
                    Keywords::NONE,
                    1,
                ));
        }

        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let p2 = game.player(Seat::Second);
        assert_eq!(p2.board.len(), 3);
        let damaged_count = p2.board.iter().filter(|u| u.life == 1).count();
        let undamaged_count = p2.board.iter().filter(|u| u.life == 5).count();
        assert_eq!(damaged_count, 1);
        assert_eq!(undamaged_count, 2);
    }

    // 2. 4 PPでは強化され、ランダムなフォロワー3枚に4ダメージ。
    {
        let mut game = common::init_game(&db);
        put_in_hand(&mut game, Seat::First, &[THREE_PRINCESSES_STRIKE], 4);
        common::player_mut(&mut game, Seat::Second).board.clear();
        for i in 0..3 {
            common::player_mut(&mut game, Seat::Second)
                .board
                .push(common::make_unit(
                    i + 2,
                    DRAGON_FOLLOWER,
                    CardKind::Follower,
                    5,
                    5,
                    Keywords::NONE,
                    1,
                ));
        }

        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let p2 = game.player(Seat::Second);
        assert_eq!(p2.board.len(), 3);
        for u in &p2.board {
            assert_eq!(u.life, 1);
        }
    }
}

// (card:10422110)：【ファンファーレ】で相手フォロワー全体に3点。【威圧】。
#[test]
fn agravain_fanfare_damages_all_enemy_followers() {
    let db = card_db();
    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[AGRAVAIN], 6);

    common::player_mut(&mut game, Seat::Second).board.clear();
    common::player_mut(&mut game, Seat::Second)
        .board
        .push(common::make_unit(
            2,
            DRAGON_FOLLOWER,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            1,
        ));
    common::player_mut(&mut game, Seat::Second)
        .board
        .push(common::make_unit(
            3,
            DRAGON_FOLLOWER,
            CardKind::Follower,
            3,
            3,
            Keywords::NONE,
            1,
        ));
    common::player_mut(&mut game, Seat::Second)
        .board
        .push(common::make_unit(
            4,
            DRAGON_FOLLOWER,
            CardKind::Follower,
            4,
            5,
            Keywords::NONE,
            1,
        ));

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p2 = game.player(Seat::Second);
    assert_eq!(p2.board.len(), 1);
    assert_eq!(p2.board[0].life, 2); // 5 - 3 = 2。
}

// (card:10822120)：【威圧】。登場時に相手フォロワー全体へ6点。
#[test]
fn oda_nobunaga_fanfare_damages_all_enemy_followers() {
    let db = card_db();
    let mut game = common::init_game(&db);

    put_in_hand(&mut game, Seat::First, &[ODA_NOBUNAGA], 10);

    common::player_mut(&mut game, Seat::Second).board.clear();
    common::player_mut(&mut game, Seat::Second)
        .board
        .push(common::make_unit(
            10,
            DRAGON_FOLLOWER,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        ));
    common::player_mut(&mut game, Seat::Second)
        .board
        .push(common::make_unit(
            20,
            DRAGON_FOLLOWER,
            CardKind::Follower,
            8,
            8,
            Keywords::NONE,
            1,
        ));

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p2 = game.player(Seat::Second);
    assert_eq!(p2.board.len(), 1);
    assert_eq!(p2.board[0].life, 2); // 8 - 6 = 2。

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 1);
    assert_eq!(p1.board[0].atk, 10);
    assert_eq!(p1.board[0].life, 10);
    assert!(p1.board[0].keywords.contains(Keywords::INTIMIDATE));
}

// 《文面:10323110》
//
// 財宝をプレイするたびに3ダメージ。
#[test]
fn usurping_unifier_adds_loot_and_damages_when_one_is_played() {
    let db = card_db();
    let mut g = evolvable_game(&db, &[USURPING_UNIFIER], 7);
    common::player_mut(&mut g, Seat::Second).board = vec![follower(700, QUICKBLADER, 1, 9)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(hand_ids(&g, Seat::First), vec![GOLDEN_CUP, GOLDEN_SHOES]);

    g.step(&db, Action::Play { hand: 0 }).unwrap(); // (card:90021320)（財宝、1コスト）
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        6,
        "3 damage when a loot card is played"
    );
    // (card:90021330)（財宝、1コスト。自分のフォロワー1枚を選ぶ）。
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        3,
        "3 damage each time a loot card is played"
    );

    let pp = g.player(Seat::First).pp;
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).pp, pp + 1, "+1 PP on evolve");
}

#[test]
fn kissho_frog_damages_all_enemy_followers_at_turn_end() {
    let db = card_db();
    for (spells, dmg) in [(1, 0), (2, 5)] {
        let mut game = common::init_game(&db);
        enemy_followers_of(&db, &mut game, FEROCIOUS_COMMANDER, 1);
        common::player_mut(&mut game, Seat::Second).board[0].life = 9;
        common::player_mut(&mut game, Seat::Second).board[0].max_life = 9;
        common::player_mut(&mut game, Seat::First).board = vec![card_unit(&db, 1, KISSHO_FROG)];
        put_in_hand(&mut game, Seat::First, &vec![GOLD_COIN; spells], 0);
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::Second).board[0].life, 9 - dmg);
    }
}

// (card:10822110)：同じターンにスペルを2回プレイしてもダメージは1回だけ。次の自分のターンにはまた1回働く。
#[test]
fn katze_triggers_once_per_turn_on_spell_played() {
    let db = card_db();
    let mut game = common::init_game(&db);
    set_enemy_lives(&db, &mut game, &[6]);
    put_in_hand(
        &mut game,
        Seat::First,
        &[KATZE, GOLDEN_CUP, GOLDEN_CUP, GOLDEN_CUP],
        10,
    );
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    // このターンの1回目のスペル：2ダメージ（6 → 4）。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::Second).board[0].life, 4);

    // 同じターンの2回目のスペル：ターンごとに1回の制限で働かず、相手フォロワーの体力は4のまま。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::Second).board[0].life, 4);

    // 両者のターンを進める。先攻の次のターン開始時に once_used が戻る。
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::Second).board[0].life, 2);

    // 進化：(card:90021350) を1枚だけ手札に加える。
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 5;
    p1.ep = 2;
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(
        game.player(Seat::First)
            .hand
            .iter()
            .filter(|h| h.card() == CardId::new(GOLD_COIN))
            .count(),
        1,
        "one coin on evolve"
    );
}

/// 《文面:10524110》
/// 《カードQ&A:10524110》回ごとに場を見て引き直す。
#[test]
fn orlorn_hits_all_enemies_unevolved_and_three_random_targets_evolved() {
    use cardsim_core::Evolution;
    let db = card_db();
    let mut game = common::init_game(&db);
    common::player_mut(&mut game, Seat::First).board = vec![card_unit(&db, 700, 10524110)];
    set_enemy_lives(&db, &mut game, &[7, 7]);
    game.step(&db, Action::EndTurn).unwrap();
    assert!(game.player(Seat::Second).board.is_empty());

    for seed in 0..12 {
        let mut game = common::build_game(
            &db,
            [common::deck(10021110, 40), common::deck(10021110, 40)],
            seed,
        );
        let mut unit = card_unit(&db, 700, 10524110);
        unit.evolution = Evolution::Evolved;
        common::player_mut(&mut game, Seat::First).board = vec![unit];
        let total = game.player(Seat::First).life + game.player(Seat::Second).life;
        game.step(&db, Action::EndTurn).unwrap();
        let after = game.player(Seat::First).life + game.player(Seat::Second).life;
        // 他のフォロワーがいなければ、3回ともどちらかのリーダーに当たる。
        assert_eq!(total - after, 21);
    }
}

/// 《カードQ&A:10524110》進化後の3回は、回ごとに場を見て引き直す。破壊されたフォロワーは次の回の対象にならない。
#[test]
fn evolved_orlorn_redraws_each_of_the_three_hits() {
    use cardsim_core::Evolution;
    let db = card_db();
    for seed in 0..40 {
        let mut game = common::build_game(
            &db,
            [common::deck(10021110, 40), common::deck(10021110, 40)],
            seed,
        );
        let mut unit = card_unit(&db, 700, 10524110);
        unit.evolution = Evolution::Evolved;
        common::player_mut(&mut game, Seat::First).board = vec![unit];
        set_enemy_lives(&db, &mut game, &[3, 3, 3]);
        let total = game.player(Seat::First).life + game.player(Seat::Second).life;
        game.step(&db, Action::EndTurn).unwrap();
        let after = game.player(Seat::First).life + game.player(Seat::Second).life;
        let followers = 3 - game.player(Seat::Second).board.len() as i32;
        assert_eq!((total - after) / 7 + followers, 3, "seed {seed}");
    }
}

// 《文面:11122310》
#[test]
fn covert_intrusion_destroys_a_follower_and_brings_the_ninja_master() {
    let db = card_db();
    let mut game = evolvable_game(&db, &[11122310], 7);
    set_enemy_lives(&db, &mut game, &[9, 8]);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(1))).unwrap();
    let enemies = &game.player(Seat::Second).board;
    assert_eq!(enemies.len(), 1);
    assert_eq!(enemies[0].life, 9);
    let ninja = &game.player(Seat::First).board[0];
    assert_eq!((ninja.card.raw(), ninja.atk, ninja.life), (10221120, 4, 5));
}

/// (card:10524122) がターン終了時に金貨を加えても、ターン終了を押した時点のスペルが1枚なら(card:10522120) は働かない 《カードQ&A:10522120》。
#[test]
fn kissho_frog_does_not_count_the_coin_the_unkei_crest_adds_at_the_same_turn_end() {
    let db = card_db();
    let mut game = common::init_game(&db);
    enemy_followers_of(&db, &mut game, FEROCIOUS_COMMANDER, 1);
    common::player_mut(&mut game, Seat::Second).board[0].life = 9;
    common::player_mut(&mut game, Seat::Second).board[0].max_life = 9;
    let me = common::player_mut(&mut game, Seat::First);
    me.board = vec![card_unit(&db, 1, KISSHO_FROG)];
    me.leader_area.crests.push(cardsim_core::Crest {
        id: common::test_id(800),
        card: CardId::new(10524122),
        countdown: Some(4),
        once_used: false,
        options_used: 0,
        seq_step: 0,
    });
    put_in_hand(&mut game, Seat::First, &[GOLD_COIN], 0);
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(hand_ids(&game, Seat::First), vec![GOLD_COIN, GOLD_COIN]);
    assert_eq!(game.player(Seat::Second).board[0].life, 9);
}
