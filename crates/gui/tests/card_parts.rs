//! カードの部品（絵の切り抜き・大きさ・並べ方）のテスト（gpui-kit の `test-support`）。
//!
//! 期待値は画面の見本の数から書く。実装の定数をそのまま読まない。

mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use cardsim_app::{Cards, DeckFile, GameSetup, HandView, PlayerRecord, Seat, Session};
use cardsim_core::{Action, Evolution};
use cardsim_gui::art::{ArtSize, card_art_size};
use cardsim_gui::play::Humans;
use cardsim_gui::{PlayConfig, PlayOptions, PlayView, ids};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Bounds, Entity, TestAppContext, Window, WindowBounds,
    WindowOptions, base::Root, point, px, size, test::TestWindowExt as _,
};

/// 見本の数字。
const BOARD_W: f32 = 112.;
const WIDE_W: f32 = 176.;
const CARD_H: f32 = 145.;
const HAND_W: f32 = 100.;
const HAND_H: f32 = 130.;
/// 場の段の高さ（カードの高さと進化の飾りの分9）。
const BOARD_ROW_H: f32 = 154.;

fn player(deck: &DeckFile) -> PlayerRecord {
    cardsim_app::deck_player(deck, "human")
}

/// 相手の席のプレイヤー。手札は伏せる。
fn opponent(deck: &DeckFile) -> PlayerRecord {
    cardsim_app::deck_player(deck, "greedy")
}

fn config(humans: Humans) -> PlayConfig {
    PlayConfig {
        humans,
        delay: Duration::ZERO,
        ..PlayConfig::default()
    }
}

fn open(
    cx: &mut TestAppContext,
    cards: Arc<Cards>,
    config: PlayConfig,
    session: Option<Session>,
) -> (AnyWindowHandle, Entity<PlayView>) {
    let bounds = cx.update(|cx| Bounds::maximized(None, cx));
    open_with_bounds(cx, cards, config, session, WindowBounds::Windowed(bounds))
}

/// 決めた大きさのウィンドウで開く。
fn open_sized(
    cx: &mut TestAppContext,
    cards: Arc<Cards>,
    config: PlayConfig,
    session: Option<Session>,
    width: f32,
    height: f32,
) -> (AnyWindowHandle, Entity<PlayView>) {
    open_with_bounds(
        cx,
        cards,
        config,
        session,
        WindowBounds::Windowed(Bounds::new(
            point(px(0.), px(0.)),
            size(px(width), px(height)),
        )),
    )
}

fn open_with_bounds(
    cx: &mut TestAppContext,
    cards: Arc<Cards>,
    config: PlayConfig,
    session: Option<Session>,
    window_bounds: WindowBounds,
) -> (AnyWindowHandle, Entity<PlayView>) {
    cx.update(cardsim_gui::init);
    cx.update(|cx| {
        let options = PlayOptions {
            decks: common::test_decks(),
            config,
            initial_session: session,
            show_hidden: false,
            images_dir: None,
            user_db: Path::new(env!("CARGO_TARGET_TMPDIR")).join("card-parts-unused"),
            title: "test".to_string(),
            focus: true,
            show: true,
            saved_settings: cardsim_app::Settings::default(),
            settings: cardsim_app::Settings::default(),
            settings_path: None,
        };
        let (window, view) = gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(window_bounds),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| PlayView::new(cards, options, window, cx)),
        )
        .expect("open the test window");
        let handle = window.downcast::<Root>().expect("a Base Root").into();
        (handle, view)
    })
}

