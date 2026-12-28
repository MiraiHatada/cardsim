#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_fields,
    reason = "the tests compare the screen with the game and the card data"
)]

//! 開いた記録を読む対戦画面の操作テスト（gpui-kitの `test-support`）。
//!
//! 操作対象は `cardsim_gui_play::ids` のIDで指定する。
//! 状態は `PlayView::session`・`PlayScreen::texts` と `window.find` のUI木構造から取得する。
//! Windows ではoffscreen の描画を省略するため、画素の検査には `gui-ctl shot` を使う。
//!

#![expect(
    clippy::redundant_closure_for_method_calls,
    reason = "the GUI tests do not depend on cardsim-data, so CardText::display cannot be named"
)]

use std::path::Path;
use std::sync::Arc;

mod common;

use common::{armed_tail, open_in, open_session as open, open_tabs, reopened};

use cardsim_app::{
    Cards, DeckFile, DiscName, GameSetup, Labels, PlayerRecord, Seat, Session, TimelineEntry, Zone,
};
use cardsim_core::{Action, Phase, Pick, ViewEvent};
use cardsim_eumenides::GreedyAgent;
use cardsim_gui_board::ids as board_ids;
use cardsim_gui_play::{PlayView, ids};
use gpui_kit::{AppContext as _, Entity, TestAppContext, test::TestWindowExt as _};

fn player(deck: &DeckFile, agent: &str) -> PlayerRecord {
    cardsim_app::deck_player(deck, agent)
}

/// greedy が `limit` 手まで指した対局。見出しの席は `agents`。`think` の候補を保存する。
fn played(cards: &Cards, seed: u64, agents: [&str; 2], limit: usize) -> Session {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let setup = GameSetup::new(
        seed,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [player(&sword, agents[0]), player(&dragon, agents[1])],
    );
    let mut session = Session::start(cards, setup).expect("a new game");
    let mut agent = GreedyAgent::new(seed);
    while !session.is_over() && session.len() < limit {
        session
            .step_agent(cards, &mut agent)
            .expect("the agent acts");
    }
    session
}

/// greedy 同士の対局を最後まで指した記録。両方の手札を伏せる。
fn greedy_game(cards: &Cards, seed: u64) -> Session {
    reopened(cards, &played(cards, seed, ["greedy", "greedy"], 400))
}

/// 後攻のエクストラPP有効化で履歴が終わる対局。
fn armed_session(cards: &Cards) -> Session {
    armed_tail(cards).1
}

fn position_text(current: usize, last: usize) -> String {
    Labels::JA.position(current, last)
}

/// 履歴の手 `raw` を指す行の添え字。隠した手が末尾に続くとき、最後の行が指すのは履歴の末尾のみ。
fn display_step(timeline: &cardsim_app::TimelineView, raw: usize) -> usize {
    (0..timeline.total)
        .find(|&display| timeline.session_step(display) == Some(raw))
        .expect("the step has a visible row")
}

