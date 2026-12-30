#![allow(
    clippy::disallowed_methods,
    reason = "the tests compare the screen with the game and the card data"
)]

//! 対局を始める前の画面。デッキや対戦の形を選ぶ操作と、対局に反映する値、保存する値を確かめる。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use cardsim_app::{
    AgentKind, Cards, DeckId, GameForm, NewGame, Seat, StoredDeck, UserStore, import_deck,
};
use cardsim_gui_board::ids as board_ids;
use cardsim_gui_parts::widgets::select_item;
use cardsim_gui_play::{Gap, PlayView, ids};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Bounds, ElementId, Entity, ScrollDelta, TestAppContext, WindowBounds, point,
    px, size,
};

mod common;

use common::{Config, Humans, NORMAL_GAP, OpenedPlay, click, config, frame, open_setup, press};

/// 乱数のシード（8桁まで）と重ならないシード。
const LONG_SEED: &str = "123456789";

/// 呼び出しごとに別のDBのパスを返す。
fn unused_db() -> PathBuf {
    static OPENED: AtomicUsize = AtomicUsize::new(0);
    let index = OPENED.fetch_add(1, Ordering::Relaxed);
    emptied_db(&format!("{}-{index}", std::process::id()))
}

/// プロセス番号が再利用されても前の実行のDBを開かないように、`name` のディレクトリを削除してからDBのパスを返す。
/// ディレクトリが存在するのに削除できなければ panic する。
fn emptied_db(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("setup")
        .join(name);
    match std::fs::remove_dir_all(&dir) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => panic!("cannot remove {}: {error}", dir.display()),
    }
    dir.join("cardsim.db")
}

#[test]
fn a_database_left_at_the_same_place_is_gone_before_the_place_is_used() {
    let name = format!("{}-leftover", std::process::id());
    let db = emptied_db(&name);
    add_deck(&db, &common::test_cards());
    let decks = |db: &Path| {
        UserStore::open(db)
            .and_then(|store| store.list_decks())
            .expect("the decks")
            .len()
    };
    assert_eq!(decks(&db), 1);
    assert_eq!(emptied_db(&name), db);
    assert_eq!(decks(&db), 0, "the deck of the earlier run is still there");
}

/// 3つのデッキ（番号0がロイヤル、1がドラゴン、2が予備のロイヤル）で、左に0、右に1を選んだ画面。
fn open(cx: &mut TestAppContext) -> OpenedPlay {
    open_with(cx, config(Humans::First))
}

fn open_with(cx: &mut TestAppContext, start: Config) -> OpenedPlay {
    open_setup(
        cx,
        Arc::new(common::test_cards()),
        common::test_decks(),
        start,
        unused_db(),
    )
}

fn chosen(opened: &OpenedPlay, cx: &mut TestAppContext) -> [Option<DeckId>; 2] {
    cx.update(|cx| opened.view.read(cx).new_game().decks)
}

fn decks(left: i64, right: i64) -> [Option<DeckId>; 2] {
    [Some(DeckId::new(left)), Some(DeckId::new(right))]
}

fn present(opened: &OpenedPlay, cx: &mut TestAppContext, id: impl Into<ElementId>) -> bool {
    frame(cx, opened.handle);
    let id = id.into();
    cx.update_window(opened.handle, |_, window, _| window.try_find(id).is_some())
        .expect("the window is open")
}

fn label(opened: &OpenedPlay, cx: &mut TestAppContext, id: impl Into<ElementId>) -> String {
    frame(cx, opened.handle);
    let id = id.into();
    cx.update_window(opened.handle, |_, window, _| {
        window.find(id).label().unwrap_or_default().to_string()
    })
    .expect("the window is open")
}

fn value(opened: &OpenedPlay, cx: &mut TestAppContext, id: impl Into<ElementId>) -> String {
    frame(cx, opened.handle);
    let id = id.into();
    cx.update_window(opened.handle, |_, window, _| {
        window.find(id).value().unwrap_or_default().to_string()
    })
    .expect("the window is open")
}

fn disabled(opened: &OpenedPlay, cx: &mut TestAppContext, id: impl Into<ElementId>) -> bool {
    frame(cx, opened.handle);
    let id = id.into();
    cx.update_window(opened.handle, |_, window, _| {
        window.find(id).disabled() == Some(true)
    })
    .expect("the window is open")
}

