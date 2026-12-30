#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_fields,
    reason = "the tests compare the screen with the game and the card data"
)]

//! 対戦画面の操作テスト（gpui-kit の `test-support`）。
//!
//! 操作対象は `cardsim_gui_play::ids` のIDで指定し、`window.click`・`window.drag_to` が実際のヒットテストを通る。
//! 状態は `PlayView::session`・`PlayScreen::texts` と `window.find` のUIの木構造から取得する。
//! 盤面を目的の場面まで進めるときだけ、`Interaction` が出した行動を `PlayView` の操作メソッドに渡す。
//!

#![expect(
    clippy::redundant_closure_for_method_calls,
    reason = "the GUI tests do not depend on cardsim-data, so CardText::display cannot be named"
)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

mod common;

use common::{Config, Humans, NORMAL_GAP, config};

use cardsim_app::{
    Action, AgentKind, AgentRecord, Annotated, Annotations, Button, CardEntry, CardId, Cards,
    DeckBody, DeckFile, Environment, Format, GameSetup, Interaction, Match, MenuName, MoveList,
    NewDeck, Notice, Place, PlayerRecord, ScreenName, Seat, Session, StoredDeck, UserStore, Zone,
    export_record,
};
use cardsim_core::{Phase, Pick, Target, ViewEvent};
use cardsim_eumenides::Agent;
use cardsim_gui_board::ids as board_ids;
use cardsim_gui_parts::art::{ArtSize, Drawn};
use cardsim_gui_play::{Gap, PlayOptions, PlayView, ids};
use cardsim_gui_play::{Metrics, Panel};
use cardsim_kamo::{Position, Row};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, ElementId, Entity, InputEvent as _, KeyDownEvent,
    KeyUpEvent, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PlatformInput, ScrollDelta, TestAppContext, Window, point, px, size,
    test::{TestEventExt as _, TestWindowExt as _},
};

/// 【モード】のスペルだけのデッキ。
fn mode_deck() -> DeckFile {
    deck_of(cardsim_testcards::MODE_SPELL)
}

/// `card` だけのデッキ（40枚）。
fn deck_of(card: cardsim_app::CardId) -> DeckFile {
    DeckFile {
        header: Annotations::default(),
        format: None,
        class: Annotated::new(cardsim_app::Class::Sword),
        deck: DeckBody {
            name: Some(Annotated::new("mode".to_string())),
            cards: vec![Annotated::new(CardEntry {
                id: card,
                count: 40,
            })],
        },
    }
}

/// 製品と同じ `gpui_kit::open_window` で開いたウィンドウ。
fn open(
    cx: &mut TestAppContext,
    cards: Arc<Cards>,
    decks: Vec<StoredDeck>,
    config: Config,
) -> (AnyWindowHandle, Entity<PlayView>) {
    open_with(cx, cards, decks, config, None)
}

/// 対局の開始画面を省略し、`initial_session` の盤面から開く。
fn open_with(
    cx: &mut TestAppContext,
    cards: Arc<Cards>,
    decks: Vec<StoredDeck>,
    config: Config,
    initial_session: Option<Session>,
) -> (AnyWindowHandle, Entity<PlayView>) {
    let opened = open_shell(cx, cards, decks, config, initial_session, None);
    (opened.handle, opened.view)
}

/// カードの絵のディレクトリを指定して開く。
fn open_with_images(
    cx: &mut TestAppContext,
    cards: Arc<Cards>,
    decks: Vec<StoredDeck>,
    config: Config,
    images_dir: Option<PathBuf>,
) -> (AnyWindowHandle, Entity<PlayView>) {
    let opened = open_shell(cx, cards, decks, config, None, images_dir);
    (opened.handle, opened.view)
}

/// 枠も触るテストの開き方。
fn open_shell(
    cx: &mut TestAppContext,
    cards: Arc<Cards>,
    decks: Vec<StoredDeck>,
    config: Config,
    initial_session: Option<Session>,
    images_dir: Option<PathBuf>,
) -> common::OpenedPlay {
    let initial_match = initial_session
        .map(|session| Match::from_session(cards.clone(), session, config.agent, config.seed));
    let options = config.options(decks, initial_match);
    common::open_play(cx, cards, options, images_dir, unused_db(), None)
}

/// 呼び出しごとに別のDBのパスを返す。DBがあると開始画面がデッキの一覧を読み直すため、テスト間で共有しない。
fn unused_db() -> PathBuf {
    static OPENED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let index = OPENED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("play")
        .join(format!("{}-{index}", std::process::id()));
    remove_leftover(&dir);
    dir.join("cardsim.db")
}

/// プロセス番号が再利用されても前の実行のDBを開かないように、`dir` が残っていれば削除する。削除に失敗したら panic する。
fn remove_leftover(dir: &Path) {
    match std::fs::remove_dir_all(dir) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => panic!("cannot remove {}: {error}", dir.display()),
    }
}

fn with_interaction<R>(
    view: &Entity<PlayView>,
    cx: &App,
    f: impl FnOnce(&Interaction<'_>) -> R,
) -> R {
    let view = view.read(cx);
    let interaction = view
        .cards()
        .interaction(view.session().expect("a game has started"));
    f(&interaction)
}

/// 選べる操作か。`Interaction::operable` は `with_interaction` の高階の寿命を満たさない。
fn operable(interaction: &Interaction<'_>) -> bool {
    interaction.operable()
}

fn last_action(view: &Entity<PlayView>, cx: &App) -> Option<Action> {
    let session = view.read(cx).session()?;
    session.steps().last().and_then(|step| step.action)
}

fn steps(view: &Entity<PlayView>, cx: &App) -> usize {
    view.read(cx).session().map_or(0, cardsim_app::Session::len)
}

/// 人間の席の1手。
/// マリガンは交換なし、選ぶ段階は最初の選択肢、それ以外は `main` が決める。
/// `main` が `None` ならターン終了。
fn human_move(
    view: &Entity<PlayView>,
    cx: &mut App,
    main: impl Fn(&Interaction<'_>) -> Option<Action>,
) {
    let (button, action) = with_interaction(view, cx, |interaction| {
        let buttons = interaction.buttons();
        if interaction.mulligan_seat().is_some() {
            return buttons
                .into_iter()
                .find(|(button, _)| *button == Button::Mulligan)
                .map(|(button, action)| (Some(button), action))
                .expect("the mulligan button");
        }
        if let Some((button, action)) = buttons
            .iter()
            .find(|(button, _)| matches!(button, Button::Mode(_) | Button::FuseDone))
        {
            return (Some(*button), *action);
        }
        let picks: Vec<Action> = interaction
            .actions(cardsim_app::Labels::JA)
            .into_iter()
            .map(|entry| entry.action)
            .filter(|action| matches!(action, Action::Choose(_)))
            .collect();
        if let Some(&pick) = picks.first() {
            return (None, Some(pick));
        }
        match main(interaction) {
            Some(action) => (None, Some(action)),
            None => (Some(Button::EndTurn), Some(Action::EndTurn)),
        }
    });
    view.update(cx, |view, cx| match button {
        Some(button) => view.press_button(button, action, cx),
        None => view.press_action(action.expect("an action"), cx),
    });
}

/// 人間が両方の席を操作する対局を `until` が成り立つまで進める。`main` が自分の番の手を選ぶ。
fn advance(
    view: &Entity<PlayView>,
    window: &mut Window,
    cx: &mut App,
    main: impl Fn(&Interaction<'_>) -> Option<Action>,
    until: impl Fn(&Interaction<'_>) -> bool,
) {
    for _ in 0..400 {
        if with_interaction(view, cx, |interaction| until(interaction)) {
            window.render_frame(cx);
            return;
        }
        assert!(
            !view.read(cx).session().unwrap().is_over(),
            "the game ended before the scene"
        );
        human_move(view, cx, &main);
    }
    panic!("the scene did not come in 400 moves");
}

/// 画面の状態が `until` を満たすまで、人間が両方の席を操作する対局を進める。
fn advance_board(
    view: &Entity<PlayView>,
    window: &mut Window,
    cx: &mut App,
    main: impl Fn(&Interaction<'_>) -> Option<Action>,
    until: impl Fn(&cardsim_gui_play::PlayScreen) -> bool,
) {
    for _ in 0..400 {
        if until(&view.read(cx).screen().expect("a game has started")) {
            window.render_frame(cx);
            return;
        }
        assert!(
            !view.read(cx).session().unwrap().is_over(),
            "the game ended before the scene"
        );
        human_move(view, cx, &main);
    }
    panic!("the scene did not come in 400 moves");
}

/// 手札のフォロワー・スペルをプレイする行動。無ければ `None`。
fn first_play(interaction: &Interaction<'_>) -> Option<Action> {
    interaction
        .actions(cardsim_app::Labels::JA)
        .into_iter()
        .map(|entry| entry.action)
        .find(|action| matches!(action, Action::Play { .. }))
}

fn hand_card_to_play(interaction: &Interaction<'_>) -> Option<Zone> {
    first_play(interaction).and_then(|action| interaction.source(action))
}

#[gpui_kit::test]
fn the_mulligan_swipes_cards_and_confirms_the_swap(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let (handle, view) = open(
        cx,
        Arc::new(cards),
        common::test_decks(),
        config(Humans::Both),
    );
    cx.update_window(handle, |_, window, cx| {
        window.click(ids::PLAY_START, cx);
        window.render_frame(cx);
        let card = |column| board_ids::mulligan_card(Seat::First, column);
        let first_hand = view
            .read(cx)
            .screen()
            .unwrap()
            .board
            .seat(Seat::First)
            .hand_card(0)
            .expect("a face-up hand card")
            .name
            .clone();
        // 押しただけなら、カードの詳細を出して段を変えない。
        window.click(card(0), cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).info_card_name(), Some(first_hand.as_str()));
        assert_eq!(window.find(card(0)).selected(), Some(false));
        let swipe = |window: &mut Window, column, by: f32, cx: &mut App| {
            let from = window.find(card(column)).bounds().center();
            window.drag(from, from + point(px(0.), px(by)), cx);
            window.render_frame(cx);
        };
        swipe(window, 0, -160., cx);
        swipe(window, 2, -160., cx);
        assert_eq!(window.find(card(0)).selected(), Some(true));
        assert_eq!(window.find(card(1)).selected(), Some(false));
        assert_eq!(window.find(card(2)).selected(), Some(true));
        // 下へ払うと残す段に戻る。
        swipe(window, 2, 160., cx);
        assert_eq!(window.find(card(2)).selected(), Some(false));
        window.click(ids::play_button(Button::Mulligan), cx);
        assert_eq!(
            last_action(&view, cx),
            Some(Action::Mulligan { swap: 0b0001 })
        );
        window.render_frame(cx);
        assert_eq!(
            window.find(ids::PLAY_PHASE).value(),
            Some("マリガン（後攻）")
        );
    })
    .unwrap();
}

/// 手札はつかんで場へ落としたときだけプレイする。クリックで選んで場をクリックすると、選択が外れるだけ。
#[gpui_kit::test]
fn clicking_a_hand_card_and_then_the_field_only_clears_the_selection(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let (handle, view) = open(
        cx,
        Arc::new(cards),
        common::test_decks(),
        config(Humans::Both),
    );
    cx.update_window(handle, |_, window, cx| {
        window.click(ids::PLAY_START, cx);
        advance(
            &view,
            window,
            cx,
            |_| None,
            |i| hand_card_to_play(i).is_some(),
        );
        let (from, seat) = with_interaction(&view, cx, |i| {
            (hand_card_to_play(i).unwrap(), i.acting().unwrap())
        });
        let before = steps(&view, cx);
        window.click(board_ids::zone(from), cx);
        window.render_frame(cx);
        assert_eq!(window.find(board_ids::zone(from)).selected(), Some(true));
        let screen = view.read(cx).screen().unwrap();
        assert!(screen.targets.is_empty(), "a click aims at nothing");
        assert!(window.try_find(ids::play_action(0)).is_some());
        // Esc で選び直せる。
        window.press("escape", cx);
        window.render_frame(cx);
        assert_eq!(window.find(board_ids::zone(from)).selected(), Some(false));
        window.click(board_ids::zone(from), cx);
        window.click(board_ids::field(seat), cx);
        assert_eq!(steps(&view, cx), before);
        assert_eq!(view.read(cx).screen().unwrap().selected, None);
    })
    .unwrap();
}

/// 攻撃できる場のカードを選び、相手の場の行の空いた所をクリックすると選択が解ける。
#[gpui_kit::test]
fn pressing_an_empty_field_row_clears_the_selection(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let (handle, view) = open(
        cx,
        Arc::new(cards),
        common::test_decks(),
        config(Humans::Both),
    );
    cx.update_window(handle, |_, window, cx| {
        window.click(ids::PLAY_START, cx);
        let attack = |i: &Interaction<'_>| {
            i.actions(cardsim_app::Labels::JA)
                .into_iter()
                .map(|entry| entry.action)
                .find(|action| {
                    matches!(
                        action,
                        Action::Attack {
                            target: Target::Leader,
                            ..
                        }
                    )
                })
        };
        advance(&view, window, cx, first_play, |i| attack(i).is_some());
        let (from, onto) = with_interaction(&view, cx, |i| {
            let action = attack(i).unwrap();
            (i.source(action).unwrap(), i.destination(action).unwrap())
        });
        window.click(board_ids::zone(from), cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).screen().unwrap().selected, Some(from));
        // 相手の場の行の、カードのない左上をクリックする。
        window.click_at(board_ids::field(onto.seat), point(px(2.), px(2.)), cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).screen().unwrap().selected, None);
    })
    .unwrap();
}

/// 手札のカードを選んで中央の盤面の欄の空いた所をクリックすると、選択は解けて詳細は残る。
#[gpui_kit::test]
fn pressing_the_empty_board_area_clears_the_selection_but_keeps_the_card_info(
    cx: &mut TestAppContext,
) {
    let cards = common::test_cards();
    let (handle, view) = open(
        cx,
        Arc::new(cards),
        common::test_decks(),
        config(Humans::Both),
    );
    cx.update_window(handle, |_, window, cx| {
        window.click(ids::PLAY_START, cx);
        advance(
            &view,
            window,
            cx,
            |_| None,
            |i| hand_card_to_play(i).is_some(),
        );
        let from = with_interaction(&view, cx, hand_card_to_play).unwrap();
        let cardsim_app::Place::Hand(slot) = from.place else {
            panic!("a hand card");
        };
        let name = view
            .read(cx)
            .screen()
            .unwrap()
            .board
            .seat(from.seat)
            .hand_card(slot)
            .expect("a face-up hand card")
            .name
            .clone();
        window.click(board_ids::zone(from), cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).screen().unwrap().selected, Some(from));
        assert_eq!(view.read(cx).info_card_name(), Some(name.as_str()));
        // 中央の盤面の欄の、カードと行の外（行と行の間）をクリックする。
        window.click(board_ids::PLAY_FIELD_GAP, cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).screen().unwrap().selected, None);
        assert_eq!(view.read(cx).info_card_name(), Some(name.as_str()));
    })
    .unwrap();
}