/// 進化を優先し、次にプレイ、それ以外はターン終了で進める対局。超進化が出るまで進める。
fn evolve_session(cards: &Cards, seed: u64) -> Session {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let setup = GameSetup::new(
        seed,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [player(&sword), opponent(&dragon)],
    );
    let mut session = Session::start(cards, setup).expect("a new game");
    for _ in 0..400 {
        if session.is_over() {
            break;
        }
        let legal = session.game().legal_actions(cards.db());
        let next = legal
            .iter()
            .copied()
            .find(|action| matches!(action, Action::Mulligan { .. }))
            .or_else(|| {
                legal
                    .iter()
                    .copied()
                    .find(|action| matches!(action, Action::SuperEvolve { .. }))
            })
            .or_else(|| {
                legal
                    .iter()
                    .copied()
                    .find(|action| matches!(action, Action::Evolve { .. }))
            })
            .or_else(|| {
                legal
                    .iter()
                    .copied()
                    .find(|action| matches!(action, Action::Play { .. }))
            })
            .or_else(|| {
                legal
                    .iter()
                    .copied()
                    .find(|action| matches!(action, Action::Choose(_)))
            })
            .unwrap_or(Action::EndTurn);
        session.apply(cards, next);
        let board = cards.board(&session, session.visibility(false));
        if [Seat::First, Seat::Second].iter().any(|&seat| {
            board
                .seat(seat)
                .board
                .iter()
                .any(|card| card.evolution == Evolution::SuperEvolved)
        }) {
            return session;
        }
    }
    panic!("no game reached a super evolution in 400 moves");
}

fn bounds_of(window: &Window, id: impl Into<gpui_kit::ElementId>) -> Bounds<gpui_kit::Pixels> {
    window.find(id).bounds()
}

/// 手札を7・8・9枚にした時点の対局（先攻の席）。マリガンのあとはターンを終えるだけ。
fn hand_count_sessions(cards: &Cards, seed: u64) -> Vec<(usize, Session)> {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let setup = GameSetup::new(
        seed,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [player(&sword), player(&dragon)],
    );
    let mut session = Session::start(cards, setup).expect("a new game");
    let mut out: Vec<(usize, Session)> = Vec::new();
    for _ in 0..80 {
        let hand = session.game().player(Seat::First).hand.len();
        if (7..=9).contains(&hand) && !out.iter().any(|(count, _)| *count == hand) {
            out.push((hand, session.clone()));
            if out.len() == 3 {
                break;
            }
        }
        let legal = session.game().legal_actions(cards.db());
        let next = legal
            .iter()
            .copied()
            .find(|action| matches!(action, Action::Mulligan { .. }))
            .or_else(|| {
                legal
                    .iter()
                    .copied()
                    .find(|action| matches!(action, Action::Choose(_)))
            })
            .unwrap_or(Action::EndTurn);
        if !session.apply(cards, next) {
            break;
        }
    }
    out
}

#[gpui_kit::test]
fn the_board_card_super_evolution_and_hand_have_the_sizes_of_the_mock(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let session = evolve_session(&cards, 5);
    let (handle, view) = open(cx, cards, config(Humans::First), Some(session));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let screen = view.read(cx).screen().expect("a game");
        let mut saw_wide = false;
        for seat in [Seat::First, Seat::Second] {
            for card in &screen.board.seat(seat).board {
                let bounds = bounds_of(window, ids::board(seat, card.slot));
                let width = if card.evolution == Evolution::SuperEvolved {
                    saw_wide = true;
                    WIDE_W
                } else {
                    BOARD_W
                };
                assert_eq!(bounds.size.width, px(width), "the board card's width");
                assert_eq!(bounds.size.height, px(CARD_H), "the board card's height");
            }
            // 場の段はカードの高さと進化の飾りの分9を足した高さ。
            let row = bounds_of(window, ids::field(seat));
            assert_eq!(row.size.height, px(BOARD_ROW_H), "the field row's height");
        }
        assert!(saw_wide, "the board shows a super evolution");
        // 表の手札。
        for (slot, card) in screen.board.seat(Seat::First).hand.iter().enumerate() {
            if matches!(card, HandView::FaceUp(_)) {
                let bounds = bounds_of(window, ids::hand(Seat::First, slot));
                assert_eq!(bounds.size.width, px(HAND_W), "the hand card's width");
                assert_eq!(bounds.size.height, px(HAND_H), "the hand card's height");
            }
        }
        // 相手の手札は裏で、表と同じ大きさ。
        let hidden = screen
            .board
            .seat(Seat::Second)
            .hand
            .iter()
            .position(|card| matches!(card, HandView::Hidden))
            .expect("the opponent's hand is face down");
        let bounds = bounds_of(window, ids::hand(Seat::Second, hidden));
        assert_eq!(bounds.size.width, px(HAND_W), "the back's width");
        assert_eq!(bounds.size.height, px(HAND_H), "the back's height");
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_rows_keep_their_heights_when_the_hands_are_shown(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let session = evolve_session(&cards, 5);
    let (handle, view) = open(cx, cards, config(Humans::First), Some(session));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let before = positions(window, &view, cx);
        view.update(cx, |view, cx| view.set_show_hidden(true, cx));
        window.render_frame(cx);
        let after = positions(window, &view, cx);
        // 手札の公開の切り替えで、リーダー・場・手札の位置が動かない。
        assert_eq!(before, after, "the screen moved when the hands were shown");
    })
    .unwrap();
}