#[gpui_kit::test]
fn buttons_keys_and_the_log_move_through_the_game(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let mut session = played(&cards, 3, ["human", "greedy"], 400);
    session.goto(0);
    let last = session.len() - 1;
    // 手札から選ぶ途中の盤面。‹・› はここで止まらない。
    let mid_choice: Vec<bool> = session
        .steps()
        .iter()
        .map(|step| matches!(step.game.phase, Phase::Choosing(_)))
        .collect();
    let (handle, view) = open(cx, Arc::new(cards), session, false);

    cx.update_window(handle, |_, window, cx| {
        let current = |cx: &mut gpui_kit::App| view.read(cx).session().unwrap().current();
        let timeline = view.read(cx).screen().expect("a game").timeline.clone();
        let last_display = timeline.total.saturating_sub(1);
        let last_move = timeline.moves;
        // 表示の行の手の番号（選択と有効化・解除を数えない）。隠した手は行を持たない。
        let move_at = |display: usize| {
            timeline
                .entries
                .iter()
                .find_map(|entry| match entry {
                    TimelineEntry::Step { index, number, .. } if *index == display => *number,
                    _ => None,
                })
                .expect("the display step has a move number")
        };
        // 3つ目の盤面は手札からの選択の途中なので、確定した4つ目の盤面の行を使う。
        let confirmed = display_step(&timeline, 4);
        let earlier = display_step(&timeline, 2);
        let visible: Vec<usize> = (0..timeline.total)
            .filter_map(|display| timeline.session_step(display))
            .collect();
        assert!(visible.len() < last + 1, "the game has hidden steps");
        window.render_frame(cx);
        assert_eq!(current(cx), 0);
        assert_eq!(
            window.find(ids::PLAY_POSITION).value(),
            Some(position_text(0, last_move).as_str())
        );
        // 先頭では戻れない。
        window.click(ids::PLAY_PREVIOUS, cx);
        assert_eq!(current(cx), 0);

        window.click(ids::PLAY_NEXT, cx);
        window.click(ids::PLAY_NEXT, cx);
        assert_eq!(current(cx), 2);
        // 人がマリガンで選んでいる間はログの代わりにデッキの残りが出るので、済んだ後の手で押す。
        assert!(mid_choice[3], "the game chooses from the hand here");
        window.click(ids::PLAY_LOG_NEXT, cx);
        assert_eq!(current(cx), 4);
        window.click(ids::PLAY_LOG_FIRST, cx);
        assert_eq!(current(cx), 0);
        window.click(ids::PLAY_NEXT, cx);
        assert_eq!(current(cx), 1);

        // `cardsim_gui_play::register` のキーの割り当て。
        window.press("right", cx);
        assert_eq!(current(cx), 2);
        window.press("left", cx);
        assert_eq!(current(cx), 1);
        window.press("end", cx);
        assert_eq!(current(cx), last);
        let at_end = view.read(cx).screen().expect("a game").timeline.clone();
        assert_eq!(at_end.current, last_display);
        // 末尾では進めない。
        window.render_frame(cx);
        window.click(ids::PLAY_NEXT, cx);
        assert_eq!(current(cx), last);
        // 一覧は画面の手まで動く（スクロールは1〜2フレーム後）。
        for _ in 0..3 {
            window.render_frame(cx);
        }
        assert!(
            window.find(ids::play_step(last_display)).visible(),
            "the last row is in view"
        );
        assert!(
            !window.find(ids::play_step(0)).visible(),
            "the first row scrolled out"
        );
        window.press("home", cx);
        assert_eq!(current(cx), 0);

        window.click(ids::PLAY_LAST, cx);
        assert_eq!(current(cx), last);
        window.click(ids::PLAY_FIRST, cx);
        assert_eq!(current(cx), 0);
        for _ in 0..3 {
            window.render_frame(cx);
        }
        // 0手目では「最初へ」と「前へ」に `disabled` が付き、「最後へ」には付かない。
        assert_eq!(window.find(ids::PLAY_FIRST).disabled(), Some(true));
        assert_eq!(window.find(ids::PLAY_PREVIOUS).disabled(), Some(true));
        assert_ne!(window.find(ids::PLAY_LAST).disabled(), Some(true));

        // 一覧の行はその手を示し、画面の手の行に印が付く。マリガンの後まで進めて一覧を出す。
        window.press("right", cx);
        window.press("right", cx);
        window.render_frame(cx);
        window.click(ids::play_step(confirmed), cx);
        assert_eq!(current(cx), 4);
        window.render_frame(cx);
        assert_eq!(
            window.find(ids::play_step(confirmed)).selected(),
            Some(true)
        );
        assert_eq!(window.find(ids::play_step(earlier)).selected(), Some(false));
        assert_eq!(
            window.find(ids::PLAY_POSITION).value(),
            Some(position_text(move_at(confirmed), last_move).as_str())
        );

        // 1手ずつ進めてから開始時まで戻す。隠した手と選択の途中は飛ばす。
        for &raw in visible
            .iter()
            .skip(confirmed + 1)
            .filter(|&&raw| !mid_choice[raw])
        {
            window.press("right", cx);
            assert_eq!(current(cx), raw);
        }
        for _ in 0..visible.len() - 1 {
            window.press("left", cx);
        }
        assert_eq!(current(cx), 0);

        // 隠した手の盤面へ直接移っても、直前の見える手の思考を出したままにする。
        let hidden = (0..=last)
            .find(|raw| !visible.contains(raw))
            .expect("the game has a hidden step");
        assert!(view.update(cx, |view, cx| view.go_to(hidden, cx)));
        let at_hidden = view.read(cx).screen().expect("a game").timeline.clone();
        let previous = visible
            .iter()
            .rposition(|&raw| raw < hidden)
            .expect("a visible step before the hidden one");
        assert_eq!(at_hidden.current, previous);
        assert!(
            at_hidden.thought.is_some(),
            "the hidden step keeps the visible thought"
        );
    })
    .unwrap();
}