/// 手札のカードを選んだまま、左の欄や下のパネルをクリックしても選択は残る。
#[gpui_kit::test]
fn pressing_the_side_panels_keeps_the_selection(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let (handle, view) = open(
        cx,
        Arc::new(cards),
        common::test_decks(),
        config(Humans::Both),
    );
    cx.update_window(handle, |_, window, cx| {
        window.click(ids::PLAY_START, cx);
        advance(
            &view,
            window,
            cx,
            |_| None,
            |i| hand_card_to_play(i).is_some(),
        );
        let from = with_interaction(&view, cx, hand_card_to_play).unwrap();
        window.click(board_ids::zone(from), cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).screen().unwrap().selected, Some(from));
        window.click(ids::play_tab(0), cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).screen().unwrap().selected, Some(from));
        window.click(ids::PLAY_THOUGHT, cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).screen().unwrap().selected, Some(from));
    })
    .unwrap();
}

/// マウスを載せただけではカード情報の欄は変わらず、クリックするとそのカードが出る。
#[gpui_kit::test]
fn hovering_a_card_does_not_change_the_card_info(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let (handle, view) = open(
        cx,
        Arc::new(cards),
        common::test_decks(),
        config(Humans::Both),
    );
    cx.update_window(handle, |_, window, cx| {
        window.click(ids::PLAY_START, cx);
        advance_board(&view, window, cx, first_play, |screen| {
            let me = screen.bottom.index();
            !screen.plays[me].is_empty()
                && !screen.board.seat(screen.bottom).board.is_empty()
                && screen.board.seat(screen.bottom).hand_card(0).is_some()
        });
        let screen = view.read(cx).screen().unwrap();
        let me = screen.bottom;
        let board = screen.board.seat(me).board[0].clone();
        let hand = screen.board.seat(me).hand_card(0).unwrap().clone();
        // 場のカード・表向きの手札・左の一覧の行のどれも、載せただけでは出ない。
        for id in [
            board_ids::board(me, board.slot),
            board_ids::hand(me, 0),
            ids::play_list_row(0),
        ] {
            window.hover(id, cx);
            window.render_frame(cx);
            assert_eq!(view.read(cx).info_card_name(), None);
        }
        // クリックした後に別のカードへ載せても、クリックしたカードのまま。
        window.click(board_ids::hand(me, 0), cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).info_card_name(), Some(hand.name.as_str()));
        window.hover(board_ids::board(me, board.slot), cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).info_card_name(), Some(hand.name.as_str()));
        window.hover(ids::play_list_row(0), cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).info_card_name(), Some(hand.name.as_str()));
    })
    .unwrap();
}

/// 場のカード（どちらの席でも）、表向きの手札、左の一覧の行をクリックすると、その名前がカード情報の欄に出る。
#[gpui_kit::test]
fn pressing_a_card_shows_its_detail(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let (handle, view) = open(
        cx,
        Arc::new(cards),
        common::test_decks(),
        config(Humans::Both),
    );
    cx.update_window(handle, |_, window, cx| {
        window.click(ids::PLAY_START, cx);
        advance_board(&view, window, cx, first_play, |screen| {
            let me = screen.bottom.index();
            !screen.plays[me].is_empty()
                && !screen.board.seat(Seat::First).board.is_empty()
                && !screen.board.seat(Seat::Second).board.is_empty()
                && screen.board.seat(screen.bottom).hand_card(0).is_some()
        });
        let screen = view.read(cx).screen().unwrap();
        let me = screen.bottom;
        let opponent = me.other();
        let opponent_card = screen.board.seat(opponent).board[0].clone();
        window.click(board_ids::board(opponent, opponent_card.slot), cx);
        window.render_frame(cx);
        assert_eq!(
            view.read(cx).info_card_name(),
            Some(opponent_card.name.as_str())
        );
        let own_card = screen.board.seat(me).board[0].clone();
        window.click(board_ids::board(me, own_card.slot), cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).info_card_name(), Some(own_card.name.as_str()));
        let hand = screen.board.seat(me).hand_card(0).unwrap().clone();
        window.click(board_ids::hand(me, 0), cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).info_card_name(), Some(hand.name.as_str()));
        // 左の一覧（自分のプレイ）の行。
        window.click(ids::play_tab(0), cx);
        window.render_frame(cx);
        let played = view.read(cx).screen().unwrap().plays[me.index()][0]
            .card
            .name
            .clone();
        window.click(ids::play_list_row(0), cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).info_card_name(), Some(played.as_str()));
    })
    .unwrap();
}

/// 選べないカードをクリックすると、詳細と読んでいる印がそのカードへ移り、選んでいたカードは外れる。リーダーでは何も変わらない。
#[gpui_kit::test]
fn pressing_an_unselectable_card_reads_it_and_drops_the_selection(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let (handle, view) = open(
        cx,
        Arc::new(cards),
        common::test_decks(),
        config(Humans::Both),
    );
    cx.update_window(handle, |_, window, cx| {
        window.click(ids::PLAY_START, cx);
        advance_board(&view, window, cx, first_play, |screen| {
            !screen.board.seat(screen.bottom.other()).board.is_empty()
                && screen.board.seat(screen.bottom.other()).hand_len > 0
                && screen
                    .sources
                    .iter()
                    .any(|zone| matches!(zone.place, cardsim_app::Place::Hand(_)))
        });
        let (from, board_zone) = {
            let screen = view.read(cx).screen().unwrap();
            let board_zones: Vec<Zone> = [Seat::First, Seat::Second]
                .into_iter()
                .flat_map(|seat| {
                    screen
                        .board
                        .seat(seat)
                        .board
                        .iter()
                        .map(move |card| Zone::board(seat, card.slot))
                        .collect::<Vec<_>>()
                })
                .collect();
            with_interaction(&view, cx, |i| {
                let sources = i.sources();
                let hands = sources
                    .iter()
                    .copied()
                    .filter(|zone| matches!(zone.place, Place::Hand(_)));
                for from in hands {
                    let targets = i.drop_targets(from);
                    if let Some(&zone) = board_zones
                        .iter()
                        .find(|zone| !sources.contains(zone) && !targets.contains(zone))
                    {
                        return (from, zone);
                    }
                }
                panic!("no unselectable board card");
            })
        };
        let (board_seat, board_slot) = match board_zone.place {
            Place::Board(slot) => (board_zone.seat, slot),
            _ => unreachable!("a board zone"),
        };
        let board_card = view
            .read(cx)
            .screen()
            .unwrap()
            .board
            .seat(board_seat)
            .board_card(board_slot)
            .expect("a board card")
            .clone();
        window.click(board_ids::zone(from), cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).screen().unwrap().selected, Some(from));
        let before = steps(&view, cx);
        window.click(board_ids::board(board_seat, board_slot), cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).screen().unwrap().selected, None);
        // 前に選んでいたカードの行き先を続けて押しても、そのカードは動かない。
        window.click(board_ids::field(from.seat), cx);
        window.render_frame(cx);
        assert_eq!(steps(&view, cx), before);
        window.click(board_ids::zone(from), cx);
        window.click(board_ids::board(board_seat, board_slot), cx);
        assert_eq!(
            view.read(cx).info_card_name(),
            Some(board_card.name.as_str())
        );
        window.click(board_ids::zone(from), cx);
        window.render_frame(cx);
        // リーダーをクリックしても選択は変わらず、詳細も変えない。
        let leader_zone = with_interaction(&view, cx, |i| {
            let targets = i.drop_targets(from);
            [Seat::First, Seat::Second]
                .into_iter()
                .map(Zone::leader)
                .find(|zone| !i.sources().contains(zone) && !targets.contains(zone))
                .expect("an unselectable leader")
        });
        let shown = view.read(cx).info_card_name().map(str::to_string);
        window.click(board_ids::leader(leader_zone.seat), cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).screen().unwrap().selected, Some(from));
        assert_eq!(view.read(cx).info_card_name(), shown.as_deref());
        // 選べない手札（表向きの手札）でも、詳細が替わって選択が外れる。
        let (hand_seat, hand_slot, hand_name) = {
            let screen = view.read(cx).screen().unwrap();
            let mut found = None;
            for seat in [Seat::First, Seat::Second] {
                let view_seat = screen.board.seat(seat);
                for slot in 0..view_seat.hand_len {
                    let Some(card) = view_seat.hand_card(slot) else {
                        continue;
                    };
                    let zone = Zone::hand(seat, slot);
                    let unselectable = with_interaction(&view, cx, |i| {
                        !i.sources().contains(&zone) && !i.drop_targets(from).contains(&zone)
                    });
                    if unselectable {
                        found = Some((seat, slot, card.name.clone()));
                        break;
                    }
                }
                if found.is_some() {
                    break;
                }
            }
            found.expect("a face-up hand card that cannot be selected")
        };
        window.click(board_ids::hand(hand_seat, hand_slot), cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).screen().unwrap().selected, None);
        assert_eq!(view.read(cx).info_card_name(), Some(hand_name.as_str()));
    })
    .unwrap();
}

