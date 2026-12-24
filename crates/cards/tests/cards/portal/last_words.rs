//! 【ラストワード】。

use super::*;
use crate::common;
use crate::common::card_db;

// (card:10471130)。
#[test]
fn isaac_last_words() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    add_follower(&mut game, Seat::First, 1, ISAAC, 2, 2);
    add_follower(&mut game, Seat::Second, 2, 10041110, 5, 5);

    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    )
    .unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 0);
    assert_eq!(p1.hand.len(), 1);
    assert_eq!(p1.hand[0].card(), CardId::new(ATTACK_ARTIFACT));
}

// (card:10573110)。
#[test]
fn neuron_interruptor_pp_recover_and_last_words() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    // 自分の場に他のフォロワーが2枚
    add_follower(&mut game, Seat::First, 1, 10071120, 2, 1);
    add_follower(&mut game, Seat::First, 2, 10071120, 2, 1);

    common::player_mut(&mut game, Seat::First).pp = 5;
    common::player_mut(&mut game, Seat::First).max_pp = 10;
    give_hand(&mut game, NEURON_INTERRUPTOR);

    // プレイで5PP消費して0、ファンファーレで他の味方2体分回復して2PP
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).pp, 2);

    // 突進で敵の5/5を攻撃して破壊する。【ラストワード】で2枚引く。
    add_follower(&mut game, Seat::Second, 3, 10041110, 5, 5);
    game.step(
        &db,
        Action::Attack {
            attacker: 2,
            target: Target::Follower(0),
        },
    )
    .unwrap();

    assert_eq!(game.player(Seat::First).hand.len(), 2);
}

// (card:10871110)。
#[test]
fn kratos_last_words_resummon() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    add_follower(&mut game, Seat::First, 1, KRATOS, 7, 7);
    add_follower(&mut game, Seat::Second, 2, 10041110, 10, 10);

    // 攻撃して(card:10871110) を破壊。
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    )
    .unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 1);
    assert_eq!(p1.board[0].card, CardId::new(KRATOS));

    // ターンを経過させて次のターンにする。
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();

    // もう一度攻撃して破壊する。2回目は【ラストワード】を失っているので復活しない。
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    )
    .unwrap();
    assert_eq!(game.player(Seat::First).board.len(), 0);
}

// (card:10872110)。
#[test]
fn leyla_last_words_adds_an_ancient_artifact() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    add_follower(&mut game, Seat::First, 1, LEYLA, 6, 4);
    add_follower(&mut game, Seat::Second, 2, 10041110, 10, 10);

    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    )
    .unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.hand.len(), 1);
    assert_eq!(p1.hand[0].card(), CardId::new(ANCIENT_ARTIFACT));
}

// (card:90074150)。
#[test]
fn firing_pin_jailer_last_words_heal() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    common::player_mut(&mut game, Seat::First).life = 15;
    add_follower_with_tribes(
        &mut game,
        Seat::First,
        1,
        FIRING_PIN_JAILER,
        3,
        3,
        cardsim_core::Tribes::ARTIFACT,
    );
    add_follower(&mut game, Seat::Second, 2, 10041110, 5, 5);

    // 攻撃して(card:90074150) を破壊する。【ラストワード】でリーダーを2回復。
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    )
    .unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 0);
    assert_eq!(p1.life, 17); // 15 + 2
}

/// 《文面:10171110》
///
/// 破壊されると(card:90071220) が手札に来る。
#[test]
fn iris_last_words_adds_past_core() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[], 0));
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, IRIS, 1, 1, 0)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 5, 5, 0)];
    attack_follower(&mut g, &db, 0, 0);
    assert!(
        g.player(Seat::First).board.is_empty(),
        "destroyed in the trade"
    );
    assert_eq!(hand_ids(&g, Seat::First), vec![PAST_CORE]);
}

/// 《文面:10173130》
///
/// 3枚出て、人形だけが【守護】と【ラストワード】を持つ。
#[test]
fn liam_summons_three_and_grants_ward_and_last_words() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[LIAM], 9));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        g.player(Seat::First).board.len(),
        4,
        "one follower and three improved puppets"
    );
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    {
        let me = g.player(Seat::First);
        assert!(
            !me.board[0].keywords.contains(Keywords::WARD),
            "the card is not a puppet"
        );
        for u in &me.board[1..] {
            assert!(u.keywords.contains(Keywords::WARD), "the puppet has ward");
            assert_eq!(u.granted.len(), 1, "the puppet has one last words");
        }
    }

    // 人形が1枚破壊されると、付与された【ラストワード】が働き、相手プレイヤーに2ダメージ。
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 9, 9, 0)];
    attack_follower(&mut g, &db, 1, 0);
    assert_eq!(
        g.player(Seat::Second).life,
        18,
        "2 damage to the enemy leader"
    );
}

