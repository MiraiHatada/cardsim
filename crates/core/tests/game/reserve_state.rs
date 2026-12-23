//! 控えの札の可変状態と、共通の演算（`ReserveCard::apply_mutation`）。
//!
//! 初期の状態・領域・操作と期待値をリテラルで書き、`Game` を通さずに `apply_mutation` を呼ぶ。
//! 演算の意味は `MutationResult` と、下の各テストが持つ。

use cardsim_core::state::deck_card_cost;
use cardsim_core::{
    Ability, CardDb, CardDef, CardId, CardKind, Effect, Held, Keywords, MutationResult,
    ReserveCard, ReserveMutation, ReserveState, ReserveZone, Seat, Timed, Trigger,
};

use crate::common::*;

/// フォロワー cost 4、4/4（`common::db`）。
const COST_4: u32 = 11;
/// スペル cost 1（`common::db`）。
const SPELL: u32 = 8;
/// アミュレット cost 1（`common::db`）。
const AMULET: u32 = 9;

fn card(id: u32, card: u32) -> ReserveCard {
    ReserveCard::new(test_id(id), CardId::new(card))
}

/// 印刷の【ラストワード】1つと、ほかのトリガー1つを持つフォロワー。
const LAST_WORDS: u32 = 100;
/// 【ラストワード】と【ファンファーレ】の付与用の雛形を持つカード。
const GRANT_SOURCE: u32 = 101;

fn last_words_db() -> CardDb {
    let mut db = CardDb::new();
    db.insert(CardDef {
        id: CardId::new(LAST_WORDS),
        name: "reserve state test 100".to_string(),
        kind: CardKind::Follower,
        cost: 2,
        atk: 2,
        life: 2,
        abilities: vec![
            Ability::new(Trigger::last_words(), Effect::Seq(Vec::new())),
            Ability::new(Trigger::Fanfare, Effect::Seq(Vec::new())),
        ],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(GRANT_SOURCE),
        name: "reserve state test 101".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![
            Ability::granted(Trigger::last_words(), Effect::Seq(Vec::new())),
            Ability::granted(Trigger::Fanfare, Effect::Seq(Vec::new())),
        ],
        ..Default::default()
    });
    db
}

#[test]
fn a_new_card_starts_from_the_default_state() {
    let fresh = card(1, COST_4);
    assert_eq!(*fresh.state(), ReserveState::default());
    // 何も失っていない。`Default` の導出が別の値にしない。
    assert_eq!(fresh.state().held, Held::ALL);
    assert!(!fresh.lost_last_words());
    assert_eq!(
        (fresh.state().atk_mod, fresh.state().deck_atk_mod),
        (0, 0),
        "no stat change"
    );
}

#[test]
fn setting_and_adding_a_cost_keeps_the_order_with_the_deck_halving() {
    let db = db();
    let mut c = card(1, COST_4);
    // コスト4 → 「コストを8にする」→ 8。
    assert_eq!(
        c.apply_mutation(&db, ReserveZone::Deck, &ReserveMutation::SetCost(8)),
        MutationResult::Applied
    );
    assert_eq!(deck_card_cost(&c, db.get(c.card())), 8);
    // 半分にする → 4。
    c.apply_mutation(&db, ReserveZone::Deck, &ReserveMutation::HalveDeckCost);
    assert_eq!(deck_card_cost(&c, db.get(c.card())), 4);
    // -1 → 3。
    c.apply_mutation(&db, ReserveZone::Deck, &ReserveMutation::AddDeckCost(-1));
    assert_eq!(deck_card_cost(&c, db.get(c.card())), 3);
    assert_eq!(c.state().deck_cost_add, -1);
    // もう一度半分にする → 3を半分にして2（切り上げ）。`deck_cost_add` は、2から8を2回半分にした2を引いた0に書き換える。
    c.apply_mutation(&db, ReserveZone::Deck, &ReserveMutation::HalveDeckCost);
    assert_eq!(deck_card_cost(&c, db.get(c.card())), 2);
    assert_eq!(c.state().deck_halvings, 2);
    assert_eq!(c.state().deck_cost_add, 0);
}