/// 対象を選んでいる途中は、選べないカードと空いた所のクリック、`Escape` のどれでも、プレイする前の盤面に戻る。
/// カード情報は変わらず、読んでいる印も付かない。リーダーを押しても選び続ける。
#[gpui_kit::test]
fn pressing_a_dark_place_while_choosing_takes_the_play_back(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let session = session_of(&cards, &deck_of(cardsim_testcards::PICK_HAND_SPELL));
    let (handle, view) = open_with(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        Some(session),
    );
    cx.update_window(handle, |_, window, cx| {
        advance(
            &view,
            window,
            cx,
            |_| None,
            |i| hand_card_to_play(i).is_some(),
        );
        let play = with_interaction(&view, cx, |i| first_play(i).unwrap());
        view.update(cx, |view, cx| view.press_action(play, cx));
        window.render_frame(cx);
        // 自分の手札は選べて、相手の手札は選べない。
        let me = with_interaction(&view, cx, |i| i.acting().unwrap());
        let dark = Zone::hand(me.other(), 0);
        with_interaction(&view, cx, |i| {
            assert!(i.click(Zone::hand(me, 0)).is_some());
            assert!(i.click(dark).is_none());
        });
        let chosen = steps(&view, cx);
        let shown = view.read(cx).info_card_name().map(str::to_string);
        window.click(board_ids::leader(me), cx);
        window.render_frame(cx);
        assert_eq!(steps(&view, cx), chosen, "a leader keeps the choice");
        for way in ["card", "field", "escape"] {
            match way {
                "card" => window.click(board_ids::zone(dark), cx),
                "field" => window.click(board_ids::PLAY_FIELD_GAP, cx),
                _ => window.press("escape", cx),
            }
            window.render_frame(cx);
            assert_eq!(steps(&view, cx), chosen - 1, "{way} takes the play back");
            let screen = view.read(cx).screen().unwrap();
            assert_eq!(screen.selected, None, "{way}");
            assert_eq!(view.read(cx).info_card_name(), shown.as_deref(), "{way}");
            view.update(cx, |view, cx| view.press_action(play, cx));
            window.render_frame(cx);
            assert_eq!(steps(&view, cx), chosen, "the card can be played again");
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn dragging_plays_a_card_and_attacks_and_a_bad_drop_does_nothing(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let (handle, view) = open(
        cx,
        Arc::new(cards),
        common::test_decks(),
        config(Humans::Both),
    );
    cx.update_window(handle, |_, window, cx| {
        window.click(ids::PLAY_START, cx);
        advance(
            &view,
            window,
            cx,
            |_| None,
            |i| hand_card_to_play(i).is_some(),
        );
        let (from, seat) = with_interaction(&view, cx, |i| {
            (hand_card_to_play(i).unwrap(), i.acting().unwrap())
        });
        // 合法でない所（相手のリーダー）で離すと何も起きない。
        let before = steps(&view, cx);
        window.drag_to(board_ids::zone(from), board_ids::leader(seat.other()), cx);
        window.render_frame(cx);
        assert_eq!(steps(&view, cx), before);
        assert!(view.read(cx).screen().unwrap().targets.is_empty());
        // 場へ落とすとプレイする。
        window.drag_to(board_ids::zone(from), board_ids::field(seat), cx);
        assert_eq!(steps(&view, cx), before + 1);
        assert!(matches!(last_action(&view, cx), Some(Action::Play { .. })));

        // 攻撃できるユニットができるまで、フォロワーをプレイしながら進める。
        let attack = |i: &Interaction<'_>| {
            i.actions(cardsim_app::Labels::JA)
                .into_iter()
                .map(|e| e.action)
                .find(|a| {
                    matches!(
                        a,
                        Action::Attack {
                            target: Target::Leader,
                            ..
                        }
                    )
                })
        };
        advance(&view, window, cx, first_play, |i| attack(i).is_some());
        let (from, onto) = with_interaction(&view, cx, |i| {
            let action = attack(i).unwrap();
            (i.source(action).unwrap(), i.destination(action).unwrap())
        });
        let before = steps(&view, cx);
        assert_eq!(view.read(cx).screen().unwrap().attacker, None);
        window.drag_to(board_ids::zone(from), board_ids::zone(onto), cx);
        assert_eq!(view.read(cx).screen().unwrap().attacker, None);
        assert_eq!(steps(&view, cx), before + 1);
        assert!(matches!(
            last_action(&view, cx),
            Some(Action::Attack {
                target: Target::Leader,
                ..
            })
        ));
        let metrics = view.read(cx).metrics();
        assert!(metrics.drags.len() >= 3, "each drag is measured");
        assert!(metrics.drags.iter().all(|frames| !frames.is_empty()));
    })
    .unwrap();
}

/// 場のカードはつかんだときだけ攻撃の相手を示す。クリックで選んで相手をクリックしても攻撃しない [fact:screen.attack-lift]。
#[gpui_kit::test]
fn an_attack_is_aimed_by_dragging_and_never_by_clicking(cx: &mut TestAppContext) {
    let (handle, view) = open(
        cx,
        Arc::new(common::test_cards()),
        common::test_decks(),
        config(Humans::Both),
    );
    cx.update_window(handle, |_, window, cx| {
        window.click(ids::PLAY_START, cx);
        // 相手のフォロワーを攻撃できる場面まで、フォロワーを並べながら進める。
        let attack = |i: &Interaction<'_>| {
            i.actions(cardsim_app::Labels::JA)
                .into_iter()
                .map(|entry| entry.action)
                .find(|action| {
                    matches!(
                        action,
                        Action::Attack {
                            target: Target::Follower(_),
                            ..
                        }
                    )
                })
        };
        advance(&view, window, cx, first_play, |i| attack(i).is_some());
        let (from, onto) = with_interaction(&view, cx, |i| {
            let action = attack(i).unwrap();
            (i.source(action).unwrap(), i.destination(action).unwrap())
        });
        let before = steps(&view, cx);
        for target in [Zone::leader(onto.seat), onto] {
            window.click(board_ids::zone(from), cx);
            window.render_frame(cx);
            let screen = view.read(cx).screen().unwrap();
            assert_eq!(screen.selected, Some(from));
            assert_eq!(screen.attacker, None);
            assert!(screen.targets.is_empty(), "a click aims at nothing");
            window.click(board_ids::zone(target), cx);
            window.render_frame(cx);
            assert_eq!(steps(&view, cx), before, "{target:?}");
        }
        assert_eq!(view.read(cx).screen().unwrap().selected, None);

        let start = window.find(board_ids::zone(from)).bounds().center();
        let held = point(start.x + px(24.), start.y);
        window.pointer_move(start, None, cx);
        window.pointer_down(start, MouseButton::Left, cx);
        window.pointer_move(held, Some(MouseButton::Left), cx);
        let screen = view.read(cx).screen().unwrap();
        assert_eq!(screen.attacker, Some(from));
        assert!(screen.targets.contains(&onto));
        window.pointer_up(held, MouseButton::Left, cx);
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_held_drag_queues_no_work_beyond_the_blinking_targets(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let (handle, view) = open(
        cx,
        Arc::new(cards),
        common::test_decks(),
        config(Humans::Both),
    );
    cx.update_window(handle, |_, window, cx| {
        window.click(ids::PLAY_START, cx);
        advance(
            &view,
            window,
            cx,
            |_| None,
            |i| hand_card_to_play(i).is_some(),
        );
        let from = with_interaction(&view, cx, |i| hand_card_to_play(i).unwrap());
        let start = window.find(board_ids::zone(from)).bounds().center();
        // 手札のカードを押さえたまま、しきい値を越えて動かす。行き先も点滅する。
        window.pointer_move(start, None, cx);
        window.pointer_down(start, MouseButton::Left, cx);
        window.pointer_move(
            point(start.x + px(24.), start.y),
            Some(MouseButton::Left),
            cx,
        );
        assert!(cx.has_active_drag(), "the move starts the drag");
        // 前の入力が積んだ処理を消化してから、次のフレームの予約を確かめる。
        for _ in 0..3 {
            window.simulate_next_frame(cx);
            window.render_frame(cx);
        }
        // 点滅する行き先は毎フレーム描き直す予約を積む。ドラッグの絵は積まない。
        let blinking = view.read(cx).screen().expect("a game").targets.len();
        let queued = window.simulate_next_frame(cx);
        assert!(
            queued <= blinking,
            "a held drag queues no work beyond the blinking targets: {queued} > {blinking}"
        );
        window.pointer_up(point(start.x + px(24.), start.y), MouseButton::Left, cx);
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_target_is_chosen_by_clicking_it(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    // 対象を選ぶ場面のある最初の seed とデッキの組。
    let picks_a_zone = |i: &Interaction<'_>| {
        i.actions(cardsim_app::Labels::JA).iter().any(|e| {
            matches!(
                e.action,
                Action::Choose(Pick::Enemy(_) | Pick::Ally(_) | Pick::EnemyLeader)
            )
        })
    };
    let cards = Arc::new(cards);
    for seed in 1..20 {
        for (first, second) in [(0, 1), (1, 0)] {
            let mut config = config(Humans::Both);
            config.seed = seed;
            config.decks = [first, second];
            let (handle, view) = open(cx, cards.clone(), common::test_decks(), config);
            let found = cx
                .update_window(handle, |_, window, cx| {
                    window.click(ids::PLAY_START, cx);
                    for _ in 0..300 {
                        if with_interaction(&view, cx, picks_a_zone) {
                            break;
                        }
                        if view.read(cx).session().unwrap().is_over() {
                            return false;
                        }
                        human_move(&view, cx, first_play);
                    }
                    if !with_interaction(&view, cx, picks_a_zone) {
                        return false;
                    }
                    window.render_frame(cx);
                    let (action, zone) = with_interaction(&view, cx, |i| {
                        let action = i
                            .actions(cardsim_app::Labels::JA)
                            .into_iter()
                            .map(|e| e.action)
                            .find(|a| {
                                matches!(
                                    a,
                                    Action::Choose(
                                        Pick::Enemy(_) | Pick::Ally(_) | Pick::EnemyLeader
                                    )
                                )
                            })
                            .unwrap();
                        (action, i.highlight(action)[0])
                    });
                    let screen = view.read(cx).screen().unwrap();
                    assert!(screen.targets.contains(&zone), "the target is emphasized");
                    let expected = match zone.place {
                        cardsim_app::Place::Board(slot) => screen
                            .board
                            .seat(zone.seat)
                            .board_card(slot)
                            .map(|card| card.name.clone()),
                        cardsim_app::Place::Hand(slot) => screen
                            .board
                            .seat(zone.seat)
                            .hand_card(slot)
                            .map(|card| card.name.clone()),
                        cardsim_app::Place::Leader | cardsim_app::Place::Field => None,
                    };
                    window.click(board_ids::zone(zone), cx);
                    assert_eq!(last_action(&view, cx), Some(action));
                    // 手が確定する操作でも、クリックしたカードの詳細を出す。
                    assert_eq!(view.read(cx).info_card_name().map(str::to_string), expected);
                    true
                })
                .unwrap();
            if found {
                return;
            }
        }
    }
    panic!("no game picked a target");
}

/// 【モード】のスペルだけのデッキ（40枚）の対局。
/// デッキの規則に合わないので、開始画面の検査を通さずにセッションを作る。
fn mode_session(cards: &Cards) -> Session {
    session_of(cards, &mode_deck())
}

/// 両者が `deck` を使う、人どうしの対局。
fn session_of(cards: &Cards, deck: &DeckFile) -> Session {
    let setup = cardsim_app::GameSetup::new(
        7,
        [deck.deck_list().expand(), deck.deck_list().expand()],
        [
            cardsim_app::deck_player(deck, "human"),
            cardsim_app::deck_player(deck, "human"),
        ],
    );
    Session::start(cards, setup).expect("the deck starts a game")
}

#[gpui_kit::test]
fn a_mode_is_chosen_on_the_board(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let session = mode_session(&cards);
    let (handle, view) = open_with(
        cx,
        cards.clone(),
        common::test_decks(),
        config(Humans::Both),
        Some(session),
    );
    cx.update_window(handle, |_, window, cx| {
        advance(
            &view,
            window,
            cx,
            |_| None,
            |i| i.acting() == Some(Seat::First) && hand_card_to_play(i).is_some(),
        );
        let (from, seat) = with_interaction(&view, cx, |i| {
            (hand_card_to_play(i).unwrap(), i.acting().unwrap())
        });
        window.drag_to(board_ids::zone(from), board_ids::field(seat), cx);
        window.render_frame(cx);
        let screen = view.read(cx).screen().unwrap();
        let prompt = screen.mode.clone().expect("the mode prompt");
        assert_eq!(prompt.modes.len(), 2);
        assert_eq!(prompt.count, 1);
        let label = window
            .find(board_ids::mode(1))
            .label()
            .map(str::to_string)
            .unwrap();
        assert_eq!(label, "リーダーを打つ");
        window.click(board_ids::mode(1), cx);
        assert_eq!(
            view.read(cx)
                .session()
                .unwrap()
                .steps()
                .iter()
                .rev()
                .find_map(|step| match step.action {
                    Some(Action::Choose(pick)) => Some(pick),
                    _ => None,
                }),
            Some(Pick::Mode(1))
        );
    })
    .unwrap();
}

/// 同じ名前のカードを2枚プレイした一覧でも、行の id は重ならない。
#[gpui_kit::test]
fn list_rows_of_the_same_card_have_unique_ids(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    // 同じカードだけのデッキで、同じ名前を2回プレイする。
    let deck = DeckFile {
        header: Annotations::default(),
        format: None,
        class: Annotated::new(cardsim_app::Class::Sword),
        deck: DeckBody {
            name: Some(Annotated::new("one card".to_string())),
            cards: vec![Annotated::new(CardEntry {
                id: CardId::new(101),
                count: 40,
            })],
        },
    };
    let setup = cardsim_app::GameSetup::new(
        7,
        [deck.deck_list().expand(), deck.deck_list().expand()],
        [
            cardsim_app::deck_player(&deck, "human"),
            cardsim_app::deck_player(&deck, "human"),
        ],
    );
    let session = Session::start(&cards, setup).expect("a game with one card");
    let expected = cards
        .catalog()
        .get(cardsim_app::CardId::new(101))
        .expect("the card")
        .def
        .name
        .clone();
    let (handle, view) = open_with(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        Some(session),
    );
    cx.update_window(handle, |_, window, cx| {
        for _ in 0..400 {
            if view.read(cx).screen().unwrap().plays[Seat::First.index()].len() >= 2 {
                break;
            }
            assert!(
                !view.read(cx).session().unwrap().is_over(),
                "the game ended before two plays"
            );
            human_move(&view, cx, first_play);
        }
        window.render_frame(cx);
        let names: Vec<String> = view.read(cx).screen().unwrap().plays[Seat::First.index()]
            .iter()
            .take(2)
            .map(|played| played.card.name.clone())
            .collect();
        assert_eq!(names, [expected.clone(), expected.clone()]);
        // `find` は同じ id が2つあればパニックする。行の番号で分かれている。
        assert_eq!(
            window.find(ids::play_list_row(0)).label(),
            Some(expected.as_str())
        );
        assert_eq!(
            window.find(ids::play_list_row(1)).label(),
            Some(expected.as_str())
        );
        // 行の中のターン・コスト・名前は横に並ぶ（縦に積まれていない）。
        for index in 0..2 {
            let row = window.find(ids::play_list_row(index));
            assert!(
                row.bounds().size.height < px(40.),
                "row {index} stacks its items: {:?}",
                row.bounds()
            );
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_opponent_moves_by_itself_after_the_gap(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let mut config = config(Humans::First);
    config.gap = Gap::Normal;
    let (handle, view) = open(cx, Arc::new(cards), common::test_decks(), config);
    cx.update_window(handle, |_, window, cx| {
        window.click(ids::PLAY_START, cx);
        window.click(ids::play_button(Button::Mulligan), cx);
        assert!(
            view.read(cx).thinking(),
            "the agent's mulligan is scheduled"
        );
        window.render_frame(cx);
        // マリガンの間は、相手が考えているかを出さない。
        assert_eq!(
            window.find(ids::PLAY_STATUS).value(),
            Some("戻すカードを選んでいます")
        );
    })
    .unwrap();
    // 計算が終わっても、手と手の間が過ぎるまで選んだ手は盤面に適用されない。
    cx.run_until_parked();
    let waiting = cx.update(|cx| steps(&view, cx));
    assert_eq!(waiting, 2);
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| steps(&view, cx)), 2, "still inside the gap");
    cx.executor().advance_clock(Duration::from_millis(20));
    cx.run_until_parked();
    let after = cx.update(|cx| steps(&view, cx));
    assert_eq!(after, 3, "the agent's mulligan");

    cx.update_window(handle, |_, window, cx| {
        assert!(with_interaction(&view, cx, operable));
        window.click(ids::play_button(Button::EndTurn), cx);
        assert!(view.read(cx).thinking());
    })
    .unwrap();
    // 相手のターンが終わるまで、手と手の間ごとに1手ずつ進む。選択の途中の盤面は1手に数えない。
    let moves = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let session = view.read(cx).session().expect("a game");
            MoveList::of(session, session.visibility(false))
                .moves()
                .len()
        })
    };
    let ended = moves(cx);
    let mut played = ended;
    for _ in 0..200 {
        cx.executor().advance_clock(NORMAL_GAP);
        cx.run_until_parked();
        let now = moves(cx);
        assert!(now <= played + 1, "one move per gap: {played} -> {now}");
        played = now;
        if cx.update(|cx| with_interaction(&view, cx, operable)) {
            break;
        }
    }
    let operable = cx.update(|cx| with_interaction(&view, cx, operable));
    assert!(operable, "the turn came back");
    assert!(played > ended, "the agent made its moves");
    let agent_ms = cx.update(|cx| view.read(cx).metrics().agent_ms);
    assert!(!agent_ms.is_empty());
}

/// 考えている途中で後ろに回した対局の手は、新しいタブで始めた対局の手にも計測にもならない。
#[gpui_kit::test]
fn a_move_of_a_game_left_behind_does_not_reach_the_next_one(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let mut config = config(Humans::First);
    config.gap = Gap::Normal;
    let opened = open_shell(
        cx,
        Arc::new(cards),
        common::test_decks(),
        config,
        None,
        None,
    );
    let handle = opened.handle;
    let view = opened.view.clone();
    cx.update_window(handle, |_, window, cx| {
        window.click(ids::PLAY_START, cx);
        window.click(ids::play_button(Button::Mulligan), cx);
        assert!(view.read(cx).thinking());
    })
    .unwrap();
    // 「新しい対局」のタブは今の更新を終えてから足すので、更新を分ける。
    cx.update_window(handle, |_, window, cx| {
        window.click(ids::PLAY_NEW, cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(ids::PLAY_START, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.executor().advance_clock(NORMAL_GAP);
    cx.run_until_parked();
    cx.update(|cx| {
        let front = opened.tabs.read(cx).front_view();
        assert_eq!(steps(front, cx), 1, "the next game has not moved");
        assert!(front.read(cx).metrics().agent_ms.is_empty());
    });
}

/// 相手の手札は裏向きのまま。
/// 手札にしか無いカードの名前は画面の文字にも観測用の木構造にも含まれない。
/// 開発用の切り替えで表にしたときだけ出る。
#[gpui_kit::test]
fn the_opponent_hand_stays_face_down(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let cards = Arc::new(cards);
    let (handle, view) = open(
        cx,
        cards.clone(),
        common::test_decks(),
        config(Humans::First),
    );
    let name = |card: cardsim_app::CardId| {
        cards
            .catalog()
            .get(card)
            .map(|meta| meta.def.name.clone())
            .unwrap_or_default()
    };
    cx.update_window(handle, |_, window, cx| window.click(ids::PLAY_START, cx))
        .unwrap();
    let mut checked = 0;
    for _turn in 0..6 {
        // 人間の番：マリガンかターン終了。
        cx.update_window(handle, |_, _, cx| {
            if with_interaction(&view, cx, operable) {
                human_move(&view, cx, |_| None);
            }
        })
        .unwrap();
        for _ in 0..200 {
            cx.run_until_parked();
            if cx.update(|cx| {
                view.read(cx).session().unwrap().is_over() || with_interaction(&view, cx, operable)
            }) {
                break;
            }
        }
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let session = view.read(cx).session().unwrap();
            // 公開情報として、両者の場にあったカードの名前と文面、プレイしたカードを含む行動の説明、表の自分の手札にある名前を集める。
            // 同じ名前のカードは両方のデッキに入りうる。
            // 手札から選ぶ行動の説明は選んだ手札のカードを名指しするので除く。
            let mut public: Vec<String> = Vec::new();
            for (index, step) in session.steps().iter().enumerate() {
                if let Some(action) = step.action
                    && !matches!(action, Action::Choose(Pick::Hand(_)))
                {
                    let before = &session.steps()[index.saturating_sub(1)].game;
                    public.push(cardsim_app::describe_action(
                        before,
                        cards.catalog(),
                        action,
                        cardsim_app::Locale::Ja,
                    ));
                }
                for seat in [Seat::First, Seat::Second] {
                    for unit in &step.game.player(seat).board {
                        public.push(name(unit.card));
                        if let Some(meta) = cards.catalog().get(unit.card) {
                            public.push(meta.text.display());
                            public.extend(meta.evo_text.as_ref().map(|text| text.display()));
                        }
                    }
                }
            }
            let own_hand = &session.game().player(Seat::First).hand;
            public.extend(own_hand.iter().map(|card| name(card.card())));
            let hidden: Vec<String> = session
                .game()
                .player(Seat::Second)
                .hand
                .iter()
                .map(|card| name(card.card()))
                .filter(|card| !public.iter().any(|text| text.contains(card.as_str())))
                .collect();
            let hand = session.game().player(Seat::Second).hand.len();
            for slot in 0..hand {
                assert_eq!(
                    window.find(board_ids::hand(Seat::Second, slot)).label(),
                    Some("SV:WB")
                );
            }
            let mut shown = view.read(cx).screen().unwrap().texts();
            for snapshot in gpui_kit::base::test_support::snapshots(window) {
                shown.extend(snapshot.label().map(str::to_string));
                shown.extend(snapshot.value().map(str::to_string));
            }
            for card in &hidden {
                for text in &shown {
                    assert!(
                        !text.contains(card.as_str()),
                        "{text:?} names {card}, which is only in the opponent's face-down hand"
                    );
                }
            }
            checked += hidden.len();
            // 手札を表にする設定では名前が含まれることも確かめ、名前の検出漏れでテストが通るのを防ぐ。
            if let Some(card) = hidden.first() {
                window.click(ids::PLAY_TOGGLE_HIDDEN, cx);
                window.render_frame(cx);
                let shown = view.read(cx).screen().unwrap().texts();
                assert!(shown.iter().any(|text| text.contains(card.as_str())));
                window.press("h", cx);
                assert!(!view.read(cx).show_hidden());
            }
        })
        .unwrap();
        if cx.update(|cx| view.read(cx).session().unwrap().is_over()) {
            break;
        }
    }
    assert!(
        checked > 0,
        "some card stayed hidden in the opponent's hand"
    );
}

/// `Agent` どうしの対局を記録し、途中のメインフェーズの盤面を選ぶ。書き出した `.kamo` のパスも返す。
fn recorded_game(cards: &Cards, decks: &[StoredDeck]) -> (PathBuf, usize, cardsim_core::Game) {
    let first = &decks[0].file;
    let second = &decks[1].file;
    let setup = cardsim_app::GameSetup::new(
        7,
        [first.deck_list().expand(), second.deck_list().expand()],
        [
            cardsim_app::deck_player(first, "greedy"),
            cardsim_app::deck_player(second, "greedy"),
        ],
    );
    let mut session = Session::start(cards, setup).expect("the decks are valid");
    let mut greedy = common::greedy_agent(3);
    for _ in 0..60 {
        if session.is_over() || session.step_agent(cards, &mut greedy).is_none() {
            break;
        }
    }
    let step = (5..session.len().saturating_sub(1))
        .find(|&step| matches!(session.steps()[step].game.phase, Phase::Main(_)))
        .expect("a main phase in the middle of the game");
    let expected = session.steps()[step].game.clone();
    let index = RECORDED_GAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/tmp/gui-resume")
        .join(format!("{}-{index}", std::process::id()));
    remove_leftover(&dir);
    std::fs::create_dir_all(&dir).expect("a place to write");
    let mut store = UserStore::open(&dir.join("user").join("cardsim.db")).expect("the store opens");
    let id = session
        .save_record(cards, &mut store, None)
        .expect("the record writes");
    let path = dir.join("game.kamo");
    export_record(&store, id, &path).expect("the record exports");
    (path, step, expected)
}

/// `recorded_game` が作るディレクトリの番号。同時に走るテストでもぶつからない。
static RECORDED_GAMES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// 止まった記録を `--play --from` と同じ手順（再開してから新しい乱数で続ける）で開くと、止まった理由が画面に残る。
#[gpui_kit::test]
fn a_resumed_stopped_record_shows_the_stop_reason(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let decks = common::test_decks();
    let (path, _, _) = recorded_game(&cards, &decks);
    let mut record = cardsim_app::read_file(&path).expect("the record reads");
    let moves: Vec<usize> = record
        .body
        .iter()
        .enumerate()
        .filter(|(_, line)| line.row.is_move())
        .map(|(index, _)| index)
        .collect();
    let play = moves
        .iter()
        .copied()
        .find(|&index| matches!(record.body[index].row, Row::Play(_)))
        .expect("the game has a play");
    let card = match &record.body[play].row {
        Row::Play(play_row) => play_row.card,
        _ => unreachable!("the row is a play"),
    };
    // その手の位置を範囲の外にして、そこで再生が止まるようにする。
    record.body[play].row = Row::Play(cardsim_kamo::PlayRow {
        hand: Position::Index(99),
        card,
    });
    let stopped = path.with_file_name("stopped.kamo");
    cardsim_app::write_file(&stopped, &record).expect("the stopped record writes");

    let cards = Arc::new(cards);
    let mut resumed = Session::default();
    resumed
        .resume_file(&cards, &stopped, None, None, "greedy")
        .expect("the stopped board resumes");
    assert!(resumed.resume(5), "the stopped board starts a new random");
    let (handle, view) = open_with(cx, cards, decks, config(Humans::First), Some(resumed));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let screen = view.read(cx).screen().expect("the board");
        assert!(
            screen
                .texts()
                .iter()
                .any(|text| text.contains("そこで再生を止めた")),
            "{:?}",
            screen.texts()
        );
    })
    .unwrap();
    std::fs::remove_file(&stopped).ok();
}

/// 記録を開いただけの画面は、記録が持たない seed を出さない。
#[gpui_kit::test]
fn a_record_opened_for_reading_shows_no_seed(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let decks = common::test_decks();
    let (path, _, _) = recorded_game(&cards, &decks);
    let mut session = Session::default();
    session.open_file(&cards, &path).expect("the record opens");
    let cards = Arc::new(cards);
    let (handle, view) = open_with(cx, cards, decks, config(Humans::First), Some(session));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let screen = view.read(cx).screen().expect("the board");
        assert_eq!(screen.seed, None, "a record has no seed to show");
    })
    .unwrap();
    assert_eq!(
        drawn_value(cx, handle, ids::PLAY_SEED_VALUE),
        None,
        "a record has no seed to show"
    );
    std::fs::remove_file(&path).ok();
}

/// 記録から続けた画面は、続きの乱数の元にした seed を出す。
#[gpui_kit::test]
fn a_resumed_record_shows_the_seed_it_continues_with(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let decks = common::test_decks();
    let (path, step, _) = recorded_game(&cards, &decks);
    let cards = Arc::new(cards);
    let mut session = Session::default();
    session
        .resume_file(&cards, &path, Some(step), Some([false, false]), "random")
        .expect("the record resumes");
    assert!(session.resume(99), "the continued game starts a new random");
    let (handle, view) = open_with(cx, cards, decks, config(Humans::First), Some(session));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let screen = view.read(cx).screen().expect("the board");
        assert_eq!(screen.seed, Some(99));
    })
    .unwrap();
    assert_eq!(
        drawn_value(cx, handle, ids::PLAY_SEED_VALUE),
        Some("seed 99".to_string()),
        "the continued game shows the seed it draws from"
    );
    std::fs::remove_file(&path).ok();
}

/// 記録の指定した盤面から対局を再開でき、人間の着手後に相手のCPUも指せる。
#[gpui_kit::test]
fn a_resumed_record_starts_on_its_board_and_the_agent_continues(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let decks = common::test_decks();
    let (path, step, expected) = recorded_game(&cards, &decks);
    let Phase::Main(acting) = expected.phase else {
        panic!("the recorded step is in a main phase");
    };
    let cards = Arc::new(cards);
    let mut resumed = Session::default();
    resumed
        .resume_file(&cards, &path, Some(step), None, "greedy")
        .expect("continue the record");
    assert!(resumed.resume(5), "the continued game starts a new random");
    let (handle, view) = open_with(cx, cards, decks, config(Humans::First), Some(resumed));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            view.read(cx).session().is_some(),
            "the setup screen is skipped"
        );
        let session = view.read(cx).session().expect("the resumed game");
        assert_eq!(session.len(), step + 1);
        assert_eq!(session.current(), step);
        assert!(session.is_human(acting), "the acting seat is human");
        let screen = view.read(cx).screen().expect("the board");
        let turn = expected.player(acting).turns_taken;
        assert_eq!(screen.board.turn, turn);
        let seat = screen.board.seat(acting);
        assert!(seat.active, "the acting seat has the turn");
        assert_eq!(seat.life, expected.player(acting).life);
        assert_eq!(seat.max_life, expected.player(acting).max_life);
        let texts = screen.texts();
        assert!(
            texts
                .iter()
                .any(|text| text.starts_with(&format!("ターン {turn}"))),
            "{texts:?}"
        );
        assert!(
            texts.contains(&format!(
                "体力 {}/{}",
                expected.player(acting).life,
                expected.player(acting).max_life
            )),
            "{texts:?}"
        );
        // 人間がターンを終えると、相手のCPUが指し始める。
        window.click(ids::play_button(Button::EndTurn), cx);
        assert!(view.read(cx).thinking());
    })
    .unwrap();
    for _ in 0..50 {
        cx.run_until_parked();
        if cx.update(|cx| {
            view.read(cx)
                .session()
                .is_some_and(|session| session.len() > step + 1)
        }) {
            break;
        }
    }
    let len = cx.update(|cx| view.read(cx).session().expect("the game").len());
    assert!(len > step + 1, "the opponent made its move");
}

