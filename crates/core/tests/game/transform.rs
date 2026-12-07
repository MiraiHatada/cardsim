//! 変身 [rule:transform.definition] ほか。

use crate::cards::splits_and_transforms::*;
use cardsim_core::{Action, CardId, Pick, Seat};

// ----- 手札の変身（条件に適合する・選ぶ・ランダム） -------------------

#[test]
fn the_rose_queen_transforms_every_cheap_forest_card_in_hand() {
    // (card:10114120)：コスト2以下のエルフクラスのカードすべて（コスト0も） 《カードQ&A:10114120》。
    // コスト3のエルフ・カードと、クラスの違うカードは変身しない。
    let db = splits_and_transforms_db();
    let mut g = start(
        &db,
        &[
            ROSE_QUEEN,
            FOREST_LOW,
            FOREST_ZERO,
            FOREST_HIGH,
            NEUTRAL_TWO,
        ],
    );
    g.step(&db, Action::Play { hand: 0 })
        .expect("play rose queen");
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 4, "the count does not change");
    assert_eq!(
        me.hand[0].card,
        CardId::new(ROSE_FLASH),
        "the cost-2 forest card"
    );
    assert_eq!(
        me.hand[1].card,
        CardId::new(ROSE_FLASH),
        "cost 0 transforms too"
    );
    assert_eq!(me.hand[2].card, CardId::new(FOREST_HIGH), "cost 3 stays");
    assert_eq!(
        me.hand[3].card,
        CardId::new(NEUTRAL_TWO),
        "another class, so it stays"
    );
}

#[test]
fn fear_transforms_the_chosen_puppet_follower_in_place() {
    // (card:10272110)：手札の人形フォロワーを1枚選び、(card:90072130)に変身させる。
    // 手札の位置は変わらず、手札で加えた変更は引き継がない [rule:transform.in-hand-new]（`Effect::TransformInHand` と同じ規則）。
    let db = splits_and_transforms_db();
    let mut g = start(&db, &[FEAR, PUPPET, NEUTRAL_TWO, SPELL_ONE]);
    player_mut(&mut g, Seat::First).hand[1].state.life_mod = 1;
    player_mut(&mut g, Seat::First).hand[2].state.life_mod = 1;
    g.step(&db, Action::Play { hand: 0 }).expect("play fear");
    assert_eq!(picks(&g, &db), vec![Pick::Hand(0)], "only puppet followers");
    g.step(&db, Action::Choose(Pick::Hand(0)))
        .expect("choose the puppet");
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 3);
    assert_eq!(me.hand[0].card, CardId::new(DOLL_SLAUGHTER));
    assert_eq!(
        (me.hand[0].state.atk_mod, me.hand[0].state.life_mod),
        (0, 0),
        "in-hand changes are not carried over"
    );
    assert_eq!(me.hand[1].card, CardId::new(NEUTRAL_TWO));
    assert_eq!(me.hand[1].state.life_mod, 1, "the card not chosen stays");
}

#[test]
fn leo_transforms_one_random_spell_and_makes_it_free_until_the_turn_ends() {
    // (card:10334120)：手札にあるスペルからランダムに1枚を(card:90034310)に変身させ、ターン終了までそのコストを0にする。
    let db = splits_and_transforms_db();
    let mut g = start(&db, &[LEO, SPELL_ONE, SPELL_TWO]);
    g.step(&db, Action::Play { hand: 0 }).expect("play leo");
    let me = g.player(Seat::First);
    let proof = db.get(CardId::new(FALSE_PROOF));
    assert_eq!(
        me.hand
            .iter()
            .filter(|h| h.card == CardId::new(FALSE_PROOF))
            .count(),
        1,
        "only one spell transforms"
    );
    let proof_card = me
        .hand
        .iter()
        .find(|h| h.card == CardId::new(FALSE_PROOF))
        .expect("the transformed spell");
    assert_eq!(
        proof_card.cost(proof),
        0,
        "cost 0 until the end of the turn"
    );
    assert_eq!(
        me.hand
            .iter()
            .filter(|h| h.card == CardId::new(SPELL_ONE) || h.card == CardId::new(SPELL_TWO))
            .count(),
        1,
        "the spell that did not transform stays"
    );
    // ターンが終わるとコストは元（4）に戻る。
    end_turns(&mut g, &db, 1);
    let me = g.player(Seat::First);
    let proof_card = me
        .hand
        .iter()
        .find(|h| h.card == CardId::new(FALSE_PROOF))
        .expect("the transformed spell stays");
    assert_eq!(
        proof_card.cost(proof),
        4,
        "the until-end-of-turn change ends"
    );
}
