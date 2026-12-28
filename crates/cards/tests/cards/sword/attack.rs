//! 【攻撃時】と攻撃回数の増減、攻撃できないこと。

use super::*;
use crate::common;
use crate::common::card_db;

// 《文面:10924120》
//
// 文面の行のキーワードを持たせたカードで、1ターンに攻撃できる回数。

#[test]
fn bertezol_attacks_three_times() {
    let db = card_db();
    let mut g = common::init_game(&db);
    let kw = db.get(CardId::new(BERTEZOL)).marks();
    common::player_mut(&mut g, Seat::First).board = vec![common::make_unit(
        600,
        BERTEZOL,
        CardKind::Follower,
        2,
        12,
        kw,
        0,
    )];
    common::player_mut(&mut g, Seat::Second).board.clear();
    for _ in 0..3 {
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: AttackTarget::Leader,
            },
        )
        .unwrap();
    }
    assert_eq!(g.player(Seat::Second).life, 14);
    assert!(!g.legal_actions(&db).contains(&Action::Attack {
        attacker: 0,
        target: AttackTarget::Leader
    }));
}

/// 手札からプレイした(card:10924120) はそのターンに3回攻撃できる。
#[test]
fn bertezol_played_from_hand_attacks_three_times() {
    let db = card_db();
    let mut g = hand_game(&db, &[BERTEZOL], 10);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert!(me.board[0].keywords.contains(Keywords::TRIPLE_ATTACK));
    common::player_mut(&mut g, Seat::Second).board.clear();
    for _ in 0..3 {
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: AttackTarget::Leader,
            },
        )
        .unwrap();
    }
    assert_eq!(g.player(Seat::Second).life, 14);
    assert!(g.player(Seat::First).board[0].out_of_attacks());
    assert!(
        !g.legal_actions(&db)
            .iter()
            .any(|a| matches!(a, Action::Attack { attacker: 0, .. }))
    );
}

// (card:10823110) の攻撃時能力が交戦前に相手を倒すので、攻撃したフォロワーはダメージを受けない。
#[test]
fn okita_kills_before_combat() {
    let db = card_db();
    let mut game = attack_game(&db, OKITA, &[3]);
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: AttackTarget::Follower(0),
        },
    )
    .unwrap();
    assert!(game.player(Seat::Second).board.is_empty());
    let okita = &game.player(Seat::First).board[0];
    assert_eq!(okita.life, 1, "no combat happened");
    assert!(okita.out_of_attacks());
}

#[test]
fn okita_trigger_damages_then_combat_happens() {
    let db = card_db();
    let mut game = attack_game(&db, OKITA, &[5]);
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: AttackTarget::Follower(0),
        },
    )
    .unwrap();
    // 攻撃時能力で3、交戦で2。攻撃力1のフォロワーが反撃で攻撃側を倒す。
    assert!(game.player(Seat::Second).board.is_empty());
    assert!(game.player(Seat::First).board.is_empty());
}

#[test]
fn evolved_okita_hits_three_times() {
    let db = card_db();
    let mut game = attack_game(&db, OKITA, &[9, 9]);
    common::player_mut(&mut game, Seat::First).board[0].evolution = Evolution::Evolved;
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: AttackTarget::Follower(1),
        },
    )
    .unwrap();
    let enemy = &game.player(Seat::Second).board;
    assert_eq!(enemy.len(), 1, "9 damage kills the target before combat");
    assert_eq!(enemy[0].life, 9);
}

#[test]
fn okita_against_the_leader_does_nothing_extra() {
    let db = card_db();
    let mut game = attack_game(&db, OKITA, &[9]);
    let life = game.player(Seat::Second).life;
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: AttackTarget::Leader,
        },
    )
    .unwrap();
    assert_eq!(game.player(Seat::Second).life, life - 2);
    assert_eq!(game.player(Seat::Second).board[0].life, 9);
}

#[test]
fn okita_fanfare_evolves_on_super_evolve_turns() {
    let db = card_db();
    for (turns, evolved) in [(6, Evolution::None), (7, Evolution::Evolved)] {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.turns_taken = turns;
        p1.pp = 3;
        p1.hand = vec![common::make_hand_card(500, OKITA)];
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let okita = &game.player(Seat::First).board[0];
        assert_eq!(okita.evolution, evolved, "turn {turns}");
    }
}