/// フォーカスのある入力欄に打つ。
fn input(opened: &OpenedPlay, cx: &mut TestAppContext, text: &str) {
    frame(cx, opened.handle);
    cx.update_window(opened.handle, |_, window, cx| window.input(text, cx))
        .expect("the window is open");
}

/// シードの欄の中身を `text` にする。
fn type_seed(opened: &OpenedPlay, cx: &mut TestAppContext, text: &str) {
    click(opened, cx, ids::PLAY_SEED.into());
    press(opened, cx, "ctrl-a");
    press(opened, cx, "backspace");
    input(opened, cx, text);
}

#[gpui_kit::test]
fn a_side_changes_only_when_a_deck_row_is_picked(cx: &mut TestAppContext) {
    let opened = open(cx);
    assert_eq!(chosen(&opened, cx), decks(0, 1));

    click(&opened, cx, ids::play_change(0));
    assert!(present(&opened, cx, ids::PLAY_DECK_PICKER));
    press(&opened, cx, "escape");
    assert!(!present(&opened, cx, ids::PLAY_DECK_PICKER), "Esc closes");
    assert_eq!(chosen(&opened, cx), decks(0, 1));

    click(&opened, cx, ids::play_change(0));
    assert!(present(&opened, cx, ids::PLAY_DECK_PICKER));
    click(&opened, cx, ids::play_seat(1));
    assert!(
        !present(&opened, cx, ids::PLAY_DECK_PICKER),
        "a click outside closes"
    );
    assert_eq!(chosen(&opened, cx), decks(0, 1));

    click(&opened, cx, ids::play_change(0));
    click(&opened, cx, ids::play_deck(DeckId::new(2)));
    assert!(!present(&opened, cx, ids::PLAY_DECK_PICKER));
    assert_eq!(chosen(&opened, cx), decks(2, 1));
    assert_eq!(label(&opened, cx, ids::play_change(0)), "test spare sword");
}

#[gpui_kit::test]
fn the_search_narrows_the_deck_list_to_the_matching_names_and_classes(cx: &mut TestAppContext) {
    let opened = open(cx);
    let listed = |cx: &mut TestAppContext| {
        [0, 1, 2].map(|id| present(&opened, cx, ids::play_deck(DeckId::new(id))))
    };
    click(&opened, cx, ids::play_change(1));
    assert_eq!(listed(cx), [true, true, true]);
    input(&opened, cx, "SPARE");
    assert_eq!(listed(cx), [false, false, true]);
    press(&opened, cx, "escape");

    // 開き直すと検索は空に戻る。
    click(&opened, cx, ids::play_change(1));
    assert_eq!(listed(cx), [true, true, true]);
    input(&opened, cx, "ドラゴン");
    assert_eq!(listed(cx), [false, true, false]);
}

#[gpui_kit::test]
fn swapping_exchanges_the_decks_of_the_two_sides(cx: &mut TestAppContext) {
    let opened = open(cx);
    click(&opened, cx, ids::PLAY_SWAP.into());
    assert_eq!(chosen(&opened, cx), decks(1, 0));
    assert_eq!(label(&opened, cx, ids::play_change(0)), "test dragon");
    assert_eq!(label(&opened, cx, ids::play_change(1)), "test sword");
}

#[gpui_kit::test]
fn the_game_form_renames_the_sides_and_shows_the_turn_order_only_against_a_cpu(
    cx: &mut TestAppContext,
) {
    let opened = open(cx);
    let sides =
        |cx: &mut TestAppContext| [0, 1].map(|side| label(&opened, cx, ids::play_seat(side)));
    let cpus =
        |cx: &mut TestAppContext| [0, 1].map(|side| present(&opened, cx, ids::play_cpu(side)));
    assert_eq!(sides(cx), ["自分", "相手"]);
    assert_eq!(cpus(cx), [false, true]);
    assert!(present(&opened, cx, ids::PLAY_ORDER_FIRST));

    click(&opened, cx, ids::PLAY_HUMAN_BOTH.into());
    assert_eq!(sides(cx), ["先攻", "後攻"]);
    assert_eq!(cpus(cx), [false, false]);
    assert!(!present(&opened, cx, ids::PLAY_ORDER_FIRST));

    click(&opened, cx, ids::PLAY_HUMAN_NONE.into());
    assert_eq!(sides(cx), ["先攻", "後攻"]);
    assert_eq!(cpus(cx), [true, true]);
    assert!(!present(&opened, cx, ids::PLAY_ORDER_FIRST));
}

