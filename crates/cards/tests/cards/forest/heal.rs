//! リーダーとフォロワーの回復。

use super::*;
use crate::common;
use crate::common::card_db;

// 《文面:90011310》
#[test]
fn forest_mystery_heals() {
    let db = card_db();
    let mut game = setup_game(&db);
    common::player_mut(&mut game, Seat::First).life = 15;
    give_hand(&mut game, Seat::First, FOREST_MYSTERY);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    assert_eq!(game.player(Seat::First).life, 16);
}

// 《文面:10411110》
#[test]
fn kou_and_you_heals_on_attack() {
    let db = card_db();
    let mut game = setup_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.life = 15;
    add_unit(
        &mut game,
        Seat::First,
        101,
        KOU_AND_YOU,
        CardKind::Follower,
        8,
        6,
        Keywords::RUSH,
        Evolution::None,
    );
    add_unit(
        &mut game,
        Seat::First,
        102,
        QUICKBLADER,
        CardKind::Follower,
        1,
        5,
        Keywords::NONE,
        Evolution::None,
    );
    common::player_mut(&mut game, Seat::First).board[1].life = 2; // 体力2/5
    add_unit(
        &mut game,
        Seat::Second,
        201,
        QUICKBLADER,
        CardKind::Follower,
        1,
        10,
        Keywords::NONE,
        Evolution::None,
    );

    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: ActionTarget::Follower(0),
        },
    )
    .unwrap();
    assert_eq!(game.player(Seat::First).life, 18);
    assert_eq!(game.player(Seat::First).board[1].life, 5);
}

// 《文面:10812310》
#[test]
fn tranquil_solitude_destroys_and_heals() {
    let db = card_db();
    let mut game = setup_game(&db);
    common::player_mut(&mut game, Seat::First).life = 18;
    add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 2, 2);

    give_hand(&mut game, Seat::First, TRANQUIL_SOLITUDE);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    assert!(game.player(Seat::Second).board.is_empty());
    assert_eq!(game.player(Seat::First).life, 20);
}

/// 《文面:10112110》
///
/// 破壊と2回復。守護はデータの性質。
#[test]
fn frost_crystalia_erin_destroys_and_heals() {
    let db = card_db();
    let mut g = setup_hand(&db, &[FROST_CRYSTALIA_ERIN], 7);
    common::player_mut(&mut g, Seat::First).life = 15;
    add_follower(&mut g, Seat::Second, 700, QUICKBLADER, 1, 1);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert!(
        g.player(Seat::Second).board.is_empty(),
        "the enemy follower is destroyed"
    );
    assert_eq!(
        g.player(Seat::First).life,
        17,
        "the own leader is healed by 2"
    );
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::WARD),
        "ward"
    );
}

/// 《文面:10411110》
///
/// 回復も1つの段で働く。リーダーと他のフォロワーが同じ段で回復する [rule:damage.heal-followers-and-leader]。
#[test]
fn kou_and_you_heals_the_followers_and_the_leader_in_one_step() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let me = common::player_mut(&mut game, Seat::First);
    me.life = 10;
    me.board = vec![unit(10, KOU_AND_YOU, 8, 6), unit(11, MARSHA, 5, 2)];
    me.board[1].life = 1;

    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: ActionTarget::Leader,
        },
    )
    .expect("an attack");

    let me = game.player(Seat::First);
    assert_eq!(me.life, 13, "the own leader was healed");
    assert_eq!(me.board[1].life, 2, "the other follower was healed as well");
    assert_eq!(me.board[0].life, 6, "the attacker is at its maximum");
}

/// 《文面:10314110》
///
/// -X/-Yの効果でだけ働き、ダメージでは働かない [rule:stat-down.life-only]。同じターンに2回下げても回復は1回。
/// 自身の【ファンファーレ】で相手フォロワーに-0/-2しても働く [rule:stat-down.own-fanfare]。
#[test]
fn kururu_heals_once_on_a_lowered_enemy_but_not_on_damage() {
    let db = card_db();
    // 手札は(card:10314110)、(card:10312110)、(card:10311310)。
    let mut g = setup_hand(&db, &[KURURU, UNKILLING_PRIEST, WILD_ONSLAUGHT], 12);
    add_follower(&mut g, Seat::Second, 700, QUICKBLADER, 1, 10);
    common::player_mut(&mut g, Seat::First).life = 15;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        stats(&g, Seat::Second),
        vec![(1, 8)],
        "-0/-2 from the fanfare"
    );
    assert_eq!(
        g.player(Seat::First).life,
        16,
        "one heal because the life was lowered on the board"
    );
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(stats(&g, Seat::Second), vec![(1, 5)], "-0/-3");
    assert_eq!(
        g.player(Seat::First).life,
        16,
        "no more heals because it works once per own turn"
    );
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(stats(&g, Seat::Second), vec![(1, 1)], "4 damage");
    assert_eq!(
        g.player(Seat::First).life,
        16,
        "damage does not count as being lowered"
    );
}

// 体力を下げる効果で相手フォロワーが破壊されても、(card:10314110) の能力は働く [rule:stat-down.own-fanfare]。
#[test]
fn kururu_heals_when_the_lowered_follower_dies() {
    let db = card_db();
    let mut g = setup_hand(&db, &[UNKILLING_PRIEST], 12);
    common::player_mut(&mut g, Seat::First).life = 15;
    add_follower(&mut g, Seat::First, 9001, KURURU, 1, 3);
    add_follower(&mut g, Seat::Second, 700, QUICKBLADER, 1, 2);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(
        g.player(Seat::Second).board.is_empty(),
        "the follower died from -0/-3"
    );
    assert_eq!(
        g.player(Seat::First).life,
        16,
        "the lowered follower died, but the heal still worked"
    );
}

// EP・SEP・効果のどの進化でも働き、超進化も進化として数える [rule:evolve.ally-evolved-any]。EPの進化で確かめる。
#[test]
fn attendant_heals_when_another_follower_evolves() {
    let db = card_db();
    let mut g = setup_with(&db, &[ATTENDANT], QUICKBLADER, 42);
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.life = 15;
        me.board = vec![unit(9001, QUICKBLADER, 1, 1)];
    }
    play(&mut g, &db, ATTENDANT);
    // 【ファンファーレ】で(card:90011120) を出す。
    assert!(
        board_cards(&g, Seat::First).contains(&VERDANT_FAIRY),
        "the fanfare puts a verdant fairy on the board"
    );
    step(&mut g, &db, Action::Evolve { unit: 0 });
    assert_eq!(
        g.player(Seat::First).life,
        16,
        "one heal when an own follower evolves"
    );
}

// (card:10613110) 自身が進化しても働く [rule:evolve.ally-evolved-any]。
#[test]
fn attendant_heals_when_it_evolves_itself() {
    let db = card_db();
    let mut g = setup_with(&db, &[ATTENDANT], QUICKBLADER, 42);
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.life = 15;
        me.board = vec![unit(9001, QUICKBLADER, 1, 1)];
    }
    play(&mut g, &db, ATTENDANT);
    assert_eq!(board_cards(&g, Seat::First)[1], ATTENDANT);
    step(&mut g, &db, Action::Evolve { unit: 1 });
    assert_eq!(
        g.player(Seat::First).life,
        16,
        "one heal from its own evolve"
    );
}
