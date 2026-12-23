//! コストとPPを扱う効果。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use crate::common::card_db;
use cardsim_core::{Action, Keywords, Seat};

/// 《文面:10502120》
/// 現在のコスト変更は無視する [rule:cost.top-three-sum]。
#[test]
fn gunbai_compares_original_costs() {
    let db = card_db();
    // 自分の上位3枚 = 7 + 4 + 1 = 12。
    for (opp, destroys) in [
        (vec![GRANT, GRANT, TIES, QUICKBLADER], true), // 11
        (vec![GRANT, GRANT, GRANT], false),            // 12: 大きくない
        (vec![BLADE], true),                           // 7: 3枚に満たない
    ] {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.turns_taken = 8;
        p1.board = vec![unit(1, GUNBAI, 1, 5, Keywords::NONE)];
        hand(
            &mut game,
            Seat::First,
            500,
            &[BLADE, GRANT, QUICKBLADER, QUICKBLADER],
        );
        // 現在のコストを下げても元のコストは変わらない。
        common::player_mut(&mut game, Seat::First).hand[0]
            .state_mut()
            .cost = cardsim_core::Timed::settled(-7);
        hand(&mut game, Seat::Second, 600, &opp);
        common::player_mut(&mut game, Seat::Second).board =
            vec![unit(900, QUICKBLADER, 1, 5, Keywords::NONE)];
        game.step(&db, Action::Evolve { unit: 0 }).unwrap();
        assert_eq!(
            game.player(Seat::Second).board.is_empty(),
            destroys,
            "{opp:?}"
        );
    }
}

/// 《文面:10301310》
/// 判定はプレイした時点で行う [rule:cond.highlander-at-play] 《カードQ&A:10301310》。引いて重複が消えても回復しない。
#[test]
fn supreme_surpass_recovers_pp_only_when_the_deck_was_highlander() {
    let db = common::card_db();

    // 文面の順に、引いてから回復する。
    let cardsim_core::Effect::Seq(steps) = &db.get(CardId::new(10301310)).abilities[0].effect
    else {
        panic!("two steps");
    };
    assert!(matches!(steps[0], cardsim_core::Effect::Draw(_)));
    assert!(matches!(
        steps[1],
        cardsim_core::Effect::If(cardsim_core::Cond::DeckHighlanderAtPlay, _)
    ));

    // プレイした時点で重複がある（引いた後に無くなっても回復しない）。
    let mut g = setup(&db, &[10301310], 10);
    let mut deck: Vec<cardsim_core::ReserveCard> = common::deck_cards(&mut g, QUICKBLADER, 2);
    deck.extend(common::deck_cards(&mut g, 10101110, 2));
    common::player_mut(&mut g, Seat::First).deck = deck.into();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        g.player(Seat::First).pp,
        6,
        "decided at play time, not after the draw"
    );

    // プレイした時点で重複が無い。
    let mut g = setup(&db, &[10301310], 10);
    let mut deck: Vec<cardsim_core::ReserveCard> = common::deck_cards(&mut g, QUICKBLADER, 1);
    deck.extend(common::deck_cards(&mut g, 10101110, 1));
    deck.extend(common::deck_cards(&mut g, 10101120, 1));
    deck.extend(common::deck_cards(&mut g, ODIN, 1));
    common::player_mut(&mut g, Seat::First).deck = deck.into();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).pp, 9, "no duplicates, so 3 recovery");
}