/// 見える最後の行は隠した手を含む履歴の末尾を指し、「次へ」と「最後へ」は無効になる。
#[gpui_kit::test]
fn a_hidden_tail_belongs_to_the_last_visible_step(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let live = armed_session(&cards);
    let mut session = reopened(&cards, &live);
    session.goto_latest();
    let last = session.len() - 1;
    let (handle, view) = open(cx, Arc::new(cards), session, false);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let timeline = view.read(cx).screen().expect("a game").timeline.clone();
        assert!(timeline.total < last + 1, "the arm is hidden");
        assert_eq!(timeline.current, timeline.total - 1);
        assert_eq!(
            timeline.session_step(timeline.current),
            Some(last),
            "the last row points at the raw end"
        );
        assert!(!timeline.can_go_forward(), "no visible step is ahead");
        assert_eq!(window.find(ids::PLAY_NEXT).disabled(), Some(true));
        assert_eq!(window.find(ids::PLAY_LAST).disabled(), Some(true));

        // 生の末尾では Next も Last も動かない。
        window.click(ids::PLAY_NEXT, cx);
        window.click(ids::PLAY_LAST, cx);
        assert_eq!(view.read(cx).session().unwrap().current(), last);

        // 先頭に戻って「最後へ」を押すと履歴の末尾へ進む。
        window.press("home", cx);
        assert_eq!(view.read(cx).session().unwrap().current(), 0);
        window.click(ids::PLAY_LAST, cx);
        assert_eq!(view.read(cx).session().unwrap().current(), last);
        let at_end = view.read(cx).screen().expect("a game").timeline.clone();
        assert_eq!(at_end.current, at_end.total - 1);
        assert!(!at_end.can_go_forward());

        // 前へは隠した手を1回で飛ばす。
        let previous = at_end
            .session_step(at_end.current - 1)
            .expect("the previous visible step");
        window.press("left", cx);
        assert_eq!(view.read(cx).session().unwrap().current(), previous);

        // 有効化前の盤面を直接開いても、選択中の行が指すのは履歴の末尾。
        // 隠した手は最後の1手に含まれるので、「次へ」はその手の終わりへ移る。
        assert!(view.update(cx, |view, cx| view.go_to(last - 1, cx)));
        window.render_frame(cx);
        let before_tail = view.read(cx).screen().expect("a game").timeline.clone();
        assert_eq!(before_tail.current, before_tail.total - 1);
        assert_eq!(before_tail.session_step(before_tail.current), Some(last));
        assert!(!before_tail.can_go_forward(), "only hidden steps are ahead");
        window.click(ids::PLAY_NEXT, cx);
        assert_eq!(view.read(cx).session().unwrap().current(), last);

        // 選択中の行を押しても履歴の末尾へ移る。
        assert!(view.update(cx, |view, cx| view.go_to(last - 1, cx)));
        window.render_frame(cx);
        window.click(ids::play_step(before_tail.current), cx);
        assert_eq!(view.read(cx).session().unwrap().current(), last);
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_step_shows_its_board_and_its_candidates(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    // 思考はメモリの上だけなので、候補は指した対局で確かめる（記録には書かない）。
    let original = played(&cards, 4, ["human", "greedy"], 400);
    let session = original.clone();
    // 期待する候補の行は、指した対局の思考から、画面の文字の形を書き下して作る。後攻の手札は伏せている。
    let last = original.steps().last().expect("a last step");
    let before = &original.steps()[original.len() - 2].game;
    let think = last
        .thought
        .as_ref()
        .expect("the greedy agent's candidates");
    assert_eq!(think.agent, "greedy");
    let mut expected: Vec<String> = think
        .candidates
        .iter()
        .map(|candidate| {
            let action: Action = candidate.action;
            let mark = if Some(action) == last.action {
                "▶ "
            } else {
                ""
            };
            let description = cardsim_app::describe_candidate(
                before,
                cards.catalog(),
                action,
                last.action,
                cardsim_app::Visibility::for_seats([true, false], false).hand_face_up,
                cardsim_app::Locale::Ja,
            );
            let value = candidate.value.expect("the greedy agent scores each move");
            format!("{mark}{description}　値 {value:.3}")
        })
        .collect();
    expected.sort();
    assert!(
        expected
            .iter()
            .filter(|line| line.starts_with("▶ "))
            .count()
            == 1,
        "one candidate is the recorded action"
    );
    let (handle, view) = open(cx, Arc::new(cards), session, false);

    cx.update_window(handle, |_, window, cx| {
        window.press("end", cx);
        window.render_frame(cx);
        let screen = view.read(cx).screen().expect("a game");
        // 両方のリーダー・後攻の手札の裏・一覧が描かれ、最後の手には候補がある。
        for seat in [Seat::First, Seat::Second] {
            assert!(window.find(board_ids::leader(seat)).visible());
        }
        for slot in 0..screen.board.seat(Seat::Second).hand_len {
            assert_eq!(
                window.find(board_ids::hand(Seat::Second, slot)).label(),
                Some("SV:WB")
            );
        }
        // 画面の候補の行が記録と同じ。記録された行動の行に印が付く。
        let mut shown: Vec<String> = (0..expected.len())
            .map(|index| {
                let row = window.find(ids::play_candidate(index));
                let label = row.label().expect("a labelled row").to_string();
                assert_eq!(row.selected(), Some(label.starts_with("▶ ")));
                label
            })
            .collect();
        shown.sort();
        assert_eq!(shown, expected);
        let texts = screen.texts();
        for line in &expected {
            assert!(texts.contains(line), "{line} is in the texts");
        }
        assert!(
            window
                .find(ids::PLAY_PHASE)
                .value()
                .unwrap()
                .contains("対戦終了")
        );

        // CPU同士の対局では、ボタンもキーも効かない。
        window.click(ids::PLAY_TOGGLE_HIDDEN, cx);
        window.press("h", cx);
        assert!(!view.read(cx).show_hidden());
        // 公開を直接指定すれば、手札が読める。
        view.update(cx, |view, cx| view.set_show_hidden(true, cx));
        window.render_frame(cx);
        let label = window
            .find(board_ids::hand(Seat::Second, 0))
            .label()
            .map(str::to_string);
        assert_ne!(label.as_deref(), Some("SV:WB"), "face up");
    })
    .unwrap();
}

/// 手札から選ぶ場面があり、両方の手札を伏せている対局の seed。
const SEED: u64 = 3;

/// 手札を伏せているとき、手札にしか無いカードの名前をどの手にも出さない。
/// 画面の文字にも観測の木構造にも出さない。
/// 対局には手札から選ぶ場面とCPUの候補があるが、それらも名前を出さない。
#[gpui_kit::test]
fn a_face_down_hand_is_never_named(cx: &mut TestAppContext) {
    assert_a_face_down_hand_is_never_named(cx, common::test_cards(), greedy_game);
}

fn assert_a_face_down_hand_is_never_named(
    cx: &mut TestAppContext,
    cards: Cards,
    greedy_game: fn(&Cards, u64) -> Session,
) {
    // 手札から選ぶ場面がある対局（両方の手札を伏せている）。
    // seed を探すとゲームを1局ごとに最後まで指すので、条件を満たす seed を定数にして、今も満たすことを確かめる。
    let session = greedy_game(&cards, SEED);
    assert!(
        session
            .steps()
            .iter()
            .any(|step| matches!(step.action, Some(Action::Choose(Pick::Hand(_))))),
        "seed {SEED} no longer has a step that picks from a hand"
    );
    let cards = Arc::new(cards);
    let name = |card: cardsim_app::CardId| {
        cards
            .catalog()
            .get(card)
            .map(|meta| meta.def.name.clone())
            .unwrap_or_default()
    };
    // 両方の場のカード名・文面と手札からの選択を除く行動ログを公開情報として集める。
    // 履歴一覧には全行動が表示されるため、対局全体を対象にする。
    let steps = session.steps().to_vec();
    let mut seen: Vec<String> = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        for seat in [Seat::First, Seat::Second] {
            // 墓場は公開で、左の一覧に出る。
            // あふれて燃えたカードと捨てたカードの種類は、両者が知るときだけ出る。
            for moment in &step.moments {
                match moment.event {
                    ViewEvent::Destroyed { card, .. } | ViewEvent::SentToCemetery { card, .. } => {
                        seen.push(name(card));
                    }
                    ViewEvent::Burned { card, .. } | ViewEvent::Discarded { card, .. }
                        if card.known_to.contains(Seat::First)
                            && card.known_to.contains(Seat::Second) =>
                    {
                        seen.push(name(card.truth));
                    }
                    _ => {}
                }
            }
            for unit in &step.game.player(seat).board {
                seen.push(name(unit.card));
                // 場のカードの文面（ツールチップ）は他のカードの名前を書いてよい。これも公開。
                if let Some(meta) = cards.catalog().get(unit.card) {
                    seen.push(meta.text.display());
                    seen.extend(meta.evo_text.as_ref().map(|text| text.display()));
                }
            }
        }
        if let Some(action) = step.action
            && !matches!(action, Action::Choose(Pick::Hand(_)))
        {
            let before = &steps[index.saturating_sub(1)].game;
            seen.push(cardsim_app::describe_action(
                before,
                cards.catalog(),
                action,
                cardsim_app::Locale::Ja,
            ));
        }
    }
    let mut hidden_by_step = Vec::new();
    for index in 0..steps.len() {
        let mut in_hands: Vec<String> = Vec::new();
        for game in [&steps[index.saturating_sub(1)].game, &steps[index].game] {
            for seat in [Seat::First, Seat::Second] {
                in_hands.extend(game.player(seat).hand.iter().map(|card| name(card.card())));
            }
        }
        let hidden: Vec<String> = in_hands
            .into_iter()
            .filter(|card| {
                !card.is_empty() && !seen.iter().any(|text| text.contains(card.as_str()))
            })
            .collect();
        hidden_by_step.push(hidden);
    }
    assert!(
        hidden_by_step.iter().any(|hidden| !hidden.is_empty()),
        "some card stays unseen in a hand"
    );

    let (handle, view) = open(cx, cards.clone(), session, false);
    let mut checked_detail = false;
    cx.update_window(handle, |_, window, cx| {
        // 場・手札の枚数・ログは手ごとに変わる（ログにはその手の行動が増える）ので、前に確かめた手と同じ画面になる手は無い。
        // 押す手順は毎手省かずに確かめる。
        for (index, hidden) in hidden_by_step.iter().enumerate() {
            assert!(view.update(cx, |view, cx| view.go_to(index, cx)));
            window.render_frame(cx);
            let screen = view.read(cx).screen().expect("a game");
            assert_hidden_names_absent(window, cx, &view, hidden, index, "opened");
            // 場のカードをクリックして、カード情報の欄に詳細を出しておく。
            let mut kept = None;
            for seat in [Seat::First, Seat::Second] {
                if let Some(card) = screen.board.seat(seat).board.first() {
                    common::click_without_rendering(window, board_ids::board(seat, card.slot), cx);
                    kept = Some(card.name.clone());
                    checked_detail = true;
                    break;
                }
            }
            // 伏せた手札をクリックしてもカード情報の欄は変わらない。名前を出さず、前の詳細も消さない。
            for seat in [Seat::First, Seat::Second] {
                // マリガン中は手札の段ではなく、マリガンの枠の札を押す。
                let card = if screen.mulligan.is_some() {
                    board_ids::mulligan_card(seat, 0)
                } else {
                    board_ids::hand(seat, 0)
                };
                if screen.board.seat(seat).hand_len > 0 {
                    common::click_without_rendering(window, card, cx);
                }
            }
            window.render_frame(cx);
            assert_eq!(
                view.read(cx).info_card_name().map(str::to_string),
                kept,
                "step {index}: pressing a face-down hand keeps the detail"
            );
            assert_hidden_names_absent(window, cx, &view, hidden, index, "pressed");
        }
    })
    .unwrap();
    assert!(
        checked_detail,
        "some step had a board card to keep in the card info"
    );
}