/// 開始画面のデッキを利用者のDBに入れ、DBの版のIDを指すようにする。
fn stored_test_decks(db: &Path) -> Vec<StoredDeck> {
    let mut decks = common::test_decks();
    let mut store = UserStore::open(db).expect("the store opens");
    let format = Format::rotation(Environment::new(10, 0));
    for deck in &mut decks {
        let cards: Vec<CardEntry> = deck.file.deck.cards.iter().map(|card| card.value).collect();
        let name = deck.name().to_string();
        let class = deck.file.class();
        let id = {
            let mut write = store.write().expect("the write starts");
            let id = write
                .insert_deck(&NewDeck {
                    name: &name,
                    class,
                    format,
                    cards: &cards,
                })
                .expect("the deck is inserted");
            write.commit().expect("the write commits");
            id
        };
        let stored = store.deck(id).expect("the deck reads").expect("stored");
        deck.id = stored.id;
        deck.version_id = stored.version_id;
        deck.version_number = stored.version_number;
    }
    decks
}

#[gpui_kit::test]
fn the_game_is_saved_as_a_record(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let cards = Arc::new(cards);
    let db = unused_db();
    std::fs::create_dir_all(db.parent().expect("a directory")).expect("a place to write");
    let decks = stored_test_decks(&db);
    let versions = [decks[0].version_id, decks[1].version_id];
    let start = Config {
        decks: [decks[0].id.raw(), decks[1].id.raw()],
        ..config(Humans::Both)
    };
    let options = start.options(decks, None);
    let opened = common::open_play(cx, cards.clone(), options, None, db.clone(), None);
    let (handle, view) = (opened.handle, opened.view);
    cx.update_window(handle, |_, window, cx| {
        window.click(ids::PLAY_START, cx);
        window.click(ids::play_button(Button::Mulligan), cx);
        window.click(ids::play_button(Button::Mulligan), cx);
        window.click(ids::play_button(Button::EndTurn), cx);
        window.click(ids::PLAY_SAVE, cx);
        window.render_frame(cx);
        let notice = window
            .find(ids::PLAY_NOTICE)
            .value()
            .map(str::to_string)
            .unwrap();
        assert!(notice.starts_with("記録を保存した"), "{notice}");
        let id: cardsim_app::RecordId = notice
            .trim_start_matches("記録を保存した（ID ")
            .trim_end_matches('）')
            .parse()
            .expect("the notice names the record id");
        let session = view.read(cx).session().unwrap();
        let record = session.to_record(&cards).expect("a record");
        assert_eq!(cardsim_record::action_count(&record), session.len() - 1);
        // 記録は対局に使った環境を持つ。
        assert_eq!(record.format.value.environment, cards.data_environment());

        // 保存はDBの行に入り、原文はその場の記録の正規形。
        let store = UserStore::open(&db).expect("the store opens");
        let stored = store
            .record(id)
            .expect("the record reads")
            .expect("the saved record is in the store");
        assert_eq!(stored.text, cardsim_kamo::write_record(&record));
        // 保存した記録は、対局に選んだ2つのデッキの版を結ぶ。
        assert_eq!(
            stored.entry.deck_version_ids,
            [Some(versions[0]), Some(versions[1])]
        );
    })
    .unwrap();
}

/// 環境の外のカードを含むデッキでは対局を始めず、問題を知らせる [rule:deck.rotation]。
#[gpui_kit::test]
fn the_start_screen_refuses_a_deck_outside_the_environment(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let mut decks = common::test_decks();
    // トークンはどの弾にも属さず、環境の外。
    let outside = cardsim_testcards::TOKEN.raw();
    let deck = &mut decks[0].file;
    let last = deck.deck.cards.last_mut().expect("a deck has cards");
    *last = Annotated::new(CardEntry {
        id: CardId::new(outside),
        count: 1,
    });
    let (handle, view) = open(cx, cards, decks, config(Humans::Both));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(ids::PLAY_START, cx);
        window.render_frame(cx);
        assert!(view.read(cx).session().is_none(), "the game does not start");
        assert_eq!(window.find(ids::PLAY_START).disabled(), Some(true));
        assert_eq!(
            window.find(ids::play_judgment(0)).value(),
            Some("ロイヤル 使用不可 39／40枚")
        );
        assert_eq!(
            window.find(ids::PLAY_NOTICE).value(),
            Some("先攻のデッキを直すと始められます")
        );
    })
    .unwrap();
}

// ---- キャッシュを通した確かめ（子のビューが本当に描き直されるか） ----

/// 1フレーム描く。`render_frame` はキャッシュを捨てるので使わない。
fn draw(cx: &mut TestAppContext, handle: AnyWindowHandle) {
    cx.update_window(handle, |_, window, cx| {
        window.draw(cx).clear(cx);
    })
    .unwrap();
}

/// `zone` のカードをつかみ、離さずに少し動かす。
fn grab(cx: &mut TestAppContext, handle: AnyWindowHandle, zone: Zone) {
    cx.update_window(handle, |_, window, cx| {
        let start = window.find(board_ids::zone(zone)).bounds().center();
        let held = point(start.x + px(24.), start.y);
        window.pointer_move(start, None, cx);
        window.pointer_down(start, MouseButton::Left, cx);
        window.pointer_move(held, Some(MouseButton::Left), cx);
        assert!(cx.has_active_drag(), "the move starts the drag");
    })
    .unwrap();
}