/// リーダー・場の段・手札の段・手札のカードの位置。
fn positions(window: &Window, view: &Entity<PlayView>, cx: &mut App) -> Vec<([f32; 4], String)> {
    let screen = view.read(cx).screen().expect("a game").clone();
    let mut out = Vec::new();
    for seat in [Seat::First, Seat::Second] {
        for id in [ids::leader(seat), ids::field(seat), ids::hand_row(seat)] {
            let bounds = bounds_of(window, id.clone());
            out.push((
                [
                    bounds.origin.x.as_f32(),
                    bounds.origin.y.as_f32(),
                    bounds.size.width.as_f32(),
                    bounds.size.height.as_f32(),
                ],
                id.to_string(),
            ));
        }
        for slot in 0..screen.board.seat(seat).hand_len {
            let bounds = bounds_of(window, ids::hand(seat, slot));
            out.push((
                [
                    bounds.origin.x.as_f32(),
                    bounds.origin.y.as_f32(),
                    bounds.size.width.as_f32(),
                    bounds.size.height.as_f32(),
                ],
                ids::hand(seat, slot).to_string(),
            ));
        }
    }
    out
}

#[gpui_kit::test]
fn an_empty_field_row_keeps_the_height_of_a_row_with_cards(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let setup = GameSetup::new(
        5,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [player(&sword), player(&dragon)],
    );
    let session = Session::start(&cards, setup).expect("a new game");
    let (handle, view) = open(cx, cards, config(Humans::Both), Some(session));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let screen = view.read(cx).screen().expect("a game");
        for seat in [Seat::First, Seat::Second] {
            assert!(
                screen.board.seat(seat).board.is_empty(),
                "the opening board is empty"
            );
            let row = bounds_of(window, ids::field(seat));
            assert_eq!(
                row.size.height,
                px(BOARD_ROW_H),
                "the empty field row's height"
            );
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_hand_row_and_the_field_keep_their_place_as_the_hand_grows(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let session = evolve_session(&cards, 5);
    let (handle, view) = open(cx, cards, config(Humans::Both), Some(session));
    cx.update_window(handle, |_, window, cx| {
        let mut seen = Vec::new();
        for _ in 0..60 {
            if view.read(cx).session().is_none_or(Session::is_over) {
                break;
            }
            window.render_frame(cx);
            let screen = view.read(cx).screen().expect("a game");
            let hand = bounds_of(window, ids::hand_row(screen.bottom));
            let field = bounds_of(window, ids::field(screen.bottom));
            seen.push((
                screen.board.seat(screen.bottom).hand_len,
                hand.size.height.as_f32(),
                field.origin.y.as_f32(),
            ));
            let action = {
                let session = view.read(cx).session().expect("a game");
                session
                    .game()
                    .legal_actions(view.read(cx).cards().db())
                    .into_iter()
                    .find(|action| matches!(action, Action::Play { .. }))
                    .unwrap_or(Action::EndTurn)
            };
            view.update(cx, |view, cx| view.press_action(action, cx));
        }
        let heights: Vec<f32> = seen.iter().map(|(_, height, _)| *height).collect();
        let tops: Vec<f32> = seen.iter().map(|(_, _, top)| *top).collect();
        let counts: Vec<usize> = seen.iter().map(|(count, _, _)| *count).collect();
        assert!(
            counts.iter().any(|&count| count != counts[0]),
            "the hand changed its size while the test ran: {counts:?}"
        );
        assert!(
            heights.windows(2).all(|pair| pair[0] == pair[1]),
            "the hand row changed its height: {heights:?}"
        );
        assert!(
            tops.windows(2).all(|pair| pair[0] == pair[1]),
            "the field moved as the hand changed: {tops:?}"
        );
        assert_eq!(heights[0], px(HAND_H).as_f32(), "the hand row's height");
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_leader_and_the_first_hand_card_keep_their_place_as_the_hand_grows(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let sessions = hand_count_sessions(&cards, 5);
    assert_eq!(
        sessions.iter().map(|(count, _)| *count).collect::<Vec<_>>(),
        [7, 8, 9],
        "the game reaches hands of 7, 8 and 9 cards"
    );
    let mut positions = Vec::new();
    for (count, session) in sessions {
        let (handle, view) = open_sized(
            cx,
            cards.clone(),
            config(Humans::Both),
            Some(session),
            1600.,
            1000.,
        );
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let screen = view.read(cx).screen().expect("a game");
            assert_eq!(screen.board.seat(Seat::First).hand_len, count);
            // 上の席は手札の見出しが長いので、両席を見る。
            for seat in [Seat::First, Seat::Second] {
                let leader = bounds_of(window, ids::leader(seat));
                let first = bounds_of(window, ids::hand(seat, 0));
                positions.push((leader.origin.x.as_f32(), first.origin.x.as_f32()));
            }
        })
        .unwrap();
    }
    for (index, position) in positions.iter().enumerate() {
        assert_eq!(
            position,
            &positions[index % 2],
            "the leader or the first hand card moved as the hand grew: {positions:?}"
        );
    }
}

#[gpui_kit::test]
fn the_hands_and_the_fields_fit_in_the_board_column_at_the_default_size(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let hand9 = hand_count_sessions(&cards, 5)
        .into_iter()
        .find(|(count, _)| *count == 9)
        .expect("a hand of 9 cards")
        .1;
    let sessions = [("midgame", evolve_session(&cards, 5)), ("hand9", hand9)];
    for (label, session) in sessions {
        let (handle, _view) = open_sized(
            cx,
            cards.clone(),
            config(Humans::Both),
            Some(session),
            1600.,
            1000.,
        );
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(
                window.viewport_size(),
                size(px(1600.), px(1000.)),
                "{label}: the window is the default size"
            );
            let column = bounds_of(window, ids::PLAY_FIELD.to_string());
            for seat in [Seat::First, Seat::Second] {
                for id in [ids::hand_row(seat), ids::field(seat)] {
                    let bounds = bounds_of(window, id.clone());
                    assert!(
                        bounds.origin.x >= column.origin.x
                            && bounds.origin.y >= column.origin.y
                            && bounds.origin.x + bounds.size.width
                                <= column.origin.x + column.size.width
                            && bounds.origin.y + bounds.size.height
                                <= column.origin.y + column.size.height,
                        "{label}: {id} at {bounds:?} is outside the board column {column:?}"
                    );
                }
            }
        })
        .unwrap();
    }
}

#[gpui_kit::test]
fn the_hand_spreads_to_seven_and_fits_eight_and_nine_in_808(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let mut starts = Vec::new();
    for (count, session) in hand_count_sessions(&cards, 5) {
        let (handle, _view) = open_sized(
            cx,
            cards.clone(),
            config(Humans::Both),
            Some(session),
            1600.,
            1000.,
        );
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let first = bounds_of(window, ids::hand(Seat::First, 0));
            let last = bounds_of(window, ids::hand(Seat::First, count - 1));
            let span = last.origin.x + last.size.width - first.origin.x;
            assert!(span <= px(808.), "{count} cards span {span}, past 808");
            if count == 7 {
                for slot in 1..count {
                    let left = bounds_of(window, ids::hand(Seat::First, slot - 1));
                    let right = bounds_of(window, ids::hand(Seat::First, slot));
                    assert!(
                        left.origin.x + left.size.width <= right.origin.x,
                        "cards {} and {} overlap in a hand of seven",
                        slot - 1,
                        slot
                    );
                }
            }
            starts.push(first.origin.x.as_f32());
        })
        .unwrap();
    }
    assert!(
        starts.windows(2).all(|pair| pair[0] == pair[1]),
        "the hand's left edge moved as the count changed: {starts:?}"
    );
}