// (card:10123110)：2回攻撃し、攻撃のたびに【バリア】を得て(card:90021110) を場に出す。
#[test]
fn geno_attacks_twice() {
    let db = card_db();
    let mut game = attack_game(&db, GENO, &[1, 1, 1]);
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: AttackTarget::Follower(0),
        },
    )
    .unwrap();
    let me = game.player(Seat::First);
    assert!(!me.board[0].out_of_attacks(), "one attack left");
    assert_eq!(me.board[0].life, 6, "barrier took the counter damage");
    assert!(
        !me.board[0].keywords.contains(Keywords::BARRIER),
        "and was spent"
    );
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: AttackTarget::Leader,
        },
    )
    .unwrap();
    let me = game.player(Seat::First);
    assert!(me.board[0].out_of_attacks());
    assert_eq!(me.board.len(), 3, "two knights");
    assert!(
        !game
            .legal_actions(&db)
            .iter()
            .any(|a| matches!(a, Action::Attack { attacker: 0, .. }))
    );
}

// 最初の攻撃の後に2回攻撃を獲得・喪失すると、残りの攻撃回数が変わる [rule:combat.attack-limit]。
#[test]
fn attacks_left_follow_double_attack_changes() {
    let db = card_db();
    let can_attack = |game: &Game| {
        game.legal_actions(&db)
            .iter()
            .any(|a| matches!(a, Action::Attack { attacker: 0, .. }))
    };

    let mut game = attack_game(&db, QUICKBLADER, &[9]);
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: AttackTarget::Leader,
        },
    )
    .unwrap();
    assert!(!can_attack(&game));
    let u = &mut common::player_mut(&mut game, Seat::First).board[0];
    u.add_keywords(Keywords::DOUBLE_ATTACK);
    assert!(can_attack(&game), "gained after the first attack");

    let mut game = attack_game(&db, GENO, &[9]);
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: AttackTarget::Leader,
        },
    )
    .unwrap();
    assert!(can_attack(&game));
    let u = &mut common::player_mut(&mut game, Seat::First).board[0];
    u.strip_keywords(Keywords::DOUBLE_ATTACK);
    assert!(!can_attack(&game), "lost after the first attack");
}

// 《文面:10523110》
#[test]
fn immovable_officer_cannot_attack_summons_steel_knight_and_super_evolves() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let officer = card_unit(&db, 11, IMMOVABLE_OFFICER);
    let ally = follower_with_tribes(10, KNIGHT, 1, 1, cardsim_core::Tribes::OFFICER);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 7;
    p1.sep = 2;
    p1.board = vec![officer, ally];
    common::player_mut(&mut game, Seat::Second).board = vec![follower_with_tribes(
        20,
        KNIGHT,
        1,
        1,
        cardsim_core::Tribes::OFFICER,
    )];

    // 0番の将校には攻撃の行動が無く、1番の(card:90021110) は攻撃できる。
    let legal = game.legal_actions(&db);
    assert!(
        !legal
            .iter()
            .any(|a| matches!(a, Action::Attack { attacker: 0, .. }))
    );
    assert!(
        legal
            .iter()
            .any(|a| matches!(a, Action::Attack { attacker: 1, .. }))
    );

    // 0番のフォロワーを超進化させると他の味方フォロワーを+3/+3し、0番は依然として攻撃できない。
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let b = &game.player(Seat::First).board;
    assert_eq!(b[0].evolution, Evolution::SuperEvolved);
    assert_eq!((b[0].atk, b[0].life), (8, 9));
    assert_eq!((b[1].atk, b[1].life), (4, 4));
    assert!(
        !game
            .legal_actions(&db)
            .iter()
            .any(|a| matches!(a, Action::Attack { attacker: 0, .. }))
    );

    // 自分のターン終了時に(card:90021120) 2/2を出す。
    game.step(&db, Action::EndTurn).unwrap();
    let b = &game.player(Seat::First).board;
    assert_eq!(b.len(), 3);
    assert_eq!(b[2].card, CardId::new(STEEL_KNIGHT));
    assert_eq!((b[2].atk, b[2].life), (2, 2));
}