/// 数値が同じになる演算（すでにその値である `SetCost`）も `Applied`。ターン終了までの変化は終わる。
#[test]
fn setting_a_cost_to_its_current_value_is_applied() {
    let db = db();
    let mut c = card(1, COST_4);
    c.apply_mutation(
        &db,
        ReserveZone::Hand,
        &ReserveMutation::AddCostUntil {
            n: -1,
            seat: Seat::First,
        },
    );
    assert_eq!(c.raw_cost(db.get(c.card())), 3);
    assert_eq!(
        c.apply_mutation(&db, ReserveZone::Hand, &ReserveMutation::SetCost(3)),
        MutationResult::Applied,
        "the same value is still an applicable pair"
    );
    assert_eq!(c.raw_cost(db.get(c.card())), 3);
    assert_eq!(
        c.state().cost,
        Timed::settled(-1),
        "the temporary change ends"
    );
}

#[test]
fn a_negative_cost_is_kept_internally_and_shown_as_zero() {
    let db = db();
    let mut c = card(1, 1);
    c.apply_mutation(&db, ReserveZone::Hand, &ReserveMutation::AddCost(-3));
    assert_eq!(
        c.raw_cost(db.get(c.card())),
        -2,
        "the internal cost is kept"
    );
    assert_eq!(c.cost(db.get(c.card())), 0, "the paid cost is floored");
    c.apply_mutation(&db, ReserveZone::Hand, &ReserveMutation::AddCost(1));
    assert_eq!(c.raw_cost(db.get(c.card())), -1);
    assert_eq!(c.cost(db.get(c.card())), 0);
}

#[test]
fn a_temporary_cost_change_expires_at_the_end_of_the_turn() {
    let db = db();
    let mut c = card(1, COST_4);
    // 「ターン終了まで-2」→ 2。
    c.apply_mutation(
        &db,
        ReserveZone::Hand,
        &ReserveMutation::AddCostUntil {
            n: -2,
            seat: Seat::First,
        },
    );
    assert_eq!(c.raw_cost(db.get(c.card())), 2);
    // 永続のコスト指定は期限つきの変更も消す。
    c.apply_mutation(&db, ReserveZone::Hand, &ReserveMutation::SetCost(3));
    assert_eq!(c.raw_cost(db.get(c.card())), 3);
    assert_eq!(c.state().cost, Timed::settled(-1));
    // 期限切れで空になるのはターンを終えた席の箱だけ。
    c.apply_mutation(
        &db,
        ReserveZone::Hand,
        &ReserveMutation::AddCostUntil {
            n: -1,
            seat: Seat::First,
        },
    );
    c.apply_mutation(
        &db,
        ReserveZone::Hand,
        &ReserveMutation::AddCostUntil {
            n: 1,
            seat: Seat::Second,
        },
    );
    assert_eq!(c.raw_cost(db.get(c.card())), 3);
    c.apply_mutation(
        &db,
        ReserveZone::Hand,
        &ReserveMutation::Expire { seat: Seat::Second },
    );
    assert_eq!(c.state().cost.until(Seat::Second), 0);
    assert_eq!(c.state().cost.until(Seat::First), -1);
    assert_eq!(c.raw_cost(db.get(c.card())), 2);
    c.apply_mutation(
        &db,
        ReserveZone::Hand,
        &ReserveMutation::Expire { seat: Seat::First },
    );
    assert_eq!(c.state().cost.until(Seat::First), 0);
    assert_eq!(
        c.raw_cost(db.get(c.card())),
        3,
        "the permanent change stays"
    );
}

#[test]
fn moving_from_the_deck_to_the_hand_turns_the_deck_cost_into_the_hand_expression() {
    let db = db();
    let mut c = card(1, COST_4);
    c.apply_mutation(&db, ReserveZone::Deck, &ReserveMutation::HalveDeckCost);
    c.apply_mutation(&db, ReserveZone::Deck, &ReserveMutation::AddDeckCost(-1));
    assert_eq!(deck_card_cost(&c, db.get(c.card())), 1, "4 -> 2 -> 1");
    assert_eq!(
        c.apply_mutation(&db, ReserveZone::Deck, &ReserveMutation::EnterHandFromDeck),
        MutationResult::Applied
    );
    // デッキ内の表現（半分にした回数と±nの補正）を解除し、そのコストを手札の表現へ移す。
    assert_eq!(c.state().deck_halvings, 0);
    assert_eq!(c.state().deck_cost_add, 0);
    assert_eq!(c.raw_cost(db.get(c.card())), 1);
    assert_eq!(c.cost(db.get(c.card())), 1);
    // 手札では、その後の加算が手札の表現にだけかかる。
    c.apply_mutation(&db, ReserveZone::Hand, &ReserveMutation::AddCost(1));
    assert_eq!(c.raw_cost(db.get(c.card())), 2);
}