/// 最後に描いたフレームの要素 `id` の中心でクリックし、次のフレームを描く。
/// 送信と描画を別の `App::update` に分けるのは、`cx.notify()` の効果が update の終わりに流れるため。
fn click_drawn(cx: &mut TestAppContext, handle: AnyWindowHandle, id: impl Into<ElementId>) {
    let id = id.into();
    cx.update_window(handle, |_, window, cx| {
        let at = window.find(id).bounds().center();
        window.dispatch_event(
            MouseMoveEvent {
                position: at,
                pressed_button: None,
                modifiers: window.modifiers(),
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(
            MouseDownEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: window.modifiers(),
                click_count: 1,
                first_mouse: false,
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(
            MouseUpEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: window.modifiers(),
                click_count: 1,
            }
            .to_platform_input(),
            cx,
        );
    })
    .unwrap();
    draw(cx, handle);
}

/// キーを送り、次のフレームを描く。
fn press_drawn(cx: &mut TestAppContext, handle: AnyWindowHandle, key: &'static str) {
    let keystroke = Keystroke::parse(key).expect("a key name");
    let released = keystroke.clone();
    cx.update_window(handle, |_, window, cx| {
        window.dispatch_event(
            KeyDownEvent {
                keystroke,
                is_held: false,
                prefer_character_input: false,
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(
            KeyUpEvent {
                keystroke: released,
            }
            .to_platform_input(),
            cx,
        );
    })
    .unwrap();
    draw(cx, handle);
}

fn metrics(cx: &TestAppContext, view: &Entity<PlayView>) -> Metrics {
    cx.update(|cx| view.read(cx).metrics())
}

fn drawn_value(
    cx: &mut TestAppContext,
    handle: AnyWindowHandle,
    id: impl Into<ElementId>,
) -> Option<String> {
    cx.update_window(handle, |_, window, _| {
        window.try_find(id)?.value().map(str::to_string)
    })
    .unwrap()
}

fn drawn_selected(
    cx: &mut TestAppContext,
    handle: AnyWindowHandle,
    id: impl Into<ElementId>,
) -> Option<bool> {
    cx.update_window(handle, |_, window, _| window.try_find(id)?.selected())
        .unwrap()
}

fn drawn_exists(
    cx: &mut TestAppContext,
    handle: AnyWindowHandle,
    id: impl Into<ElementId>,
) -> bool {
    cx.update_window(handle, |_, window, _| window.try_find(id).is_some())
        .unwrap()
}

/// 描いた一覧の行のラベル。`ids::play_list_row(i)` が無くなるまで読む。
fn drawn_list_labels(cx: &mut TestAppContext, handle: AnyWindowHandle) -> Vec<String> {
    cx.update_window(handle, |_, window, _| {
        let mut labels = Vec::new();
        for index in 0..64 {
            match window.try_find(ids::play_list_row(index)) {
                Some(row) => labels.push(row.label().unwrap_or_default().to_string()),
                None => break,
            }
        }
        labels
    })
    .unwrap()
}

/// 描いた行動の一覧のラベル。`ids::play_action(i)` が無くなるまで読む。
fn drawn_action_labels(cx: &mut TestAppContext, handle: AnyWindowHandle) -> Vec<String> {
    cx.update_window(handle, |_, window, _| {
        let mut labels = Vec::new();
        for index in 0..64 {
            match window.try_find(ids::play_action(index)) {
                Some(row) => labels.push(row.label().unwrap_or_default().to_string()),
                None => break,
            }
        }
        labels
    })
    .unwrap()
}

/// 点滅する場所 `zone` を含む段のビュー。
fn stage_of(zone: Zone) -> Panel {
    match zone.place {
        Place::Leader | Place::Hand(_) => Panel::Hand(zone.seat),
        Place::Board(_) | Place::Field => Panel::Field(zone.seat),
    }
}

/// 次のフレームの予約（ログの追従・点滅）を流してから、落ち着いたフレームを描く。
fn settle(cx: &mut TestAppContext, handle: AnyWindowHandle) {
    for _ in 0..5 {
        cx.update_window(handle, |_, window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
        })
        .unwrap();
    }
}

/// 両方の席を人間が指す対局を開き、マリガンを終えたところまで進める。
fn mulliganed(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<PlayView>) {
    let (handle, view) = open(
        cx,
        Arc::new(common::test_cards()),
        common::test_decks(),
        config(Humans::Both),
    );
    cx.update_window(handle, |_, window, cx| {
        window.click(ids::PLAY_START, cx);
        window.click(ids::play_button(Button::Mulligan), cx);
        window.render_frame(cx);
        window.click(ids::play_button(Button::Mulligan), cx);
    })
    .unwrap();
    settle(cx, handle);
    (handle, view)
}

/// 手を進めて、行き先のある札を選べる場面にする。
fn with_a_source(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<PlayView>) {
    let (handle, view) = mulliganed(cx);
    cx.update_window(handle, |_, window, cx| {
        advance_board(&view, window, cx, first_play, |screen| {
            screen.operable && !screen.sources.is_empty()
        });
    })
    .unwrap();
    settle(cx, handle);
    (handle, view)
}

/// リーダーを攻撃できるカードがあり、手札から場へ落とせるカードもある場面。攻撃できるカードの場所も返す。
fn with_an_attacker(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<PlayView>, Zone) {
    let (handle, view) = mulliganed(cx);
    let attacker = |screen: &cardsim_gui_play::PlayScreen| {
        let fields = [Zone::field(Seat::First), Zone::field(Seat::Second)];
        screen
            .drops
            .iter()
            .find(|(onto, _)| fields.contains(onto))?;
        let (_, froms) = screen
            .drops
            .iter()
            .find(|(onto, _)| onto.place == Place::Leader)?;
        froms.first().copied()
    };
    let from = cx
        .update_window(handle, |_, window, cx| {
            advance_board(&view, window, cx, first_play, |screen| {
                attacker(screen).is_some()
            });
            attacker(&view.read(cx).screen().unwrap()).unwrap()
        })
        .unwrap();
    settle(cx, handle);
    (handle, view, from)
}

/// ターン終了だけが合法手になると緑の枠が出る。ターン終了ボタンの大きさは変わらない。
#[gpui_kit::test]
fn the_end_turn_button_is_ready_only_when_no_other_move_is_left(cx: &mut TestAppContext) {
    let (handle, view) = with_a_source(cx);
    let end_turn = ids::play_button(Button::EndTurn);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let screen = view.read(cx).screen().expect("a game");
        assert!(!screen.only_end_turn_left(), "a card can still act");
        let frame = format!("{end_turn}-ready");
        assert!(window.try_find(frame.clone()).is_none());
        let before = window.find(end_turn.clone()).bounds().size;

        advance_board(&view, window, cx, first_play, |screen| {
            screen.only_end_turn_left()
        });
        window.render_frame(cx);
        let screen = view.read(cx).screen().expect("a game");
        assert!(screen.sources.is_empty(), "no card can act");
        assert!(window.try_find(frame).is_some(), "the green frame");
        assert_eq!(window.find(end_turn).bounds().size, before);
    })
    .unwrap();
}

/// 相手のCPUが考え終わり、その手が対局に入るまで、時計を進めて待つ。
fn wait_for_agent(cx: &mut TestAppContext, view: &Entity<PlayView>) {
    for _ in 0..200 {
        let busy = cx.update(|cx| {
            let view = view.read(cx);
            view.thinking() || view.game().is_some_and(Match::has_agent_move)
        });
        if !busy {
            return;
        }
        cx.run_until_parked();
        cx.executor().advance_clock(NORMAL_GAP);
        cx.run_until_parked();
    }
    panic!("the agent does not finish");
}

/// 先攻だけを人間が指す対局を開き、マリガンを終えて相手のマリガンも済ませる。
fn mulliganed_against_the_agent(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<PlayView>) {
    let (handle, view) = open(
        cx,
        Arc::new(common::test_cards()),
        common::test_decks(),
        config(Humans::First),
    );
    cx.update_window(handle, |_, window, cx| {
        window.click(ids::PLAY_START, cx);
        window.click(ids::play_button(Button::Mulligan), cx);
    })
    .unwrap();
    wait_for_agent(cx, &view);
    settle(cx, handle);
    (handle, view)
}

/// 過去の盤面を表示中にCPUが選んだ手は、最新の盤面に戻ってから適用する。
/// 適用を待つ間は思考中の表示を消す。
#[gpui_kit::test]
fn a_cpu_move_decided_while_looking_back_waits_for_the_latest_board(cx: &mut TestAppContext) {
    let (handle, view) = mulliganed_against_the_agent(cx);
    click_drawn(cx, handle, ids::play_button(Button::EndTurn));
    let before = cx.update(|cx| steps(&view, cx));
    click_drawn(cx, handle, ids::PLAY_PREVIOUS);
    cx.run_until_parked();
    cx.executor().advance_clock(NORMAL_GAP);
    cx.run_until_parked();
    cx.update(|cx| {
        let view = view.read(cx);
        assert_eq!(view.session().expect("a game").len(), before);
        assert!(!view.thinking());
        assert!(view.game().expect("a game").has_agent_move());
    });
    draw(cx, handle);
    assert_ne!(
        drawn_value(cx, handle, ids::PLAY_STATUS).as_deref(),
        Some("相手が考えています…")
    );

    click_drawn(cx, handle, ids::PLAY_LAST);
    cx.run_until_parked();
    assert!(cx.update(|cx| steps(&view, cx)) > before, "the held move");
}

/// 演出が「なし」なので、まとめ役が描く盤面は、どの操作の後も画面の盤面と同じになる。
#[gpui_kit::test]
fn the_director_draws_the_board_that_the_screen_shows(cx: &mut TestAppContext) {
    let mut config = config(Humans::First);
    config.gap = Gap::Normal;
    let (handle, view) = open(
        cx,
        Arc::new(common::test_cards()),
        common::test_decks(),
        config,
    );
    let same = |cx: &mut TestAppContext, after: &str| {
        cx.update(|cx| {
            let view = view.read(cx);
            let session = view.session().expect("a game");
            let shown = view
                .cards()
                .board(session, session.visibility(view.show_hidden()));
            assert_eq!(view.playback_board(), Some(&shown), "after {after}");
        });
    };
    cx.update_window(handle, |_, window, cx| window.click(ids::PLAY_START, cx))
        .unwrap();
    same(cx, "the start");
    click_drawn(cx, handle, ids::play_button(Button::Mulligan));
    same(cx, "the human's mulligan");
    wait_for_agent(cx, &view);
    same(cx, "the agent's mulligan");
    click_drawn(cx, handle, ids::play_button(Button::EndTurn));
    same(cx, "the end of the turn");
    wait_for_agent(cx, &view);
    same(cx, "the agent's turn");
    for id in [
        ids::PLAY_PREVIOUS,
        ids::PLAY_PREVIOUS,
        ids::PLAY_NEXT,
        ids::PLAY_FIRST,
        ids::PLAY_NEXT,
    ] {
        click_drawn(cx, handle, id);
        same(cx, id);
    }
    cx.update(|cx| view.update(cx, |view, cx| assert!(view.go_to(1, cx))));
    same(cx, "a row of the log");
    cx.update_window(handle, |_, window, cx| window.press("h", cx))
        .unwrap();
    assert!(cx.update(|cx| view.read(cx).show_hidden()));
    same(cx, "showing the hidden cards");
    click_drawn(cx, handle, ids::PLAY_LAST);
    same(cx, "the latest board");
    click_drawn(cx, handle, ids::PLAY_PREVIOUS);
    cx.dispatch_action(handle, cardsim_gui_play::ResumeFromHere);
    cx.run_until_parked();
    same(cx, "resuming from a past board");
}

/// 静止している間は、時計を進めても表示データを作り直さず、欄も描き直さない。
#[gpui_kit::test]
fn a_still_board_is_not_drawn_again_as_time_passes(cx: &mut TestAppContext) {
    let mut config = config(Humans::First);
    config.gap = Gap::Normal;
    let (handle, view) = open(
        cx,
        Arc::new(common::test_cards()),
        common::test_decks(),
        config,
    );
    cx.update_window(handle, |_, window, cx| window.click(ids::PLAY_START, cx))
        .unwrap();
    click_drawn(cx, handle, ids::play_button(Button::Mulligan));
    wait_for_agent(cx, &view);
    click_drawn(cx, handle, ids::play_button(Button::EndTurn));
    wait_for_agent(cx, &view);
    let still = |cx: &mut TestAppContext, when: &str| {
        // 手と手の間のタイマーと、押したボタンのツールチップの表示を待ってから計測する。
        cx.executor().advance_clock(Duration::from_secs(60));
        cx.run_until_parked();
        settle(cx, handle);
        let before = metrics(cx, &view);
        cx.executor().advance_clock(Duration::from_secs(60));
        cx.run_until_parked();
        draw(cx, handle);
        let after = metrics(cx, &view);
        assert_eq!(after.screen_builds, before.screen_builds, "{when}");
        for panel in Panel::ALL {
            assert_eq!(
                after.panel_renders(panel),
                before.panel_renders(panel),
                "{when}: {}",
                panel.name()
            );
        }
    };
    still(cx, "waiting for the human");
    click_drawn(cx, handle, ids::PLAY_PREVIOUS);
    still(cx, "looking back");
    click_drawn(cx, handle, ids::PLAY_LAST);
    still(cx, "back at the latest board");
}

/// 人間が手番を渡した後にほかの画面へ移ると、CPUは次の手を考えない。戻ると続ける。
#[gpui_kit::test]
fn the_agent_waits_while_another_screen_is_in_front(cx: &mut TestAppContext) {
    let opened = open_shell(
        cx,
        Arc::new(common::test_cards()),
        common::test_decks(),
        config(Humans::First),
        None,
        None,
    );
    let (handle, view, shell) = (opened.handle, opened.view, opened.shell);
    cx.update_window(handle, |_, window, cx| {
        window.click(ids::PLAY_START, cx);
        shell.update(cx, |shell, cx| shell.show(ScreenName::Records, window, cx));
        // 後ろにいる間に手番が相手へ移る。
        view.update(cx, |view, cx| {
            let game = view.session().expect("a game").game();
            let mulligan = game.legal_actions(view.cards().db())[0];
            view.press_action(mulligan, cx);
        });
    })
    .unwrap();
    cx.run_until_parked();
    let steps =
        |cx: &mut TestAppContext| cx.update(|cx| view.read(cx).session().expect("a game").len());
    assert!(!cx.update(|cx| view.read(cx).thinking()));
    let waiting = steps(cx);

    cx.update_window(handle, |_, window, cx| {
        shell.update(cx, |shell, cx| shell.show(ScreenName::Play, window, cx));
    })
    .unwrap();
    wait_for_agent(cx, &view);
    assert_eq!(
        steps(cx),
        waiting + 1,
        "the agent mulligans after the return"
    );
}

/// `from` から `onto` へのクリックとドロップ、行動一覧とボタンからの `action`、エクストラPPの解除、キーでのターン終了を試す。
fn try_every_entry(
    view: &Entity<PlayView>,
    window: &mut Window,
    cx: &mut App,
    (from, onto): (Zone, Zone),
    action: Action,
) {
    view.update(cx, |view, cx| {
        view.press_zone(from, cx);
        view.press_zone(onto, cx);
        view.dropped(from, onto, cx);
        view.press_action(action, cx);
        view.press_button(Button::EndTurn, Some(action), cx);
        view.press_button(Button::DisarmExtraPp, None, cx);
    });
    window.press("ctrl-e", cx);
}

/// 過去の手を見ている間は、どの入口も対局を進めず、マリガンの交換の指定も変えない。
#[gpui_kit::test]
fn no_entry_moves_the_game_from_a_past_position(cx: &mut TestAppContext) {
    let (handle, view) = with_a_source(cx);
    cx.update_window(handle, |_, window, cx| {
        human_move(&view, cx, first_play);
        let state = |cx: &App| {
            let session = view.read(cx).session().expect("a game");
            (session.len(), session.mulligan_swaps())
        };
        let before = state(cx);
        for step in 0..before.0 - 1 {
            assert!(view.update(cx, |view, cx| view.go_to(step, cx)));
            let (seat, legal) = {
                let view = view.read(cx);
                let game = view.session().expect("a game").game();
                let seat = game.deciding_seat().expect("the game goes on");
                (seat, game.legal_actions(view.cards().db()))
            };
            let hand_to_field = (Zone::hand(seat, 0), Zone::field(seat));
            // 交換の指定は2回押すと元に戻るので、1回押した所でも比べる。
            view.update(cx, |view, cx| view.press_zone(hand_to_field.0, cx));
            assert_eq!(state(cx), before, "step {step}, one press");
            for action in legal {
                try_every_entry(&view, window, cx, hand_to_field, action);
            }
            assert_eq!(state(cx), before, "step {step}");
        }
    })
    .unwrap();
}

/// 先攻のCPUのマリガンを見て1手戻り、非公開情報を隠しても、後攻はマリガンを決められる。
#[gpui_kit::test]
fn hiding_the_first_mulligan_from_a_past_position_does_not_block_the_second_player(
    cx: &mut TestAppContext,
) {
    let (handle, view) = open(
        cx,
        Arc::new(common::test_cards()),
        common::test_decks(),
        config(Humans::Second),
    );
    cx.update_window(handle, |_, window, cx| window.click(ids::PLAY_START, cx))
        .unwrap();
    wait_for_agent(cx, &view);
    cx.update_window(handle, |_, window, cx| {
        assert_eq!(steps(&view, cx), 2, "the first player decided");
        view.update(cx, |view, cx| {
            view.set_show_hidden(true, cx);
            assert!(view.go_to(0, cx));
            view.set_show_hidden(false, cx);
        });
        window.click(ids::play_button(Button::Mulligan), cx);
        assert_eq!(steps(&view, cx), 3, "the second player decides");
    })
    .unwrap();
}

/// 最新の盤面でもCPUの番なら、どの操作でも対局は進まない。
#[gpui_kit::test]
fn no_entry_moves_the_game_in_the_turn_of_the_agent(cx: &mut TestAppContext) {
    let (handle, view) = open(
        cx,
        Arc::new(common::test_cards()),
        common::test_decks(),
        config(Humans::First),
    );
    cx.update_window(handle, |_, window, cx| {
        window.click(ids::PLAY_START, cx);
        window.click(ids::play_button(Button::Mulligan), cx);
        // 考えている途中のCPUの手は、`run_until_parked` を呼ぶまで届かない。
        let before = steps(&view, cx);
        let legal = {
            let view = view.read(cx);
            let game = view.session().expect("a game").game();
            assert_eq!(game.deciding_seat(), Some(Seat::Second));
            game.legal_actions(view.cards().db())
        };
        let hand_to_field = (Zone::hand(Seat::Second, 0), Zone::field(Seat::Second));
        try_every_entry(&view, window, cx, hand_to_field, legal[0]);
        assert_eq!(steps(&view, cx), before);
        let swaps = view.read(cx).session().expect("a game").mulligan_swaps();
        assert!(!swaps.contains(&true), "no card is marked for a swap");
    })
    .unwrap();
}

/// 題名に出る記録の名前は、新しい対局のタブが前に出ると消える。
#[gpui_kit::test]
fn the_title_names_the_opened_record_until_a_new_game(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let setup = GameSetup::new(
        7,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [
            common::player(&sword, "human"),
            common::player(&dragon, "greedy"),
        ],
    );
    let mut session = Session::start(&cards, setup).expect("valid decks");
    assert!(session.apply(&cards, Action::Mulligan { swap: 0 }));
    let record = session.to_record(&cards).expect("a record");
    let game = Match::open(cards.clone(), &record, "test", 0, AgentKind::Greedy, 1)
        .expect("the record opens");
    let options = PlayOptions {
        record_file_name: Some("game.kamo".to_string()),
        ..config(Humans::Both).options(common::test_decks(), Some(game))
    };
    let opened = common::open_play(cx, cards, options, None, PathBuf::new(), None);
    let title = |cx: &mut TestAppContext| cx.update(|cx| opened.shell.read(cx).title().to_string());
    assert_eq!(title(cx), "cardsim 対局検証 — game.kamo");
    cx.dispatch_action(opened.handle, cardsim_gui_play::NewGame);
    assert_eq!(title(cx), "cardsim 対局検証");
}

#[gpui_kit::test]
fn stepping_back_and_forward_redraws_the_position_and_the_log(cx: &mut TestAppContext) {
    let (handle, view) = mulliganed(cx);
    let (last, moves) = cx.update(|cx| {
        let screen = view.read(cx).screen().expect("a game");
        (screen.last_step(), screen.timeline.moves)
    });
    assert!(last >= 2, "the mulligans make two steps");
    let before = metrics(cx, &view);
    press_drawn(cx, handle, "home");
    assert_eq!(
        drawn_value(cx, handle, ids::PLAY_POSITION),
        Some(format!("0 / {moves}手"))
    );
    // マリガンの手では、ログの代わりにデッキの残りを出す。
    assert!(drawn_exists(cx, handle, ids::PLAY_DECK_LEFT));
    assert!(!drawn_exists(cx, handle, ids::play_step(0)));
    let after = metrics(cx, &view);
    assert!(
        after.screen_builds > before.screen_builds,
        "moving a step builds the display data again"
    );
    assert!(
        after.panel_renders(Panel::Toolbar) > before.panel_renders(Panel::Toolbar),
        "the position in the toolbar is new"
    );
    assert!(
        after.panel_renders(Panel::Dock) > before.panel_renders(Panel::Dock),
        "the selected log row is new"
    );

    press_drawn(cx, handle, "right");
    assert_eq!(
        drawn_value(cx, handle, ids::PLAY_POSITION),
        Some(format!("1 / {moves}手"))
    );
    press_drawn(cx, handle, "right");
    assert_eq!(drawn_selected(cx, handle, ids::play_step(2)), Some(true));
}

#[gpui_kit::test]
fn selecting_a_card_redraws_its_border_and_the_action_list(cx: &mut TestAppContext) {
    let (handle, view) = with_a_source(cx);
    let source = cx.update(|cx| view.read(cx).screen().expect("a game").sources[0]);
    let actions_before = cx.update(|cx| view.read(cx).screen().expect("a game").actions.len());
    assert_eq!(
        drawn_action_labels(cx, handle).len(),
        actions_before,
        "the list shows every legal action before a card is selected"
    );
    let before = metrics(cx, &view);
    click_drawn(cx, handle, board_ids::zone(source));
    assert_eq!(
        drawn_selected(cx, handle, board_ids::zone(source)),
        Some(true)
    );
    let selected_actions = cx.update(|cx| {
        view.read(cx)
            .screen()
            .expect("a game")
            .selected_actions
            .len()
    });
    assert!(selected_actions > 0, "the source has actions");
    assert_eq!(
        drawn_action_labels(cx, handle).len(),
        selected_actions,
        "the list shows the actions of the selected card"
    );
    let after = metrics(cx, &view);
    assert!(
        after.screen_builds > before.screen_builds,
        "the state change builds the display data again"
    );
    assert!(
        after.panel_renders(stage_of(source)) > before.panel_renders(stage_of(source)),
        "the selected border is new"
    );
    assert!(
        after.panel_renders(Panel::Dock) > before.panel_renders(Panel::Dock),
        "the action list is new"
    );

    click_drawn(cx, handle, board_ids::PLAY_FIELD_GAP);
    assert_eq!(
        drawn_selected(cx, handle, board_ids::zone(source)),
        Some(false)
    );
    assert_eq!(
        drawn_action_labels(cx, handle).len(),
        actions_before,
        "clearing the selection shows every legal action again"
    );
}

#[gpui_kit::test]
fn clicking_a_log_row_redraws_the_position_and_the_board_at_that_step(cx: &mut TestAppContext) {
    let (handle, view) = mulliganed(cx);
    cx.update_window(handle, |_, window, cx| {
        advance_board(&view, window, cx, first_play, |screen| {
            screen.last_step() >= 4
        });
    })
    .unwrap();
    settle(cx, handle);
    let moves = cx.update(|cx| view.read(cx).screen().expect("a game").timeline.moves);
    let before = metrics(cx, &view);
    // ログは末尾まで送られているので、末尾の近くの行を押す。
    let row = moves - 1;
    click_drawn(cx, handle, ids::play_step(row));
    assert_eq!(
        drawn_value(cx, handle, ids::PLAY_POSITION),
        Some(format!("{row} / {moves}手"))
    );
    assert_eq!(drawn_selected(cx, handle, ids::play_step(row)), Some(true));
    let after = metrics(cx, &view);
    assert!(
        after.screen_builds > before.screen_builds,
        "the state change builds the display data again"
    );
    assert!(after.panel_renders(Panel::Dock) > before.panel_renders(Panel::Dock));
    assert!(
        after.panel_renders(Panel::Field(Seat::First))
            > before.panel_renders(Panel::Field(Seat::First))
    );
}

/// 何もプレイせず、自分のターンを終えるだけの `Agent`。
/// 手札が9枚になってから引くと、引いたカードが燃える。
struct EndTurnAgent;

impl Agent for EndTurnAgent {
    fn name(&self) -> &'static str {
        "end-turn"
    }

    fn act(&mut self, _db: &cardsim_core::CardDb, game: &cardsim_core::Game) -> Action {
        match game.phase {
            Phase::Mulligan { .. } => Action::Mulligan { swap: 0 },
            _ => Action::EndTurn,
        }
    }
}

