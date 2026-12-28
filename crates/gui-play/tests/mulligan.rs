#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_fields,
    reason = "the tests compare the screen with the game and the card data"
)]

//! マリガンの操作テスト。札を払って決める操作、伏せた相手の決定が画面に出ないこと、公開の切り替えを確かめる。

use std::path::PathBuf;
use std::sync::Arc;

mod common;

use common::{Humans, config, open_play, open_session as open, reopened};

use cardsim_app::{
    Action, Button, Cards, DeckFile, GameSetup, HandView, Match, PlayerRecord, Seat, Session,
};
use cardsim_gui_board::ids as board_ids;
use cardsim_gui_play::{Gap, PlayView, ids};
use gpui_kit::{
    App, AppContext as _, Bounds, ElementId, Entity, TestAppContext, Window, WindowBounds, point,
    px, size, test::TestWindowExt as _,
};

fn player(deck: &DeckFile, agent: &str) -> PlayerRecord {
    cardsim_app::deck_player(deck, agent)
}

/// `agents` で各席の操作者を指定して始めた直後の対局。
fn started(cards: &Cards, agents: [&str; 2]) -> Session {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let setup = GameSetup::new(
        3,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [player(&sword, agents[0]), player(&dragon, agents[1])],
    );
    Session::start(cards, setup).expect("a new game")
}

/// 先攻がCPU、後攻が人の対局。
fn second_human(cards: &Cards) -> Session {
    started(cards, ["greedy", "human"])
}

fn steps(view: &Entity<PlayView>, cx: &App) -> usize {
    view.read(cx).session().expect("a game").len()
}

/// 最後のフレームに `id` の要素があるか。
fn exists(window: &Window, id: &ElementId) -> bool {
    gpui_kit::base::test_support::snapshots(window)
        .iter()
        .any(|element| element.path().last() == Some(id))
}

/// 札を `by` だけ払う。
fn swipe(window: &mut Window, seat: Seat, column: usize, by: (f32, f32), cx: &mut App) {
    let from = window
        .find(board_ids::mulligan_card(seat, column))
        .bounds()
        .center();
    window.drag(from, from + point(px(by.0), px(by.1)), cx);
    window.render_frame(cx);
}

fn returned(window: &Window, seat: Seat) -> [bool; 4] {
    std::array::from_fn(|column| {
        window
            .find(board_ids::mulligan_card(seat, column))
            .selected()
            == Some(true)
    })
}

/// 画面の文字、観測できるすべての要素、盤面に渡す値。
/// どれかが変わると相手が決めたことが分かってしまう。
fn everything_shown(window: &mut Window, view: &Entity<PlayView>, cx: &mut App) -> Vec<String> {
    window.render_frame(cx);
    let mut shown: Vec<String> = gpui_kit::base::test_support::snapshots(window)
        .iter()
        .map(|element| {
            // ビューの番号はウィンドウごとに違うので外す。
            let path: Vec<&ElementId> = element
                .path()
                .iter()
                .filter(|id| !matches!(id, ElementId::View(_)))
                .collect();
            format!(
                "{path:?} label={:?} value={:?} selected={:?} disabled={:?} checked={:?} visible={} bounds={:?}",
                element.label(),
                element.value(),
                element.selected(),
                element.disabled(),
                element.checked(),
                element.visible(),
                element.bounds(),
            )
        })
        .collect();
    shown.sort();
    let screen = view.read(cx).screen().expect("a game");
    let scene = screen.scene();
    let timeline = &screen.timeline;
    shown.extend(screen.texts());
    shown.push(screen.phase());
    shown.push(screen.status().to_string());
    shown.push(format!("status colour: {}", screen.shows_thinking()));
    shown.push(screen.position());
    shown.push(format!("{:?}", screen.buttons));
    shown.push(format!("{:?}", screen.actions));
    shown.push(format!("{:?}", screen.deck));
    shown.push(format!(
        "{:?}",
        (
            &timeline.entries,
            timeline.current,
            timeline.total,
            &timeline.thought,
        )
    ));
    shown.push(format!(
        "{:?}",
        (&scene.mulligan, scene.disc, scene.operable, &scene.marks)
    ));
    shown
}

fn assert_same(before: &[String], after: &[String], when: &str) {
    for line in before {
        assert!(after.contains(line), "{when}: only before: {line}");
    }
    for line in after {
        assert!(before.contains(line), "{when}: only after: {line}");
    }
    assert_eq!(before.len(), after.len(), "{when}");
}