#[test]
fn only_followers_take_a_stat_change() {
    let db = db();
    for (id, kind) in [(1, SPELL), (2, AMULET)] {
        let mut in_hand = card(id, kind);
        assert_eq!(
            in_hand.apply_mutation(
                &db,
                ReserveZone::Hand,
                &ReserveMutation::Buff { atk: 1, life: 1 }
            ),
            MutationResult::NotApplicable
        );
        assert_eq!((in_hand.state().atk_mod, in_hand.state().life_mod), (0, 0));

        let mut in_deck = card(id, kind);
        assert_eq!(
            in_deck.apply_mutation(
                &db,
                ReserveZone::Deck,
                &ReserveMutation::Buff { atk: 1, life: 1 }
            ),
            MutationResult::NotApplicable
        );
        assert_eq!(
            (in_deck.state().deck_atk_mod, in_deck.state().deck_life_mod),
            (0, 0)
        );
    }

    // フォロワーは手札とデッキで別の欄に受ける（見ている側に見えるかが違う）。
    let mut in_hand = card(3, COST_4);
    in_hand.apply_mutation(
        &db,
        ReserveZone::Hand,
        &ReserveMutation::Buff { atk: 1, life: 2 },
    );
    assert_eq!((in_hand.state().atk_mod, in_hand.state().life_mod), (1, 2));
    assert_eq!(in_hand.state().deck_atk_mod, 0);

    let mut in_deck = card(4, COST_4);
    in_deck.apply_mutation(
        &db,
        ReserveZone::Deck,
        &ReserveMutation::Buff { atk: 1, life: 2 },
    );
    assert_eq!(
        (in_deck.state().deck_atk_mod, in_deck.state().deck_life_mod),
        (1, 2)
    );
    assert_eq!((in_deck.state().atk_mod, in_deck.state().life_mod), (0, 0));
}

#[test]
fn losing_the_last_words_drops_the_printed_and_the_granted_ones() {
    let db = last_words_db();
    let mut c = card(1, LAST_WORDS);
    for ability in [0, 1] {
        c.apply_mutation(
            &db,
            ReserveZone::Hand,
            &ReserveMutation::GrantText {
                card: CardId::new(GRANT_SOURCE),
                ability,
            },
        );
    }
    assert_eq!(c.granted().len(), 2);
    assert_eq!(
        c.apply_mutation(&db, ReserveZone::Hand, &ReserveMutation::LoseLastWords),
        MutationResult::Applied
    );
    assert!(c.lost_last_words());
    assert_eq!(
        c.granted(),
        &[(CardId::new(GRANT_SOURCE), 1)],
        "only the granted last words is dropped"
    );
    // 落とすのは【ラストワード】のビットだけ。
    assert!(!c.state().held.holds(0), "the printed last words is lost");
    assert!(c.state().held.holds(1), "the other ability stays");
}

#[test]
fn fusion_appends_the_materials_in_order_and_records_the_turn() {
    let db = db();
    let mut c = card(1, COST_4);
    let materials = [CardId::new(2), CardId::new(1), CardId::new(2)];
    assert_eq!(
        c.apply_mutation(
            &db,
            ReserveZone::Hand,
            &ReserveMutation::Fuse {
                materials: materials.to_vec(),
                turn: 7,
            },
        ),
        MutationResult::Applied
    );
    assert_eq!(c.state().fused, materials, "the order is kept");
    assert_eq!(c.state().fused_turn, 7);
    assert_eq!(c.fused_kinds(), 2, "two kinds of cards");
}

