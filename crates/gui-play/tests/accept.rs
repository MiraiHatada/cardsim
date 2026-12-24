#![allow(
    clippy::disallowed_methods,
    reason = "the tests compare the screen with the game and the card data"
)]

//! 対局検証が受け取る頼み：開いた記録のタブと、新しい対局のカードデータ。

use std::sync::Arc;

use cardsim_app::{AgentKind, Cards, DeckFile, Environment, Match, ScreenName, Session, UserStore};
use cardsim_gui_frame::Request;
use cardsim_gui_play::{Humans, PlayConfig, PlayOptions, ids};
use gpui_kit::AppContext as _;
use gpui_kit::test::TestWindowExt as _;

mod common;

/// 対局の始め方。`decks` は開始画面で選べるデッキ。
fn options(
    decks: Vec<cardsim_app::StoredDeck>,
    initial_match: Option<Match>,
    record_file_name: Option<String>,
) -> PlayOptions {
    PlayOptions {
        decks,
        config: PlayConfig {
            decks: [0, 1],
            humans: Humans::Both,
            ..PlayConfig::default()
        },
        initial_match,
        show_hidden: false,
        record_file_name,
        name: None,
    }
}

/// `db` に自作の2つのデッキを入れて、保存に使える版のIDを持つデッキを返す。
fn store_decks(db: &std::path::Path) -> Vec<cardsim_app::StoredDeck> {
    let mut store = UserStore::open(db).expect("the store opens");
    for file in [common::test_sword(), common::test_dragon()] {
        let cards: Vec<cardsim_app::CardEntry> =
            file.deck.cards.iter().map(|card| card.value).collect();
        let name = file.deck.name().unwrap_or_default();
        let mut write = store.write().expect("the write starts");
        write
            .insert_deck(&cardsim_app::NewDeck {
                name,
                class: file.class(),
                format: cardsim_app::Format::rotation(cardsim_app::Environment::new(10, 0)),
                cards: &cards,
            })
            .expect("the deck is inserted");
        write.commit().expect("the write commits");
    }
    store.list_decks().expect("the decks are listed")
}

/// 記録を見るだけの対局。`cards` をその対局のカードデータとして持つ。
fn opened_record(cards: Arc<Cards>, decks: &[DeckFile; 2], seed: u64) -> Match {
    let [first, second] = decks;
    let players = [
        common::player(first, "greedy"),
        common::player(second, "human"),
    ];
    let setup = cardsim_app::GameSetup::new(
        seed,
        [first.deck_list().expand(), second.deck_list().expand()],
        players,
    );
    let mut session = Session::start(&cards, setup).expect("valid decks");
    let mut agent = cardsim_eumenides::RandomAgent::new(seed ^ 0x77);
    for _ in 0..5 {
        if session.is_over() || session.step_agent(&cards, &mut agent).is_none() {
            break;
        }
    }
    let record = session.to_record(&cards).expect("the record writes");
    Match::open(cards, &record, "test", 0, AgentKind::Greedy, 1).expect("the record opens")
}

/// 枠に描く。
fn frame(cx: &mut gpui_kit::TestAppContext, handle: gpui_kit::AnyWindowHandle) {
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .expect("the window is open");
}

/// 頼みを預ける。枠が見張っている `Requests` に書く。
fn put(cx: &mut gpui_kit::TestAppContext, opened: &common::OpenedPlay, game: Match) {
    let requests = opened.requests.clone();
    cx.update(|cx| {
        requests.update(cx, |requests, cx| {
            requests.put(Request::OpenMatch { game, name: None }, cx);
        });
    });
}