#[test]
fn the_crop_window_is_the_same_rectangle_for_every_card() {
    // 進化の状態ごとの画像の段と、切り抜いたあとの大きさを確かめる。
    assert_eq!(card_art_size(Evolution::None), ArtSize::Card);
    assert_eq!(card_art_size(Evolution::Evolved), ArtSize::Card);
    assert_eq!(card_art_size(Evolution::SuperEvolved), ArtSize::Wide);
    assert_eq!(ArtSize::Card.target((530, 687)), (216, 192));
    assert_eq!(ArtSize::Wide.target((530, 687)), (344, 192));
}

#[test]
fn the_crop_keeps_only_the_window_of_the_picture() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("card-parts-crop");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a temporary directory");

    // 領域の内側だけ緑。
    // 外側は上下左右で色を変える。
    // 領域の中央には白い印を置く。
    let mut source = image::RgbaImage::from_pixel(530, 687, image::Rgba([0, 255, 0, 255]));
    for y in 0..687 {
        for x in 0..530 {
            let color = if (262..271).contains(&x) && (317..326).contains(&y) {
                [255, 255, 255, 255]
            } else if x < 68 {
                [255, 0, 0, 255]
            } else if x >= 465 {
                [0, 0, 255, 255]
            } else if y < 145 {
                [255, 255, 0, 255]
            } else if y >= 498 {
                [255, 0, 255, 255]
            } else {
                [0, 255, 0, 255]
            };
            source.put_pixel(x, y, image::Rgba(color));
        }
    }
    let path = dir.join("card.png");
    source.save(&path).expect("the PNG is written");

    let picture = cardsim_gui::art::read(&path, ArtSize::Card).expect("the picture is read");
    let size = picture.size(0);
    assert_eq!((size.width.0, size.height.0), (216, 192));
    let bytes = picture.as_bytes(0).expect("the frame's bytes");
    // 領域の端の画素が緑に近いことを確かめる。
    for (x, y) in [
        (0, 0),
        (215, 0),
        (0, 191),
        (215, 191),
        (108, 0),
        (0, 96),
        (215, 96),
    ] {
        let [red, green, blue] = bgra(bytes, 216, x, y);
        assert!(
            green > 200 && red < 60 && blue < 60,
            "({x}, {y}) is {red}/{green}/{blue}, not the window's colour"
        );
    }
    let [red, green, blue] = bgra(bytes, 216, 108, 96);
    assert!(
        red > 230 && green > 230 && blue > 230,
        "the window's centre mark is missing: {red}/{green}/{blue}"
    );
}