/// 両者が何もプレイせずにターンを終え、手札の上限でカードが燃えるまで進めた対局。
fn burning_session(cards: &Cards) -> Session {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let setup = GameSetup::new(
        42,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [
            PlayerRecord::new(
                None,
                cardsim_app::SeatClass::Class(cardsim_app::Class::Sword),
                AgentRecord::new("human"),
            ),
            PlayerRecord::new(
                None,
                cardsim_app::SeatClass::Class(cardsim_app::Class::Sword),
                AgentRecord::new("greedy"),
            ),
        ],
    );
    let mut session = Session::start(cards, setup).expect("the decks are valid");
    let mut agent = EndTurnAgent;
    for _ in 0..30 {
        if session.is_over() {
            break;
        }
        session.step_agent(cards, &mut agent);
    }
    session
}

#[gpui_kit::test]
fn the_cemetery_tabs_show_only_what_the_viewer_knows(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let session = burning_session(&cards);
    let (handle, view) = open_with(
        cx,
        cards.clone(),
        common::test_decks(),
        config(Humans::First),
        Some(session),
    );
    settle(cx, handle);
    let (own, opponent_burned) = cx.update(|cx| {
        let screen = view.read(cx).screen().expect("a game");
        let own: Vec<String> = screen.cemetery[Seat::First.index()]
            .iter()
            .map(|card| card.name.clone())
            .collect();
        // 相手（Second）が引いて燃やしたカードの名前。
        let burned: Vec<String> = view
            .read(cx)
            .session()
            .expect("a game")
            .steps()
            .iter()
            .flat_map(|step| &step.moments)
            .filter_map(|moment| match moment.event {
                ViewEvent::Burned {
                    seat: Seat::Second,
                    card,
                    ..
                } => Some(
                    cards
                        .catalog()
                        .get(card.truth)
                        .map(|meta| meta.def.name.clone())
                        .unwrap_or_default(),
                ),
                _ => None,
            })
            .collect();
        (own, burned)
    });
    assert!(!own.is_empty(), "the viewer's own cemetery has cards");
    assert!(!opponent_burned.is_empty(), "the opponent burned a card");
    click_drawn(cx, handle, ids::play_tab(1));
    assert_eq!(drawn_list_labels(cx, handle), own);
    click_drawn(cx, handle, ids::play_tab(3));
    let labels = drawn_list_labels(cx, handle);
    for name in opponent_burned {
        assert!(
            !labels.contains(&name),
            "the opponent's burned card {name:?} is hidden"
        );
    }
}

#[gpui_kit::test]
fn choosing_another_left_tab_redraws_the_list(cx: &mut TestAppContext) {
    let (handle, view) = mulliganed(cx);
    // 両方の席が1枚ずつプレイした場面まで進める。
    cx.update_window(handle, |_, window, cx| {
        advance_board(&view, window, cx, first_play, |screen| {
            !screen.plays[Seat::First.index()].is_empty()
                && !screen.plays[Seat::Second.index()].is_empty()
        });
    })
    .unwrap();
    settle(cx, handle);
    let (own, opponent) = cx.update(|cx| {
        let screen = view.read(cx).screen().expect("a game");
        let names = |seat: Seat| {
            screen.plays[seat.index()]
                .iter()
                .map(|played| played.card.name.clone())
                .collect::<Vec<_>>()
        };
        (names(Seat::First), names(Seat::Second))
    });
    assert!(!own.is_empty() && !opponent.is_empty());
    click_drawn(cx, handle, ids::play_tab(0));
    assert_eq!(drawn_list_labels(cx, handle), own);
    let before = metrics(cx, &view);
    click_drawn(cx, handle, ids::play_tab(2));
    assert_eq!(drawn_list_labels(cx, handle), opponent);
    let after = metrics(cx, &view);
    assert!(
        after.screen_builds > before.screen_builds,
        "the state change builds the display data again"
    );
    assert!(after.panel_renders(Panel::Left) > before.panel_renders(Panel::Left));
}

/// 対局メニューの「この盤面から続ける」。
/// 最新の盤面では押しても何も起きず、過去の盤面では押すと新しい乱数で続ける。
fn continue_a_past_board(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<PlayView>) {
    let (handle, view) = mulliganed(cx);
    let len = cx.update(|cx| view.read(cx).session().expect("a game").len());
    // 最新の盤面では無効。押しても履歴も乱数も変わらない。
    click_drawn(cx, handle, cardsim_gui_frame::ids::menu(MenuName::Game));
    cx.update_window(handle, |_, window, cx| {
        window.within("popup-menu").click(0, cx);
    })
    .unwrap();
    assert!(
        drawn_exists(cx, handle, ids::id("popup-menu")),
        "a disabled item does not dismiss the menu"
    );
    cx.update_window(handle, |_, window, cx| window.press("escape", cx))
        .unwrap();
    settle(cx, handle);
    let (len_now, seeded, notice) = cx.update(|cx| {
        let session = view.read(cx).session().expect("a game");
        (
            session.len(),
            session
                .step(session.current())
                .expect("the step")
                .next_seed
                .is_some(),
            session.notice().cloned(),
        )
    });
    assert_eq!(len_now, len, "a disabled item keeps the history");
    assert!(!seeded, "a disabled item makes no new random");
    assert!(
        !matches!(notice, Some(Notice::Reseeded { .. })),
        "a disabled item is not announced"
    );

    // 1手前の盤面へ移り、そこから続ける。
    press_drawn(cx, handle, "left");
    assert!(
        !cx.update(|cx| view.read(cx).session().expect("a game").at_latest()),
        "the past board is on screen"
    );
    click_drawn(cx, handle, cardsim_gui_frame::ids::menu(MenuName::Game));
    cx.update_window(handle, |_, window, cx| {
        window.within("popup-menu").click(0, cx);
    })
    .unwrap();
    settle(cx, handle);
    (handle, view)
}

#[gpui_kit::test]
fn the_game_menu_continues_with_a_new_random_seed(cx: &mut TestAppContext) {
    let (_handle, view) = continue_a_past_board(cx);
    let (step, len, seeded, notice) = cx.update(|cx| {
        let session = view.read(cx).session().expect("the game");
        let step = session.current();
        (
            step,
            session.len(),
            session
                .step(step)
                .expect("the branch step")
                .next_seed
                .is_some(),
            session.notice().cloned(),
        )
    });
    assert_eq!(len, step + 1, "the moves after the branch are dropped");
    assert!(seeded, "the branch starts a new random");
    match notice {
        Some(Notice::Reseeded { step: at }) if at == step => {}
        other => panic!("expected a reseed notice, got {other:?}"),
    }
    // 記録にして再生すると、同じ盤面になる。`reseed` の行は書かない。
    let (has_reseed, replayed) = cx.update(|cx| {
        let view = view.read(cx);
        let record = view
            .session()
            .expect("the game")
            .to_record(view.cards())
            .expect("a record");
        let text = cardsim_kamo::write_record(&record);
        let replayed = cardsim_record::replay(view.cards().db(), &record)
            .expect("the record of the branch replays");
        (text.contains("reseed"), replayed)
    });
    assert!(!has_reseed, "no reseed row is written");
    assert!(
        replayed.agrees(),
        "the record of the branch replays to the same boards"
    );
}
#[gpui_kit::test]
fn switching_the_theme_redraws_every_panel(cx: &mut TestAppContext) {
    let (handle, view) = mulliganed(cx);
    let before = metrics(cx, &view);
    cx.dispatch_action(
        handle,
        cardsim_gui_frame::ChooseTheme(cardsim_app::Theme::GitHubLight),
    );
    draw(cx, handle);
    assert_eq!(
        cx.update(|cx| cardsim_gui_parts::palette::theme(cx)),
        cardsim_app::Theme::GitHubLight
    );
    let after = metrics(cx, &view);
    assert!(
        after.screen_builds > before.screen_builds,
        "the state change builds the display data again"
    );
    for panel in Panel::ALL {
        assert!(
            after.panel_renders(panel) > before.panel_renders(panel),
            "{panel:?} reads the palette again"
        );
    }
}