/// 画面の文字と観測の木構造のどれにも、伏せた手札にしか無いカードの名前を出さない。
fn assert_hidden_names_absent(
    window: &mut gpui_kit::Window,
    cx: &mut gpui_kit::App,
    view: &Entity<PlayView>,
    hidden: &[String],
    index: usize,
    when: &str,
) {
    let mut shown = view.read(cx).screen().expect("a game").texts();
    shown.extend(view.read(cx).info_card_name().map(str::to_string));
    for snapshot in gpui_kit::base::test_support::snapshots(window) {
        shown.extend(snapshot.label().map(str::to_string));
        shown.extend(snapshot.value().map(str::to_string));
    }
    for card in hidden {
        for text in &shown {
            assert!(
                !text.contains(card.as_str()),
                "step {index} ({when}): {text:?} names {card}, which is only in a face-down hand"
            );
        }
    }
}

/// 途中の手で開くと、ログは画面の手を見せる。
#[gpui_kit::test]
fn the_log_shows_the_step_after_opening(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let mut session = greedy_game(&cards, 3);
    let step = session.len() / 2;
    assert!(session.goto(step));
    let (handle, view) = open(cx, Arc::new(cards), session, false);
    cx.update_window(handle, |_, window, cx| {
        for _ in 0..4 {
            window.render_frame(cx);
        }
        let timeline = view.read(cx).screen().expect("a game").timeline.clone();
        let display = timeline.current;
        let raw = timeline
            .session_step(display)
            .expect("the current step has a row");
        assert!(
            window.find(ids::play_step(display)).visible(),
            "the row of step {raw} is in view"
        );
    })
    .unwrap();
}