#[test]
fn the_wide_crop_uses_the_shorter_window() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("card-parts-wide-crop");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a temporary directory");

    // 横長の領域（y145〜367）の内側だけ緑。
    // 領域の下は紫、左右と上は別の色にする。
    // 領域の中央には白い印を置く。
    let mut source = image::RgbaImage::from_pixel(530, 687, image::Rgba([0, 255, 0, 255]));
    for y in 0..687 {
        for x in 0..530 {
            let color = if (262..271).contains(&x) && (252..261).contains(&y) {
                [255, 255, 255, 255]
            } else if x < 68 {
                [255, 0, 0, 255]
            } else if x >= 465 {
                [0, 0, 255, 255]
            } else if y < 145 {
                [255, 255, 0, 255]
            } else if y >= 367 {
                [255, 0, 255, 255]
            } else {
                [0, 255, 0, 255]
            };
            source.put_pixel(x, y, image::Rgba(color));
        }
    }
    let path = dir.join("wide.png");
    source.save(&path).expect("the PNG is written");

    let picture = cardsim_gui::art::read(&path, ArtSize::Wide).expect("the picture is read");
    let size = picture.size(0);
    assert_eq!((size.width.0, size.height.0), (344, 192));
    let bytes = picture.as_bytes(0).expect("the frame's bytes");
    for (x, y) in [
        (0, 0),
        (343, 0),
        (0, 191),
        (343, 191),
        (172, 0),
        (0, 96),
        (343, 96),
    ] {
        let [red, green, blue] = bgra(bytes, 344, x, y);
        assert!(
            green > 200 && red < 60 && blue < 60,
            "({x}, {y}) is {red}/{green}/{blue}, not the wide window"
        );
    }
    let [red, green, blue] = bgra(bytes, 344, 172, 96);
    assert!(
        red > 230 && green > 230 && blue > 230,
        "the wide window's centre mark is missing: {red}/{green}/{blue}"
    );
}

