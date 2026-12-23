//! デッキと開始 [rule:deck.opening-hand] ほか。

use crate::common::*;
use cardsim_core::{Action, Game, Phase, Seat};

// 初手は双方4枚。マリガンの行動は16通り。
// 両方のマリガンの後、先攻の1ターン目はPPの最大値1・PP1・手札5（1枚引く）で始まる [rule:deck.opening-hand] [rule:turn.first-draw]。
#[test]
fn opening_hand_mulligan_and_first_turn_start() {
    let db = db();
    let mut game = Game::new(&db, [deck(1, 40), deck(2, 40)], 1).unwrap();

    assert_eq!(game.player(Seat::First).hand.len(), 4);
    assert_eq!(game.player(Seat::Second).hand.len(), 4);

    assert_eq!(game.phase, Phase::Mulligan(Seat::First));
    let first_mulligan_actions = game.legal_actions(&db);
    assert_eq!(first_mulligan_actions.len(), 16);
    for m in 0..16u8 {
        assert!(first_mulligan_actions.contains(&Action::Mulligan { swap: m }));
    }

    game.step(&db, Action::Mulligan { swap: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Mulligan(Seat::Second));
    let second_mulligan_actions = game.legal_actions(&db);
    assert_eq!(second_mulligan_actions.len(), 16);
    for m in 0..16u8 {
        assert!(second_mulligan_actions.contains(&Action::Mulligan { swap: m }));
    }

    game.step(&db, Action::Mulligan { swap: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Main(Seat::First));
    assert_eq!(game.turn, 1);
    let p1 = game.player(Seat::First);
    assert_eq!(p1.max_pp, 1);
    assert_eq!(p1.pp, 1);
    assert_eq!(p1.hand.len(), 5);
    assert_eq!(p1.deck.len(), 35);
    assert_eq!(p1.turns_taken, 1);
}

// マリガンで入れ替えても手札は4枚、デッキは36枚（40-4）のまま。`Action::EndTurn` の前の状態で確かめる。
#[test]
fn mulligan_swap_preserves_hand_and_deck_size() {
    let db = db();
    let mut game = Game::new(&db, [deck(1, 40), deck(2, 40)], 42).unwrap();

    assert_eq!(game.player(Seat::First).hand.len(), 4);
    assert_eq!(game.player(Seat::First).deck.len(), 36);

    game.step(&db, Action::Mulligan { swap: 0b0111 }).unwrap();
    assert_eq!(game.phase, Phase::Mulligan(Seat::Second));
    assert_eq!(game.player(Seat::First).hand.len(), 4);
    assert_eq!(game.player(Seat::First).deck.len(), 36);

    game.step(&db, Action::Mulligan { swap: 0b0011 }).unwrap();
    // `Action::EndTurn` の前（後攻はまだ自分のターンを始めていない）。
    assert_eq!(game.player(Seat::Second).hand.len(), 4);
    assert_eq!(game.player(Seat::Second).deck.len(), 36);
}

// 引き直しは、戻すカードを山札に入れる前に引くので、戻したカードは引き直しの候補に入らない [rule:deck.mulligan-redraw]。
#[test]
fn a_mulligan_redraw_does_not_draw_the_returned_cards() {
    let db = db();
    let mut game = Game::new(&db, [deck(1, 8), deck(2, 8)], 7).unwrap();
    let returned: Vec<_> = game.player(Seat::First).hand.iter().map(|h| h.id).collect();
    game.step(&db, Action::Mulligan { swap: 0b1111 }).unwrap();
    let hand = &game.player(Seat::First).hand;
    assert_eq!(hand.len(), 4);
    assert!(
        hand.iter().all(|card| !returned.contains(&card.id)),
        "the returned cards are not drawn again"
    );
    let deck = &game.player(Seat::First).deck;
    assert!(
        returned
            .iter()
            .all(|id| deck.iter().any(|card| card.id == *id)),
        "the returned cards go back to the deck after the redraw"
    );
}

// 山札から引くカードは、集まりの中から一様に選ばれる [fact:deck.draw-random]。
// 同じ種類のカード3枚と別の種類のカード1枚を、手札からデッキへ戻す操作だけで山札に並べる。
// 戻す順を変えても、3枚ある種類を引く割合は3/4に近い [rule:deck.hidden-order]。
#[test]
fn a_draw_is_uniform_over_the_deck() {
    use crate::cards::deck_changes::{ALL_TO_DECK, deck_db};

    const GAMES: usize = 800;
    let db = deck_db();
    let arrangements: [&[&[u32]]; 3] = [
        &[&[1, 1, 1], &[2]],
        &[&[2], &[1, 1, 1]],
        &[&[1], &[2], &[1, 1]],
    ];
    let mut ratios = Vec::new();
    for arrangement in arrangements {
        let mut same: u32 = 0;
        for seed in 0..GAMES as u64 {
            let mut game = build_game(&db, [deck(1, 40), deck(2, 40)], seed);
            let me = player_mut(&mut game, Seat::First);
            me.deck.clear();
            me.hand.clear();
            me.max_pp = 10;
            me.pp = 10;
            let mut next_id = 1000;
            for batch in arrangement {
                let mut hand = vec![make_hand_card(next_id, ALL_TO_DECK)];
                next_id += 1;
                for &card in *batch {
                    hand.push(make_hand_card(next_id, card));
                    next_id += 1;
                }
                player_mut(&mut game, Seat::First).hand = hand;
                game.step(&db, Action::Play { hand: 0 }).unwrap();
            }
            assert_eq!(
                game.player(Seat::First).deck.len(),
                4,
                "the four cards came back to the deck"
            );
            game.step(&db, Action::EndTurn).unwrap();
            game.step(&db, Action::EndTurn).unwrap();
            let drawn = game.player(Seat::First).hand[0].card();
            if drawn == cardsim_core::CardId::new(1) {
                same += 1;
            }
        }
        // 手で数えた割合は3/4。
        let ratio = f64::from(same) / GAMES as f64;
        assert!(
            (0.70..=0.80).contains(&ratio),
            "the same card was drawn {same} of {GAMES} times after returning {arrangement:?}"
        );
        ratios.push(ratio);
    }
    let min = ratios.iter().copied().fold(f64::INFINITY, f64::min);
    let max = ratios.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    assert!(
        max - min <= 0.08,
        "the return order does not change the draw ratio: {ratios:?}"
    );
}

// デッキに残っていたカードも手札から戻したカードも、1枚ごとに引かれる確率は等しい [rule:deck.hidden-order] [fact:deck.draw-random]。
#[test]
fn a_draw_is_uniform_between_returned_and_remaining_cards() {
    use crate::cards::deck_changes::{ALL_TO_DECK, deck_db};

    const GAMES: usize = 800;
    let db = deck_db();
    let mut returned: u32 = 0;
    for seed in 0..GAMES as u64 {
        let mut game = build_game(&db, [deck(1, 40), deck(2, 40)], seed);
        {
            let me = player_mut(&mut game, Seat::First);
            me.max_pp = 10;
            me.pp = 10;
        }
        // デッキに残す4枚（2番）と手札から戻す4枚（1番）をカードIDで区別する。
        set_deck(&mut game, Seat::First, &[2, 2, 2, 2]);
        player_mut(&mut game, Seat::First).hand = vec![
            make_hand_card(1000, ALL_TO_DECK),
            make_hand_card(1001, 1),
            make_hand_card(1002, 1),
            make_hand_card(1003, 1),
            make_hand_card(1004, 1),
        ];
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(
            game.player(Seat::First).deck.len(),
            8,
            "four remaining cards and four returned cards"
        );
        game.step(&db, Action::EndTurn).unwrap();
        game.step(&db, Action::EndTurn).unwrap();
        let drawn = game.player(Seat::First).hand[0].card();
        if drawn == cardsim_core::CardId::new(1) {
            returned += 1;
        }
    }
    // 戻したカードを引く確率は `4 / 8 = 1 / 2`。800回での割合の標準偏差（約1.77ポイント）の4倍を丸めて±7ポイントとする。
    let ratio = f64::from(returned) / GAMES as f64;
    assert!(
        (0.43..=0.57).contains(&ratio),
        "the returned cards were drawn {returned} of {GAMES} times"
    );
}