#[test]
fn shirley_evolve_locks_target_through_opponent_turn_then_expires() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let shirley = card_unit(&db, 10, SHIRLEY);
    assert!(shirley.keywords.contains(Keywords::AMBUSH));

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 5;
    p1.ep = 2;
    p1.board = vec![shirley];
    common::player_mut(&mut game, Seat::Second).board = vec![follower_with_tribes(
        20,
        KNIGHT,
        2,
        2,
        cardsim_core::Tribes::OFFICER,
    )];

    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    let target = &game.player(Seat::Second).board[0];
    assert!(target.keywords.contains(Keywords::CANNOT_ATTACK));
    assert_eq!(
        target.keyword_parts.until(Seat::Second),
        Keywords::CANNOT_ATTACK
    );

    // 後攻のターンに渡しても、対象はまだ攻撃できない。
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.active(), Some(Seat::Second));
    assert!(
        game.player(Seat::Second).board[0]
            .keywords
            .contains(Keywords::CANNOT_ATTACK)
    );
    assert!(
        !game
            .legal_actions(&db)
            .iter()
            .any(|a| matches!(a, Action::Attack { attacker: 0, .. }))
    );

    // 後攻がターンを終えると、攻撃できない付与は相手のターンの終わりに切れる。
    game.step(&db, Action::EndTurn).unwrap();
    let target = &game.player(Seat::Second).board[0];
    assert!(!target.keywords.contains(Keywords::CANNOT_ATTACK));
    assert_eq!(target.keyword_parts.until(Seat::Second), Keywords::NONE);

    // 後攻の次のターンに戻ると、対象はまた攻撃できる。
    game.step(&db, Action::EndTurn).unwrap();
    assert!(game.legal_actions(&db).contains(&Action::Attack {
        attacker: 0,
        target: AttackTarget::Leader,
    }));
}

// ファンファーレで相手の場に出た(card:90021110)2枚にも、このカードの能力が働く [rule:combat.knights-entering-enemy]。
#[test]
fn yurius_heals_and_locks_entering_followers_through_the_turn() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.life = 15;
    p1.pp = 10;
    p1.max_pp = 10;
    p1.hand = vec![common::make_hand_card(100, YURIUS)];
    let p2 = common::player_mut(&mut game, Seat::Second);
    p2.hand = vec![common::make_hand_card(200, QUICKBLADER)];

    // (card:10224120) をプレイ：後攻の場に(card:90021110) 2体を出し、2回働く。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).life, 17, "healed 1 twice");
    assert_eq!(game.player(Seat::Second).life, 18, "damaged 1 twice");

    let opp_board = &game.player(Seat::Second).board;
    assert_eq!(opp_board.len(), 2);
    for u in opp_board {
        assert_eq!(u.card, CardId::new(KNIGHT));
        assert!(u.keywords.contains(Keywords::CANNOT_ATTACK));
        assert_eq!(u.keyword_parts.until(Seat::Second), Keywords::CANNOT_ATTACK);
    }

    // 後攻のターンに渡すと、どちらの(card:90021110) も攻撃できない。
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.active(), Some(Seat::Second));
    assert!(
        !game
            .legal_actions(&db)
            .iter()
            .any(|a| matches!(a, Action::Attack { .. }))
    );

    // 後攻が自分のターンに(card:10021110)（【疾走】）をプレイする。
    // 先攻の(card:10224120) が攻撃を禁じる。期限は後攻のこのターンの終わり [rule:grant.expiry-seat]。
    let hand_idx = game
        .player(Seat::Second)
        .hand
        .iter()
        .position(|h| h.card() == CardId::new(QUICKBLADER))
        .unwrap();
    game.step(&db, Action::Play { hand: hand_idx }).unwrap();
    assert_eq!(game.player(Seat::First).life, 18);
    assert_eq!(game.player(Seat::Second).life, 17);

    let quick = &game.player(Seat::Second).board[2];
    assert!(quick.keywords.contains(Keywords::STORM));
    assert!(quick.keywords.contains(Keywords::CANNOT_ATTACK));
    assert_eq!(
        quick.keyword_parts.until(Seat::Second),
        Keywords::CANNOT_ATTACK
    );
    assert!(
        !game
            .legal_actions(&db)
            .iter()
            .any(|a| matches!(a, Action::Attack { .. })),
        "Storm follower locked by Yurius cannot attack"
    );

    // 後攻のターン終了時、3体とも攻撃できない付与を失う。
    game.step(&db, Action::EndTurn).unwrap();
    for u in &game.player(Seat::Second).board {
        assert!(!u.keywords.contains(Keywords::CANNOT_ATTACK));
        assert_eq!(u.keyword_parts.until(Seat::Second), Keywords::NONE);
    }
}

