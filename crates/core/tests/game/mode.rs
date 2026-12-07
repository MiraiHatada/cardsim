//! 【モード】 [rule:mode.text-order] ほか。

use crate::cards::primitives::*;
use cardsim_core::{Action, CardId, Cond, Pick, Seat};

#[test]
fn mode_choice_runs_only_the_picked_option() {
    let db = mode_spell(1.into());
    let mut g = setup(&db, 0);
    cast(&mut g, &db);
    assert_eq!(g.phase, cardsim_core::Phase::Choosing(Seat::First));
    assert_eq!(
        g.legal_actions(&db),
        (0..3)
            .map(|i| Action::Choose(Pick::Mode(i)))
            .collect::<Vec<_>>()
    );
    g.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    assert_eq!(g.player(Seat::Second).life, 18);
    assert_eq!(g.phase, cardsim_core::Phase::Main(Seat::First));
}

#[test]
fn mode_picks_run_in_text_order_and_cannot_repeat() {
    let db = mode_spell(2.into());
    let mut g = setup(&db, 0);
    cast(&mut g, &db);
    g.step(&db, Action::Choose(Pick::Mode(2))).unwrap();
    assert_eq!(
        g.legal_actions(&db),
        vec![Action::Choose(Pick::Mode(0)), Action::Choose(Pick::Mode(1))]
    );
    g.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    assert_eq!(g.player(Seat::Second).life, 15);
}

#[test]
fn mode_count_reaching_all_options_skips_the_choice() {
    // エンハンスしたときの「1つだけ選ばず、すべてを選ぶ」。
    let db = mode_spell(cardsim_core::Value::when(Cond::Enhanced(5), 3, 1));
    let mut db = db;
    db.get_mut(CardId::new(SPELL)).unwrap().enhance = vec![5];
    let mut g = setup(&db, 0);
    cast(&mut g, &db);
    assert_eq!(g.phase, cardsim_core::Phase::Main(Seat::First));
    assert_eq!(g.player(Seat::Second).life, 13);
}
mod at_trigger_sentence {
    use crate::cards::rulings::*;

    use cardsim_core::Seat;

    /// 【モード】は本文の中の「その能力が働く」の文の位置で働く [rule:mode.at-trigger-sentence]。
    /// このカードでは文が引く段の後にあるので、選択肢の値は引いた1枚を数える。
    #[test]
    fn the_mode_runs_where_its_sentence_is() {
        let db = faq_db();
        let mut g = setup(&db, &[LEAD_THEN_MODE]);
        play(&mut g, &db, 0);
        assert_eq!(g.player(Seat::Second).life, 19);
    }
}
