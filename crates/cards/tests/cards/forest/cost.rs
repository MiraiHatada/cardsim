//! 手札のカードのコスト変更。

use super::*;
use crate::common;
use crate::common::card_db;

/// 《文面:10212120》
///
/// 超進化で手札のコストが1になる。
#[test]
fn fairy_fencer_costs_one_after_an_ally_super_evolves() {
    let db = card_db();
    let mut g = setup_hand(&db, &[FAIRY_FENCER], 2);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];
    assert_eq!(hand_costs(&db, &g), vec![(FAIRY_FENCER, 2)]);
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert_eq!(
        hand_costs(&db, &g),
        vec![(FAIRY_FENCER, 1)],
        "its cost becomes 1"
    );
}

/// 《文面:10113130》
///
/// 自分のフォロワーが破壊されても手札に戻っても（場を離れる）コストが-1。
/// 何も離れなければ8のまま。
/// 相手のターン中に破壊されても-1 《カードQ&A:10113130》。
#[test]
fn bayle_costs_one_less_when_a_follower_leaves_the_board() {
    let db = card_db();
    // 1. 破壊（1/1が5/5に攻撃して倒れる）。
    let mut g = setup_hand(&db, &[BAYLE], 0);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, FAIRY, 1, 1)];
    add_follower(&mut g, Seat::Second, 700, QUICKBLADER, 5, 5);
    assert_eq!(cost_of(&g, &db, BAYLE), 8, "cost 8 in the hand");
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: ActionTarget::Follower(0),
        },
    )
    .unwrap();
    assert_eq!(cost_of(&g, &db, BAYLE), 7, "destroyed and left the board");

    // 2. 手札に戻す（(card:10112130) の【ファンファーレ】）。
    let mut g = setup_hand(&db, &[BAYLE, BABY_CARBUNCLE], 3);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, FAIRY, 1, 1)];
    g.step(&db, Action::Play { hand: 1 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    assert_eq!(
        cost_of(&g, &db, BAYLE),
        7,
        "returning to the hand leaves the board"
    );

    // 3. 相手のターン中に、相手のフォロワーに破壊される 《カードQ&A:10113130》。
    let mut g = setup_hand(&db, &[BAYLE], 0);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, FAIRY, 1, 1)];
    add_follower(&mut g, Seat::Second, 700, QUICKBLADER, 5, 5);
    g.step(&db, Action::EndTurn).unwrap();
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: ActionTarget::Follower(0),
        },
    )
    .unwrap();
    assert!(
        g.player(Seat::First).board.is_empty(),
        "destroyed during the opponent's turn"
    );
    assert_eq!(
        cost_of(&g, &db, BAYLE),
        7,
        "one less even on the opponent's turn"
    );
}

/// 《文面:90014320》
///
/// 自分のターン終了時に6から5になる。
#[test]
fn death_strike_costs_one_less_at_own_turn_end() {
    let db = card_db();
    let mut g = setup_hand(&db, &[DEATH_STRIKE, FAIRY], 0);
    assert_eq!(cost_of(&g, &db, DEATH_STRIKE), 6);
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        cost_of(&g, &db, DEATH_STRIKE),
        5,
        "one less at the end of the own turn"
    );
}

// 《文面:10913310》
#[test]
fn higan_tousui_lowers_its_cost_at_combo_three() {
    let db = card_db();
    let mut game = setup_game(&db);

    give_hand(&mut game, Seat::First, HIGAN_TOUSUI);
    assert_eq!(cost_of(&game, &db, HIGAN_TOUSUI), 4);

    // 【コンボ】2でターン終了してもコストは下がらない。
    common::player_mut(&mut game, Seat::First).combo = 2;
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(cost_of(&game, &db, HIGAN_TOUSUI), 4);

    // 相手のターンを終了する。
    game.step(&db, Action::EndTurn).unwrap();

    // 【コンボ】3でターン終了するとコストが4から3になる。
    common::player_mut(&mut game, Seat::First).combo = 3;
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(cost_of(&game, &db, HIGAN_TOUSUI), 3);

    // 相手のターンを終了してからプレイする。
    game.step(&db, Action::EndTurn).unwrap();
    add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 1, 1);
    let deck_len = game.player(Seat::First).deck.len();

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    let opp = game.player(Seat::Second);
    assert!(opp.board.is_empty(), "the enemy follower is destroyed");
    let me = game.player(Seat::First);
    assert_eq!(me.deck.len(), deck_len - 1, "one card is drawn");
}