/// 自分が後攻のときは、左（自分）のデッキが後攻の席、右（相手）のデッキが先攻の席に入る。
#[gpui_kit::test]
fn the_chosen_decks_turn_order_cpu_and_seed_reach_their_seats(cx: &mut TestAppContext) {
    let opened = open(cx);
    click(&opened, cx, ids::play_change(1));
    click(&opened, cx, ids::play_deck(DeckId::new(2)));
    click(&opened, cx, ids::PLAY_ORDER_SECOND.into());
    click(&opened, cx, ids::play_cpu(1));
    click(&opened, cx, ids::play_agent("random"));
    assert!(!present(&opened, cx, ids::PLAY_CPU_PICKER));
    type_seed(&opened, cx, "12345");
    assert_eq!(value(&opened, cx, ids::PLAY_SEED), "12345");
    click(&opened, cx, ids::PLAY_START.into());
    frame(cx, opened.handle);
    cx.update(|cx| {
        let view = opened.view.read(cx);
        let session = view.session().expect("the game started");
        assert_eq!(session.human_seats(), [false, true]);
        assert_eq!(session.setup().expect("a live game").seed, Some(12345));
        assert_eq!(
            view.screen().expect("a game").players,
            ["CPU（ランダム）/ test spare sword", "人間 / test sword"]
        );
    });
}

#[gpui_kit::test]
fn the_choices_are_kept_for_a_new_tab_only_after_a_game_starts(cx: &mut TestAppContext) {
    let opened = open(cx);
    let front = |cx: &mut TestAppContext| -> Entity<PlayView> {
        cx.update(|cx| opened.tabs.read(cx).front_view().clone())
    };
    click(&opened, cx, ids::PLAY_HUMAN_BOTH.into());
    click(&opened, cx, ids::PLAY_SWAP.into());
    type_seed(&opened, cx, LONG_SEED);
    click(&opened, cx, ids::PLAY_START.into());
    frame(cx, opened.handle);
    let started = cx.update(|cx| opened.view.read(cx).new_game());
    assert_eq!(started.form, GameForm::Manual);
    assert_eq!(started.decks, decks(1, 0));

    click(&opened, cx, ids::PLAY_NEW.into());
    let next = front(cx);
    cx.update(|cx| {
        let next = next.read(cx);
        assert!(next.session().is_none());
        assert_eq!(next.new_game(), started);
        assert_eq!(
            next.environment(),
            common::test_cards().data_environment(),
            "the environment is the latest one"
        );
        assert_ne!(next.seed_text(), LONG_SEED, "the seed is new");
    });

    // 始めないまま変えた値は覚えない。
    click(&opened, cx, ids::PLAY_HUMAN_NONE.into());
    click(&opened, cx, ids::PLAY_SWAP.into());
    click(&opened, cx, ids::play_doc_tab(0));
    click(&opened, cx, ids::PLAY_NEW.into());
    let third = front(cx);
    cx.update(|cx| {
        assert_ne!(third.entity_id(), next.entity_id());
        assert_eq!(third.read(cx).new_game(), started);
    });
}

