//! デッキからカードを引く効果。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use crate::common::card_db;
use cardsim_core::{Action, CardId, CardKind, Keywords, Phase, Pick, Seat};

/// 《文面:10101110》
/// 戻した1枚は手札から消え、1枚引く。
/// 手札がこのカード1枚のときは戻さずに1枚引く 《カードQ&A:10101110#1》。
#[test]
fn greed_kelp_ruby_returns_a_card_and_draws() {
    let db = common::card_db();
    let mut g = setup(&db, &[10101110, ODIN], 10);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    assert_eq!(
        hand_ids(&g, Seat::First).len(),
        1,
        "returned one and drew one"
    );
    let odin_left = hand_ids(&g, Seat::First).contains(&ODIN)
        || common::deck_ids(&g.player(Seat::First).deck).contains(&ODIN);
    assert!(odin_left, "the returned card is in the deck, not the hand");

    // 手札がこのカード1枚のとき: 戻さずに1枚引く。
    let mut g = setup(&db, &[10101110], 2);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.phase, Phase::Main(Seat::First), "nothing to choose");
    assert_eq!(hand_ids(&g, Seat::First), vec![QUICKBLADER]);
}

/// 《文面:10403120》
#[test]
fn lyria_draws_and_recovers_pp_with_enhance() {
    let db = card_db();

    // 2 PPで【エンハンス】なし: 引かず、PPも回復しない。
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 2;
        p1.max_pp = 2;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10403120));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 1);
        assert!(p1.board[0].keywords.contains(Keywords::BARRIER));
        assert_eq!(p1.hand.len(), 0);
        assert_eq!(p1.pp, 0);
    }

    // 8 PPで【エンハンス】: 7コストのフォロワーを引き、PPを7回復する。
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 8;
        p1.max_pp = 8;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10403120));

        // デッキに条件に合う7コストと、合わない1コスト。
        common::set_deck(&mut game, Seat::First, &[10021110, 10902110]);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.hand.len(), 1);
        assert_eq!(p1.hand[0].card(), CardId::new(10902110));
        assert_eq!(p1.pp, 7); // 8使って7回復。
    }
}

/// 《文面:10701110》
#[test]
fn purely_kids_draws_a_neutral_card_on_evolve() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 5;
    p1.ep = 1;
    p1.hand.clear();
    p1.board.clear();
    p1.board.push(common::make_unit(
        1,
        10701110,
        CardKind::Follower,
        2,
        2,
        Keywords::NONE,
        1,
    ));

    // デッキにニュートラルとロイヤル。引くのはニュートラルだけ。
    common::set_deck(&mut game, Seat::First, &[10021110, 10001110]);

    game.step(&db, Action::Evolve { unit: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board[0].atk, 4);
    assert_eq!(p1.board[0].life, 4);
    assert_eq!(p1.hand.len(), 1);
    assert_eq!(p1.hand[0].card(), CardId::new(10001110));
}

/// 《文面:10102310》
#[test]
fn seraphic_blessing_draws_two() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 3;
    p1.max_pp = 3;
    p1.hand.clear();
    p1.hand.push(common::make_hand_card(1, 10102310));
    let deck_len = p1.deck.len();

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.hand.len(), 2);
    assert_eq!(p1.deck.len(), deck_len - 2);
}

/// 《文面:10704120》
#[test]
fn eltalo_draws_at_turn_end() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.board.clear();
    p1.board.push(common::make_unit(
        1,
        10704120,
        CardKind::Follower,
        0,
        3,
        Keywords::AMBUSH,
        1,
    ));

    let deck_len = p1.deck.len();
    game.step(&db, Action::EndTurn).unwrap();

    // ターン終了時に1枚引く。
    assert_eq!(game.player(Seat::First).deck.len(), deck_len - 1);
}

/// (card:10101110) で戻した(card:10032120) は、引き直してもコスト5のまま 《カードQ&A:10101110#2》。
/// 戻したカードは続けて引くことがある 《FAQ:zovycv1914》。
#[test]
fn greed_cherub_redraws_the_returned_blaze_with_its_cost() {
    let db = card_db();
    let blaze = 10032120;
    let mut g = setup(&db, &[10101110, blaze], 10);
    common::player_mut(&mut g, Seat::First).deck.clear();
    let held = &mut common::player_mut(&mut g, Seat::First).hand[1];
    held.state_mut().spellboosts = 5;
    held.state_mut().cost = cardsim_core::Timed::settled(-5);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    let hand = &g.player(Seat::First).hand;
    assert_eq!(hand.len(), 1);
    assert_eq!(hand[0].card(), CardId::new(blaze));
    assert_eq!(hand[0].cost(db.get(CardId::new(blaze))), 5);
}

/// 超進化で引いて【疾走】を得た(card:10022120) は、戻して引き直しても【疾走】を持つ 《カードQ&A:10101110#3》。
#[test]
fn greed_cherub_redraws_the_returned_rusty_with_storm() {
    let db = card_db();
    let rusty = 10022120;
    let mut g = setup(&db, &[10101110], 10);
    common::set_deck(&mut g, Seat::First, &[rusty]);
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 600, rusty)];
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert_eq!(hand_ids(&g, Seat::First), vec![10101110, rusty]);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    assert_eq!(hand_ids(&g, Seat::First), vec![rusty]);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let last = g.player(Seat::First).board.last().unwrap();
    assert_eq!(last.card, CardId::new(rusty));
    assert!(last.keywords.contains(Keywords::STORM));
}
