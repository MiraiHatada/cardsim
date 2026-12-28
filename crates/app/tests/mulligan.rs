//! マリガンの場面の値と、伏せた相手の決定が漏れないこと [fact:screen.mulligan]。
//!
//! 期待値は、手で決めたデッキ・戻し方・見える範囲から書く。

use std::collections::BTreeMap;
use std::sync::Arc;

use cardsim_app::{
    AgentKind, Cards, GameSetup, HandView, Labels, Match, MulliganChoice, MulliganSeat,
    MulliganState, MulliganView, Session, TimelineEntry, TimelineView, Visibility,
};
use cardsim_core::{Action, CardId, Seat};
use cardsim_eumenides::GreedyAgent;

mod common;

/// 各席の操作者を `agents` で指定して対局を始める。
fn session(cards: &Cards, agents: [&str; 2]) -> Session {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let setup = GameSetup::new(
        42,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [
            cardsim_app::deck_player(&sword, agents[0]),
            cardsim_app::deck_player(&dragon, agents[1]),
        ],
    );
    Session::start(cards, setup).expect("the decks are valid")
}

fn view(cards: &Cards, session: &Session, step: usize, visibility: Visibility) -> MulliganView {
    cards
        .mulligan(session, step, visibility)
        .expect("a board of the mulligan")
}

fn timeline(cards: &Cards, session: &Session, visibility: Visibility) -> TimelineView {
    cards.timeline(session, visibility, Seat::Second, Labels::JA)
}

fn seat(view: &MulliganView, seat: Seat) -> &MulliganSeat {
    &view.seats[seat.index()]
}

/// 表向きの手札のカードID。裏向きのカードがあればパニックする。
fn face_up_ids(cards: &[HandView]) -> Vec<CardId> {
    cards
        .iter()
        .map(|card| match card {
            HandView::FaceUp(card) => card.id,
            HandView::Hidden => panic!("a face-up card"),
        })
        .collect()
}

/// 履歴の位置 `step` で手札にあるカードのID。
fn hand_at(session: &Session, step: usize, seat: Seat) -> Vec<CardId> {
    session.steps()[step]
        .game
        .player(seat)
        .hand
        .iter()
        .map(cardsim_core::ReserveCard::card)
        .collect()
}

fn apply_mulligan(cards: &Cards, session: &mut Session, swap: u8) {
    assert!(
        session.apply(cards, Action::Mulligan { swap }),
        "a mulligan"
    );
}

fn step_rows(timeline: &TimelineView) -> usize {
    timeline
        .entries
        .iter()
        .filter(|entry| matches!(entry, TimelineEntry::Step { .. }))
        .count()
}

/// 後攻の人が決めるまで、先攻のCPUが何枚戻してもマリガンの表示と対戦ログは変わらない。
#[test]
fn a_hidden_first_mulligan_changes_nothing_before_the_second_player_decides() {
    let cards = common::test_cards();
    for swap in [0b0000, 0b0101, 0b1111] {
        let mut session = session(&cards, ["random", "human"]);
        let visibility = session.visibility(false);
        let before_view = view(&cards, &session, 0, visibility);
        let before = timeline(&cards, &session, visibility);

        // 前提：後攻の手札は表向き、先攻の4枚は裏向き。どちらも選択中と表示する。
        assert_eq!(
            seat(&before_view, Seat::First).cards,
            vec![HandView::Hidden; 4]
        );
        assert_eq!(
            face_up_ids(&seat(&before_view, Seat::Second).cards),
            hand_at(&session, 0, Seat::Second)
        );
        for found in &before_view.seats {
            assert_eq!(found.state, MulliganState::Choosing);
            assert_eq!(found.exchange, None);
        }

        apply_mulligan(&cards, &mut session, swap);
        let after_view = view(&cards, &session, 1, visibility);
        let after = timeline(&cards, &session, visibility);

        assert_eq!(after_view, before_view, "swap {swap:#06b}");
        assert_eq!(after.entries, before.entries, "swap {swap:#06b}");
        assert_eq!(
            (after.current, after.total, after.moves, after.current_move),
            (
                before.current,
                before.total,
                before.moves,
                before.current_move
            ),
            "swap {swap:#06b}"
        );
        assert_eq!(after.thought, before.thought);
        assert_eq!(after.next_step(), None);
        assert_eq!(after.previous_step(), None);
        assert!(!after.can_go_forward());
        // 表示される唯一の行は履歴の末尾を指し、後攻が操作できる。
        assert_eq!(after.session_step(0), Some(1));
        let interaction = cards.interaction(&session);
        assert!(interaction.operable(), "the second player can decide");
        assert_eq!(interaction.mulligan_seat(), Some(Seat::Second));
    }
}

