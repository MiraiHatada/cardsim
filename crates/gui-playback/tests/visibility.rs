//! 見えない情報。見せていない手札・選択は、描くもの・時刻・操作の可否のどれにも出ない。

use std::sync::Arc;

use cardsim_app::{Action, CardId, Cards, HandView, Match, MoveList, PhaseView, Seat, Visibility};
use cardsim_core::Pick;
use cardsim_gui_playback::{Director, PlayState};
use cardsim_testcards::PICK_HAND_SPELL;

mod common;

use common::{
    FIRST_ONLY, OPEN, Shot, full, match_of, ms, session_of, settle, shot, test_cards, test_deck,
};

/// 人どうしの対局。後攻のデッキは手札から対象を選ぶスペルと `other` を半分ずつにし、後攻がそのスペルを使えるまで進める。
fn before_the_hidden_choice(cards: &Arc<Cards>, other: CardId) -> (Match, usize) {
    for seed in 0..50 {
        let mut second = vec![PICK_HAND_SPELL; 20];
        second.extend(vec![other; 20]);
        let session = session_of(cards, [test_deck(0), second], ["human", "human"], seed);
        let mut m =
            Match::from_session(cards.clone(), session, cardsim_app::AgentKind::Greedy, seed);
        assert!(m.apply(Action::Mulligan { swap: 0 }));
        assert!(m.apply(Action::Mulligan { swap: 0 }));
        assert!(m.apply(Action::EndTurn));
        for _ in 0..6 {
            let board = m.cards().board(m.session(), OPEN);
            if board.phase != (PhaseView::Main { seat: Seat::Second }) {
                break;
            }
            let spell = board.seats[1].hand.iter().position(
                |card| matches!(card, HandView::FaceUp(card) if card.id == PICK_HAND_SPELL),
            );
            if let Some(spell) = spell
                && board.seats[1].hand.len() > 2
                && m.apply(Action::Play { hand: spell })
            {
                assert!(matches!(
                    m.cards().board(m.session(), OPEN).phase,
                    PhaseView::Choosing { .. }
                ));
                // スペルを使う前の盤面から指し直せるように分岐する。
                assert!(m.goto(m.session().len() - 2));
                assert!(m.resume(1));
                return (m, spell);
            }
            assert!(m.apply(Action::EndTurn));
            assert!(m.apply(Action::EndTurn));
        }
    }
    panic!("no board where the spell can be played");
}

/// 2つの対局で同じ時刻に同じ操作をしたときの表示を比較するための記録。
fn watch(
    cards: &Arc<Cards>,
    other: CardId,
    choice: usize,
) -> (Vec<Shot>, Vec<cardsim_app::BoardView>) {
    let (mut m, spell) = before_the_hidden_choice(cards, other);
    let mut director = Director::new(&m, FIRST_ONLY, full(), 7);
    let mut shots = vec![shot(&director, &m)];
    let record = |director: &mut Director, m: &mut Match, shots: &mut Vec<Shot>| {
        for _ in 0..400 {
            director.advance(m, ms(10));
            shots.push(shot(director, m));
        }
    };
    let before = shot(&director, &m);
    assert!(director.operate(&mut m, |m| m.apply(Action::Play { hand: spell })));
    // 非公開の選択中は表示が変わらず、再生時間も使わない。
    assert_eq!(shot(&director, &m), before);
    record(&mut director, &mut m, &mut shots);
    let mut open = vec![m.cards().board(m.session(), OPEN)];
    assert!(director.operate(&mut m, |m| { m.apply(Action::Choose(Pick::Hand(choice))) }));
    record(&mut director, &mut m, &mut shots);
    open.push(m.cards().board(m.session(), OPEN));
    // 指し終えた手を、もう一度流して見る。
    director.previous(&mut m);
    shots.push(shot(&director, &m));
    director.next(&mut m);
    shots.push(shot(&director, &m));
    record(&mut director, &mut m, &mut shots);
    (shots, open)
}