/// 第10弾環境のロイヤルの見本は第5弾のカードを含むので、最新の第11弾のローテーションでは使えない [rule:deck.rotation]。
#[gpui_kit::test]
fn an_old_deck_can_start_after_the_environment_is_changed(cx: &mut TestAppContext) {
    let cards = Arc::new(Cards::from_table(None).expect("the card id table and the scripts"));
    let old = cards
        .environments()
        .into_iter()
        .find(|environment| environment.card_set.number() == 10)
        .expect("set 10 is an environment");
    let decks = common::stored([
        common::require_deck(common::SWORD_DECK),
        common::require_deck("env10/r1/haven_azvaldt"),
    ]);
    let opened = open_setup(cx, cards, decks, config(Humans::Both), unused_db());
    assert!(disabled(&opened, cx, ids::PLAY_START));
    assert_eq!(
        value(&opened, cx, ids::PLAY_NOTICE),
        "先攻のデッキを直すか、環境を変えると始められます"
    );
    assert!(present(&opened, cx, ids::play_trouble(0)));

    click(&opened, cx, ids::PLAY_ENVIRONMENT.into());
    let item = format!("{}-{}", old.card_set.number(), old.revision);
    click(&opened, cx, select_item(ids::PLAY_ENVIRONMENT, &item));
    assert_eq!(cx.update(|cx| opened.view.read(cx).environment()), old);
    assert!(!present(&opened, cx, ids::play_trouble(0)));
    assert!(!disabled(&opened, cx, ids::PLAY_START));
    click(&opened, cx, ids::PLAY_START.into());
    frame(cx, opened.handle);
    cx.update(|cx| {
        let view = opened.view.read(cx);
        assert!(view.session().is_some(), "the game started");
        assert_eq!(view.cards().data_environment(), old);
    });
}

#[gpui_kit::test]
fn a_seed_that_is_empty_or_too_large_disables_the_start(cx: &mut TestAppContext) {
    let opened = open(cx);
    type_seed(&opened, cx, "");
    assert!(disabled(&opened, cx, ids::PLAY_START));
    assert_eq!(
        value(&opened, cx, ids::PLAY_NOTICE),
        "シードに数字を入れると始められます"
    );
    // 数字でない文字は欄に入らない。
    input(&opened, cx, "a");
    assert_eq!(value(&opened, cx, ids::PLAY_SEED), "");
    input(&opened, cx, "18446744073709551616");
    assert!(disabled(&opened, cx, ids::PLAY_START));
    assert_eq!(
        value(&opened, cx, ids::PLAY_NOTICE),
        "シードの数が大きすぎます"
    );
    click(&opened, cx, ids::PLAY_SEED_RANDOM.into());
    assert!(!disabled(&opened, cx, ids::PLAY_START));
    let rerolled = value(&opened, cx, ids::PLAY_SEED);
    assert!((1..=8).contains(&rerolled.len()), "{rerolled}");
}

#[gpui_kit::test]
fn a_deck_imported_on_the_empty_screen_fills_both_sides_and_starts(cx: &mut TestAppContext) {
    let db = unused_db();
    let dir = db.parent().expect("a directory").to_path_buf();
    std::fs::create_dir_all(&dir).expect("a place to write");
    let file = dir.join("imported.damo");
    std::fs::write(&file, cardsim_kamo::write_deck(&common::test_sword())).expect("the deck");
    let opened = open_setup(
        cx,
        Arc::new(common::test_cards()),
        Vec::new(),
        config(Humans::Both),
        db,
    );
    assert!(present(&opened, cx, ids::PLAY_SETUP_EMPTY));
    assert!(!present(&opened, cx, ids::PLAY_START));

    click(&opened, cx, ids::PLAY_EMPTY_IMPORT.into());
    cx.simulate_path_prompt_response(|_| Some(vec![file.clone()]));
    cx.run_until_parked();

    assert!(!present(&opened, cx, ids::PLAY_SETUP_EMPTY));
    let [left, right] = chosen(&opened, cx);
    assert!(left.is_some());
    assert_eq!(left, right);
    click(&opened, cx, ids::PLAY_START.into());
    frame(cx, opened.handle);
    cx.update(|cx| assert!(opened.view.read(cx).session().is_some()));
}

#[gpui_kit::test]
fn a_game_between_cpus_advances_by_itself_and_waits_while_stepped_back(cx: &mut TestAppContext) {
    let opened = open_with(
        cx,
        Config {
            agent: AgentKind::Greedy,
            gap: Gap::Normal,
            ..config(Humans::First)
        },
    );
    click(&opened, cx, ids::PLAY_HUMAN_NONE.into());
    click(&opened, cx, ids::PLAY_START.into());
    let advance = |cx: &mut TestAppContext| {
        for _ in 0..3 {
            cx.run_until_parked();
            cx.executor().advance_clock(NORMAL_GAP);
            cx.run_until_parked();
        }
    };
    let steps = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let session = opened.view.read(cx).session().expect("a game");
            assert_eq!(session.human_seats(), [false, false]);
            session.len()
        })
    };
    let started = steps(cx);
    advance(cx);
    let running = steps(cx);
    assert!(running > started, "the CPUs move without any input");
    // 人がいない対局は両方の手札が見える。
    for seat in [Seat::First, Seat::Second] {
        assert_ne!(label(&opened, cx, board_ids::hand(seat, 0)), "SV:WB");
    }

    press(&opened, cx, "left");
    advance(cx);
    let waiting = steps(cx);
    advance(cx);
    assert_eq!(steps(cx), waiting, "stepping back stops the CPUs");

    press(&opened, cx, "end");
    advance(cx);
    assert!(steps(cx) > waiting, "the latest step resumes the game");
}