/// 後攻が決めるまでは先攻のCPUが考えた候補も表示しない。
#[test]
fn the_candidates_of_a_hidden_first_mulligan_are_not_shown() {
    let cards = common::test_cards();
    let mut session = session(&cards, ["greedy", "human"]);
    let visibility = session.visibility(false);
    let mut greedy = GreedyAgent::new(5);
    session
        .step_agent(&cards, &mut greedy)
        .expect("the agent's mulligan");
    assert!(
        session.steps()[1].thought.is_some(),
        "the agent left its candidates"
    );
    assert_eq!(timeline(&cards, &session, visibility).thought, None);
}

/// 後攻が決めた後は先攻が戻した枚数だけを示し、実際の位置は隠す。
#[test]
fn after_the_second_decides_the_first_exchange_is_left_aligned_and_hidden() {
    let cards = common::test_cards();
    let mut session = session(&cards, ["random", "human"]);
    let visibility = session.visibility(false);
    apply_mulligan(&cards, &mut session, 0b1010);
    apply_mulligan(&cards, &mut session, 0);

    let found = view(&cards, &session, 2, visibility);
    let first = seat(&found, Seat::First);
    assert_eq!(first.state, MulliganState::Decided);
    assert_eq!(first.cards, vec![HandView::Hidden; 4]);
    let exchange = first.exchange.as_ref().expect("the first seat decided");
    assert_eq!(exchange.columns, [0, 1], "not the real columns 1 and 3");
    assert_eq!(exchange.returned, vec![HandView::Hidden; 2]);

    let log = timeline(&cards, &session, visibility);
    assert_eq!(step_rows(&log), 3, "the start and both mulligans");
    assert_eq!(log.moves, 2);
}

/// 非公開情報を表示すると、後攻が選んでいる途中でも、先攻の本当の列とカードが出る [fact:screen.mulligan-spectate]。
#[test]
fn showing_the_hidden_information_reveals_the_first_exchange_at_once() {
    let cards = common::test_cards();
    let mut session = session(&cards, ["random", "human"]);
    apply_mulligan(&cards, &mut session, 0b1010);

    let found = view(&cards, &session, 1, session.visibility(true));
    let first = seat(&found, Seat::First);
    assert_eq!(first.state, MulliganState::Decided);
    assert_eq!(face_up_ids(&first.cards), hand_at(&session, 1, Seat::First));
    let exchange = first.exchange.as_ref().expect("the first seat decided");
    assert_eq!(exchange.columns, [1, 3]);
    let dealt = hand_at(&session, 0, Seat::First);
    assert_eq!(face_up_ids(&exchange.returned), [dealt[1], dealt[3]]);
    let second = seat(&found, Seat::Second);
    assert_eq!(second.state, MulliganState::Choosing);
    assert_eq!(second.exchange, None);
}

/// 後攻が決めると先攻のターンが始まる。先攻がそこで引く1枚はマリガンの4枚に含めない。
#[test]
fn the_cards_of_the_first_seat_do_not_include_the_draw_of_the_first_turn() {
    let cards = common::test_cards();
    let mut session = session(&cards, ["random", "human"]);
    let visibility = session.visibility(true);
    apply_mulligan(&cards, &mut session, 0b0001);
    apply_mulligan(&cards, &mut session, 0);
    assert_eq!(hand_at(&session, 2, Seat::First).len(), 5, "the turn draw");

    let found = view(&cards, &session, 2, visibility);
    let first = seat(&found, Seat::First);
    assert_eq!(face_up_ids(&first.cards), hand_at(&session, 1, Seat::First));
    assert_eq!(first.cards.len(), 4);
}

/// 両者の手札がともに表向きかともに裏向きなら、実際の手番どおりに表示する。
#[test]
fn the_states_follow_the_turn_order_when_both_seats_are_alike() {
    let cards = common::test_cards();
    for (agents, show_hidden) in [(["human", "human"], false), (["random", "random"], false)] {
        let mut session = session(&cards, agents);
        let visibility = session.visibility(show_hidden);
        let mut states = vec![];
        let states_of = |found: MulliganView| found.seats.map(|seat| seat.state);
        states.push(states_of(view(&cards, &session, 0, visibility)));
        apply_mulligan(&cards, &mut session, 0);
        states.push(states_of(view(&cards, &session, 1, visibility)));
        apply_mulligan(&cards, &mut session, 0);
        states.push(states_of(view(&cards, &session, 2, visibility)));
        assert_eq!(
            states,
            [
                [MulliganState::Choosing, MulliganState::Waiting],
                [MulliganState::Decided, MulliganState::Choosing],
                [MulliganState::Decided, MulliganState::Decided],
            ],
            "{agents:?}"
        );
    }
}

