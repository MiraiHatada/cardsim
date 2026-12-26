//! 行動ログの見出しと表示位置の手の探索候補。

use cardsim_app::{
    Cards, DeckFile, GameSetup, MomentEvent, PhaseView, PlayerRecord, Session,
    ThoughtCandidateView, TimelineEntry, TimelineView, Visibility,
};
use cardsim_core::{Action, CardDb, Game, Phase, Rng, Seat};
use cardsim_eumenides::{Agent, GreedyAgent, MctsAgent, MctsConfig, Thought, ThoughtCandidate};

mod common;

fn player(deck: &DeckFile) -> PlayerRecord {
    cardsim_app::deck_player(deck, "human")
}

fn started(cards: &Cards, seed: u64) -> Session {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let setup = GameSetup::new(
        seed,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [player(&sword), player(&dragon)],
    );
    Session::start(cards, setup).expect("the decks are valid")
}

#[test]
fn the_log_groups_steps_like_the_viewer() {
    let cards = common::test_cards();
    let mut session = started(&cards, 42);

    // マリガンを2回して最初のターンを終える。ログの見出しはマリガン・ターン1（先攻）の順。
    assert!(session.apply(&cards, Action::Mulligan { swap: 0 }));
    assert!(session.apply(&cards, Action::Mulligan { swap: 0 }));
    assert!(matches!(session.game().phase, Phase::Main(Seat::First)));
    assert!(session.apply(&cards, Action::EndTurn));

    session.goto(2);
    let timeline = TimelineView::build(
        &session,
        cards.db(),
        cards.catalog(),
        Visibility::for_seats([true; 2], false),
        Seat::First,
        cardsim_app::Labels::JA,
    );
    assert_eq!(timeline.current, 2);
    assert_eq!(timeline.total, 4);
    assert_eq!(timeline.thought, None, "no agent chose these steps");

    let groups: Vec<&TimelineEntry> = timeline
        .entries
        .iter()
        .filter(|entry| matches!(entry, TimelineEntry::Mulligan | TimelineEntry::Turn { .. }))
        .collect();
    // ターン開始の経過で見出しができるので、ターンを終えた手の中に後攻の1ターン目の見出しも出る。
    assert_eq!(*groups[0], TimelineEntry::Mulligan);
    let turns: Vec<(u32, Seat)> = groups[1..]
        .iter()
        .map(|entry| match entry {
            TimelineEntry::Turn { turn, seat, at } => {
                assert!(at.is_some(), "the heading comes from a turn start moment");
                (*turn, *seat)
            }
            _ => panic!("a turn heading: {entry:?}"),
        })
        .collect();
    assert_eq!(turns, [(1, Seat::First), (1, Seat::Second)]);
    // どの手も見出しの下に順にあり、起きたことを説明している。
    let steps: Vec<(usize, &str)> = timeline
        .entries
        .iter()
        .filter_map(|entry| match entry {
            TimelineEntry::Step {
                index, description, ..
            } => Some((*index, description.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        steps.iter().map(|(index, _)| *index).collect::<Vec<_>>(),
        vec![0, 1, 2, 3]
    );
    assert_eq!(steps[0].1, "対戦開始");
    assert_eq!(steps[1].1, "[先攻] マリガン: 0枚交換");
    assert_eq!(steps[3].1, "[先攻] ターン終了");
}

#[test]
fn thoughts_come_largest_first() {
    let cards = common::test_cards();
    let mut session = started(&cards, 42);

    // `GreedyAgent` は値を残す（回数は残さない）。
    let action = {
        let mut greedy = GreedyAgent::new(3);
        session
            .step_agent(&cards, &mut greedy)
            .expect("the greedy agent acts")
    };
    let _ = action;
    session.goto(1);
    let timeline = TimelineView::build(
        &session,
        cards.db(),
        cards.catalog(),
        Visibility::for_seats([true; 2], false),
        Seat::First,
        cardsim_app::Labels::JA,
    );
    let thought = timeline.thought.expect("the greedy agent left a thought");
    assert_eq!(thought.agent, "greedy");
    assert!(!thought.candidates.is_empty());
    assert!(
        thought
            .candidates
            .iter()
            .all(|candidate| candidate.visits.is_none() && candidate.description.starts_with('['))
    );
    let values: Vec<f32> = thought
        .candidates
        .iter()
        .filter_map(|candidate| candidate.value)
        .collect();
    let mut sorted = values.clone();
    sorted.sort_by(|a, b| b.partial_cmp(a).unwrap());
    assert_eq!(values, sorted, "candidates come by value, largest first");

    // 記録に探索結果は書かない。開き直した記録の候補は出ない。
    let record = session.to_record(&cards).expect("the session records");
    let mut reopened = Session::default();
    reopened
        .open(&cards, &record, "test.kamo")
        .expect("the record replays");
    reopened.goto(1);
    let timeline = TimelineView::build(
        &reopened,
        cards.db(),
        cards.catalog(),
        Visibility::for_seats([true; 2], false),
        Seat::First,
        cardsim_app::Labels::JA,
    );
    assert!(
        timeline.thought.is_none(),
        "a reopened record has no candidates"
    );

    // 回数を持つ `Agent`（MCTS）なら、回数と値の順に並ぶ。マリガンは人間が済ませる。
    let mut mcts_session = started(&cards, 43);
    assert!(mcts_session.apply(&cards, Action::Mulligan { swap: 0 }));
    assert!(mcts_session.apply(&cards, Action::Mulligan { swap: 0 }));
    let mut mcts = MctsAgent::new(
        5,
        MctsConfig {
            iterations: 8,
            candidates: 4,
            horizon_turns: 0,
            ..MctsConfig::default()
        },
    );
    mcts_session
        .step_agent(&cards, &mut mcts)
        .expect("the mcts agent acts");
    let step = mcts_session.len() - 1;
    mcts_session.goto(step);
    let timeline = TimelineView::build(
        &mcts_session,
        cards.db(),
        cards.catalog(),
        Visibility::for_seats([true; 2], false),
        Seat::First,
        cardsim_app::Labels::JA,
    );
    let thought = timeline.thought.expect("the mcts agent left a thought");
    assert_eq!(thought.agent, "mcts");
    let order: Vec<(Option<u32>, Option<f32>)> = thought
        .candidates
        .iter()
        .map(|candidate: &ThoughtCandidateView| (candidate.visits, candidate.value))
        .collect();
    let visits: Vec<u32> = order.iter().filter_map(|(visits, _)| *visits).collect();
    let mut sorted = visits.clone();
    sorted.sort_by(|a, b| b.cmp(a));
    assert_eq!(visits.len(), order.len(), "every candidate has visits");
    assert_eq!(visits, sorted, "visits decide the order");
    assert!(
        thought
            .candidates
            .iter()
            .all(|candidate| !candidate.description.is_empty())
    );
}

#[test]
fn the_turn_start_of_the_next_seat_follows_its_heading() {
    let cards = common::test_cards();
    let mut session = started(&cards, 42);
    assert!(session.apply(&cards, Action::Mulligan { swap: 0 }));
    assert!(session.apply(&cards, Action::Mulligan { swap: 0 }));
    assert!(session.apply(&cards, Action::EndTurn));
    let timeline = TimelineView::build(
        &session,
        cards.db(),
        cards.catalog(),
        Visibility::for_seats([true; 2], false),
        Seat::First,
        cardsim_app::Labels::JA,
    );
    let rows: Vec<String> = timeline
        .entries
        .iter()
        .map(|entry| cardsim_app::Labels::JA.log_row(entry))
        .collect();
    let at = rows
        .iter()
        .position(|row| row == "3: [先攻] ターン終了")
        .expect("the action row");
    // 後攻のターン開始の処理は見出しの下に並び、ターンの終わりと始まりの行は出さない。
    // 後攻のターンに後攻が引いたので、「相手が」は付けない。
    assert_eq!(rows[at + 1], "── ターン 1（後攻） ──", "{rows:?}");
    assert!(
        rows[at + 2].starts_with("  引いた：") && rows.len() == at + 3,
        "only the draw of the second seat follows: {rows:?}"
    );
    // 見出しは、ターン開始の経過の位置を指す。
    let Some(TimelineEntry::Turn {
        at: Some(found), ..
    }) = timeline
        .entries
        .iter()
        .rev()
        .find(|entry| matches!(entry, TimelineEntry::Turn { .. }))
    else {
        panic!("the last heading has a position");
    };
    assert_eq!(found.step, 3);
    let raw = timeline
        .moment_step(found.step)
        .expect("the heading names a step");
    let moments = cards.moments(&session, raw, Visibility::for_seats([true; 2], false));
    assert_eq!(
        moments[found.index].event,
        MomentEvent::TurnStarted { seat: Seat::Second }
    );
}

/// 手の途中の盤面を画面に出せる。ログの行と段と見出しは、`Cards::moments` が返す並びの位置を指す。
#[test]
fn every_moment_of_a_real_game_builds_a_view() {
    let cards = common::test_cards();
    let mut session = started(&cards, 42);
    let mut greedy = GreedyAgent::new(3);
    while session.step_agent(&cards, &mut greedy).is_some() {}
    assert!(session.is_over(), "the game reaches its end");
    let all = Visibility::for_seats([true; 2], false);
    let timeline = TimelineView::build(
        &session,
        cards.db(),
        cards.catalog(),
        all,
        Seat::First,
        cardsim_app::Labels::JA,
    );
    let mut built = Vec::new();
    for step in 0..session.steps().len() {
        built.push(cards.moments(&session, step, all));
        // 手札を隠す見え方でも作れる。
        let _ = cards.moments(&session, step, Visibility::hidden());
    }
    let event = |step: usize, index: usize| {
        let raw = timeline.moment_step(step).expect("the step exists");
        built[raw][index].event
    };
    let mut rows = 0;
    for entry in &timeline.entries {
        match entry {
            TimelineEntry::Moment {
                step,
                index,
                event: found,
                ..
            } => {
                assert_eq!(event(*step, *index), *found);
                rows += 1;
            }
            TimelineEntry::Effect { at, section, .. } => assert!(matches!(
                event(at.step, at.index),
                MomentEvent::AbilityFired { card, .. }
                | MomentEvent::DirectAbilityStarted { card, .. }
                    if card == section.card
            )),
            TimelineEntry::Turn {
                seat, at: Some(at), ..
            } => assert_eq!(
                event(at.step, at.index),
                MomentEvent::TurnStarted { seat: *seat }
            ),
            _ => {}
        }
    }
    assert!(rows > 0, "the game has rows");
}

#[test]
fn the_phase_view_names_the_acting_seat() {
    let cards = common::test_cards();
    let mut session = started(&cards, 42);
    let board = cards.board(&session, cardsim_app::Visibility::hidden());
    assert!(
        board.seats[Seat::First.index()].active,
        "the first seat is active"
    );
    assert!(
        !board.seats[Seat::Second.index()].active,
        "the second seat waits"
    );
    assert!(matches!(
        board.phase,
        PhaseView::Mulligan { seat: Seat::First }
    ));
    assert_eq!(board.phase.acting(), Some(Seat::First));

    assert!(session.apply(&cards, Action::Mulligan { swap: 0 }));
    assert!(matches!(
        session.game().phase,
        Phase::Mulligan(Seat::Second)
    ));
    let board = cards.board(&session, cardsim_app::Visibility::hidden());
    assert_eq!(board.phase.acting(), Some(Seat::Second));
}

/// 後攻の有効化と解除は相手のログに出さず、表示上の手も増やさない [rule:extra-pp.arm-hidden]。
#[test]
fn the_opponent_extra_pp_arm_and_disarm_leave_no_trace() {
    let cards = common::test_cards();
    let Some(mut session) = find_session(&cards, |game| common::can_arm_then_spend(game, &cards))
    else {
        panic!("no position where the second player can arm and spend the extra PP");
    };
    let opponent = Visibility::for_seats([true, false], false);
    let owner = Visibility::for_seats([false, true], false);
    let labels = cardsim_app::Labels::JA;
    let before = TimelineView::build(
        &session,
        cards.db(),
        cards.catalog(),
        opponent,
        Seat::First,
        labels,
    );
    let (before_total, before_current) = (before.total, before.current);

    assert!(session.apply(&cards, Action::ArmExtraPp));
    let timeline = TimelineView::build(
        &session,
        cards.db(),
        cards.catalog(),
        opponent,
        Seat::First,
        labels,
    );
    assert_eq!(
        timeline.total, before_total,
        "the hidden arm is not a visible step"
    );
    assert_eq!(
        timeline.current, before_current,
        "the hidden arm does not move the position"
    );
    assert_eq!(
        step_indices(&timeline),
        (0..timeline.total).collect::<Vec<_>>(),
        "the visible step numbers have no gap"
    );
    assert!(
        !timeline
            .entries
            .iter()
            .any(|entry| matches!(entry, TimelineEntry::ExtraPpArmed { .. })),
        "the opponent does not see the arm yet"
    );
    let owner_timeline = TimelineView::build(
        &session,
        cards.db(),
        cards.catalog(),
        owner,
        Seat::First,
        labels,
    );
    assert!(step_position(&owner_timeline, "[後攻] エクストラPPを有効化").is_some());

    // 解除しただけなら、持ち主には解除の手が見え、相手には何も残らない。
    assert!(session.disarm_extra_pp());
    let timeline = TimelineView::build(
        &session,
        cards.db(),
        cards.catalog(),
        opponent,
        Seat::First,
        labels,
    );
    assert_eq!(timeline.total, before_total);
    assert_eq!(timeline.current, before_current);
    assert_eq!(
        step_indices(&timeline),
        (0..timeline.total).collect::<Vec<_>>()
    );
    assert!(
        !timeline
            .entries
            .iter()
            .any(|entry| matches!(entry, TimelineEntry::ExtraPpArmed { .. }))
    );
    assert!(!timeline.entries.iter().any(
        |entry| matches!(entry, TimelineEntry::Step { description, .. }
                if description.contains("エクストラPP"))
    ));
    let owner_timeline = TimelineView::build(
        &session,
        cards.db(),
        cards.catalog(),
        owner,
        Seat::First,
        labels,
    );
    assert!(step_position(&owner_timeline, "[後攻] エクストラPPを有効化").is_some());
    assert!(step_position(&owner_timeline, "エクストラPPの有効化を解除").is_some());

    // 有効化し直して消費すると、その有効化だけが相手にも見える。
    assert!(session.apply(&cards, Action::ArmExtraPp));
    let spend = spending_play(session.game(), &cards);
    assert!(session.apply(&cards, spend));
    let timeline = TimelineView::build(
        &session,
        cards.db(),
        cards.catalog(),
        opponent,
        Seat::First,
        labels,
    );
    assert_eq!(
        step_indices(&timeline),
        (0..timeline.total).collect::<Vec<_>>()
    );
    assert_eq!(timeline.current, timeline.total - 1);
    let arm = arm_position(&timeline).expect("the spent arm is shown");
    let spend_position = last_step_position(&timeline);
    assert_eq!(
        arm + 1,
        spend_position,
        "the arm is immediately before the spending step"
    );
}

/// 隠した有効化と解除は、相手の見る手の番号に欠けを残さない。
#[test]
fn a_hidden_arm_and_disarm_leave_no_gap_in_the_move_numbers() {
    let cards = common::test_cards();
    let Some(mut session) = find_session(&cards, |game| common::can_arm_then_spend(game, &cards))
    else {
        panic!("no position where the second player can arm and spend the extra PP");
    };
    let opponent = Visibility::for_seats([true, false], false);
    let labels = cardsim_app::Labels::JA;
    let before = TimelineView::build(
        &session,
        cards.db(),
        cards.catalog(),
        opponent,
        Seat::First,
        labels,
    );

    // 後攻が有効化して解除し、見える手を1つ進める。
    assert!(session.apply(&cards, Action::ArmExtraPp));
    assert!(session.disarm_extra_pp());
    let visible = session
        .game()
        .legal_actions(cards.db())
        .into_iter()
        .find(|action| matches!(action, Action::EndTurn))
        .expect("a visible action");
    assert!(session.apply(&cards, visible));
    let timeline = TimelineView::build(
        &session,
        cards.db(),
        cards.catalog(),
        opponent,
        Seat::First,
        labels,
    );

    assert_eq!(
        timeline.moves,
        before.moves + 1,
        "only the visible action is a move"
    );
    let numbers: Vec<Option<usize>> = timeline
        .entries
        .iter()
        .filter_map(|entry| match entry {
            TimelineEntry::Step { number, .. } => Some(*number),
            _ => None,
        })
        .collect();
    assert!(
        numbers.iter().all(Option::is_some),
        "the hidden arm and disarm have no row: {numbers:?}"
    );
    let numbers: Vec<usize> = numbers.into_iter().flatten().collect();
    assert_eq!(numbers.first(), Some(&0), "the start is move 0");
    assert_eq!(
        numbers.last(),
        Some(&timeline.moves),
        "the last row is the last move"
    );
    assert!(
        numbers
            .windows(2)
            .all(|pair| pair[0] == pair[1] || pair[0] + 1 == pair[1]),
        "the move numbers have no gap: {numbers:?}"
    );
}

/// 末尾に隠した有効化があっても、見える行・再生位置・ボタンの有効状態は変わらない。
#[test]
fn a_hidden_tail_arm_changes_no_visible_row_or_button() {
    let cards = common::test_cards();
    let (without, with) = find_tail_arm(&cards)
        .expect("no position where the second player can arm at the start of a turn");
    // 先攻のターン終了に続く有効化は後攻の手。先に見出しを作ると後攻の見出しだけが残る。
    assert_eq!(
        without.steps().last().and_then(|step| step.action),
        Some(Action::EndTurn),
        "the arm starts the second player's turn"
    );
    let visibility = Visibility::for_seats([true, false], false);
    let labels = cardsim_app::Labels::JA;
    let before = TimelineView::build(
        &without,
        cards.db(),
        cards.catalog(),
        visibility,
        Seat::First,
        labels,
    );
    let after = TimelineView::build(
        &with,
        cards.db(),
        cards.catalog(),
        visibility,
        Seat::First,
        labels,
    );
    assert_eq!(after.total, before.total, "the hidden arm adds no row");
    assert_eq!(
        after.current, before.current,
        "the hidden arm moves no position"
    );
    assert_eq!(after.moves, before.moves);
    assert_eq!(after.can_go_forward(), before.can_go_forward());
    assert!(!after.can_go_forward(), "the last visible row is the end");
    assert_eq!(
        after.entries, before.entries,
        "a group of hidden steps leaves no heading"
    );
    assert!(
        !matches!(
            after.entries.last(),
            Some(TimelineEntry::Turn { .. } | TimelineEntry::Mulligan)
        ),
        "the log does not end with a heading"
    );
}

/// 見える最後の行は隠した有効化を含む履歴の末尾を指す。
#[test]
fn the_last_visible_row_points_at_the_hidden_tail() {
    let cards = common::test_cards();
    let (_, with) = find_tail_arm(&cards)
        .expect("no position where the second player can arm at the start of a turn");
    let timeline = TimelineView::build(
        &with,
        cards.db(),
        cards.catalog(),
        Visibility::for_seats([true, false], false),
        Seat::First,
        cardsim_app::Labels::JA,
    );
    assert_eq!(
        timeline.session_step(timeline.total - 1),
        Some(with.len() - 1),
        "the last row points at the end of the history"
    );
    assert_eq!(
        timeline.moment_step(timeline.total - 1),
        Some(with.len() - 2),
        "its moments come from the visible step, not from the hidden arm"
    );
    assert_eq!(timeline.current, timeline.total - 1);
}

/// 隠した手が続いても、見える最後の手の思考を表示する。
#[test]
fn a_hidden_tail_keeps_the_thought_of_the_last_visible_step() {
    let cards = common::test_cards();
    let (without, _) = find_tail_arm(&cards)
        .expect("no position where the second player can arm at the start of a turn");
    // 先攻のターン終了を思考を記録する `Agent` で打ち直す。直後に後攻がエクストラPPを有効化する。
    let last = without.len() - 1;
    let action = without.steps()[last]
        .action
        .expect("the last visible step is an action");
    let setup = without.setup().expect("the session has a setup").clone();
    let mut session = Session::start(&cards, setup).expect("the decks are valid");
    for step in &without.steps()[1..last] {
        match step.action {
            Some(action) => assert!(session.apply(&cards, action)),
            None => assert!(session.disarm_extra_pp()),
        }
    }
    let mut agent = FixedAgent {
        action,
        thought: Thought {
            candidates: vec![ThoughtCandidate {
                action,
                visits: Some(7),
                value: Some(0.5),
            }],
            summary: None,
        },
    };
    assert_eq!(session.step_agent(&cards, &mut agent), Some(action));
    assert_eq!(session.len(), without.len());
    assert!(session.apply(&cards, Action::ArmExtraPp));
    let timeline = TimelineView::build(
        &session,
        cards.db(),
        cards.catalog(),
        Visibility::for_seats([true, false], false),
        Seat::First,
        cardsim_app::Labels::JA,
    );
    assert_eq!(timeline.current, timeline.total - 1);
    assert_eq!(
        timeline.session_step(timeline.current),
        Some(session.len() - 1),
        "the last row points at the hidden arm"
    );
    let thought = timeline
        .thought
        .expect("the hidden tail still shows the thought of the visible step");
    assert_eq!(thought.agent, "fixed");
    assert_eq!(thought.candidates.len(), 1);
    assert_eq!(thought.candidates[0].action, action);
}

/// 非公開情報を表示する設定では、履歴の各手に行が対応する。
#[test]
fn showing_hidden_information_keeps_one_row_per_step() {
    let cards = common::test_cards();
    let (_, with) = find_tail_arm(&cards)
        .expect("no position where the second player can arm at the start of a turn");
    let timeline = TimelineView::build(
        &with,
        cards.db(),
        cards.catalog(),
        Visibility::for_seats([true; 2], false),
        Seat::First,
        cardsim_app::Labels::JA,
    );
    assert_eq!(timeline.total, with.len());
    assert_eq!(timeline.current, with.current());
    for index in 0..timeline.total {
        assert_eq!(timeline.session_step(index), Some(index));
    }
}

/// 末尾の隠した有効化の前後で盤面の見え方は変わらない。
#[test]
fn the_last_visible_row_shows_the_board_of_the_hidden_tail() {
    let cards = common::test_cards();
    let (_, with) = find_tail_arm(&cards)
        .expect("no position where the second player can arm at the start of a turn");
    let visibility = Visibility::for_seats([true, false], false);
    let timeline = TimelineView::build(
        &with,
        cards.db(),
        cards.catalog(),
        visibility,
        Seat::First,
        cardsim_app::Labels::JA,
    );
    let raw_end = with.len() - 1;
    assert_eq!(timeline.session_step(timeline.current), Some(raw_end));
    let mut session = with.clone();
    assert!(session.goto(raw_end));
    let at_end = cards.board(&session, visibility);
    assert!(session.goto(raw_end - 1));
    let last_visible = cards.board(&session, visibility);
    assert_eq!(
        at_end, last_visible,
        "the hidden arm does not change the board the viewer sees"
    );
}

/// 有効化と消費の間に見える行動があっても、有効化は消費の直前に出る [rule:extra-pp.arm-hidden]。
#[test]
fn the_revealed_extra_pp_arm_is_shown_right_before_the_spending_step() {
    let cards = common::test_cards();
    let Some(mut session) = find_session_with_middle(&cards) else {
        panic!("no position where the second player can arm, act, and spend the extra PP");
    };
    let opponent = Visibility::for_seats([true, false], false);
    let labels = cardsim_app::Labels::JA;
    assert!(session.apply(&cards, Action::ArmExtraPp));
    let (middle, spend) = middle_action(session.game(), &cards).expect("the middle action");
    assert!(session.apply(&cards, middle));
    let middle_step = session.len() - 1;
    assert!(session.apply(&cards, spend));
    let timeline = TimelineView::build(
        &session,
        cards.db(),
        cards.catalog(),
        opponent,
        Seat::First,
        labels,
    );
    let arm = arm_position(&timeline).expect("the spent arm is shown");
    let spend_position = last_step_position(&timeline);
    assert_eq!(
        arm + 1,
        spend_position,
        "the arm is immediately before the spending step"
    );
    let middle_display = (0..timeline.total)
        .find(|&display| timeline.session_step(display) == Some(middle_step))
        .expect("the middle action is a visible step");
    let middle_position = timeline
        .entries
        .iter()
        .position(
            |entry| matches!(entry, TimelineEntry::Step { index, .. } if *index == middle_display),
        )
        .expect("the middle action has a row");
    assert!(
        middle_position < arm,
        "the arm is not shown before the middle action"
    );
}

/// 指定された行動を選び、その思考を記録する `Agent`。
struct FixedAgent {
    action: Action,
    thought: Thought,
}

impl Agent for FixedAgent {
    fn name(&self) -> &'static str {
        "fixed"
    }

    fn act(&mut self, _db: &CardDb, _game: &Game) -> Action {
        self.action
    }

    fn last_thought(&self) -> Option<Thought> {
        Some(self.thought.clone())
    }
}

/// 後攻が初めてエクストラPPを有効化できる局面まで進め、有効化の前後の対局を返す。
fn find_tail_arm(cards: &Cards) -> Option<(Session, Session)> {
    for seed in 0..40u64 {
        let mut session = started(cards, seed);
        let mut rng = Rng::new(seed ^ 0x5a5a);
        if !common::drive_to(&mut session, cards, &mut rng, |game| {
            game.legal_actions(cards.db()).contains(&Action::ArmExtraPp)
        }) {
            continue;
        }
        let without = session.clone();
        if session.apply(cards, Action::ArmExtraPp) {
            return Some((without, session));
        }
    }
    None
}

/// `stop` を満たす盤面まで進めた対局。
fn find_session(cards: &Cards, stop: impl Fn(&Game) -> bool) -> Option<Session> {
    for seed in 0..40u64 {
        let mut session = started(cards, seed);
        let mut rng = Rng::new(seed ^ 0x5a5a);
        if common::drive_to(&mut session, cards, &mut rng, &stop) {
            return Some(session);
        }
    }
    None
}

/// 後攻が有効化でき、その後に見える行動を挟んで消費できる盤面まで進めた対局。
fn find_session_with_middle(cards: &Cards) -> Option<Session> {
    for seed in 0..40u64 {
        let mut session = started(cards, seed);
        let mut rng = Rng::new(seed ^ 0x5a5a);
        if !common::drive_to(&mut session, cards, &mut rng, |game| {
            common::can_arm_then_spend(game, cards)
        }) {
            continue;
        }
        let mut armed = session.game().clone();
        if armed.step(cards.db(), Action::ArmExtraPp).is_err() {
            continue;
        }
        if middle_action(&armed, cards).is_some() {
            return Some(session);
        }
    }
    None
}

/// ログの `Step` の表示上の添え字。飛びが無いことを確かめる。
fn step_indices(timeline: &TimelineView) -> Vec<usize> {
    timeline
        .entries
        .iter()
        .filter_map(|entry| match entry {
            TimelineEntry::Step { index, .. } => Some(*index),
            _ => None,
        })
        .collect()
}

/// 説明文が `description` の `Step` の、ログの中の位置。
fn step_position(timeline: &TimelineView, description: &str) -> Option<usize> {
    timeline.entries.iter().position(|entry| {
        matches!(entry, TimelineEntry::Step { description: seen, .. } if seen == description)
    })
}

/// 消費が確定した有効化の行の、ログの中の位置。
fn arm_position(timeline: &TimelineView) -> Option<usize> {
    timeline.entries.iter().position(|entry| {
        matches!(entry, TimelineEntry::ExtraPpArmed { description }
            if description == "[後攻] エクストラPPを有効化")
    })
}

/// 最後の `Step` の、ログの中の位置。
fn last_step_position(timeline: &TimelineView) -> usize {
    timeline
        .entries
        .iter()
        .rposition(|entry| matches!(entry, TimelineEntry::Step { .. }))
        .expect("the log has a step")
}

/// エクストラPPを払うプレイ。`can_arm_then_spend` を満たす盤面で有効化した後に使う。
fn spending_play(game: &Game, cards: &Cards) -> Action {
    spending_play_opt(game, cards).expect("a play spends the extra PP")
}

fn spending_play_opt(game: &Game, cards: &Cards) -> Option<Action> {
    let second = game.player(Seat::Second);
    game.legal_actions(cards.db())
        .into_iter()
        .find(|action| match action {
            Action::Play { hand } => second
                .hand
                .get(*hand)
                .is_some_and(|card| card.cost(cards.db().get(card.card())) > second.pp),
            _ => false,
        })
}

/// 有効化したまま行えて、その後に消費できる見える行動と、その後の消費。
fn middle_action(game: &Game, cards: &Cards) -> Option<(Action, Action)> {
    let spend = spending_play_opt(game, cards)?;
    for action in game.legal_actions(cards.db()) {
        if action == spend || matches!(action, Action::ArmExtraPp | Action::EndTurn) {
            continue;
        }
        let mut next = game.clone();
        if next.step(cards.db(), action).is_err() {
            continue;
        }
        if !matches!(next.phase, Phase::Main(Seat::Second))
            || !next.player(Seat::Second).extra_pp_armed
        {
            continue;
        }
        let Some(spend) = spending_play_opt(&next, cards) else {
            continue;
        };
        return Some((action, spend));
    }
    None
}