/// 対局開始前に最後のタブを閉じると、設定が新しいタブと同じ初期値に戻る。
#[gpui_kit::test]
fn closing_the_last_setup_screen_starts_over_like_a_new_tab(cx: &mut TestAppContext) {
    let cards = Arc::new(Cards::from_table(None).expect("the card id table and the scripts"));
    let latest = cards.data_environment();
    let old = cards.environments()[1];
    let opened = open_setup(
        cx,
        cards,
        common::test_decks(),
        config(Humans::First),
        unused_db(),
    );
    let fresh = cx.update(|cx| opened.view.read(cx).new_game());

    click(&opened, cx, ids::PLAY_HUMAN_NONE.into());
    click(&opened, cx, ids::PLAY_SWAP.into());
    type_seed(&opened, cx, LONG_SEED);
    click(&opened, cx, ids::PLAY_ENVIRONMENT.into());
    let item = format!("{}-{}", old.card_set.number(), old.revision);
    click(&opened, cx, select_item(ids::PLAY_ENVIRONMENT, &item));
    let front = cx.update(|cx| opened.tabs.read(cx).front_view().clone());
    cx.update(|cx| {
        assert_ne!(front.read(cx).new_game(), fresh);
        assert_eq!(front.read(cx).environment(), old);
    });

    click(&opened, cx, ids::play_doc_tab_close(0));
    let seed = value(&opened, cx, ids::PLAY_SEED);
    let front = cx.update(|cx| opened.tabs.read(cx).front_view().clone());
    cx.update(|cx| {
        let view = front.read(cx);
        assert_eq!(view.new_game(), fresh);
        assert_eq!(view.environment(), latest);
        assert_ne!(view.seed_text(), LONG_SEED);
        assert_eq!(view.seed_text(), seed, "the field shows the new seed");
    });
}

/// 検索に一致したデッキがすべて使用不可なら、畳まずに表示する。
#[gpui_kit::test]
fn a_search_that_finds_only_unusable_decks_shows_them(cx: &mut TestAppContext) {
    let cards = Arc::new(Cards::from_table(None).expect("the card id table and the scripts"));
    let mut decks = common::stored([
        common::require_deck(common::SWORD_DECK),
        common::require_deck("env10/r1/haven_azvaldt"),
    ]);
    decks[0].tags = vec!["old".to_string()];
    let old = decks[0].id;
    let opened = open_setup(cx, cards, decks, config(Humans::First), unused_db());
    click(&opened, cx, ids::play_change(1));
    assert!(!present(&opened, cx, ids::play_deck(old)), "folded");
    input(&opened, cx, "old");
    assert!(present(&opened, cx, ids::play_deck(old)));
    // 畳めないので、開閉の行は無い。
    assert!(!present(&opened, cx, ids::PLAY_DECK_UNUSABLE));
}

/// 自作のロイヤルのデッキを `db` に足す。
fn add_deck(db: &Path, cards: &Cards) -> DeckId {
    let dir = db.parent().expect("a directory");
    std::fs::create_dir_all(dir).expect("a place to write");
    let file = dir.join("added.damo");
    std::fs::write(&file, cardsim_kamo::write_deck(&common::test_sword())).expect("the deck");
    let mut store = UserStore::open(db).expect("the store");
    import_deck(&mut store, &file, cards).expect("the deck is imported")
}

