//! ドロー。

use super::*;
use crate::common;
use crate::common::card_db;

// (card:10571310)。
#[test]
fn floral_blessing_draw() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    common::set_deck(&mut game, Seat::First, &[MARIONETTE_LANCER]);
    give_hand(&mut game, FLORAL_BLESSING);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).hand.len(), 1);
}

// (card:10671110)。
#[test]
fn inferior_toy_draws_three() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    give_hand(&mut game, INFERIOR_TOY);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    assert_eq!(game.player(Seat::First).hand.len(), 3);
}

/// 《文面:10372210》
///
/// 他のカードを破壊して2枚引く。【ラストワード】でも1枚引く。
#[test]
fn wilderness_destroys_a_card_and_draws() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[WILDERNESS], 4));
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, common::QUICKBLADER, 1, 1, 0)];
    common::set_deck(&mut g, Seat::First, &[common::QUICKBLADER; 10]);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    {
        let me = g.player(Seat::First);
        assert_eq!(board_ids(&g, Seat::First), vec![WILDERNESS]);
        assert_eq!(me.hand.len(), 2, "two cards from the deck");
    }

    // 【ラストワード】で1枚引く（(card:90074310) で破壊する）。
    common::player_mut(&mut g, Seat::First).hand = vec![common::make_hand_card(960, SOUL_SOLO)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    let me = g.player(Seat::First);
    assert!(me.board.is_empty(), "the amulet is destroyed");
    assert_eq!(me.hand.len(), 1, "last words draws one");
}

/// 「選んだなら、」は続く文すべてにかかる [rule:resolve.if-chosen-covers-rest]。
/// 選べるカードが無ければ引かない。
#[test]
fn wilderness_draws_nothing_with_nothing_to_choose() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[WILDERNESS], 2));
    common::set_deck(&mut g, Seat::First, &[common::QUICKBLADER; 10]);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.phase, Phase::Main(Seat::First), "nothing to choose");
    assert_eq!(board_ids(&g, Seat::First), vec![WILDERNESS]);
    assert_eq!(
        g.player(Seat::First).hand.len(),
        0,
        "not chosen, so no draw"
    );
}

/// 《文面:10574120》
///
/// 「2種類」は名前が違う2枚を指す [rule:deck-to-board.two-kinds]。
#[test]
fn imari_super_evolve_draws_two_kinds_of_one_cost_spells() {
    let db = card_db();
    let mut g = setup(&db, &Setup::with_deck(&[IMARI], common::QUICKBLADER, 42));
    {
        let deck: Vec<ReserveCard> = (0..40)
            .map(|i| {
                let c = if i % 2 == 0 {
                    common::WISDOM
                } else {
                    FLORAL_BLESSING
                };
                common::deck_card(&mut g, c)
            })
            .collect();
        let me = common::player_mut(&mut g, Seat::First);
        me.turns_taken = 7;
        me.max_pp = 7;
        me.pp = me.pp.min(7);
        me.sep = 2;
        me.deck = deck.into();
    }
    play(&mut g, &db, IMARI);
    step(&mut g, &db, Action::SuperEvolve { unit: 0 });
    let hand = hand_ids(&g, Seat::First);
    // ファンファーレのドロー1枚と超進化時の2枚。
    assert_eq!(hand.len(), 3, "one from fanfare plus two from super evolve");
    assert_ne!(hand[1], hand[2], "two kinds (different names)");
    for card in &hand[1..] {
        assert_eq!(db.get(CardId::new(*card)).cost, 1, "a 1-cost spell");
    }
}

/// コスト最大のフォロワーが複数あるときは、そのどれも引かれうる [rule:deck.draw-highest-cost]。
/// (card:11174120) と(card:90074110) はどちらもコスト10。
#[test]
fn pleasure_lazuli_draws_any_of_the_followers_tied_for_the_highest_cost() {
    let db = card_db();
    let mut seen = std::collections::BTreeSet::new();
    for seed in 1..=40u64 {
        let mut g = setup(&db, &Setup::new(&[PLEASURE_LAZULI], 10));
        common::set_deck(&mut g, Seat::First, &[CAT, STILL_VESHA, OMEGA]);
        g.detach_with_seed(seed);
        play(&mut g, &db, PLEASURE_LAZULI);

        let hand = hand_ids(&g, Seat::First);
        assert_eq!(hand.len(), 1, "seed {seed}");
        seen.insert(hand[0]);
    }
    assert_eq!(seen.into_iter().collect::<Vec<_>>(), [STILL_VESHA, OMEGA]);
}
