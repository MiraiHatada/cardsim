//! 攻撃の回数・対象・攻撃できない。

use super::*;
use crate::common;

// 《文面:10843110》
// フォロワーへの攻撃のときだけ2回目の攻撃ができ、その付与はターン終了まで残る [rule:combat.attack-limit]。
#[test]
fn gearda_second_attack_until_end_of_turn() {
    let db = card_db();
    let mut game = setup_attack(&db, GEARDA, &[1, 1]);
    attack(&db, &mut game, 0, Target::Leader);
    assert!(
        game.player(Seat::First).board[0].out_of_attacks(),
        "leader attack: no second"
    );

    let mut game = setup_attack(&db, GEARDA, &[1, 1]);
    attack(&db, &mut game, 0, Target::Follower(0));
    let g = &game.player(Seat::First).board[0];
    assert!(!g.out_of_attacks());
    assert_eq!(g.life, 2, "barrier from the attack trigger");
    attack(&db, &mut game, 0, Target::Follower(0));
    assert!(game.player(Seat::First).board[0].out_of_attacks());

    game.step(&db, Action::EndTurn).unwrap();
    let g = &game.player(Seat::First).board[0];
    assert!(!g.keywords.contains(Keywords::DOUBLE_ATTACK), "expired");
    assert_eq!(g.keyword_parts.until(Seat::First), Keywords::NONE);
}

// 《文面:10442310》
// 攻撃できないことは相手のターンの終了で切れる。
#[test]
fn lovemax_bomber_damages_and_grants_cannot_attack() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 10;
    p1.max_pp = 10;
    p1.hand = vec![common::make_hand_card(100, LOVEMAX_BOMBER)];
    common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit_with_tribes(
        20,
        KNIGHT,
        CardKind::Follower,
        3,
        5,
        Keywords::NONE,
        0,
        cardsim_core::Tribes::OFFICER,
    )];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    let target = &game.player(Seat::Second).board[0];
    assert_eq!(target.life, 2);
    assert!(target.keywords.contains(Keywords::CANNOT_ATTACK));

    // 相手のターンでも攻撃できない。
    game.step(&db, Action::EndTurn).unwrap();
    assert!(
        !game
            .legal_actions(&db)
            .iter()
            .any(|a| matches!(a, Action::Attack { attacker: 0, .. }))
    );

    // 相手のターンの終了で切れる。
    game.step(&db, Action::EndTurn).unwrap();
    assert!(
        !game.player(Seat::Second).board[0]
            .keywords
            .contains(Keywords::CANNOT_ATTACK)
    );
}

/// すでに攻撃できないフォロワーに同じ能力を付与しても、相手のターン終了時の解除対象には加えない [rule:grant.until-opponent-turn-end-own]。
#[test]
fn lovemax_granting_cannot_attack_to_galleon_does_not_add_a_deadline() {
    // (card:10464110)
    const GALLEON: u32 = 10464110;
    let db = card_db();
    let mut game = setup(&db, &[LOVEMAX_BOMBER], 10);
    common::player_mut(&mut game, Seat::Second).board = vec![unit(&db, 900, GALLEON)];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    let galleon = &game.player(Seat::Second).board[0];
    assert!(galleon.keywords.contains(Keywords::CANNOT_ATTACK));
    assert_eq!(
        galleon.keyword_parts.until(Seat::Second),
        Keywords::NONE,
        "the already-held keyword is not tracked by the deadline"
    );

    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    let galleon = &game.player(Seat::Second).board[0];
    assert!(
        galleon.keywords.contains(Keywords::CANNOT_ATTACK),
        "the printed keyword remains after the deadline"
    );
    assert_eq!(galleon.keyword_parts.until(Seat::Second), Keywords::NONE);
}

/// 期限つきのキーワードを期限なしで付与し直すと、ターン終了時の解除対象から外れる [rule:grant.until-end-keeps-own] [rule:grant.until-opponent-turn-end-own]。
#[test]
fn permanent_double_attack_removes_the_temporary_deadline_from_gearda() {
    // (card:90034350)
    const GREAT_RETURN: u32 = 90034350;
    let db = card_db();
    let mut game = setup(&db, &[GREAT_RETURN], 1);
    common::player_mut(&mut game, Seat::First).board = vec![unit(&db, 600, GEARDA)];
    common::player_mut(&mut game, Seat::Second).board = vec![follower(700, QUICKBLADER, 1, 5)];
    attack(&db, &mut game, 0, Target::Follower(0));
    let gearda = &game.player(Seat::First).board[0];
    assert!(gearda.keywords.contains(Keywords::DOUBLE_ATTACK));
    assert!(
        gearda
            .keyword_parts
            .until(Seat::First)
            .contains(Keywords::DOUBLE_ATTACK)
    );

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    let gearda = &game.player(Seat::First).board[0];
    assert_eq!(
        gearda.keyword_parts.until(Seat::First),
        Keywords::NONE,
        "the deadline no longer manages double attack"
    );
    assert!(gearda.keywords.contains(Keywords::DOUBLE_ATTACK));

    game.step(&db, Action::EndTurn).unwrap();
    let gearda = &game.player(Seat::First).board[0];
    assert!(
        gearda.keywords.contains(Keywords::DOUBLE_ATTACK),
        "the permanent double attack survives the turn end"
    );
}

