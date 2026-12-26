//! カード画像の読み込みのテスト（gpui-kit の `test-support`）。
//!
//! PNGはテストの中で一時ディレクトリに作る。
//! 自作のカードの絵のキーをそのままファイル名にする。
//! Windows では画素を見る検査をしないので、何を描くか（`ArtStore::drawn`）と状態で確かめる。
//! 画素そのものは `gui-ctl shot` で撮って確かめる。

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use cardsim_app::{Cards, DeckFile, GameSetup, HandView, Match, PlayerRecord, Seat, Session};
use cardsim_eumenides::GreedyAgent;
use cardsim_gui_board::ids as board_ids;
use cardsim_gui_parts::art::{ArtSize, ArtState, Drawn};
use cardsim_gui_play::{PlayConfig, PlayOptions, PlayView};
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Entity, TestAppContext, test::TestWindowExt as _,
};

fn player(deck: &DeckFile) -> PlayerRecord {
    cardsim_app::deck_player(deck, "greedy")
}

/// greedy 同士の対局を最後まで指した記録を開き直した、読むだけの対局。
fn record_session(cards: &Cards, seed: u64) -> Session {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let setup = GameSetup::new(
        seed,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [player(&sword), player(&dragon)],
    );
    let mut session = Session::start(cards, setup).expect("a new game");
    let mut agent = GreedyAgent::new(seed);
    while !session.is_over() && session.len() < 400 {
        session
            .step_agent(cards, &mut agent)
            .expect("the agent acts");
    }
    let record = session.to_record(cards).expect("a record");
    let mut opened = Session::default();
    opened
        .open(cards, &record, "test.kamo")
        .expect("the record replays");
    opened
}

/// 両デッキのカードの絵のキー。実装の手順で作らず、手で書いた期待値を使う。
fn deck_keys() -> BTreeSet<String> {
    cardsim_testcards::DECK_ART_KEYS
        .iter()
        .map(std::string::ToString::to_string)
        .collect()
}

/// テストの一時ディレクトリ。前のテストのファイルを残さない。
fn image_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a temporary directory");
    dir
}

/// カードの絵（530×687）を `dir` に書く。絵の中身は問わない。
fn write_png(dir: &Path, key: &str) {
    let buffer = image::RgbaImage::from_pixel(530, 687, image::Rgba([200, 40, 40, 255]));
    buffer
        .save(dir.join(format!("{key}.png")))
        .expect("the PNG is written");
}

fn open(
    cx: &mut TestAppContext,
    cards: Arc<Cards>,
    session: Session,
    show_hidden: bool,
    images_dir: Option<PathBuf>,
) -> (AnyWindowHandle, Entity<PlayView>) {
    let config = PlayConfig {
        decks: [0, 0],
        delay: Duration::ZERO,
        ..PlayConfig::default()
    };
    let initial_match = Match::from_session(cards.clone(), session, config.agent, config.seed);
    let options = PlayOptions {
        decks: Vec::new(),
        config,
        initial_match: Some(initial_match),
        show_hidden,
        record_file_name: None,
        name: None,
    };
    let opened = common::open_play(
        cx,
        cards,
        options,
        images_dir,
        Path::new(env!("CARGO_TARGET_TMPDIR")).join("art-unused"),
        None,
    );
    (opened.handle, opened.view)
}

/// 画面の場と手札のカードのキー。伏せた手札は含まない。
fn screen_keys(view: &PlayView) -> Vec<(String, ArtSize)> {
    view.screen().expect("a game").art_keys(None)
}

#[gpui_kit::test]
fn opening_a_record_starts_the_pictures_of_both_decks_before_the_first_frame(
    cx: &mut TestAppContext,
) {
    let cards = common::test_cards();
    let session = record_session(&cards, 3);
    let keys: Vec<String> = deck_keys().into_iter().collect();
    assert!(!keys.is_empty(), "the decks have pictures");
    let dir = image_dir("both-decks");
    for key in &keys {
        write_png(&dir, key);
    }
    let (_handle, view) = open(cx, Arc::new(cards), session, false, Some(dir));

    // まだ1フレームも描いていないが、両デッキの絵の読み込みが始まっている。
    cx.update(|cx| {
        let art = view.read(cx).art().read(cx);
        assert_eq!(art.pending(), keys.len(), "every deck picture is loading");
        for key in &keys {
            assert!(
                matches!(art.state(key, ArtSize::Card), Some(ArtState::Loading)),
                "{key} is loading"
            );
            // 読み込み中は色だけを描く。
            assert!(
                matches!(art.drawn(Some(key), ArtSize::Card), Drawn::Blank),
                "{key} draws a picture before it is loaded"
            );
        }
    });
    cx.run_until_parked();
    cx.update(|cx| {
        let art = view.read(cx).art().read(cx);
        assert_eq!(art.pending(), 0, "every deck picture has loaded");
        for key in &keys {
            assert!(
                matches!(art.state(key, ArtSize::Card), Some(ArtState::Ready(_))),
                "{key} is ready"
            );
            assert!(
                matches!(art.drawn(Some(key), ArtSize::Card), Drawn::Picture(_)),
                "{key} does not draw its picture"
            );
        }
    });
}