/// 起動時の一覧を `decks` にし、デッキを選んでいない状態で開く。
fn open_unchosen(
    cx: &mut TestAppContext,
    cards: &Arc<Cards>,
    decks: Vec<StoredDeck>,
    db: &Path,
) -> OpenedPlay {
    let mut options = config(Humans::Both).options(decks, None);
    options.new_game = Some(NewGame {
        form: GameForm::Manual,
        ..NewGame::default()
    });
    common::open_play(cx, cards.clone(), options, None, db.to_path_buf(), None)
}

/// デッキを選んでいなければ、最後に使ったデッキから順に入れる。
#[gpui_kit::test]
fn the_first_choice_is_the_deck_used_last(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let db = unused_db();
    let [oldest, _, newest] = [(); 3].map(|()| add_deck(&db, &cards));
    let opened = open_unchosen(cx, &cards, Vec::new(), &db);
    click(&opened, cx, ids::play_change(0));
    click(&opened, cx, ids::play_deck(oldest));
    click(&opened, cx, ids::play_change(1));
    click(&opened, cx, ids::play_deck(oldest));
    click(&opened, cx, ids::PLAY_START.into());
    // 1手も進めていない対局は保存できない。
    click(&opened, cx, ids::play_button(cardsim_app::Button::Mulligan));
    press(&opened, cx, "ctrl-s");

    let stored = UserStore::open(&db)
        .and_then(|store| store.list_decks())
        .expect("the decks");
    let opened = open_unchosen(cx, &cards, stored, &db);
    assert_eq!(chosen(&opened, cx), [Some(oldest), Some(newest)]);
}

/// 起動した後に足したデッキで始めても、新しいタブはそのデッキを選んで開く。
#[gpui_kit::test]
fn a_new_tab_keeps_a_deck_added_after_the_start(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let db = unused_db();
    let first = add_deck(&db, &cards);
    let stored = UserStore::open(&db)
        .and_then(|store| store.list_decks())
        .expect("the decks");
    let opened = open_unchosen(cx, &cards, stored, &db);
    click(&opened, cx, ids::PLAY_START.into());
    frame(cx, opened.handle);

    let added = add_deck(&db, &cards);
    let front = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let view = opened.tabs.read(cx).front_view().read(cx);
            (view.session().is_none(), view.new_game().decks)
        })
    };
    click(&opened, cx, ids::PLAY_NEW.into());
    click(&opened, cx, ids::play_change(1));
    click(&opened, cx, ids::play_deck(added));
    click(&opened, cx, ids::PLAY_START.into());
    frame(cx, opened.handle);
    click(&opened, cx, ids::PLAY_NEW.into());
    assert_eq!(front(cx), (true, [Some(first), Some(added)]));
}

/// 窓が低くて入りきらないカードも、枠の中をスクロールすれば見られる。
#[gpui_kit::test]
fn every_card_of_a_deck_can_be_scrolled_into_view(cx: &mut TestAppContext) {
    let decks = common::test_decks();
    let options = config(Humans::First).options(decks, None);
    let bounds = WindowBounds::Windowed(Bounds::new(
        point(px(0.), px(0.)),
        size(px(1100.), px(500.)),
    ));
    let cards = Arc::new(common::test_cards());
    let opened = common::open_play(cx, cards, options, None, unused_db(), Some(bounds));
    let last = (0..40)
        .take_while(|&index| present(&opened, cx, ids::play_card(0, index)))
        .last()
        .expect("a card");
    let reachable = |cx: &mut TestAppContext| {
        frame(cx, opened.handle);
        cx.update_window(opened.handle, |_, window, _| {
            window.find(ids::play_card(0, last)).visible()
        })
        .expect("the window is open")
    };
    assert!(!reachable(cx), "the window is too low for the whole list");
    cx.update_window(opened.handle, |_, window, cx| {
        let down = ScrollDelta::Pixels(point(px(0.), px(-2000.)));
        window.scroll(ids::play_card(0, 0), down, cx);
    })
    .expect("the window is open");
    assert!(reachable(cx));
}

/// 対局が無い間は、隠すものが無いので非公開情報の切り替えは効かない。
#[gpui_kit::test]
fn hidden_information_cannot_be_toggled_before_a_game(cx: &mut TestAppContext) {
    let opened = open(cx);
    press(&opened, cx, "h");
    assert!(!cx.update(|cx| opened.view.read(cx).show_hidden()));
}