// 《文面:10914120》
//
// 同じターンに2枚プレイすると-1が重なって9から7になる [rule:cost.temp-minus-stacks]。
#[test]
fn hien_lowers_its_cost_and_returns_on_last_words() {
    let db = card_db();
    let mut game = setup_game(&db);

    give_hand(&mut game, Seat::First, HIEN);
    give_hand(&mut game, Seat::First, QUICKBLADER);
    give_hand(&mut game, Seat::First, QUICKBLADER);

    assert_eq!(cost_of(&game, &db, HIEN), 9);

    // 1枚プレイするとコストは8。
    game.step(&db, Action::Play { hand: 1 }).unwrap();
    assert_eq!(cost_of(&game, &db, HIEN), 8);

    // 2枚目をプレイするとコストは7。
    game.step(&db, Action::Play { hand: 1 }).unwrap();
    assert_eq!(cost_of(&game, &db, HIEN), 7);

    // 自分のターン終了でコストは9に戻り、相手のターンを終えても9のまま。
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(cost_of(&game, &db, HIEN), 9);
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(cost_of(&game, &db, HIEN), 9);

    // 【ファンファーレ】で相手のフォロワーに4ダメージ。
    add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 1, 4);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    let opp = game.player(Seat::Second);
    assert!(
        opp.board.is_empty(),
        "the enemy follower is destroyed by 4 damage"
    );

    // 【ラストワード】。破壊されると(card:10914120) が場に出る。
    let me = common::player_mut(&mut game, Seat::First);
    assert_eq!(me.board.len(), 3); // クイック2体+(card:10914120)
    // 場の(card:10914120) に【突進】を与え、相手の10/10に攻撃して破壊される。
    let hien_unit = me.board.last_mut().unwrap();
    assert_eq!(hien_unit.card, CardId::new(HIEN));
    hien_unit.life = 0;
    let me = common::player_mut(&mut game, Seat::First);
    me.board[2].life = 4;
    me.board[2].keywords = me.board[2].keywords.union(Keywords::RUSH);
    add_follower(&mut game, Seat::Second, 202, QUICKBLADER, 10, 10);
    game.step(
        &db,
        Action::Attack {
            attacker: 2,
            target: ActionTarget::Follower(0),
        },
    )
    .unwrap();

    let me = game.player(Seat::First);
    // 【ラストワード】で新しい(card:10914120) が場に出る。
    assert!(me.board.iter().any(|u| u.card == CardId::new(HIEN)));
}

/// (card:10114120)。
const ROSE_QUEEN: u32 = 10114120;
/// (card:90011310)。0コストのスペル。
const FOREST_MYSTERY: u32 = 90011310;
/// (card:90011110)。1コストのエルフのフォロワー。
const FAIRY: u32 = 90011110;

// 実機の盤面：(card:90011310) を6回プレイして(card:10914120) を3コストにし、(card:10114120) をプレイする。
// 手札で働く-1はファンファーレの後に働くので、ファンファーレの時点では3コストのまま変身せず、その後に2コストになる。
// 手札にあった1コストの(card:90011110) は変身する [rule:in-hand.card-played]。
#[test]
fn hien_lowers_its_cost_after_the_rose_queen_fanfare() {
    let db = card_db();
    let mut game = setup_game(&db);
    give_hand(&mut game, Seat::First, HIEN);
    give_hand(&mut game, Seat::First, FAIRY);
    give_hand(&mut game, Seat::First, ROSE_QUEEN);
    for _ in 0..6 {
        give_hand(&mut game, Seat::First, FOREST_MYSTERY);
    }

    for _ in 0..6 {
        game.step(&db, Action::Play { hand: 3 }).unwrap();
    }
    assert_eq!(cost_of(&game, &db, HIEN), 3, "9 lowered six times");

    game.step(&db, Action::Play { hand: 2 }).unwrap();
    let hand: Vec<u32> = game
        .player(Seat::First)
        .hand
        .iter()
        .map(|h| h.card.raw())
        .collect();
    assert_eq!(
        hand,
        vec![HIEN, ROSE_FLASH],
        "the fanfare transforms the fairy but not the 3-cost hien"
    );
    assert_eq!(
        cost_of(&game, &db, HIEN),
        2,
        "the in-hand trigger lowers it after the fanfare"
    );
}
