//! 手の区切り。複数回選ぶ手も1手で見直せる。

use std::sync::Arc;

use cardsim_app::{Action, AgentKind, CardId, Cards, HandView, Match, PhaseView, Seat};
use cardsim_core::effect::{ChoiceFilter, Target};
use cardsim_core::{Ability, CardDef, CardKind, Class, Effect, Pick, Trigger};
use cardsim_gui_playback::{Director, PlayState};
use cardsim_testcards::PICK_HAND_SPELL;

mod common;

use common::{OPEN, full, session_of, settle, test_cards, test_deck};

/// 手札を2枚選ぶテスト用のスペル。
const TWO_PICK_SPELL: CardId = CardId::new(499);

fn cards_with_two_picks() -> Arc<Cards> {
    let mut db = cardsim_testcards::db();
    db.insert(CardDef {
        id: TWO_PICK_SPELL,
        name: "test two picks".to_string(),
        class: Class::Neutral,
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![
            Ability::new(Trigger::Spell, Effect::ModifyCost(Target::Chosen(0), -1))
                .choose(ChoiceFilter::AllyHandCard, 2),
        ],
        ..Default::default()
    });
    let catalog = cardsim_testcards::catalog_of(&db);
    let table = cardsim_testcards::table_of(&db);
    Arc::new(Cards::from_parts(db, catalog, table))
}

/// 先攻がスペル `picker` の対象を手札から選んでいる対局、まとめ役、プレイ前の盤面の添字。
fn choosing(cards: &Arc<Cards>, picker: CardId) -> (Match, Director, usize) {
    for seed in 0..50 {
        let mut first = vec![picker; 20];
        first.extend(test_deck(0).into_iter().take(20));
        let session = session_of(cards, [first, test_deck(1)], ["human", "human"], seed);
        let mut m = Match::from_session(cards.clone(), session, AgentKind::Greedy, seed);
        assert!(m.apply(Action::Mulligan { swap: 0 }));
        assert!(m.apply(Action::Mulligan { swap: 0 }));
        for _ in 0..6 {
            let board = m.cards().board(m.session(), OPEN);
            if board.phase != (PhaseView::Main { seat: Seat::First }) {
                break;
            }
            let spell = board.seats[0]
                .hand
                .iter()
                .position(|card| matches!(card, HandView::FaceUp(card) if card.id == picker));
            let mut director = common::director(&m, full());
            let before = m.session().len() - 1;
            if let Some(spell) = spell
                && board.seats[0].hand.len() > 2
                && director.operate(&mut m, |m| m.apply(Action::Play { hand: spell }))
            {
                return (m, director, before);
            }
            assert!(m.apply(Action::EndTurn));
            assert!(m.apply(Action::EndTurn));
        }
    }
    panic!("no board where the spell can be played");
}

fn shows(director: &Director, m: &Match, step: usize) -> bool {
    Some(director.frame().board.clone()) == m.cards().board_at(m.session(), step, OPEN)
}

/// 選んでいる途中も ‹ で宣言の前に戻れて、› で入力待ちの盤面に戻る。
#[test]
fn a_player_can_look_back_while_choosing() {
    let cards = test_cards();
    let (mut m, mut director, before) = choosing(&cards, PICK_HAND_SPELL);
    assert!(
        shows(&director, &m, before + 1),
        "the choice is shown as it is"
    );
    director.previous(&mut m);
    assert!(shows(&director, &m, before));
    assert!(director.can_forward(&m));
    director.next(&mut m);
    assert!(shows(&director, &m, before + 1));
    assert!(director.operable(&m), "the choice goes on");
    assert!(!director.can_forward(&m));
}

/// 選択を取り消すとプレイ前の盤面で再生が止まる。‹ と › で見直せて、すぐ次の手も指せる。
#[test]
fn a_cancelled_choice_shows_the_board_before_the_play() {
    let cards = test_cards();
    let (mut m, mut director, before) = choosing(&cards, PICK_HAND_SPELL);
    assert!(director.operate(&mut m, Match::cancel_choice));
    assert_eq!(m.session().current(), before);
    assert!(shows(&director, &m, before));
    assert_eq!(director.frame().state, PlayState::Still);
    director.previous(&mut m);
    assert!(m.session().current() < before);
    // 1回目で前の手を流し、2回目で切り上げる。
    director.next(&mut m);
    director.next(&mut m);
    assert!(shows(&director, &m, before));
    assert!(!director.can_forward(&m));
    assert!(director.operable(&m));
    assert!(director.operate(&mut m, |m| m.apply(Action::EndTurn)));
}

/// 複数の行動からなる手は、‹ 1回で手の前に戻り、› 1回で通して見直せる。
#[test]
fn a_move_of_several_actions_is_watched_again_with_one_back_and_one_forward() {
    let cards = test_cards();
    let (mut m, mut director, before) = choosing(&cards, PICK_HAND_SPELL);
    assert!(director.operate(&mut m, |m| m.apply(Action::Choose(Pick::Hand(0)))));
    settle(&mut director, &mut m);
    let after = m.session().current();
    assert_eq!(after, before + 2);
    director.previous(&mut m);
    assert!(shows(&director, &m, before));
    assert!(director.can_forward(&m));
    director.next(&mut m);
    assert_eq!(m.session().current(), after);
    assert_eq!(director.frame().state, PlayState::Progress);
    settle(&mut director, &mut m);
    assert!(shows(&director, &m, after));
    assert!(!director.can_forward(&m));
}

/// 手札を2枚選ぶ手。1枚目を選んだ後も ‹ と › でプレイ前と入力待ちの盤面を往復できる。
/// 2枚目を選んで確定した後は、‹ で戻って › を押すと手全体を1回だけ再生する。
#[test]
fn a_move_with_two_choices_is_watched_again_as_one_move() {
    let cards = cards_with_two_picks();
    let (mut m, mut director, before) = choosing(&cards, TWO_PICK_SPELL);
    // 選べる最初の手札を選ぶ。
    let choose = |m: &mut Match| (0..10).any(|slot| m.apply(Action::Choose(Pick::Hand(slot))));
    assert!(director.operate(&mut m, choose));
    assert!(
        matches!(
            m.cards().board(m.session(), OPEN).phase,
            PhaseView::Choosing { .. }
        ),
        "one more card to pick"
    );
    let waiting = m.session().current();
    assert_eq!(waiting, before + 2);
    director.previous(&mut m);
    assert!(shows(&director, &m, before), "back to the declaration");
    director.next(&mut m);
    assert!(shows(&director, &m, waiting), "and to the pending choice");
    assert!(director.operable(&m), "the choice goes on");

    assert!(director.operate(&mut m, choose));
    settle(&mut director, &mut m);
    let after = m.session().current();
    assert_eq!(after, before + 3);
    director.previous(&mut m);
    assert!(shows(&director, &m, before), "one back covers every choice");
    director.next(&mut m);
    assert_eq!(m.session().current(), after);
    assert!(
        shows(&director, &m, before),
        "the move is played from its start"
    );
    assert_eq!(director.frame().state, PlayState::Progress);
    settle(&mut director, &mut m);
    assert!(shows(&director, &m, after));
    assert!(!director.can_forward(&m), "it does not play again");
}