/// 見える結果が同じで相手の手札と選択だけが違う2つの対局は、描く盤面・構え・動き・起こす時が全部同じ。
#[test]
fn games_that_differ_only_in_hidden_cards_look_exactly_the_same() {
    let cards = test_cards();
    let followers: Vec<CardId> = {
        let mut deck = test_deck(0);
        deck.dedup();
        deck
    };
    let (a, open_a) = watch(&cards, followers[0], 0);
    let (b, open_b) = watch(&cards, followers[1], 1);
    assert_ne!(open_a, open_b, "the hidden hands differ");
    assert_eq!(a.len(), b.len());
    for (index, (a, b)) in a.iter().zip(&b).enumerate() {
        assert_eq!(a, b, "frame {index}");
    }
    assert!(a.iter().any(|shot| shot.state == PlayState::Progress));
}

/// 手札を隠した直後の画面に、隠す前の札・対象・能力・経過の番号が残らない。
#[test]
fn hiding_a_hand_leaves_nothing_of_the_old_view_in_the_frame() {
    let cards = test_cards();
    let mut m = common::finished_game(&cards, 3);
    let moves = MoveList::of(m.session(), OPEN).moves().len();
    assert!(moves >= 20, "the game has enough moves to hide in: {moves}");
    for index in 3..moves.min(20) {
        for wait in [0, 100, 500, 900] {
            let ends: Vec<usize> = MoveList::of(m.session(), OPEN)
                .moves()
                .iter()
                .map(|span| span.end)
                .collect();
            let mut director = common::director(&m, full());
            director.jump(&mut m, ends[index - 1]);
            director.play(&mut m);
            director.advance(&mut m, ms(wait));
            let hidden = Visibility {
                hand_face_up: [false, false],
            };
            director.set_visibility(&mut m, hidden);
            let frame = director.frame();
            assert!(frame.motions.is_empty(), "{index} {wait}");
            assert!(frame.stance.is_none());
            assert_eq!(frame.state, PlayState::Still);
            assert!(
                frame
                    .board
                    .seats
                    .iter()
                    .all(|seat| seat.hand.iter().all(|card| *card == HandView::Hidden)),
                "{index} {wait}"
            );
            assert!(!director.continuous());
            assert_eq!(
                *frame.board,
                m.cards().board(m.session(), hidden),
                "the board at the end of the move"
            );
        }
    }
}

/// 裏の手札から2枚消えるときは、別の位置にする。
#[test]
fn two_cards_leaving_a_hidden_hand_in_one_move_take_different_places() {
    use cardsim_app::MomentEvent;
    use cardsim_gui_playback::{Anchor, Playback};

    let start = common::face_down(common::base_board(), Seat::Second);
    let discard = MomentEvent::Discarded {
        seat: Seat::Second,
        card: None,
    };
    let mut move_ = common::replay(
        &start,
        vec![
            common::moment(discard, &start),
            common::moment(discard, &start),
        ],
    );
    move_.visibility = FIRST_ONLY;
    for temp in 0..30 {
        let slots: Vec<Anchor> = Playback::new(move_.clone(), full(), temp)
            .motions()
            .iter()
            .filter(|motion| {
                motion.kind == cardsim_gui_playback::MotionKind::Discard { card: None }
            })
            .map(|motion| motion.target)
            .collect();
        assert_eq!(slots.len(), 2, "{temp}");
        assert_ne!(slots[0], slots[1], "{temp}");
    }
}

/// 見えない席のマリガンは、どちらを返しても同じに見える。
#[test]
fn the_cards_a_hidden_seat_exchanges_do_not_show() {
    let cards = test_cards();
    let run = |swap| {
        let mut m = match_of(&cards, ["human", "human"], 5);
        assert!(m.apply(Action::Mulligan { swap: 0 }));
        let mut director = Director::new(&m, FIRST_ONLY, full(), 7);
        assert!(director.operate(&mut m, |m| m.apply(Action::Mulligan { swap })));
        let mut shots = vec![shot(&director, &m)];
        for _ in 0..300 {
            director.advance(&mut m, ms(10));
            shots.push(shot(&director, &m));
        }
        settle(&mut director, &mut m);
        shots
    };
    assert_eq!(run(0b0011), run(0b1100));
}