/// 払って決めると、上の段に移した札だけが戻る。
/// 距離は盤面の等倍の座標で数え、枠や窓の外で離しても効く。
#[gpui_kit::test]
fn swiped_cards_are_the_ones_returned_on_a_scaled_board(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let options = config(Humans::First).options(common::test_decks(), None);
    let bounds = Bounds::new(point(px(0.), px(0.)), size(px(2200.), px(1300.)));
    let opened = open_play(
        cx,
        cards,
        options,
        None,
        PathBuf::new(),
        Some(WindowBounds::Windowed(bounds)),
    );
    common::start(&opened, cx);
    let view = opened.view.clone();
    cx.update_window(opened.handle, |_, window, cx| {
        window.render_frame(cx);
        // 枠の幅は等倍で517。
        let zoom = f32::from(
            window
                .find(board_ids::mulligan(Seat::First))
                .bounds()
                .size
                .width,
        ) / 517.;
        assert!(zoom > 1.1, "the board is scaled: {zoom}");
        swipe(window, Seat::First, 0, (0., -23. * zoom), cx);
        assert_eq!(returned(window, Seat::First), [false; 4]);
        swipe(window, Seat::First, 0, (0., -25. * zoom), cx);
        assert_eq!(returned(window, Seat::First), [true, false, false, false]);
        // 窓の外で離す。
        swipe(window, Seat::First, 1, (0., -2000.), cx);
        assert_eq!(returned(window, Seat::First), [true, true, false, false]);
        // 横だけの移動は段を変えない。
        swipe(window, Seat::First, 2, (300., 0.), cx);
        assert_eq!(returned(window, Seat::First), [true, true, false, false]);
        window.click(ids::play_button(Button::Mulligan), cx);
        let session = view.read(cx).session().expect("a game");
        assert_eq!(
            session.steps()[1].action,
            Some(Action::Mulligan { swap: 0b0011 })
        );
    })
    .expect("the window is open");
}

/// 先攻のCPUの手札を伏せていれば、何枚戻しても決定の前後で画面の文字・要素の木構造・盤面に渡す値が変わらない。
#[gpui_kit::test]
fn a_hidden_first_decision_changes_nothing_on_the_screen(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let start = second_human(&cards);
    let (handle, view) = open(cx, cards.clone(), start.clone(), false);
    let before = cx
        .update_window(handle, |_, window, cx| {
            let shown = everything_shown(window, &view, cx);
            assert_eq!(steps(&view, cx), 1, "the agent has not decided");
            // 決めるボタンは、先攻が決める前から出ている。
            assert!(exists(window, &board_ids::PLAY_MULLIGAN.into()));
            shown
        })
        .expect("the window is open");
    for swap in [0, 0b0001, 0b0110, 0b1111] {
        let mut decided = start.clone();
        assert!(decided.apply(&cards, Action::Mulligan { swap }));
        let (handle, view) = open(cx, cards.clone(), decided, false);
        cx.update_window(handle, |_, window, cx| {
            let after = everything_shown(window, &view, cx);
            assert_same(&before, &after, &format!("swap {swap:#06b}"));
        })
        .expect("the window is open");
    }
}

/// CPUに実際に決めさせても画面は変わらず、先に付けた印は残る。
#[gpui_kit::test]
fn marks_stay_while_the_hidden_agent_decides(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let session = second_human(&cards);
    let (handle, view) = open(cx, cards, session, false);
    let before = cx
        .update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(steps(&view, cx), 1, "the agent has not decided");
            swipe(window, Seat::Second, 1, (0., -200.), cx);
            swipe(window, Seat::Second, 3, (0., -200.), cx);
            everything_shown(window, &view, cx)
        })
        .expect("the window is open");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        assert_eq!(steps(&view, cx), 2, "the agent has decided");
        let after = everything_shown(window, &view, cx);
        assert_same(&before, &after, "after the agent");
        assert_eq!(returned(window, Seat::Second), [false, true, false, true]);
    })
    .expect("the window is open");
}

/// 先攻のCPUは手と手の間を待たずにマリガンを決める。時計を進めなくても決まる。
#[gpui_kit::test]
fn the_first_agent_decides_without_the_gap_between_moves(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let mut config = config(Humans::Second);
    config.gap = Gap::Long;
    let game = Match::from_session(
        cards.clone(),
        second_human(&cards),
        config.agent,
        config.seed,
    );
    let options = config.options(Vec::new(), Some(game));
    let opened = open_play(cx, cards, options, None, PathBuf::new(), None);
    common::frame(cx, opened.handle);
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| steps(&opened.view, cx)), 2);
}