/// (card:10871120) の【超進化時】で(card:10962110) に期限なしの【潜伏】を付与する。
/// 付与済みの【潜伏】は解除対象から外れ、相手のターン終了後も残る [rule:grant.until-opponent-turn-end-own]。
#[test]
fn permanent_ambush_removes_the_opponent_turn_deadline() {
    // (card:10962110)
    const AGENT: u32 = 10962110;
    // (card:10871120)
    const RIONA: u32 = 10871120;
    let db = card_db();
    let mut game = setup(&db, &[AGENT], 10);
    common::player_mut(&mut game, Seat::First).board = vec![unit(&db, 600, RIONA)];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let agent = &game.player(Seat::First).board[1];
    assert!(agent.keywords.contains(Keywords::AMBUSH));
    assert!(
        agent
            .keyword_parts
            .until(Seat::Second)
            .contains(Keywords::AMBUSH)
    );
    assert_eq!(agent.keyword_parts.until(Seat::First), Keywords::NONE);

    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Ally(1))).unwrap();
    let agent = &game.player(Seat::First).board[1];
    assert!(agent.keywords.contains(Keywords::AMBUSH));
    assert_eq!(
        agent.keyword_parts.until(Seat::Second),
        Keywords::NONE,
        "the deadline no longer manages ambush"
    );
    assert_eq!(
        agent.keyword_parts.until(Seat::First),
        Keywords::NONE,
        "the permanent grant does not add a turn-end deadline"
    );

    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    let agent = &game.player(Seat::First).board[1];
    assert!(
        agent.keywords.contains(Keywords::AMBUSH),
        "the permanent ambush survives the opponent's turn end"
    );
    assert_eq!(agent.keyword_parts.until(Seat::Second), Keywords::NONE);
}

// (card:10441110) の【守護】は相手のフォロワーの攻撃先を自身に限る。
#[test]
fn joel_ward_limits_attack_targets() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.board.clear();
    p1.board.push(common::make_unit(
        1,
        10021110,
        CardKind::Follower,
        1,
        1,
        Keywords::NONE,
        0,
    ));

    let p2 = common::player_mut(&mut game, Seat::Second);
    p2.board.clear();
    p2.board.push(common::make_unit(
        2,
        10441110,
        CardKind::Follower,
        3,
        3,
        Keywords::WARD | Keywords::AURA,
        1,
    ));

    // (card:10441110) が【守護】を持つので、リーダーを攻撃先にできない
    let actions = game.legal_actions(&db);
    assert!(!actions.contains(&Action::Attack {
        attacker: 0,
        target: Target::Leader,
    }));
    assert!(actions.contains(&Action::Attack {
        attacker: 0,
        target: Target::Follower(0),
    }));
}

// 《文面:10944110》
// 文面の行からキーワードを読む。
#[test]
fn antemaria_ignores_ward() {
    let db = common::card_db();
    let mut g = common::init_game(&db);
    let kw = db.get(CardId::new(ANTEMARIA)).marks();
    assert!(kw.contains(Keywords::IGNORE_WARD) && !kw.contains(Keywords::WARD));
    common::player_mut(&mut g, Seat::First).board = vec![common::make_unit(
        600,
        ANTEMARIA,
        CardKind::Follower,
        6,
        5,
        kw,
        0,
    )];
    common::player_mut(&mut g, Seat::Second).board = vec![
        common::make_unit(
            700,
            QUICKBLADER,
            CardKind::Follower,
            1,
            1,
            Keywords::WARD,
            0,
        ),
        common::make_unit(
            701,
            QUICKBLADER,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            0,
        ),
    ];
    let legal = g.legal_actions(&db);
    for target in [Target::Follower(1), Target::Leader] {
        assert!(legal.contains(&Action::Attack {
            attacker: 0,
            target
        }));
    }
}

/// 《文面:11042120》
///
/// 攻撃すると、他の進化前の味方1枚が進化する。これ自身は進化しない。
#[test]
fn scout_dragonewt_evolves_another_unevolved_follower_when_it_attacks() {
    let db = card_db();
    let mut game = setup(&db, &[], 3);
    align_turns(&mut game, 3);
    assert_eq!(
        game.player(Seat::First).turns_taken,
        3,
        "the board is a real turn"
    );
    // 進化前の候補を2体と、進化済みの1体。
    // 進化前を全部進化させる誤りなら、進化済みと合わせて3体が進化した状態になり、進化前の候補が残らない。
    let mut evolved = follower(13, common::QUICKBLADER, 1, 2);
    evolved.evolution = Evolution::Evolved;
    common::player_mut(&mut game, Seat::First).board = vec![
        follower(10, SCOUT_DRAGONEWT, 1, 3),
        follower(11, common::QUICKBLADER, 1, 2),
        follower(12, common::QUICKBLADER, 1, 2),
        evolved,
    ];

    attack(&db, &mut game, 0, Target::Leader);

    let board = &game.player(Seat::First).board;
    assert_eq!(board[0].evolution, Evolution::None, "not this follower");
    assert_eq!(
        board[3].evolution,
        Evolution::Evolved,
        "the evolved follower stays evolved"
    );
    assert_eq!(
        board
            .iter()
            .filter(|u| u.evolution == Evolution::Evolved)
            .count(),
        2,
        "exactly one other unevolved follower evolves"
    );
}
