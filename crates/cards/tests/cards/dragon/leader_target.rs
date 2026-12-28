//! リーダーへの攻撃と、リーダーを守る働き。

use super::*;
use crate::common;

/// 1つ前の自分のターンに味方のフォロワーが相手のリーダーを攻撃したかは、攻撃を宣言した時点で数える [rule:combat.attacked-last-turn]。
#[test]
fn thief_has_storm_after_a_leader_attack_on_the_previous_own_turn() {
    let db = card_db();
    let mut game = common::init_game(&db);
    common::player_mut(&mut game, Seat::First).board = vec![follower(400, QUICKBLADER, 1, 1)];
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Leader,
        },
    )
    .unwrap();
    assert!(game.player(Seat::First).tally.attacked_leader_this_turn);
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    assert!(game.player(Seat::First).tally.attacked_leader_last_turn);
    assert!(!game.player(Seat::First).tally.attacked_leader_this_turn);
    set_hand_and_pp(&mut game, Seat::First, &[THIEF], 1);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let u = game.player(Seat::First).board.last().unwrap();
    assert!(u.keywords.contains(Keywords::STORM));

    // リーダーを攻撃しないまま自分のターンを1回終えると、次の自分のターンの開始で attacked_leader_last_turn は偽になる。
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    assert!(!game.player(Seat::First).tally.attacked_leader_last_turn);
}

#[test]
fn raider_gains_attack_after_a_leader_attack_last_turn() {
    let db = card_db();
    assert!(
        db.get(CardId::new(RAIDER))
            .keywords
            .contains(Keywords::STORM)
    );
    for (last, life_lost) in [(true, 2), (false, 1)] {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.board = vec![unit(&db, 1, RAIDER)];
        p1.tally.attacked_leader_last_turn = last;
        let life = game.player(Seat::Second).life;
        game.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Leader,
            },
        )
        .unwrap();
        assert_eq!(game.player(Seat::Second).life, life - life_lost, "{last}");
    }
}

#[test]
fn ruffian_hits_twice_after_a_leader_attack_last_turn() {
    let db = card_db();
    for (last, total) in [(true, 8), (false, 4)] {
        let mut game = common::init_game(&db);
        common::player_mut(&mut game, Seat::First)
            .tally
            .attacked_leader_last_turn = last;
        common::player_mut(&mut game, Seat::Second).board =
            vec![unit(&db, 900, QUICKBLADER), unit(&db, 901, QUICKBLADER)];
        for u in &mut common::player_mut(&mut game, Seat::Second).board {
            u.life = 20;
            u.max_life = 20;
        }
        play(&db, &mut game, Seat::First, RUFFIAN, 10);
        let dealt: i32 = game
            .player(Seat::Second)
            .board
            .iter()
            .map(|u| 20 - u.life)
            .sum();
        assert_eq!(dealt, total, "{last}");
    }
}

#[test]
fn zoe_at_ten_shields_the_leader_until_the_opponents_turn_ends() {
    let db = common::card_db();
    // 通常コストでプレイし、【ファンファーレ】でPP最大値を+1する。
    let mut g = common::init_game(&db);
    set_hand_and_pp(&mut g, Seat::First, &[ZOE], 9);
    common::player_mut(&mut g, Seat::First).board.clear();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!((me.max_pp, me.max_life, me.life), (10, 20, 20));

    let mut g = common::init_game(&db);
    set_hand_and_pp(&mut g, Seat::First, &[ZOE], 10);
    common::player_mut(&mut g, Seat::First).board.clear();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!((me.max_life, me.life), (1, 1));
    assert!(me.board[0].keywords.contains(Keywords::STORM));
    g.step(&db, Action::EndTurn).unwrap();
    // 相手のフォロワーがリーダーへ攻撃してもダメージは0。
    common::player_mut(&mut g, Seat::Second).board = vec![common::make_unit(
        700,
        FIRE_LIZARD,
        CardKind::Follower,
        5,
        5,
        Keywords::NONE,
        0,
    )];
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Leader,
        },
    )
    .unwrap();
    assert_eq!(g.player(Seat::First).life, 1);
    g.step(&db, Action::EndTurn).unwrap();
    assert!(
        !g.player(Seat::First)
            .leader_marks
            .current(cardsim_core::LeaderMarks::NONE)
            .contains(cardsim_core::LeaderMarks::DAMAGE_CAP_0),
        "expired"
    );
}

/// 【エンハンス_10】の次の相手のターン終了時まで、相手の(card:10153142) の1ダメージは受けない 《カードQ&A:10444120》。
#[test]
fn zoe_at_ten_blocks_the_bounty_crest_at_the_opponents_turn_end() {
    let db = card_db();
    let mut game = setup(&db, &[ZOE], 10);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    hold(&mut game, Seat::Second, 10153142, Some(4));
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::First).life, 1);
    assert_eq!(game.player(Seat::Second).life, 19);
    assert!(!matches!(game.phase, Phase::Over(_)));
}