/// 非公開情報の表示でカード情報の欄に出した手札のカードは、表示を切ると消える。
#[gpui_kit::test]
fn turning_off_hidden_clears_the_card_info(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let session = greedy_game(&cards, 3);
    let (handle, view) = open(cx, Arc::new(cards), session, true);
    cx.update_window(handle, |_, window, cx| {
        assert!(view.update(cx, |view, cx| view.go_to(2, cx)));
        window.render_frame(cx);
        window.click(board_ids::hand(Seat::Second, 0), cx);
        window.render_frame(cx);
        assert!(view.read(cx).info_card_name().is_some());
        window.press("h", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).info_card_name(), None);
    })
    .unwrap();
}

/// クリックしたカードの詳細は、別の手へ移っても残る。
#[gpui_kit::test]
fn moving_to_another_step_keeps_the_card_info(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let session = greedy_game(&cards, 3);
    // 場にカードがある手を選び、そのカードの名前を期待値にする。
    let (step, seat, slot, name) = session
        .steps()
        .iter()
        .enumerate()
        .find_map(|(index, step)| {
            let seat = [Seat::First, Seat::Second]
                .into_iter()
                .find(|&seat| !step.game.player(seat).board.is_empty())?;
            let card = step.game.player(seat).board[0].card;
            let name = cards.catalog().get(card)?.def.name.clone();
            Some((index, seat, 0, name))
        })
        .expect("a step with a board card");
    let (handle, view) = open(cx, Arc::new(cards), session, false);
    cx.update_window(handle, |_, window, cx| {
        assert!(view.update(cx, |view, cx| view.go_to(step, cx)));
        window.render_frame(cx);
        window.click(board_ids::board(seat, slot), cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).info_card_name(), Some(name.as_str()));
        // 別の手へ移っても詳細は消えない。
        let other = usize::from(step == 0);
        assert!(view.update(cx, |view, cx| view.go_to(other, cx)));
        window.render_frame(cx);
        assert_eq!(view.read(cx).info_card_name(), Some(name.as_str()));
    })
    .unwrap();
}