#[test]
fn a_positive_spellboost_applies_even_at_the_cap_but_zero_does_not() {
    let db = db();
    let mut c = card(1, COST_4);
    assert_eq!(
        c.apply_mutation(&db, ReserveZone::Hand, &ReserveMutation::AddSpellboosts(0)),
        MutationResult::NotApplicable
    );
    assert_eq!(c.state().spellboosts, 0);
    assert_eq!(
        c.apply_mutation(
            &db,
            ReserveZone::Hand,
            &ReserveMutation::AddSpellboosts(255)
        ),
        MutationResult::Applied
    );
    assert_eq!(c.state().spellboosts, 255);
    // 上限に達していても、正の回数を受けたカードは適用できた（能力の予約を失わない）。
    assert_eq!(
        c.apply_mutation(&db, ReserveZone::Hand, &ReserveMutation::AddSpellboosts(1)),
        MutationResult::Applied
    );
    assert_eq!(c.state().spellboosts, 255);

    let mut in_deck = card(2, COST_4);
    assert_eq!(
        in_deck.apply_mutation(&db, ReserveZone::Deck, &ReserveMutation::AddSpellboosts(1)),
        MutationResult::Applied
    );
    assert_eq!(in_deck.state().spellboosts, 1);
}

#[test]
fn a_mutation_outside_its_zone_is_not_applicable() {
    let db = db();
    // デッキでだけ働く操作。
    let mut in_hand = card(1, COST_4);
    for mutation in [
        &ReserveMutation::HalveDeckCost,
        &ReserveMutation::AddDeckCost(1),
        &ReserveMutation::EnterHandFromDeck,
    ] {
        assert_eq!(
            in_hand.apply_mutation(&db, ReserveZone::Hand, mutation),
            MutationResult::NotApplicable,
            "{mutation:?}"
        );
    }
    assert_eq!(*in_hand.state(), ReserveState::default());

    // 手札でだけ働く操作。
    let mut in_deck = card(2, COST_4);
    let materials = [CardId::new(1)];
    for mutation in [
        &ReserveMutation::LoseLastWords,
        &ReserveMutation::AddEvolutions(1),
        &ReserveMutation::Fuse {
            materials: materials.to_vec(),
            turn: 3,
        },
    ] {
        assert_eq!(
            in_deck.apply_mutation(&db, ReserveZone::Deck, mutation),
            MutationResult::NotApplicable,
            "{mutation:?}"
        );
    }
    assert_eq!(*in_deck.state(), ReserveState::default());
}

/// デッキ内でもキーワードとテキストの付与、攻撃力と体力の入れ替えが働く。
#[test]
fn keywords_text_and_stat_swap_apply_in_the_deck() {
    let db = db();
    let mut c = card(1, COST_4);
    assert_eq!(
        c.apply_mutation(
            &db,
            ReserveZone::Deck,
            &ReserveMutation::GrantKeywords(Keywords::RUSH),
        ),
        MutationResult::Applied
    );
    assert_eq!(
        c.apply_mutation(
            &db,
            ReserveZone::Deck,
            &ReserveMutation::GrantText {
                card: CardId::new(1),
                ability: 0,
            },
        ),
        MutationResult::Applied
    );
    assert!(c.state().keywords.contains(Keywords::RUSH));
    assert_eq!(c.granted(), &[(CardId::new(1), 0)]);

    // デッキでの増減も含めて攻撃力と体力を入れ替える。
    c.apply_mutation(
        &db,
        ReserveZone::Deck,
        &ReserveMutation::Buff { atk: 2, life: -1 },
    );
    c.apply_mutation(&db, ReserveZone::Deck, &ReserveMutation::SwapStats);
    assert_eq!((c.atk_mod_total(), c.life_mod_total()), (-1, 2));
}

#[test]
fn the_same_initial_state_and_mutations_give_the_same_values() {
    let db = db();
    // 演算は状態と引数だけで決まる。同じ初期状態に同じ操作を順に適用すれば、結果の状態は等しい。
    let apply = |zone: ReserveZone| {
        let mut c = card(1, COST_4);
        c.apply_mutation(&db, zone, &ReserveMutation::AddCost(-2));
        c.apply_mutation(
            &db,
            zone,
            &ReserveMutation::AddCostUntil {
                n: 1,
                seat: Seat::First,
            },
        );
        c.apply_mutation(
            &db,
            zone,
            &ReserveMutation::AddCostUntil {
                n: 1,
                seat: Seat::Second,
            },
        );
        c.into_parts().2
    };
    assert_eq!(
        apply(ReserveZone::Hand),
        apply(ReserveZone::Hand),
        "the same inputs give the same state"
    );
    assert_eq!(apply(ReserveZone::Hand), apply(ReserveZone::Deck));
}