/// 先攻の手札だけが見えるときは、後攻が決めるまで後攻を選択中と表示し、決めた後は戻した枚数だけを示す。
#[test]
fn a_hidden_second_seat_waits_until_the_first_decides() {
    let cards = common::test_cards();
    let mut session = session(&cards, ["human", "random"]);
    let visibility = session.visibility(false);
    let start = view(&cards, &session, 0, visibility);
    for found in &start.seats {
        assert_eq!(found.state, MulliganState::Choosing);
        assert_eq!(found.exchange, None);
    }

    apply_mulligan(&cards, &mut session, 0);
    let chosen = view(&cards, &session, 1, visibility);
    assert_eq!(seat(&chosen, Seat::Second).state, MulliganState::Choosing);
    let first = seat(&chosen, Seat::First);
    assert_eq!(first.state, MulliganState::Decided);
    let exchange = first.exchange.as_ref().expect("an exchange of no cards");
    assert!(exchange.columns.is_empty() && exchange.returned.is_empty());

    apply_mulligan(&cards, &mut session, 0b1100);
    let done = view(&cards, &session, 2, visibility);
    let second = seat(&done, Seat::Second);
    assert_eq!(second.state, MulliganState::Decided);
    assert_eq!(
        second.exchange.as_ref().map(|exchange| &exchange.columns),
        Some(&vec![0, 1])
    );
}

/// 値があるのは、マリガン中と後攻が決めた直後の位置だけ。
#[test]
fn there_is_no_mulligan_scene_away_from_the_mulligan() {
    let cards = common::test_cards();
    let visibility = Visibility::hidden();
    assert_eq!(cards.mulligan(&Session::default(), 0, visibility), None);
    let mut session = session(&cards, ["random", "random"]);
    assert_eq!(
        cards.mulligan(&session, 1, visibility),
        None,
        "out of range"
    );
    apply_mulligan(&cards, &mut session, 0);
    apply_mulligan(&cards, &mut session, 0);
    assert!(session.apply(&cards, Action::EndTurn));
    assert!(cards.mulligan(&session, 2, visibility).is_some());
    assert_eq!(cards.mulligan(&session, 3, visibility), None);
}

/// 戻す印は、同じ向きを指定し直しても変わらない。
#[test]
fn setting_a_mulligan_swap_twice_keeps_it() {
    let cards = common::test_cards();
    let mut session = session(&cards, ["human", "human"]);
    session.set_mulligan_swap(2, true);
    session.set_mulligan_swap(2, true);
    assert_eq!(session.mulligan_swaps(), [false, false, true, false]);
    session.set_mulligan_swap(2, false);
    session.set_mulligan_swap(4, true);
    assert_eq!(session.mulligan_swaps(), [false; 4]);
}

/// `agents` で各席の操作者を指定して対局を始める。
fn matched(cards: &Cards, agents: [&str; 2]) -> Match {
    let session = session(cards, agents);
    Match::from_session(Arc::new(cards.clone()), session, AgentKind::Random, 7)
}

/// CPUに1手選ばせて指す。
fn agent_move(game: &mut Match) {
    let job = game.start_agent().expect("the turn of the agent");
    assert!(
        game.receive_agent(job.think()) && game.commit_agent(),
        "the move of the agent applies"
    );
}

/// 表示中の盤面で、`seat` が選んでいる内容。
fn choice(game: &Match, seat: Seat, show_hidden: bool) -> Option<MulliganChoice> {
    let visibility = game.session().visibility(show_hidden);
    let view = game.mulligan(visibility).expect("a board of the mulligan");
    view.seats[seat.index()].choice
}

/// 履歴の `step` に記録された行動。
fn decided(game: &Match, step: usize) -> Option<Action> {
    game.session().steps()[step].action
}

/// 後攻の人が先に決めると、戻す印は残り、先攻のCPUが決めた直後に後攻の手を1回だけ指す。
#[test]
fn a_decision_made_before_the_first_agent_is_applied_once_after_it() {
    let cards = common::test_cards();
    let mut game = matched(&cards, ["random", "human"]);
    game.set_mulligan_swap(1, true);
    game.set_mulligan_swap(3, true);

    assert!(
        game.decide_mulligan(Seat::Second),
        "the second seat decides early"
    );
    assert_eq!(game.session().len(), 1, "nothing is applied yet");
    assert_eq!(
        choice(&game, Seat::Second, false),
        Some(MulliganChoice {
            swaps: [false, true, false, true],
            queued: true,
        })
    );
    // CPUの決定を待つ間は、戻す印も決定も変えられない。
    game.set_mulligan_swap(0, true);
    assert_eq!(game.session().mulligan_swaps(), [false, true, false, true]);
    assert!(!game.decide_mulligan(Seat::Second));

    agent_move(&mut game);
    assert_eq!(game.session().len(), 3);
    assert_eq!(decided(&game, 2), Some(Action::Mulligan { swap: 0b1010 }));
    assert_eq!(game.session().mulligan_swaps(), [false; 4]);
}