/// 再生結果と記録の不一致を、ステータスバーで省略せず別の行に全文で表示する。
#[gpui_kit::test]
fn a_drifted_record_shows_the_notice(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let played = played(&cards, 3, ["greedy", "greedy"], 400);
    let mut record = played.to_record(&cards).expect("a record");
    let moves: Vec<usize> = record
        .body
        .iter()
        .enumerate()
        .filter(|(_, line)| line.row.is_move())
        .map(|(index, _)| index)
        .collect();
    let end = moves
        .iter()
        .copied()
        .find(|&index| matches!(record.body[index].row, cardsim_kamo::Row::End(_)))
        .expect("the game has a turn end");
    let step = moves
        .iter()
        .position(|&index| index == end)
        .expect("a step");
    let cardsim_kamo::Row::End(end_row) = &mut record.body[end].row else {
        unreachable!("the row is an end");
    };
    end_row.hash = Some(cardsim_kamo::Hash::new(0));
    let mut session = Session::default();
    session
        .open(&cards, &record, "drift.kamo")
        .expect("the record replays");
    // 表示する手数は選択と有効化を数えない。
    let reported = cardsim_record::move_number(&record, step);
    let (handle, _view) = open(cx, Arc::new(cards), session, false);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let notice = window.find(ids::PLAY_NOTICE);
        assert!(notice.visible());
        assert_eq!(
            notice.value(),
            Some(
                format!(
                    "{reported}手目の盤面のハッシュが記録と違う（カードデータやシムの版の違い、記録の手直しなどで起きる。記録を今のシムで流し直せるなら --rehash-record で書き直せる）（drift.kamo）"
                )
                .as_str()
            )
        );
    })
    .unwrap();
}

/// 自分で指して保存した記録を開いても指せない。盤面の操作もボタンも手を進めない。
#[gpui_kit::test]
fn a_human_seat_in_a_record_cannot_act(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    // 第1ターンのメインまで進めた、両方の席が人間の対局を途中で保存する。
    let played = played(&cards, 3, ["human", "human"], 12);
    assert!(!played.is_over());
    let legal = played.game().legal_actions(cards.db());
    assert!(!legal.is_empty());
    let session = reopened(&cards, &played);
    let len = session.len();
    let (handle, view) = open(cx, Arc::new(cards), session, false);

    cx.update_window(handle, |_, window, cx| {
        window.press("end", cx);
        window.render_frame(cx);
        let steps = |cx: &gpui_kit::App| view.read(cx).session().unwrap().len();
        let screen = view.read(cx).screen().expect("a game");
        assert!(screen.read_only);
        assert!(!screen.operable);
        assert!(screen.buttons.is_empty());
        assert!(screen.actions.is_empty());
        assert!(screen.sources.is_empty());
        assert_eq!(screen.status(), "記録の再生");
        assert!(
            screen
                .texts()
                .contains(&Labels::JA.record_players(&screen.players)),
            "who played is on the screen"
        );
        assert!(
            screen.players[0].contains(common::test_sword().deck.name().unwrap_or_default()),
            "the deck of the first player"
        );

        let hand = Zone {
            seat: Seat::First,
            place: cardsim_app::Place::Hand(0),
        };
        let field = Zone {
            seat: Seat::First,
            place: cardsim_app::Place::Field,
        };
        view.update(cx, |view, cx| {
            view.press_zone(hand, cx);
            view.dropped(hand, field, cx);
            view.press_action(legal[0], cx);
            view.press_action(Action::EndTurn, cx);
        });
        window.press("ctrl-e", cx);
        assert_eq!(steps(cx), len, "nothing moves the game on");
    })
    .unwrap();
}