#[gpui_kit::test]
fn a_frame_after_loading_does_not_draw_a_picture_that_is_still_loading(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let session = record_session(&cards, 3);
    let keys = deck_keys();
    let dir = image_dir("drawn-after-loading");
    // 最後の盤面にはデッキの外のトークンも出る。
    for key in keys
        .iter()
        .map(String::as_str)
        .chain(["test-art-902", "test-evo-art-902"])
    {
        write_png(&dir, key);
    }
    let cards = Arc::new(cards);
    let (handle, view) = open(cx, cards.clone(), session, false, Some(dir));
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        let last = view.read(cx).session().expect("a game").len() - 1;
        assert!(view.update(cx, |view, cx| view.go_to(last, cx)));
        window.render_frame(cx);
        let screen = screen_keys(view.read(cx));
        assert!(!screen.is_empty(), "the last board has cards on it");
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let view = view.read(cx);
        let art = view.art().read(cx);
        assert_eq!(art.pending(), 0, "nothing waits for a picture when drawn");
        for (key, size) in screen_keys(view) {
            assert!(
                !matches!(art.state(&key, size), Some(ArtState::Loading)),
                "{key} is still loading when it is drawn"
            );
            assert!(
                matches!(art.drawn(Some(&key), size), Drawn::Picture(_)),
                "{key} is drawn without its picture"
            );
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_picture_that_cannot_be_read_shows_the_emblem_and_is_not_read_again(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let session = record_session(&cards, 3);
    let keys: Vec<String> = deck_keys().into_iter().collect();
    let dir = image_dir("unreadable");
    // 壊れたPNGを1枚だけ置き、ほかのファイルは無いままにする。
    let broken = keys[0].clone();
    std::fs::write(dir.join(format!("{broken}.png")), b"not a png").expect("the file is written");
    let cards = Arc::new(cards);
    let (handle, view) = open(cx, cards.clone(), session, false, Some(dir));
    cx.run_until_parked();
    cx.update(|cx| {
        let art = view.read(cx).art().read(cx);
        assert_eq!(art.pending(), 0, "every failed picture has finished");
        for key in &keys {
            assert!(
                matches!(art.state(key, ArtSize::Card), Some(ArtState::Failed)),
                "{key} could not be read"
            );
            // 絵を読み込めない札はクラス色と種類の記号を使う。
            assert!(
                matches!(art.drawn(Some(key), ArtSize::Card), Drawn::Emblem),
                "{key} does not draw the emblem"
            );
        }
    });
    // 場に出ているカードをもう一度描いても、読めなかった絵は頼み直さない。
    let shown: Vec<String> = cx
        .update_window(handle, |_, window, cx| {
            let last = view.read(cx).session().expect("a game").len() - 1;
            assert!(view.update(cx, |view, cx| view.go_to(last, cx)));
            window.render_frame(cx);
            screen_keys(view.read(cx))
                .into_iter()
                .map(|(key, _)| key)
                .filter(|key| keys.contains(key))
                .collect()
        })
        .unwrap();
    assert!(!shown.is_empty(), "the last board shows cards of the decks");
    cx.update(|cx| {
        let art = view.read(cx).art().read(cx);
        for key in &shown {
            assert!(
                matches!(art.state(key, ArtSize::Card), Some(ArtState::Failed)),
                "{key} was read again"
            );
            assert!(
                matches!(art.drawn(Some(key), ArtSize::Card), Drawn::Emblem),
                "{key} stops drawing the emblem"
            );
        }
    });
}

#[gpui_kit::test]
fn a_card_of_no_deck_is_read_only_when_the_screen_needs_it(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let mut session = record_session(&cards, 3);
    let decks = deck_keys();
    // 両デッキの外のカード（効果で出たトークンなど）が場に出る最初の手。
    let mut target = None;
    for step in 0..session.len() {
        session.goto(step);
        let board = cards.board(&session, session.visibility(false));
        for seat in [Seat::First, Seat::Second] {
            for card in &board.seat(seat).board {
                if let Some(key) = &card.image_key
                    && !decks.contains(key)
                {
                    target = Some((step, key.clone()));
                }
            }
        }
        if target.is_some() {
            break;
        }
    }
    let (step, key) = target.expect("a card outside the decks appears on the board");
    session.goto(0);
    let dir = image_dir("outside-the-decks");
    for hash in decks.iter().chain([&key]) {
        write_png(&dir, hash);
    }
    let cards = Arc::new(cards);
    let (handle, view) = open(cx, cards.clone(), session, false, Some(dir));
    cx.run_until_parked();
    cx.update(|cx| {
        let art = view.read(cx).art().read(cx);
        assert!(
            art.state(&key, ArtSize::Card).is_none(),
            "a card outside the decks is not read before it is shown"
        );
        assert!(
            matches!(art.drawn(Some(&key), ArtSize::Card), Drawn::Blank),
            "a card outside the decks draws no picture before it is shown"
        );
    });
    cx.update_window(handle, |_, window, cx| {
        assert!(view.update(cx, |view, cx| view.go_to(step, cx)));
        window.render_frame(cx);
        assert!(
            matches!(
                view.read(cx).art().read(cx).state(&key, ArtSize::Card),
                Some(ArtState::Loading)
            ),
            "showing the card starts reading it"
        );
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        let art = view.read(cx).art().read(cx);
        assert!(
            matches!(
                view.read(cx).art().read(cx).state(&key, ArtSize::Card),
                Some(ArtState::Ready(_))
            ),
            "the card is read once it is shown"
        );
        assert!(
            matches!(art.drawn(Some(&key), ArtSize::Card), Drawn::Picture(_)),
            "the card draws its picture once it is shown"
        );
    });
}

#[gpui_kit::test]
fn the_card_info_stays_blank_until_the_detail_is_loaded(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let session = record_session(&cards, 3);
    let keys = deck_keys();
    let dir = image_dir("detail-until-loaded");
    for key in &keys {
        write_png(&dir, key);
    }
    let cards = Arc::new(cards);
    // 相手の手札をクリックして詳細を出せるように、両方の手札を表にする。
    let (handle, view) = open(cx, cards.clone(), session, true, Some(dir));
    cx.run_until_parked();
    let key = cx.update(|cx| {
        let screen = view.read(cx).screen().expect("a game");
        match &screen.board.seat(Seat::Second).hand[0] {
            HandView::FaceUp(card) => card.image_key.clone().expect("a card of the deck"),
            HandView::Hidden => panic!("the hands are shown"),
        }
    });
    cx.update(|cx| {
        let art = view.read(cx).art().read(cx);
        assert!(
            art.state(&key, ArtSize::Detail).is_none(),
            "the detail is not read before it is shown"
        );
        // `Detail` がまだ無いので、カード情報の欄は色だけにする。場の絵を拡大しない。
        assert!(
            matches!(art.drawn(Some(&key), ArtSize::Detail), Drawn::Blank),
            "the detail waits for its own picture"
        );
        assert!(
            matches!(art.drawn(Some(&key), ArtSize::Card), Drawn::Picture(_)),
            "the board picture is drawn"
        );
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(board_ids::hand(Seat::Second, 0), cx);
        assert!(
            view.read(cx).info_card_name().is_some(),
            "the card is in the panel"
        );
        window.render_frame(cx);
        assert!(
            matches!(
                view.read(cx).art().read(cx).state(&key, ArtSize::Detail),
                Some(ArtState::Loading)
            ),
            "the panel starts reading the detail"
        );
        assert!(
            matches!(
                view.read(cx)
                    .art()
                    .read(cx)
                    .drawn(Some(&key), ArtSize::Detail),
                Drawn::Blank
            ),
            "the detail stays blank while it is loading"
        );
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        let art = view.read(cx).art().read(cx);
        let Drawn::Picture(card_picture) = art.drawn(Some(&key), ArtSize::Card) else {
            panic!("the board picture is not drawn");
        };
        let Drawn::Picture(detail) = art.drawn(Some(&key), ArtSize::Detail) else {
            panic!("the detail is not drawn");
        };
        assert!(
            !Arc::ptr_eq(&detail, &card_picture),
            "the detail replaces the board picture"
        );
    });
}

#[gpui_kit::test]
fn no_picture_is_read_without_an_images_directory(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let session = record_session(&cards, 3);
    let keys = deck_keys();
    let (handle, view) = open(cx, Arc::new(cards), session, false, None);
    cx.update(|cx| {
        let art = view.read(cx).art().read(cx);
        assert!(!art.has_images(), "there is no directory of pictures");
        assert_eq!(art.pending(), 0, "nothing is reading");
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let view = view.read(cx);
        assert_eq!(view.art().read(cx).pending(), 0, "drawing reads nothing");
        for (key, size) in screen_keys(view) {
            assert!(
                view.art().read(cx).state(&key, size).is_none(),
                "{key} was read"
            );
            // 絵を使わない札はクラス色と種類の記号で描く。
            assert!(
                matches!(view.art().read(cx).drawn(Some(&key), size), Drawn::Emblem),
                "{key} does not draw the emblem"
            );
        }
        for key in &keys {
            assert!(
                view.art().read(cx).state(key, ArtSize::Card).is_none(),
                "{key} was read"
            );
            assert!(
                matches!(
                    view.art().read(cx).drawn(Some(key), ArtSize::Card),
                    Drawn::Emblem
                ),
                "{key} does not draw the emblem"
            );
        }
    })
    .unwrap();
}