/// 《文面:90072130》
///
/// 【潜伏】を持ち、破壊されると(card:10272110) が出る。
#[test]
fn doll_slaughter_last_words_summons_fia() {
    let db = common::card_db();
    let def = db.get(CardId::new(DOLL_SLAUGHTER));
    assert!(def.keywords.contains(Keywords::AMBUSH), "stealth");
    let mut g = setup(&db, &Setup::evolvable(&[], 0));
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 600, DOLL_SLAUGHTER)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 5, 5, 0)];
    attack_follower(&mut g, &db, 0, 0);
    assert_eq!(board_ids(&g, Seat::First), vec![FIA]);
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::BANE),
        "the summoned follower has bane"
    );
}

/// 相手のリーダーと同じ段でフォロワーが死ぬと、決着が先に付いてキューが回らない。
/// そのフォロワーの【ラストワード】は働かない。
#[test]
fn the_last_words_of_a_follower_dying_with_the_leader_do_not_work() {
    let db = card_db();
    let mut game = setup(
        &db,
        &Setup {
            hand_id_base: 100,
            ..Setup::new(&[MARSHA], 10)
        },
    );
    common::player_mut(&mut game, Seat::First).life = 20;
    common::player_mut(&mut game, Seat::Second).life = 1;
    common::player_mut(&mut game, Seat::Second).board = vec![unit_with_tribes(
        200,
        DOLL_SLAUGHTER,
        1,
        1,
        0,
        cardsim_core::Tribes::PUPPETRY,
    )];
    game.step(&db, Action::Play { hand: 0 })
        .expect("Marsha is playable");

    assert_eq!(game.phase, Phase::Over(Outcome::Win(Seat::First)));
    assert!(
        game.player(Seat::Second).board.is_empty(),
        "the last words did not summon anything: the game ended in the same step"
    );
}

/// 【ラストワード】で(card:90072120) が手札に加わる。
#[test]
fn cassius_last_words_adds_a_castle_artifact() {
    let db = card_db();
    let mut g = setup(&db, &Setup::with_deck(&[CASSIUS], common::QUICKBLADER, 42));
    play(&mut g, &db, CASSIUS);
    common::player_mut(&mut g, Seat::First).board[0].destroyed = true;
    end_turn(&mut g, &db);
    assert!(
        hand_ids(&g, Seat::First).contains(&CASTLE_ARTIFACT),
        "last words adds the artifact to hand"
    );
}

/// 《文面:11071110》
#[test]
fn butler_last_words_adds_two_clues() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(&[OBLIVIATION_BUTLER], common::QUICKBLADER, 42),
    );
    play(&mut g, &db, OBLIVIATION_BUTLER);
    common::player_mut(&mut g, Seat::First).board[0].destroyed = true;
    end_turn(&mut g, &db);
    assert_eq!(hand_ids(&g, Seat::First), vec![CLUE, CLUE]);
}

/// 《文面:11174120》
///
/// 能力で場に出たので【ファンファーレ】は働かず、手札は残る。
#[test]
fn still_vesha_returns_from_its_last_words_without_discarding() {
    let db = card_db();
    let mut g = setup(&db, &Setup::new(&[CAT], 10));
    let mut vesha = board_card(&db, 950, STILL_VESHA);
    vesha.life = 1;
    common::player_mut(&mut g, Seat::First).board.push(vesha);
    add_follower(&mut g, Seat::Second, 951, CAT, 5, 100);
    attack_follower(&mut g, &db, 0, 0);

    let board = &g.player(Seat::First).board;
    assert_eq!(board.len(), 1);
    assert_eq!(board[0].card, CardId::new(STILL_VESHA));
    assert_ne!(board[0].id, common::test_id(950));
    assert_eq!((board[0].atk, board[0].life), (15, 15));
    assert_eq!(hand_ids(&g, Seat::First), [CAT]);
}