/// 記録の再生中は操作の起点を設けず、取れる行動の印だけを渡す。
#[gpui_kit::test]
fn a_record_shows_what_cards_can_do_without_letting_them_act(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let session = reopened(&cards, &greedy_game(&cards, 3));
    let len = session.len();
    let (handle, view) = open(cx, Arc::new(cards), session, false);
    cx.update_window(handle, |_, _, cx| {
        let mut cues = 0;
        for step in 0..len {
            view.update(cx, |view, cx| view.go_to(step, cx));
            let screen = view.read(cx).screen().expect("a game");
            assert!(
                screen.sources.is_empty(),
                "step {step}: a card can be pressed"
            );
            cues += screen.cues.len();
        }
        assert!(cues > 0, "no step shows what a card can do");
    })
    .unwrap();
}

/// 途中で終わった記録を末尾まで進めても、CPUが続きを指さない。
#[gpui_kit::test]
fn the_cpu_does_not_continue_a_record(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let played = played(&cards, 3, ["greedy", "greedy"], 12);
    assert!(!played.is_over());
    let session = reopened(&cards, &played);
    let len = session.len();
    let (handle, view) = open(cx, Arc::new(cards), session, false);

    cx.update_window(handle, |_, window, cx| {
        window.press("end", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let view = view.read(cx);
        assert!(!view.thinking());
        let session = view.session().unwrap();
        assert!(session.at_latest());
        assert_eq!(session.len(), len);
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_record_is_not_saved_again(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let session = greedy_game(&cards, 3);
    let user_db =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join("opened-record-no-save/user/cardsim.db");
    let _ = std::fs::remove_dir_all(user_db.parent().and_then(Path::parent).expect("a root"));
    let (handle, view) = open_in(
        cx,
        Arc::new(cards),
        session,
        false,
        Vec::new(),
        user_db.clone(),
    );
    cx.update_window(handle, |_, _, cx| {
        view.update(cx, cardsim_gui_play::PlayView::save);
    })
    .unwrap();
    assert!(!user_db.exists(), "saving does nothing");
}

/// 記録から「新しい対局」へ移ると、次の対局は指せる。
/// デッキが無ければ通知で止まる。
/// 画面は記録を開いたときのカードデータをウィンドウが開いている間は替えない。
#[gpui_kit::test]
fn a_new_game_leaves_the_record(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let session = greedy_game(&cards, 3);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("opened-record-new-game");
    let decks = common::test_decks();
    let opened = open_tabs(cx, cards.clone(), session, false, decks, dir);
    let handle = opened.handle;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(ids::PLAY_NEW, cx);
    })
    .unwrap();
    // 「新しい対局」のタブは今の更新を終えてから足すので、更新を分けてから見る。
    let front = cx.update(|cx| opened.tabs.read(cx).front_view().clone());
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(front.read(cx).session().is_none());
        assert!(
            std::ptr::eq(cards.as_ref(), front.read(cx).cards()),
            "the window keeps the card data it opened with"
        );
        window.click(ids::PLAY_START, cx);
        let view = front.read(cx);
        assert!(!view.session().expect("a game").is_read_only());
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_new_game_without_decks_stays_on_the_setup_screen(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let session = greedy_game(&cards, 3);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("opened-record-new-game-no-decks");
    let opened = open_tabs(cx, Arc::new(cards), session, false, Vec::new(), dir);
    let handle = opened.handle;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(ids::PLAY_NEW, cx);
    })
    .unwrap();
    let front = cx.update(|cx| opened.tabs.read(cx).front_view().clone());
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(front.read(cx).session().is_none());
        assert!(window.try_find(ids::PLAY_SETUP_EMPTY).is_some());
        assert!(window.try_find(ids::PLAY_START).is_none());
    })
    .unwrap();
}