/// 先攻のCPUより先に決定ボタンを押すと、CPUが決めた直後に後攻の手を1回だけ指す。
#[gpui_kit::test]
fn an_early_decision_is_applied_once_after_the_agent(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let session = second_human(&cards);
    let (handle, view) = open(cx, cards, session, false);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        swipe(window, Seat::Second, 0, (0., -200.), cx);
        window.click(ids::play_button(Button::Mulligan), cx);
        window.render_frame(cx);
        assert_eq!(steps(&view, cx), 1, "the decision waits for the agent");
        // CPUの決定を待つ間は、払う操作もボタンも効かない。
        swipe(window, Seat::Second, 2, (0., -200.), cx);
        window.click(ids::play_button(Button::Mulligan), cx);
        assert_eq!(returned(window, Seat::Second), [true, false, false, false]);
    })
    .expect("the window is open");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let session = view.read(cx).session().expect("a game");
        assert_eq!(
            session.steps()[2].action,
            Some(Action::Mulligan { swap: 0b0001 })
        );
        // 2人とも決めたので、ふつうの盤面に戻る。
        assert!(!exists(window, &board_ids::mulligan(Seat::Second)));
        assert!(exists(window, &board_ids::hand(Seat::Second, 0)));
    })
    .expect("the window is open");
}

/// 記録の再生では両者が決めるまでマリガンの場面を出す。決めるボタンは出さない。
#[gpui_kit::test]
fn a_record_shows_the_scene_until_both_have_decided(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let mut played = started(&cards, ["greedy", "greedy"]);
    for swap in [0b0011, 0] {
        assert!(played.apply(&cards, Action::Mulligan { swap }));
    }
    let record = reopened(&cards, &played);
    let (handle, view) = open(cx, cards, record, false);
    cx.update_window(handle, |_, window, cx| {
        for (step, scene) in [(0, true), (1, true), (2, false), (0, true)] {
            assert!(view.update(cx, |view, cx| view.go_to(step, cx)));
            window.render_frame(cx);
            for seat in [Seat::First, Seat::Second] {
                assert_eq!(
                    exists(window, &board_ids::mulligan(seat)),
                    scene,
                    "step {step}"
                );
                assert_eq!(
                    exists(window, &board_ids::hand(seat, 0)),
                    !scene,
                    "step {step}"
                );
            }
            assert!(!exists(window, &board_ids::PLAY_MULLIGAN.into()));
        }
        // 人の席が無ければ、左が先攻。
        let left = |seat| window.find(board_ids::mulligan(seat)).bounds().left();
        assert!(left(Seat::First) < left(Seat::Second));
    })
    .expect("the window is open");
}

/// 記録の再生で相手の手札を伏せていれば、自分の枠を選択中にして自分のデッキを表示する。
/// 相手が決めた手へ進んでも、場面は変わらない。
#[gpui_kit::test]
fn a_record_with_a_hidden_opponent_follows_the_visible_seat(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let mut played = second_human(&cards);
    for swap in [0b0011, 0] {
        assert!(played.apply(&cards, Action::Mulligan { swap }));
    }
    let record = reopened(&cards, &played);
    let (handle, view) = open(cx, cards, record, false);
    cx.update_window(handle, |_, window, cx| {
        let shown = [0, 1].map(|step| {
            assert!(view.update(cx, |view, cx| view.go_to(step, cx)));
            window.render_frame(cx);
            let selected = |seat| window.find(board_ids::mulligan(seat)).selected() == Some(true);
            assert!(!selected(Seat::First), "step {step}");
            assert!(selected(Seat::Second), "step {step}");
            // 自分の席が左。
            let left = |seat| window.find(board_ids::mulligan(seat)).bounds().left();
            assert!(left(Seat::Second) < left(Seat::First), "step {step}");
            let screen = view.read(cx).screen().expect("a game");
            assert!(screen.deck.is_some(), "step {step}");
            format!("{:?}", (&screen.scene().mulligan, &screen.deck))
        });
        assert_eq!(shown[0], shown[1]);
    })
    .expect("the window is open");
}