#[test]
fn the_detail_picture_is_not_cropped() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("card-parts-detail");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a temporary directory");

    // 四半分で色を変え、画像の中央に白い印を置く。
    let mut source = image::RgbaImage::from_pixel(530, 687, image::Rgba([0, 255, 0, 255]));
    for y in 0..687 {
        for x in 0..530 {
            let color = if (255..275).contains(&x) && (333..353).contains(&y) {
                [255, 255, 255, 255]
            } else if x < 265 && y < 343 {
                [255, 0, 0, 255]
            } else if x >= 265 && y < 343 {
                [0, 255, 0, 255]
            } else if x < 265 {
                [0, 0, 255, 255]
            } else {
                [255, 255, 0, 255]
            };
            source.put_pixel(x, y, image::Rgba(color));
        }
    }
    let path = dir.join("detail.png");
    source.save(&path).expect("the PNG is written");
    let picture = cardsim_gui::art::read(&path, ArtSize::Detail).expect("the picture is read");
    let size = picture.size(0);
    assert_eq!(size.width.0, 520);
    // 切り抜かないので、元の縦横比のまま縮む。
    let height = (520. * 687. / 530.0_f32).round() as u32;
    assert_eq!(size.height.0 as u32, height);
    let bytes = picture.as_bytes(0).expect("the frame's bytes");
    let at = |x: u32, y: u32| bgra(bytes, 520, x, y);
    // 中央の白い印が画像の中央に残る。
    let [red, green, blue] = at(260, height / 2);
    assert!(
        red > 240 && green > 240 && blue > 240,
        "the centre mark is missing: {red}/{green}/{blue}"
    );
    // 四半分の色も元の位置のまま。
    assert_eq!(at(130, 168), [255, 0, 0], "top left");
    assert_eq!(at(390, 168), [0, 255, 0], "top right");
    assert_eq!(at(130, 505), [0, 0, 255], "bottom left");
    assert_eq!(at(390, 505), [255, 255, 0], "bottom right");
}

/// BGRAの画素をRGBで返す。
fn bgra(bytes: &[u8], width: u32, x: u32, y: u32) -> [u8; 3] {
    let at = ((y * width + x) * 4) as usize;
    [bytes[at + 2], bytes[at + 1], bytes[at]]
}