/// 記録を読むときも手札の公開範囲は対局と同じ。`human` の席は表、相手は裏、`--hidden` で両方が表。
#[gpui_kit::test]
fn the_hand_of_the_human_seat_stays_face_up(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let played = played(&cards, 3, ["human", "greedy"], 6);
    let session = reopened(&cards, &played);
    let (handle, view) = open(cx, Arc::new(cards), session, false);
    cx.update_window(handle, |_, window, cx| {
        assert!(view.update(cx, |view, cx| view.go_to(2, cx)));
        window.render_frame(cx);
        let label = |window: &gpui_kit::Window, seat| {
            window
                .find(board_ids::hand(seat, 0))
                .label()
                .map(str::to_string)
        };
        assert_ne!(label(window, Seat::First).as_deref(), Some("SV:WB"));
        assert_eq!(label(window, Seat::Second).as_deref(), Some("SV:WB"));
        view.update(cx, |view, cx| view.set_show_hidden(true, cx));
        window.render_frame(cx);
        assert_ne!(label(window, Seat::Second).as_deref(), Some("SV:WB"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_hidden_option_opens_with_both_hands_face_up(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let session = greedy_game(&cards, 3);
    let (handle, view) = open(cx, Arc::new(cards), session, true);
    cx.update_window(handle, |_, window, cx| {
        assert!(view.update(cx, |view, cx| view.go_to(2, cx)));
        window.render_frame(cx);
        for seat in [Seat::First, Seat::Second] {
            assert_ne!(window.find(board_ids::hand(seat, 0)).label(), Some("SV:WB"));
        }
    })
    .unwrap();
}

/// 対局中も、戻すと指せなくなり、末尾へ戻すと指せる。
#[gpui_kit::test]
fn moving_through_a_live_game_stops_and_resumes_play(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let session = played(&cards, 3, ["human", "human"], 8);
    let last = session.len() - 1;
    let (handle, view) = open(cx, Arc::new(cards), session, false);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let operable = |cx: &gpui_kit::App| view.read(cx).screen().expect("a game").operable;
        assert!(!view.read(cx).session().unwrap().is_read_only());
        assert!(operable(cx));
        window.press("left", cx);
        assert!(!operable(cx));
        window.press("right", cx);
        assert!(operable(cx));
        window.render_frame(cx);
        for _ in 0..3 {
            window.render_frame(cx);
        }
        window.click(ids::play_step(last), cx);
        assert_eq!(view.read(cx).session().unwrap().current(), last);
        assert!(operable(cx));
        window.press("home", cx);
        assert!(!operable(cx));
    })
    .unwrap();
}

/// 指せない場面（相手の番・過去の手・記録・終局）では、行動の起点を示す枠を消し、丸に場面ごとの文を表示する。
/// 丸を押して動くのは、過去の手から最新の手へ戻るときだけ。
#[gpui_kit::test]
fn a_board_that_cannot_be_played_has_no_frames_and_a_disc_that_says_why(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let humans = ["human", "human"];
    // 後攻のCPUの番で、合法手が複数ある局面を探す。
    let waiting = (8..80)
        .map(|limit| played(&cards, 3, ["human", "greedy"], limit))
        .find(|session| {
            let game = session.game();
            game.active() == Some(Seat::Second) && game.legal_actions(cards.db()).len() > 1
        })
        .expect("the second player gets a turn");
    let over = played(&cards, 3, humans, 400);
    assert!(over.is_over());
    let cases = [
        (waiting, false, DiscName::Waiting, "相手の番"),
        (
            played(&cards, 3, humans, 20),
            true,
            DiscName::Latest,
            "最新の手へ戻る",
        ),
        (
            reopened(&cards, &played(&cards, 3, humans, 20)),
            false,
            DiscName::Record,
            "記録",
        ),
        (over, false, DiscName::Over, "終局"),
    ];
    let cards = Arc::new(cards);
    let mut cues = 0;
    for (session, back, disc, name) in cases {
        let (handle, view) = open(cx, cards.clone(), session, false);
        cx.update_window(handle, |_, window, cx| {
            window.press(if back { "left" } else { "end" }, cx);
            window.render_frame(cx);
            let current = |cx: &gpui_kit::App| {
                let session = view.read(cx).session().expect("a game");
                (session.current(), session.len())
            };
            let screen = view.read(cx).screen().expect("a game");
            assert!(!screen.operable, "{name}");
            cues += screen.cues.len();
            let scene = screen.scene();
            assert!(scene.marks.sources.is_empty(), "{name}");
            assert!(scene.marks.cues.is_empty(), "{name}");
            assert_eq!(scene.disc, disc);
            assert_eq!(scene.result.is_some(), disc == DiscName::Over);
            assert_eq!(window.find(board_ids::TURN_DISC).value(), Some(name));

            let (at, len) = current(cx);
            window.click(board_ids::TURN_DISC, cx);
            let expected = if back { len - 1 } else { at };
            assert_eq!(current(cx), (expected, len), "{name}");
        })
        .unwrap();
    }
    assert!(cues > 0, "no scene has a card that could do something");
}

/// 自分の番の丸はターンを終える。
#[gpui_kit::test]
fn the_disc_ends_the_turn_of_a_live_game(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let session = played(&cards, 3, ["human", "human"], 12);
    let active = session.game().active();
    assert!(
        session
            .game()
            .legal_actions(cards.db())
            .contains(&Action::EndTurn)
    );
    let (handle, view) = open(cx, Arc::new(cards), session, false);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find(board_ids::TURN_DISC).value(),
            Some("ターン終了")
        );
        window.click(board_ids::TURN_DISC, cx);
        let session = view.read(cx).session().expect("a game");
        assert_ne!(session.game().active(), active);
    })
    .unwrap();
}