/// 相手の手札を伏せると、自分のデッキにない相手のカード名は画面の文字にも要素の木構造にも残らず、カード情報は相手の札から自分の札に替わる。
/// 自分の札を出していれば、そのまま残る。
#[gpui_kit::test]
fn hiding_the_opponent_swaps_its_card_info_for_an_own_card(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let session = second_human(&cards);
    let (handle, view) = open(cx, cards, session, true);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let screen = view.read(cx).screen().expect("a game");
        let names = |seat| -> Vec<String> {
            screen
                .board
                .seat(seat)
                .hand
                .iter()
                .filter_map(|card| match card {
                    HandView::FaceUp(card) => Some(card.name.clone()),
                    HandView::Hidden => None,
                })
                .collect()
        };
        let (opponent, own) = (names(Seat::First), names(Seat::Second));
        assert_eq!((opponent.len(), own.len()), (4, 4));

        window.click(board_ids::mulligan_card(Seat::First, 0), cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).info_card_name(), Some(opponent[0].as_str()));
        window.press("h", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).info_card_name(), Some(own[0].as_str()));
        let hidden = view.read(cx).screen().expect("a game");
        // 自分のデッキの一覧に出る名前は、相手の手札にあっても漏れではない。
        let listed: Vec<String> = hidden
            .deck
            .iter()
            .flatten()
            .map(|row| row.name.clone())
            .collect();
        assert!(!listed.is_empty(), "the own deck is listed");
        let secret: Vec<&String> = opponent
            .iter()
            .filter(|name| !own.contains(name) && !listed.contains(name))
            .collect();
        assert!(!secret.is_empty(), "the opponent holds a card of its own");
        let mut shown = hidden.texts();
        for element in gpui_kit::base::test_support::snapshots(window) {
            shown.extend(element.label().map(str::to_string));
            shown.extend(element.value().map(str::to_string));
        }
        for name in secret {
            assert!(
                !shown.iter().any(|text| text.contains(name.as_str())),
                "{name} is in the face-down hand"
            );
        }

        window.press("h", cx);
        window.render_frame(cx);
        window.click(board_ids::mulligan_card(Seat::Second, 2), cx);
        window.render_frame(cx);
        window.press("h", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).info_card_name(), Some(own[2].as_str()));
    })
    .expect("the window is open");
}

/// 全て手動とCPU同士の対局では、非公開情報の切り替えが効かない。記録を読むときは効く。
/// 公開している間だけ、ステータスバーにその旨を出す。
#[gpui_kit::test]
fn the_toggle_works_only_where_it_changes_what_is_seen(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let watched = started(&cards, ["greedy", "greedy"]);
    let mut finished = watched.clone();
    for _ in 0..2 {
        assert!(finished.apply(&cards, Action::Mulligan { swap: 0 }));
    }
    let cases: [(&str, Session, bool); 4] = [
        ("all manual", started(&cards, ["human", "human"]), false),
        ("CPU against CPU", watched.clone(), false),
        ("one human", second_human(&cards), true),
        ("a record", reopened(&cards, &finished), true),
    ];
    for (case, session, works) in cases {
        let (handle, view) = open(cx, cards.clone(), session, false);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click(ids::PLAY_TOGGLE_HIDDEN, cx);
            assert_eq!(view.read(cx).show_hidden(), works, "{case}: button");
            window.render_frame(cx);
            assert_eq!(
                exists(window, &ids::PLAY_HIDDEN_SHOWN.into()),
                works,
                "{case}"
            );
            window.press("h", cx);
            window.render_frame(cx);
            assert!(!exists(window, &ids::PLAY_HIDDEN_SHOWN.into()), "{case}");
            assert!(!view.read(cx).show_hidden(), "{case}: key");
        })
        .expect("the window is open");
    }
}

/// 盤面の下にいる席が、マリガンでは左の枠になる。
#[gpui_kit::test]
fn the_seat_at_the_bottom_of_the_board_is_on_the_left(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let record = |agents| {
        let mut session = started(&cards, agents);
        for _ in 0..2 {
            assert!(session.apply(&cards, Action::Mulligan { swap: 0 }));
        }
        reopened(&cards, &session)
    };
    let cases = [
        ("first human", started(&cards, ["human", "greedy"])),
        ("second human", second_human(&cards)),
        ("all manual", started(&cards, ["human", "human"])),
        ("CPU against CPU", started(&cards, ["greedy", "greedy"])),
        ("a record of the second human", record(["greedy", "human"])),
        ("a record without a human", record(["greedy", "greedy"])),
    ];
    for (case, session) in cases {
        let (handle, _) = open(cx, cards.clone(), session, false);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let field = |seat| window.find(board_ids::field(seat)).bounds().center().y;
            let card = |seat| {
                let id = board_ids::mulligan_card(seat, 0);
                window.find(id).bounds().center().x
            };
            let below = field(Seat::First) > field(Seat::Second);
            let left = card(Seat::First) < card(Seat::Second);
            assert_eq!(left, below, "{case}");
        })
        .expect("the window is open");
    }
}