/// 自分のターンに相手の場に(card:90021110) が2体出る。
/// 出たカードごとに自分の(card:10224120) の能力が相手の(card:10022210) の+1/+1より先に働く [rule:resolve.side-order]。
#[test]
fn yurius_enter_watcher_runs_before_the_opponents_crown_watcher() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.life = 15;
    p1.pp = 10;
    p1.max_pp = 10;
    p1.hand = vec![common::make_hand_card(100, YURIUS)];
    let mut crown = card_unit(&db, 900, CROWN);
    crown.countdown = Some(4);
    let p2 = common::player_mut(&mut game, Seat::Second);
    p2.hand.clear();
    p2.board = vec![crown];

    let moments = game
        .step_recording(&db, Action::Play { hand: 0 })
        .expect("play Yurius");
    let fired: Vec<(Seat, u32)> = moments
        .iter()
        .filter_map(|moment| match moment.event {
            cardsim_core::ViewEvent::AbilityFired { seat, card, .. }
                if card.raw() == YURIUS || card.raw() == CROWN =>
            {
                Some((seat, card.raw()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        fired,
        vec![
            (Seat::First, YURIUS),
            (Seat::Second, CROWN),
            (Seat::First, YURIUS),
            (Seat::Second, CROWN),
        ],
        "each Knight runs the turn player's watcher before the owner's watcher"
    );
    assert_eq!(game.player(Seat::First).life, 17, "healed 1 per Knight");
    assert_eq!(game.player(Seat::Second).life, 18, "damaged 1 per Knight");
    let opp = game.player(Seat::Second);
    assert_eq!(opp.board.len(), 3, "the crown and two Knights");
    for knight in &opp.board[1..] {
        assert_eq!(knight.card, CardId::new(KNIGHT));
        assert_eq!(
            (knight.atk, knight.life),
            (2, 2),
            "the Crown buffed each Knight"
        );
    }
}

// (card:10223110)：ダメージを受けている対象を交戦前に破壊する。
#[test]
fn rose_destroys_damaged_target() {
    let db = card_db();
    for (life, max_life, survives) in [(5, 5, true), (4, 5, false)] {
        let mut game = common::init_game(&db);
        let rose = common::make_unit(1, ROSE, CardKind::Follower, 3, 2, Keywords::RUSH, 0);
        common::player_mut(&mut game, Seat::First).board = vec![rose];
        let mut enemy = follower(900, QUICKBLADER, 1, life);
        enemy.max_life = max_life;
        common::player_mut(&mut game, Seat::Second).board = vec![enemy];
        game.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: AttackTarget::Follower(0),
            },
        )
        .unwrap();
        assert_eq!(!game.player(Seat::Second).board.is_empty(), survives);
        let rose_life = game.player(Seat::First).board[0].life;
        assert_eq!(
            rose_life,
            if survives { 1 } else { 2 },
            "no combat when destroyed"
        );
    }
}

#[test]
fn albert_enhance_nine_attacks_twice_and_damages_all() {
    let db = card_db();
    let mut game = common::init_game(&db);
    enemy_followers_of(&db, &mut game, FEROCIOUS_COMMANDER, 2);
    put_in_hand(&mut game, Seat::First, &[ALBERT], 9);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let a = &game.player(Seat::First).board[0];
    assert!(a.keywords.contains(Keywords::DOUBLE_ATTACK));
    assert!(a.keywords.contains(Keywords::STORM));
    assert!(
        game.player(Seat::Second)
            .board
            .iter()
            .all(|u| u.life == u.max_life - 3)
    );

    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[ALBERT], 5);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(
        !game.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::DOUBLE_ATTACK)
    );
}

/// (card:10204110) の【ファンファーレ】で(card:10224120) を消滅させる。
/// 消滅したフォロワーは、プレイしたフォロワーが場に出たことに反応しない 《カードQ&A:10224120》。
#[test]
fn yurius_banished_by_odin_does_not_react_to_odin() {
    let db = card_db();
    let odin = 10204110;
    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[odin], 7);
    common::player_mut(&mut game, Seat::First).board.clear();
    common::player_mut(&mut game, Seat::Second).life = 10;
    common::player_mut(&mut game, Seat::Second).board = vec![card_unit(&db, 700, YURIUS)];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert!(game.player(Seat::Second).board.is_empty());
    assert_eq!(game.player(Seat::Second).life, 10);
    assert_eq!(game.player(Seat::First).life, 20);
    assert!(game.legal_actions(&db).contains(&Action::Attack {
        attacker: 0,
        target: AttackTarget::Leader
    }));
}