#[gpui_kit::test]
fn showing_the_hidden_information_redraws_the_opponent_hand(cx: &mut TestAppContext) {
    let (handle, view) = mulliganed_against_the_agent(cx);
    let toggle_before = drawn_value(cx, handle, ids::PLAY_TOGGLE_HIDDEN);
    let hand_before = drawn_value(cx, handle, board_ids::hand(Seat::Second, 0));
    assert_eq!(hand_before.as_deref(), Some("SV:WB"));
    let before = metrics(cx, &view);
    click_drawn(cx, handle, ids::PLAY_TOGGLE_HIDDEN);
    assert!(cx.update(|cx| view.read(cx).show_hidden()));
    assert_ne!(
        drawn_value(cx, handle, ids::PLAY_TOGGLE_HIDDEN),
        toggle_before,
        "the toolbar button shows the new state"
    );
    assert_ne!(
        drawn_value(cx, handle, board_ids::hand(Seat::Second, 0)),
        hand_before,
        "the opponent hand is face up"
    );
    let after = metrics(cx, &view);
    assert!(
        after.screen_builds > before.screen_builds,
        "the state change builds the display data again"
    );
    assert!(
        after.panel_renders(Panel::Hand(Seat::Second))
            > before.panel_renders(Panel::Hand(Seat::Second))
    );
}

#[gpui_kit::test]
fn resizing_the_window_redraws_the_panels_at_the_new_width(cx: &mut TestAppContext) {
    let (handle, view) = mulliganed(cx);
    let before = metrics(cx, &view);
    let hand_before = cx
        .update_window(handle, |_, window, _| {
            window.find(board_ids::hand_row(Seat::First)).bounds()
        })
        .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.resize(size(px(1200.), px(900.)));
        window.bounds_changed(cx);
    })
    .unwrap();
    draw(cx, handle);
    let (viewport, hand_after) = cx
        .update_window(handle, |_, window, _| {
            (
                window.viewport_size(),
                window.find(board_ids::hand_row(Seat::First)).bounds(),
            )
        })
        .unwrap();
    assert_eq!(viewport.width, px(1200.), "the window has the new width");
    assert_eq!(viewport.height, px(900.), "the window has the new height");
    assert_ne!(
        hand_after.origin.x, hand_before.origin.x,
        "the hand row is drawn inside the narrower field"
    );
    let after = metrics(cx, &view);
    assert!(
        after.panel_renders(Panel::Hand(Seat::First))
            > before.panel_renders(Panel::Hand(Seat::First)),
        "the panels are drawn at the new bounds"
    );
}

#[gpui_kit::test]
fn the_opponent_move_redraws_the_status_and_the_board(cx: &mut TestAppContext) {
    let mut config = config(Humans::First);
    config.gap = Gap::Normal;
    let (handle, view) = open(
        cx,
        Arc::new(common::test_cards()),
        common::test_decks(),
        config,
    );
    cx.update_window(handle, |_, window, cx| {
        window.click(ids::PLAY_START, cx);
        window.click(ids::play_button(Button::Mulligan), cx);
    })
    .unwrap();
    // 相手のマリガンが済むまで待つ。
    wait_for_agent(cx, &view);
    settle(cx, handle);
    let before = metrics(cx, &view);
    click_drawn(cx, handle, ids::play_button(Button::EndTurn));
    assert!(cx.update(|cx| view.read(cx).thinking()));
    assert_eq!(
        drawn_value(cx, handle, ids::PLAY_STATUS).as_deref(),
        Some("相手が考えています…")
    );
    let thinking = metrics(cx, &view);
    assert!(thinking.screen_builds > before.screen_builds);
    assert!(
        thinking.panel_renders(Panel::Status) > before.panel_renders(Panel::Status),
        "the status bar shows that the opponent is thinking"
    );

    wait_for_agent(cx, &view);
    draw(cx, handle);
    assert!(!cx.update(|cx| view.read(cx).thinking()));
    assert_ne!(
        drawn_value(cx, handle, ids::PLAY_STATUS).as_deref(),
        Some("相手が考えています…")
    );
    let moved = metrics(cx, &view);
    assert!(moved.screen_builds > thinking.screen_builds);
    assert!(
        moved.panel_renders(Panel::Field(Seat::Second))
            > thinking.panel_renders(Panel::Field(Seat::Second))
    );
}

/// 相手のCPUは、ステータスバー・プレイヤーの見出し・リーダーの読み上げ名・思考の見出しのどれでも日本語の呼び名で出す。
#[gpui_kit::test]
fn the_opponent_reads_as_a_cpu_kind_in_the_status_bar_and_the_headings(cx: &mut TestAppContext) {
    let (handle, view) = mulliganed_against_the_agent(cx);
    let players = cx.update(|cx| view.read(cx).screen().expect("a game").players.clone());
    assert_eq!(
        players,
        ["人間 / test sword", "CPU（貪欲）/ test dragon"],
        "the player headings join the name and the deck with a middle dot"
    );
    draw(cx, handle);
    let heading = cx
        .update_window(handle, |_, window, _| {
            window
                .find(board_ids::leader(Seat::Second))
                .label()
                .map(str::to_string)
        })
        .unwrap();
    assert!(
        heading
            .as_deref()
            .is_some_and(|line| line.contains("CPU（貪欲）/ test dragon")),
        "the leader heading names the CPU in Japanese: {heading:?}"
    );
    assert_eq!(
        drawn_value(cx, handle, ids::PLAY_OPPONENT).as_deref(),
        Some("相手：CPU（貪欲）")
    );
    let texts = cx.update(|cx| view.read(cx).screen().expect("a game").texts());
    assert!(
        texts.iter().any(|text| text == "思考の候補（貪欲）"),
        "the thought heading names the kind without the agent word: {texts:?}"
    );
}

/// 両方の席を人間が指す対局では、ステータスバーに「相手：…」を出さない。
#[gpui_kit::test]
fn a_game_between_two_humans_shows_no_opponent(cx: &mut TestAppContext) {
    let (handle, view) = mulliganed(cx);
    draw(cx, handle);
    assert!(
        !cx.update(|cx| view.read(cx).screen().expect("a game").has_opponent),
        "the display data knows that no seat is the CPU"
    );
    assert!(
        !drawn_exists(cx, handle, ids::PLAY_OPPONENT),
        "the status bar does not name an opponent that is not in the game"
    );
}

/// 開始画面の設定が「先攻」でも、記録の途中から両方を人間にして続けた対局では「相手：…」を出さない。
#[gpui_kit::test]
fn a_record_resumed_between_two_humans_shows_no_opponent(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let decks = common::test_decks();
    let (path, step, _) = recorded_game(&cards, &decks);
    let cards = Arc::new(cards);
    let mut resumed = Session::default();
    resumed
        .resume_file(&cards, &path, Some(step), Some([true, true]), "greedy")
        .expect("the record resumes");
    assert!(resumed.resume(9), "the continued game starts a new random");
    let (handle, view) = open_with(cx, cards, decks, config(Humans::First), Some(resumed));
    assert_eq!(
        cx.update(|cx| view
            .read(cx)
            .session()
            .expect("the resumed game")
            .human_seats()),
        [true, true],
        "the continued game says both seats are human"
    );
    draw(cx, handle);
    assert!(
        !drawn_exists(cx, handle, ids::PLAY_OPPONENT),
        "the setup setting does not put a CPU into the status bar of a game with two humans"
    );
    std::fs::remove_file(&path).ok();
}

#[gpui_kit::test]
fn a_pulse_redraws_only_its_stage_and_keeps_the_display_data(cx: &mut TestAppContext) {
    let (handle, view) = with_a_source(cx);
    let source = cx.update(|cx| view.read(cx).screen().expect("a game").sources[0]);
    redraws_only_the_targets(cx, handle, &view, source);
}

/// リーダーの器の光が明暗する間も、描き直すのはその段だけ。
#[gpui_kit::test]
fn the_light_of_a_leader_redraws_only_its_stage(cx: &mut TestAppContext) {
    let (handle, view, attacker) = with_an_attacker(cx);
    redraws_only_the_targets(cx, handle, &view, attacker);
    let leader = Zone::leader(attacker.seat.other());
    assert!(
        cx.update(|cx| view.read(cx).screen().unwrap().targets)
            .contains(&leader)
    );
}

/// `source` をつかんでいる間、時間の経過に応じて描き直すのは行き先のある段だけ。
fn redraws_only_the_targets(
    cx: &mut TestAppContext,
    handle: AnyWindowHandle,
    view: &Entity<PlayView>,
    source: Zone,
) {
    grab(cx, handle, source);
    draw(cx, handle);
    let targets = cx.update(|cx| view.read(cx).screen().expect("a game").targets);
    assert!(!targets.is_empty(), "the held card blinks its targets");
    let mut pulsing: Vec<Panel> = Vec::new();
    for zone in targets {
        let panel = stage_of(zone);
        if !pulsing.contains(&panel) {
            pulsing.push(panel);
        }
    }
    assert!(!pulsing.is_empty());
    // つかんだ札が浮き切るまでは、その段も描き直す。
    cx.executor().advance_clock(Duration::from_millis(200));
    settle(cx, handle);
    let before = metrics(cx, view);
    for _ in 0..5 {
        // 点滅の通知は、上限があればタイマー、無ければ次のフレームの予約で届く。どちらでも進める。
        cx.executor().advance_clock(Duration::from_millis(60));
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
        })
        .unwrap();
    }
    let after = metrics(cx, view);
    assert_eq!(
        after.screen_builds, before.screen_builds,
        "the pulse does not build the display data again"
    );
    for panel in Panel::ALL {
        let increased = after.panel_renders(panel) > before.panel_renders(panel);
        assert_eq!(
            increased,
            pulsing.contains(&panel),
            "{panel:?}: only the stages with a blinking target render again"
        );
    }
}

#[gpui_kit::test]
fn scrolling_the_log_redraws_the_dock_without_building_the_display_data(cx: &mut TestAppContext) {
    let (handle, view) = mulliganed(cx);
    // ログが欄より長くなるまで進める。
    cx.update_window(handle, |_, window, cx| {
        advance_board(&view, window, cx, first_play, |screen| {
            screen.last_step() >= 12
        });
    })
    .unwrap();
    settle(cx, handle);
    let before = metrics(cx, &view);
    let first_before = cx
        .update_window(handle, |_, window, _| {
            window.find(ids::play_step(0)).bounds()
        })
        .unwrap();
    cx.update_window(handle, |_, window, cx| {
        let at = window.find(ids::PLAY_LOG).bounds().center();
        window.dispatch_event(
            MouseMoveEvent {
                position: at,
                pressed_button: None,
                modifiers: window.modifiers(),
            }
            .to_platform_input(),
            cx,
        );
        // 今の手は最後の手で、ログはいちばん下まで送られている。動ける上の向きへ送る。
        window.dispatch_event(
            gpui_kit::ScrollEvent {
                position: at,
                delta: ScrollDelta::Pixels(point(px(0.), px(160.))),
                modifiers: window.modifiers(),
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
    })
    .unwrap();
    draw(cx, handle);
    let first_after = cx
        .update_window(handle, |_, window, _| {
            window.find(ids::play_step(0)).bounds()
        })
        .unwrap();
    assert_ne!(
        first_after.origin.y, first_before.origin.y,
        "the log scrolled inside its pane"
    );
    let after = metrics(cx, &view);
    assert!(
        after.panel_renders(Panel::Dock) > before.panel_renders(Panel::Dock),
        "the scrolled pane is new"
    );
    assert_eq!(
        after.panel_renders(Panel::Toolbar),
        before.panel_renders(Panel::Toolbar),
        "the other panes are reused"
    );
    assert_eq!(after.screen_builds, before.screen_builds);
}

/// 信仰の丸を押すと置いたカードを読み、手札の選択は外れる。もう一度押しても印は外れず、手札のカードを押すとそちらへ移る。
#[gpui_kit::test]
fn a_faith_and_a_card_stay_marked_when_clicked_again(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let session = session_of(&cards, &deck_of(cardsim_testcards::FAITH_FOLLOWER));
    let (handle, view) = open_with(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        Some(session),
    );
    cx.update_window(handle, |_, window, cx| {
        advance_board(
            &view,
            window,
            cx,
            |_| None,
            |screen| screen.operable && !screen.sources.is_empty(),
        );
    })
    .unwrap();
    let (seat, card) = cx.update(|cx| {
        let screen = view.read(cx).screen().unwrap();
        (screen.sources[0].seat, screen.sources[0])
    });
    let marks = |cx: &mut TestAppContext| {
        draw(cx, handle);
        let selected = cx.update(|cx| view.read(cx).screen().unwrap().selected);
        (
            drawn_exists(cx, handle, board_ids::reading_crest(seat, 0)),
            drawn_exists(cx, handle, board_ids::reading(card)),
            selected,
        )
    };
    for _ in 0..2 {
        click_drawn(cx, handle, board_ids::zone(card));
        assert_eq!(marks(cx), (false, true, Some(card)));
    }
    for _ in 0..2 {
        click_drawn(cx, handle, board_ids::crest(seat, 0));
        assert_eq!(marks(cx), (true, false, None));
    }
    let name = cx.update(|cx| view.read(cx).info_card_name().map(str::to_string));
    assert_eq!(name.as_deref(), Some("試験の信徒"));
    click_drawn(cx, handle, board_ids::PLAY_FIELD_GAP);
    assert_eq!(marks(cx), (false, false, None));
    click_drawn(cx, handle, board_ids::zone(card));
    assert_eq!(marks(cx), (false, true, Some(card)));
}

/// 左の一覧のカードを読むと、盤面で選んでいたカードは外れ、その行動も下のパネルに残らない。
#[gpui_kit::test]
fn reading_a_listed_card_lets_go_of_the_selected_card(cx: &mut TestAppContext) {
    let (handle, view) = with_a_source(cx);
    let play = cx.update(|cx| with_interaction(&view, cx, first_play).expect("a card to play"));
    view.update(cx, |view, cx| view.press_action(play, cx));
    cx.update_window(handle, |_, window, cx| {
        advance_board(
            &view,
            window,
            cx,
            |_| None,
            |screen| screen.operable && !screen.sources.is_empty(),
        );
    })
    .unwrap();
    settle(cx, handle);
    let shown = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let screen = view.read(cx).screen().unwrap();
            (screen.selected, screen.selected_actions.len())
        })
    };
    let source = cx.update(|cx| view.read(cx).screen().unwrap().sources[0]);
    click_drawn(cx, handle, board_ids::zone(source));
    assert_eq!(shown(cx).0, Some(source));
    // どちらの席が指しても、プレイの一覧のどちらかには行がある。
    if !drawn_exists(cx, handle, ids::play_list_row(0)) {
        click_drawn(cx, handle, ids::play_tab(2));
        draw(cx, handle);
    }
    click_drawn(cx, handle, ids::play_list_row(0));
    assert_eq!(shown(cx), (None, 0));
}