/// 保存していない対局があっても、記録は新しいタブに開く。対局はそのまま残る。
#[gpui_kit::test]
fn a_record_opens_in_a_new_tab_and_leaves_the_unsaved_game(cx: &mut gpui_kit::TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let test_decks = [common::test_sword(), common::test_dragon()];
    let root = std::env::temp_dir().join(format!(
        "cardsim-play-accept-{}-unsaved",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let db = root.join("user").join("cardsim.db");
    let decks = store_decks(&db);
    let opened = common::open_play(
        cx,
        cards.clone(),
        options(decks, None, None),
        None,
        db.clone(),
        None,
    );
    // 1手だけ指した対局。保存していない。
    cx.update(|cx| {
        opened.view.update(cx, |view, cx| {
            view.start(cx);
            let action = *view
                .session()
                .expect("the game started")
                .game()
                .legal_actions(view.cards().db())
                .first()
                .expect("a legal action");
            view.press_action(action, cx);
        });
    });
    let steps = cx.update(|cx| opened.view.read(cx).session().expect("a game").len());

    let record =
        opened_record(cards.clone(), &test_decks, 7).with_record(cardsim_app::RecordId::new(7));
    put(cx, &opened, record);
    frame(cx, opened.handle);
    assert_eq!(
        cx.update(|cx| opened.shell.read(cx).front()),
        ScreenName::Play
    );
    let (count, read_only, record_id) = cx.update(|cx| {
        let tabs = opened.tabs.read(cx);
        let view = tabs.front_view().read(cx);
        (
            tabs.tab_count(),
            view.screen().expect("a game").read_only,
            view.game().and_then(cardsim_app::Match::record),
        )
    });
    assert_eq!(count, 2, "the record opened in its own tab");
    assert!(read_only, "the record is read only");
    assert_eq!(record_id, Some(cardsim_app::RecordId::new(7)));

    // 元の対局は消えず、手数もそのまま。
    cx.update(|cx| {
        let view = opened.view.read(cx);
        assert!(view.has_unsaved_changes(), "the game is still unsaved");
        assert_eq!(view.session().expect("a game").len(), steps);
    });
    let _ = std::fs::remove_dir_all(root);
}

/// 旧環境の記録を開いた後も「新しい対局」は起動時の環境で始まる。
#[gpui_kit::test]
fn a_new_game_after_a_record_of_an_old_environment_is_played_in_the_startup_environment(
    cx: &mut gpui_kit::TestAppContext,
) {
    let old = Environment::new(6, 2);
    // 起動時の環境は対局に使うデッキに合わせて第10弾にする。
    let startup_environment = Environment::new(10, 1);
    let startup =
        Arc::new(Cards::from_table(Some(startup_environment)).expect("the startup card data"));
    assert_ne!(startup_environment, old, "the two environments differ");
    let record = {
        let cards = Arc::new(Cards::from_table(Some(old)).expect("the old card data"));
        let decks = ["env06/r2/sword_aggro", "env06/r2/dragon_ramp"].map(common::require_deck);
        opened_record(cards, &decks, 7)
    };
    let decks = [common::SWORD_DECK, common::DRAGON_DECK].map(common::require_deck);
    let opened = common::open_play(
        cx,
        startup,
        options(common::stored(decks), None, None),
        None,
        std::path::PathBuf::new(),
        None,
    );
    let record = record.with_record(cardsim_app::RecordId::new(7));
    put(cx, &opened, record);
    frame(cx, opened.handle);
    assert_eq!(
        cx.update(|cx| opened.view.read(cx).cards().data_environment()),
        old,
        "the record uses the card data of its environment"
    );

    // 「新しい対局」は記録を消さず、始める前の画面のタブを足す。
    cx.update_window(opened.handle, |_, window, cx| {
        window.click(ids::PLAY_NEW, cx);
    })
    .expect("the window is open");
    let front = cx.update(|cx| opened.tabs.read(cx).front_view().clone());
    cx.update(|cx| {
        front.update(cx, |view, cx| {
            assert!(view.is_setup(), "the new tab is the screen before a game");
            view.start(cx);
        });
    });
    cx.update(|cx| {
        let view = front.read(cx);
        let session = view.session().expect("the new game started");
        assert!(!session.is_read_only(), "the new game is played");
        assert_eq!(view.cards().data_environment(), startup_environment);
    });
}
