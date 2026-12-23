//! 変身。

use super::*;
use crate::common;
use crate::common::card_db;

/// 《文面:10214110》
///
/// 変身とクレスト。
#[test]
fn titania_transforms_an_enemy_into_a_fairy() {
    let db = card_db();
    let mut g = setup_hand(&db, &[TITANIA], 4);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 2, 2)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        g.player(Seat::First).board.len(),
        2,
        "a fairy is put on the board"
    );
    assert!(has_crest(&g, TITANIA_CREST));
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    let foe = &g.player(Seat::Second).board[0];
    assert_eq!(
        foe.card,
        CardId::new(FAIRY),
        "it transforms into the fairy token"
    );
    assert_eq!((foe.atk, foe.life), (1, 1), "it becomes a new card");
}

/// 《文面:10114120》
/// 《カードQ&A:10114120》コスト0のカードも変身する。
#[test]
fn rose_queen_turns_cheap_elf_cards_into_rose_strikes() {
    use cardsim_core::{Action, Keywords, Seat};
    let db = card_db();
    let (queen, rose) = (10114120, 90014310);
    let cheap_elf = 10011120;
    let dear_elf = 10114110;
    let mut game = setup_hand(&db, &[queen, cheap_elf, dear_elf], 10);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(hand_ids(&game, Seat::First), vec![rose, dear_elf]);
    let keywords = game.player(Seat::First).board[0].keywords;
    assert!(keywords.contains(Keywords::WARD) && keywords.contains(Keywords::DOUBLE_ATTACK));
}

/// 《カードQ&A:10114120》コストが0に下がったカードも変身する。
#[test]
fn rose_queen_transforms_a_card_whose_cost_fell_to_zero() {
    use cardsim_core::{Action, Seat};
    let db = card_db();
    let (queen, rose, dear_elf) = (10114120, 90014310, 10114110);
    let mut game = setup_hand(&db, &[queen, dear_elf], 10);
    common::player_mut(&mut game, Seat::First).hand[1]
        .state_mut()
        .cost = cardsim_core::Timed::settled(-20);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(hand_ids(&game, Seat::First), vec![rose]);
}