/// 【融合】の素材はもう一度押すと外れる。「決定」を押すまで対局は進まない。
/// 下のパネルの行動でも、盤面と同じ素材を選んで外せる。
#[gpui_kit::test]
fn materials_are_toggled_until_the_fusion_is_decided(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let session = session_of(&cards, &deck_of(cardsim_testcards::FUSE_SPELL));
    let (handle, view) = open_with(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        Some(session),
    );
    cx.update_window(handle, |_, window, cx| {
        advance(
            &view,
            window,
            cx,
            |_| None,
            |i| {
                i.actions(cardsim_app::Labels::JA)
                    .iter()
                    .any(|entry| matches!(entry.action, Action::Fuse { .. }))
            },
        );
    })
    .unwrap();
    let start = cx.update(|cx| view.read(cx).session().unwrap().steps().len());
    let hand = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let board = view.read(cx).screen().unwrap().board;
            let cardsim_app::PhaseView::Main { seat } = board.phase else {
                panic!("a main phase: {:?}", board.phase);
            };
            (seat, board.seat(seat).hand.len())
        })
    };
    let (seat, held) = hand(cx);
    // カードを選ぶまで、盤面のボタンでは始まらない。
    click_drawn(cx, handle, board_ids::card_action(seat));
    assert_eq!(hand(cx), (seat, held));
    click_drawn(cx, handle, board_ids::hand(seat, 0));
    // 盤面の空いた所を押すと選択が外れ、ボタンも押せなくなる。
    click_drawn(cx, handle, board_ids::PLAY_FIELD_GAP);
    click_drawn(cx, handle, board_ids::card_action(seat));
    assert_eq!(hand(cx), (seat, held));
    click_drawn(cx, handle, board_ids::hand(seat, 0));
    click_drawn(cx, handle, board_ids::card_action(seat));
    let picked = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let view = view.read(cx);
            assert_eq!(view.session().unwrap().steps().len(), start + 1);
            view.screen().unwrap().fusion.expect("a fusion").picked()
        })
    };
    let last = held - 1;
    click_drawn(cx, handle, board_ids::FUSE);
    assert!(picked(cx).is_empty());
    click_drawn(cx, handle, board_ids::hand(seat, last));
    assert_eq!(picked(cx), [last]);
    click_drawn(cx, handle, board_ids::hand(seat, last));
    assert!(picked(cx).is_empty());
    click_drawn(cx, handle, board_ids::hand(seat, last));
    view.update(cx, |view, cx| {
        view.press_action(Action::Choose(Pick::Hand(1)), cx);
    });
    assert_eq!(picked(cx), [1, last]);
    click_drawn(cx, handle, board_ids::FUSE);
    assert_eq!(hand(cx), (seat, held - 2));

    // やめれば、選んだ素材も残らない。
    view.update(cx, |view, cx| {
        view.press_action(Action::Fuse { hand: 1 }, cx);
        view.press_action(Action::Choose(Pick::Hand(0)), cx);
        view.cancel_selection(cx);
    });
    assert_eq!(hand(cx), (seat, held - 2));
    view.update(cx, |view, cx| {
        view.press_action(Action::Fuse { hand: 1 }, cx);
    });
    let again = cx.update(|cx| view.read(cx).screen().unwrap().fusion.unwrap().picked());
    assert!(again.is_empty());
}

/// 選ぶのをやめても、ターンを終えればCPUが続けて指す。CPUの手が入っても、読んでいるカードの線は残る。
#[gpui_kit::test]
fn the_cpu_goes_on_after_a_cancelled_play_and_the_mark_stays(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let deck = deck_of(cardsim_testcards::PICK_HAND_SPELL);
    let setup = cardsim_app::GameSetup::new(
        7,
        [deck.deck_list().expand(), deck.deck_list().expand()],
        ["human", "greedy"].map(|agent| cardsim_app::deck_player(&deck, agent)),
    );
    let session = Session::start(&cards, setup).expect("the deck starts a game");
    let (handle, view) = open_with(
        cx,
        cards,
        common::test_decks(),
        config(Humans::First),
        Some(session),
    );
    click_drawn(cx, handle, ids::play_button(Button::Mulligan));
    wait_for_agent(cx, &view);
    settle(cx, handle);
    let count = |cx: &mut TestAppContext| cx.update(|cx| steps(&view, cx));
    let before = count(cx);
    let play = cx.update(|cx| with_interaction(&view, cx, first_play).expect("a card to play"));
    view.update(cx, |view, cx| view.press_action(play, cx));
    assert_eq!(count(cx), before + 1);
    click_drawn(cx, handle, board_ids::PLAY_FIELD_GAP);
    assert_eq!(count(cx), before, "the play is taken back");

    let card = Zone::hand(Seat::First, 0);
    click_drawn(cx, handle, board_ids::zone(card));
    click_drawn(cx, handle, ids::play_button(Button::EndTurn));
    wait_for_agent(cx, &view);
    settle(cx, handle);
    let turn = cx.update(|cx| view.read(cx).screen().unwrap().board.phase.clone());
    assert_eq!(turn, cardsim_app::PhaseView::Main { seat: Seat::First });
    assert!(count(cx) > before + 1, "the CPU has moved");
    assert!(drawn_exists(cx, handle, board_ids::reading(card)));
}

/// カード情報に出しているカードには線が付き、盤面の空いた所を押すと消える。つかんでいる間は隠し、手札からいなくなっても隣のカードへは移らない。
#[gpui_kit::test]
fn the_card_in_the_card_info_is_marked_and_the_mark_never_moves_to_another(
    cx: &mut TestAppContext,
) {
    let (handle, view) = with_a_source(cx);
    let marked = |cx: &mut TestAppContext, zone: Zone| {
        draw(cx, handle);
        drawn_exists(cx, handle, board_ids::reading(zone))
    };
    let (from, play) = cx.update(|cx| {
        with_interaction(&view, cx, |i| {
            // 手札からいなくなるカード。
            let play = first_play(i).expect("a card to play");
            (i.source(play).unwrap(), play)
        })
    });
    assert!(!marked(cx, from));
    click_drawn(cx, handle, board_ids::zone(from));
    assert!(marked(cx, from));
    // 空いた所を押すと線は消え、カード情報は残る。
    let name = |cx: &mut TestAppContext| {
        cx.update(|cx| view.read(cx).info_card_name().map(str::to_string))
    };
    let read = name(cx);
    assert!(read.is_some());
    click_drawn(cx, handle, board_ids::PLAY_FIELD_GAP);
    assert!(!marked(cx, from));
    assert_eq!(name(cx), read);
    click_drawn(cx, handle, board_ids::zone(from));
    // 場の列の、カードの無い端も同じ。
    cx.update_window(handle, |_, window, cx| {
        window.click_at(board_ids::field(from.seat), point(px(2.), px(2.)), cx);
    })
    .unwrap();
    assert!(!marked(cx, from));
    click_drawn(cx, handle, board_ids::zone(from));
    grab(cx, handle, from);
    assert!(!marked(cx, from), "a held card shows only what it aims at");
    cx.update_window(handle, |_, window, cx| {
        window.pointer_up(window.mouse_position(), MouseButton::Left, cx);
    })
    .unwrap();
    assert!(marked(cx, from));
    view.update(cx, |view, cx| view.press_action(play, cx));
    assert!(
        !marked(cx, from),
        "the next card takes the place in the hand"
    );
}

/// 手札だけを受ける自分の場の上で、つかんだ場のカードを離すと、浮いた姿と行き先が消える。
/// ドロップ先が受け取れないカードを離しても gpui は再描画を要求しない。
#[gpui_kit::test]
fn releasing_an_attacker_over_its_own_field_puts_it_back(cx: &mut TestAppContext) {
    let (handle, _, from) = with_an_attacker(cx);
    let width = |cx: &mut TestAppContext| {
        cx.update_window(handle, |_, window, _| {
            window.find(board_ids::zone(from)).bounds().size.width
        })
        .unwrap()
    };
    let still = width(cx);
    grab(cx, handle, from);
    draw(cx, handle);
    cx.executor().advance_clock(Duration::from_millis(200));
    settle(cx, handle);
    assert!(width(cx) > still * 1.04, "the held card is lifted");
    cx.update_window(handle, |_, window, cx| {
        // `pointer_up` は自分で描き直すので使わない。
        window.dispatch_event(
            MouseUpEvent {
                button: MouseButton::Left,
                position: window.mouse_position(),
                modifiers: window.modifiers(),
                click_count: 1,
            }
            .to_platform_input(),
            cx,
        );
        assert!(!cx.has_active_drag());
    })
    .unwrap();
    // ここで描くのは画面側が要求したフレームだけ。
    cx.run_until_parked();
    assert_eq!(width(cx), still, "the drawn card is back in its place");
}

/// 状態が変わったら次のフレームで盤面の段まで描き直す。別の再描画要求を待たない。
#[gpui_kit::test]
fn a_change_reaches_the_stages_in_the_frame_it_asks_for(cx: &mut TestAppContext) {
    let (handle, view) = with_a_source(cx);
    settle(cx, handle);
    let (source, action) = cx.update(|cx| {
        with_interaction(&view, cx, |i| {
            let source = i.sources()[0];
            (
                source,
                i.actions_from(source, cardsim_app::Labels::JA)[0].action,
            )
        })
    });
    let before = metrics(cx, &view);
    view.update(cx, |view, cx| view.hover_action(Some(action), cx));
    cx.run_until_parked();
    let after = metrics(cx, &view);
    let stage = stage_of(source);
    assert!(after.panel_renders(stage) > before.panel_renders(stage));
}

/// 落とし先の無い所でドラッグを離すと、キャッシュした表示データから行き先の点滅が消える。
#[gpui_kit::test]
fn releasing_a_drag_outside_a_target_clears_the_blinking_targets(cx: &mut TestAppContext) {
    let (handle, view) = with_a_source(cx);
    let source = cx.update(|cx| view.read(cx).screen().expect("a game").sources[0]);
    grab(cx, handle, source);
    draw(cx, handle);
    let targets = cx.update(|cx| view.read(cx).screen().expect("a game").targets);
    assert!(!targets.is_empty(), "the drag blinks its targets");
    let before = metrics(cx, &view);
    // 落とし先の無い所（メニューバーの空いた所）で離す。
    cx.update_window(handle, |_, window, cx| {
        window.dispatch_event(
            MouseUpEvent {
                button: MouseButton::Left,
                position: point(px(700.), px(13.)),
                modifiers: window.modifiers(),
                click_count: 1,
            }
            .to_platform_input(),
            cx,
        );
    })
    .unwrap();
    assert!(
        !cx.update_window(handle, |_, _, cx| cx.has_active_drag())
            .unwrap()
    );
    draw(cx, handle);
    let after = metrics(cx, &view);
    assert!(
        after.screen_builds > before.screen_builds,
        "the end of the drag rebuilds the display data"
    );
    assert!(
        cx.update(|cx| view.read(cx).screen().expect("a game").targets.is_empty()),
        "the blinking targets are gone"
    );
    // 離す前に積まれた点滅の予約を流してから、点滅が続かないことを見る。
    for _ in 0..2 {
        cx.update_window(handle, |_, window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
        })
        .unwrap();
    }
    let settled = metrics(cx, &view);
    for _ in 0..3 {
        cx.update_window(handle, |_, window, cx| {
            assert_eq!(
                window.simulate_next_frame(cx),
                0,
                "the cancelled drag leaves no pulse"
            );
            window.draw(cx).clear(cx);
        })
        .unwrap();
    }
    let quiet = metrics(cx, &view);
    assert_eq!(quiet.screen_builds, settled.screen_builds);
    for panel in Panel::ALL {
        assert_eq!(
            quiet.panel_renders(panel),
            settled.panel_renders(panel),
            "{panel:?} is not drawn again"
        );
    }
}

/// テストの画像を置く一時ディレクトリ。
fn image_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a temporary directory");
    dir
}

#[gpui_kit::test]
fn a_loaded_picture_redraws_the_hand(cx: &mut TestAppContext) {
    let dir = image_dir("gui11-cached-art");
    common::write_pngs(&dir, cardsim_testcards::DECK_ART_KEYS.iter().copied());
    let (handle, view) = open_with_images(
        cx,
        Arc::new(common::test_cards()),
        common::test_decks(),
        config(Humans::Both),
        Some(dir),
    );
    cx.update_window(handle, |_, window, cx| {
        window.click(ids::PLAY_START, cx);
    })
    .unwrap();
    draw(cx, handle);
    let before = metrics(cx, &view);
    let key = cx.update(|cx| {
        let screen = view.read(cx).screen().expect("a game");
        screen
            .board
            .seat(Seat::First)
            .hand
            .iter()
            .find_map(|card| match card {
                cardsim_app::HandView::FaceUp(card) => card.image_key.clone(),
                cardsim_app::HandView::Hidden => None,
            })
            .expect("a hand card has a picture")
    });
    cx.run_until_parked();
    draw(cx, handle);
    assert!(
        matches!(
            cx.update(|cx| view
                .read(cx)
                .art()
                .read(cx)
                .drawn(Some(&key), ArtSize::Card)),
            Drawn::Picture(_)
        ),
        "the picture is ready"
    );
    let after = metrics(cx, &view);
    assert!(
        after.screen_builds > before.screen_builds,
        "the loaded picture changes the display data"
    );
    assert!(
        after.panel_renders(Panel::Hand(Seat::First))
            > before.panel_renders(Panel::Hand(Seat::First)),
        "the hand is drawn with the picture"
    );
}

/// 低い窓で隠れた相手の札にマウスを乗せると、手札の段だけが描き直される。
#[gpui_kit::test]
fn peeking_at_a_hidden_card_redraws_only_its_hand(cx: &mut TestAppContext) {
    let (handle, view) = mulliganed_against_the_agent(cx);
    let hand = board_ids::hand(Seat::Second, 0);
    let bounds = |cx: &mut TestAppContext| {
        cx.update_window(handle, |_, window, _| window.find(hand.clone()).bounds())
            .unwrap()
    };
    cx.update_window(handle, |_, window, cx| {
        window.resize(size(px(1600.), px(950.)));
        window.bounds_changed(cx);
        window.render_frame(cx);
    })
    .unwrap();
    let place = bounds(cx);
    let before = metrics(cx, &view);
    cx.update_window(handle, |_, window, cx| {
        // `pointer_move` は前後で全部を描き直すので使わない。
        let position = point(place.center().x, place.bottom() - px(3.));
        let moved = MouseMoveEvent {
            position,
            ..Default::default()
        };
        window.dispatch_event(PlatformInput::MouseMove(moved), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| window.draw(cx).clear(cx))
        .unwrap();
    assert!(bounds(cx).top() > place.top(), "the card comes down");
    let after = metrics(cx, &view);
    assert_eq!(after.screen_builds, before.screen_builds);
    for panel in Panel::ALL {
        assert_eq!(
            after.panel_renders(panel) > before.panel_renders(panel),
            panel == Panel::Hand(Seat::Second),
            "{panel:?}"
        );
    }
}