/// 先攻のCPUが決めても、後攻が先に付けた印は残り、選んでいる内容は変わらない。
#[test]
fn marks_made_before_the_first_agent_stay_after_it() {
    let cards = common::test_cards();
    let mut game = matched(&cards, ["random", "human"]);
    game.set_mulligan_swap(2, true);
    let before = choice(&game, Seat::Second, false);
    assert!(
        before.is_some(),
        "the second seat can choose before the agent"
    );

    agent_move(&mut game);
    assert_eq!(game.session().mulligan_swaps(), [false, false, true, false]);
    assert_eq!(choice(&game, Seat::Second, false), before);
}

/// 人が自分の番に決めた手はすぐに指す。
#[test]
fn a_decision_on_the_own_turn_is_applied_at_once() {
    let cards = common::test_cards();
    let mut game = matched(&cards, ["human", "human"]);
    assert_eq!(
        choice(&game, Seat::Second, false),
        None,
        "the second seat waits"
    );
    assert!(!game.decide_mulligan(Seat::Second));
    game.set_mulligan_swap(0, true);
    assert!(game.decide_mulligan(Seat::First));
    assert_eq!(decided(&game, 1), Some(Action::Mulligan { swap: 0b0001 }));
    assert_eq!(game.session().mulligan_swaps(), [false; 4]);
    assert!(choice(&game, Seat::Second, false).is_some());
}

/// 人はCPUの手を決められず、過去の盤面では自分の手も選べない。
#[test]
fn an_agent_seat_and_a_past_board_offer_no_choice() {
    let cards = common::test_cards();
    let mut game = matched(&cards, ["random", "human"]);
    assert!(!game.decide_mulligan(Seat::First));
    assert_eq!(choice(&game, Seat::First, true), None);
    // 公開して見るときは、先攻が決めるまで後攻は待つ。
    assert_eq!(choice(&game, Seat::Second, true), None);

    agent_move(&mut game);
    assert!(choice(&game, Seat::Second, true).is_some());
    assert!(game.goto(0));
    assert_eq!(choice(&game, Seat::Second, true), None);
    assert!(!game.decide_mulligan(Seat::Second));
}

/// 後攻が人なら、先攻のCPUがマリガンを決めただけでは未保存の変更に数えない。
/// CPU同士の対局では決定を隠す必要がないので、未保存の変更に数える。
#[test]
fn a_mulligan_of_the_first_agent_alone_is_not_an_unsaved_change() {
    let cards = common::test_cards();
    let mut watched = matched(&cards, ["random", "random"]);
    agent_move(&mut watched);
    assert!(watched.has_unsaved_changes());
    let mut game = matched(&cards, ["random", "human"]);
    agent_move(&mut game);
    assert!(!game.has_unsaved_changes());
    assert!(game.decide_mulligan(Seat::Second));
    assert!(game.has_unsaved_changes());
}

/// デッキから手札の4枚を除き、カードごとの残り枚数をコスト順に表示する。手札を伏せた側のデッキは表示しない。
#[test]
fn the_deck_of_a_visible_seat_shows_what_is_left_after_the_hand() {
    let cards = common::test_cards();
    let session = session(&cards, ["random", "human"]);
    let visibility = session.visibility(false);
    assert_eq!(
        cards.remaining_deck(&session, Seat::First, visibility),
        None,
        "the hidden deck is not shown"
    );
    let rows = cards
        .remaining_deck(&session, Seat::Second, visibility)
        .expect("the own deck");

    // 配り終えた山札を数える。全部を引いたカードも0枚で並ぶ。
    let mut expected: BTreeMap<CardId, usize> = common::test_dragon()
        .deck_list()
        .expand()
        .into_iter()
        .map(|id| (id, 0))
        .collect();
    for card in session.game().player(Seat::Second).deck.cards() {
        *expected.get_mut(&card.card()).expect("a card of the deck") += 1;
    }
    let found: BTreeMap<CardId, usize> = rows.iter().map(|row| (row.id, row.remaining)).collect();
    assert_eq!(found, expected);
    assert_eq!(rows.iter().map(|row| row.remaining).sum::<usize>(), 36);
    assert!(rows.windows(2).all(|pair| pair[0].cost <= pair[1].cost));
    assert!(rows.iter().all(|row| !row.name.is_empty()));
    assert!(
        cards
            .remaining_deck(&session, Seat::First, session.visibility(true))
            .is_some()
    );
}
