#![expect(
    dead_code,
    reason = "the shared test helpers are not used by every test binary"
)]

//! 記録の画面のテストの入口。自作のカードで作った記録と、その記録を入れたDB。

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use cardsim_app::{
    AgentKind, Annotated, Annotations, CardEntry, CardId, Cards, Class, DeckBody, DeckFile, DeckId,
    DeckList, DeckSave, DeckVersionId, Environment, Format, GameSetup, Match, NewDeck,
    PlayerRecord, RecordId, ScreenName, Session, Settings, UserStore,
};
use cardsim_gui_frame::{Requests, ScreenEntry, SettingsStore, Shared, Shell};
use cardsim_gui_play::{Gap, PlayOptions, PlayTabs, PlayView};
use cardsim_gui_records::{RecordsScreen, RecordsView};
use cardsim_kamo::write_record;
use cardsim_testcards::TestDeck;
use gpui_kit::base::Root;
use gpui_kit::prelude::*;
use gpui_kit::test::{TestEventExt as _, TestWindowExt as _};
use gpui_kit::{
    AnyWindowHandle, App, Bounds, Entity, InputEvent as _, MouseButton, MouseDownEvent,
    MouseUpEvent, Pixels, Point, ScrollDelta, Subscription, TestAppContext, WindowBounds,
    WindowOptions, point, px, size,
};

/// 記録の画面と対局検証を登録した、製品と同じ枠のウィンドウ。
pub(crate) struct OpenedRecords {
    pub handle: AnyWindowHandle,
    pub shell: Entity<Shell>,
    pub view: Entity<RecordsView>,
    /// 画面から別の画面への頼み。
    pub requests: Entity<Requests>,
    /// 設定。列の幅の保存を数えるテストが見張る。
    pub settings: Entity<SettingsStore>,
    /// 設定が知らせた回数。列の幅を保存するたびに1つ増える。
    pub settings_changes: Rc<Cell<usize>>,
    /// 設定の見張り。この枠が生きている間だけ数える。
    _settings_observed: Subscription,
}

impl OpenedRecords {
    /// 設定が知らせた回数。
    pub(crate) fn settings_changes(&self) -> usize {
        self.settings_changes.get()
    }
    pub(crate) fn render(&self, cx: &mut TestAppContext) {
        cx.update_window(self.handle, |_, window, cx| window.render_frame(cx))
            .expect("the window is open");
    }

    pub(crate) fn click(&self, cx: &mut TestAppContext, id: impl Into<gpui_kit::ElementId>) {
        let id = id.into();
        self.render(cx);
        cx.update_window(self.handle, |_, window, cx| window.click(id, cx))
            .expect("the window is open");
        self.render(cx);
    }

    pub(crate) fn double_click(&self, cx: &mut TestAppContext, id: impl Into<gpui_kit::ElementId>) {
        let id = id.into();
        self.render(cx);
        cx.update_window(self.handle, |_, window, cx| window.double_click(id, cx))
            .expect("the window is open");
        self.render(cx);
    }

    pub(crate) fn press(&self, cx: &mut TestAppContext, key: &str) {
        self.render(cx);
        cx.update_window(self.handle, |_, window, cx| window.press(key, cx))
            .expect("the window is open");
        self.render(cx);
    }

    pub(crate) fn exists(
        &self,
        cx: &mut TestAppContext,
        id: impl Into<gpui_kit::ElementId>,
    ) -> bool {
        self.render(cx);
        let id = id.into();
        cx.update_window(self.handle, |_, window, _| window.try_find(id).is_some())
            .expect("the window is open")
    }

    pub(crate) fn front(&self, cx: &TestAppContext) -> ScreenName {
        cx.update(|cx| self.shell.read(cx).front())
    }

    pub(crate) fn label(
        &self,
        cx: &mut TestAppContext,
        id: impl Into<gpui_kit::ElementId>,
    ) -> Option<String> {
        let id = id.into();
        cx.update_window(self.handle, |_, window, _| {
            window.find(id).label().map(str::to_string)
        })
        .expect("the window is open")
    }

    /// 要素が選択されているか（`aria_selected`）。
    pub(crate) fn is_selected(
        &self,
        cx: &mut TestAppContext,
        id: impl Into<gpui_kit::ElementId>,
    ) -> bool {
        let id = id.into();
        cx.update_window(self.handle, |_, window, _| {
            window.find(id).selected().unwrap_or(false)
        })
        .expect("the window is open")
    }

    /// 描画後に観測した要素の `disabled` を返す。
    pub(crate) fn disabled(
        &self,
        cx: &mut TestAppContext,
        id: impl Into<gpui_kit::ElementId>,
    ) -> Option<bool> {
        self.render(cx);
        let id = id.into();
        cx.update_window(self.handle, |_, window, _| window.find(id).disabled())
            .expect("the window is open")
    }

    /// 最後に描いたフレームでの要素の位置と大きさ。
    pub(crate) fn bounds(
        &self,
        cx: &mut TestAppContext,
        id: impl Into<gpui_kit::ElementId>,
    ) -> Bounds<Pixels> {
        self.render(cx);
        let id = id.into();
        cx.update_window(self.handle, |_, window, _| window.find(id).bounds())
            .expect("the window is open")
    }

    /// 座標の間をドラッグする（要素の木構造に出ない所を引く）。
    pub(crate) fn drag(&self, cx: &mut TestAppContext, from: Point<Pixels>, to: Point<Pixels>) {
        self.render(cx);
        cx.update_window(self.handle, |_, window, cx| window.drag(from, to, cx))
            .expect("the window is open");
        self.render(cx);
    }

    /// `from` を押し、離さずに `to` まで動かす（引いている途中の状態にする）。
    pub(crate) fn start_drag(
        &self,
        cx: &mut TestAppContext,
        from: Point<Pixels>,
        to: Point<Pixels>,
    ) {
        self.render(cx);
        cx.update_window(self.handle, |_, window, cx| {
            window.pointer_move(from, None, cx);
            window.pointer_down(from, MouseButton::Left, cx);
            // 1回目の移動でドラッグが始まり、2回目から幅が変わる。
            let middle = point(from.x + (to.x - from.x) / 2., from.y + (to.y - from.y) / 2.);
            window.pointer_move(middle, Some(MouseButton::Left), cx);
            window.pointer_move(to, Some(MouseButton::Left), cx);
        })
        .expect("the window is open");
        self.render(cx);
    }

    /// 押していたボタンを `at` で離す。
    pub(crate) fn end_drag(&self, cx: &mut TestAppContext, at: Point<Pixels>) {
        self.render(cx);
        cx.update_window(self.handle, |_, window, cx| {
            window.pointer_up(at, MouseButton::Left, cx);
        })
        .expect("the window is open");
        self.render(cx);
    }

    /// 座標をクリックする（要素の木構造に出ない所を叩く）。
    pub(crate) fn click_at(&self, cx: &mut TestAppContext, position: Point<Pixels>) {
        self.render(cx);
        cx.update_window(self.handle, |_, window, cx| {
            window.dispatch_event(
                MouseDownEvent {
                    button: MouseButton::Left,
                    position,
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
                    position,
                    modifiers: window.modifiers(),
                    click_count: 1,
                }
                .to_platform_input(),
                cx,
            );
        })
        .expect("the window is open");
        self.render(cx);
    }

    /// 修飾キーを押したまま、要素の中心をクリックする。
    pub(crate) fn modifier_click(
        &self,
        cx: &mut TestAppContext,
        id: impl Into<gpui_kit::ElementId>,
        modifiers: gpui_kit::Modifiers,
    ) {
        self.modifier_press(cx, id, modifiers, 1);
    }

    /// 修飾キーを押したまま、要素の中心をもう一度押す（2回目のクリックとして届く）。
    pub(crate) fn modifier_double_click(
        &self,
        cx: &mut TestAppContext,
        id: impl Into<gpui_kit::ElementId>,
        modifiers: gpui_kit::Modifiers,
    ) {
        self.modifier_press(cx, id, modifiers, 2);
    }

    fn modifier_press(
        &self,
        cx: &mut TestAppContext,
        id: impl Into<gpui_kit::ElementId>,
        modifiers: gpui_kit::Modifiers,
        click_count: usize,
    ) {
        self.render(cx);
        let id = id.into();
        cx.update_window(self.handle, |_, window, cx| {
            let position = window.find(id).bounds().center();
            window.dispatch_event(
                MouseDownEvent {
                    button: MouseButton::Left,
                    position,
                    modifiers,
                    click_count,
                    first_mouse: false,
                }
                .to_platform_input(),
                cx,
            );
            window.dispatch_event(
                MouseUpEvent {
                    button: MouseButton::Left,
                    position,
                    modifiers,
                    click_count,
                }
                .to_platform_input(),
                cx,
            );
            // キーを離す。残すと、後の修飾なしのクリックが同じキーつきで届く。
            window.dispatch_event(
                gpui_kit::ModifiersChangedEvent {
                    modifiers: gpui_kit::Modifiers::default(),
                    capslock: gpui_kit::Capslock::default(),
                }
                .to_platform_input(),
                cx,
            );
        })
        .expect("the window is open");
        self.render(cx);
    }

    /// 座標をダブルクリックする（要素の木構造に出ない所を叩く）。
    pub(crate) fn double_click_at(&self, cx: &mut TestAppContext, position: Point<Pixels>) {
        self.render(cx);
        cx.update_window(self.handle, |_, window, cx| {
            window.dispatch_event(
                MouseDownEvent {
                    button: MouseButton::Left,
                    position,
                    modifiers: window.modifiers(),
                    click_count: 2,
                    first_mouse: false,
                }
                .to_platform_input(),
                cx,
            );
            window.dispatch_event(
                MouseUpEvent {
                    button: MouseButton::Left,
                    position,
                    modifiers: window.modifiers(),
                    click_count: 2,
                }
                .to_platform_input(),
                cx,
            );
        })
        .expect("the window is open");
        self.render(cx);
    }

    /// 要素の上でホイールを回す。
    pub(crate) fn scroll(
        &self,
        cx: &mut TestAppContext,
        id: impl Into<gpui_kit::ElementId>,
        delta: ScrollDelta,
    ) {
        self.render(cx);
        let id = id.into();
        cx.update_window(self.handle, |_, window, cx| window.scroll(id, delta, cx))
            .expect("the window is open");
        self.render(cx);
    }

    /// ウィンドウの大きさを変える。
    pub(crate) fn resize(&self, cx: &mut TestAppContext, width: f32, height: f32) {
        cx.update_window(self.handle, |_, window, cx| {
            window.resize(size(px(width), px(height)));
            window.bounds_changed(cx);
        })
        .expect("the window is open");
        self.render(cx);
    }

    /// 列の安定した名前と、今の幅（並びの順）。
    pub(crate) fn columns(&self, cx: &TestAppContext) -> Vec<(&'static str, f32)> {
        cx.update(|cx| self.view.read(cx).columns(cx))
    }
}

/// 自作のカードの `Cards`。スクリプトは組み込まない。
pub(crate) fn test_cards() -> Cards {
    let db = cardsim_testcards::db();
    let catalog = cardsim_testcards::catalog_of(&db);
    let table = cardsim_testcards::table_of(&db);
    Cards::from_parts(db, catalog, table)
}

fn deck_file(deck: &TestDeck) -> DeckFile {
    DeckFile {
        header: Annotations::default(),
        format: None,
        class: Annotated::new(class(deck.class)),
        deck: DeckBody {
            name: Some(Annotated::new(deck.name.to_string())),
            cards: deck
                .cards
                .iter()
                .map(|&(id, count)| {
                    Annotated::new(CardEntry {
                        id,
                        count: u32::try_from(count).expect("a test deck has at most 40 cards"),
                    })
                })
                .collect(),
        },
    }
}

fn class(name: &str) -> Class {
    match name {
        "Sword" => Class::Sword,
        "Dragon" => Class::Dragon,
        other => panic!("the test cards have no class {other}"),
    }
}

pub(crate) fn test_sword() -> DeckFile {
    deck_file(&cardsim_testcards::decks()[0])
}

pub(crate) fn test_dragon() -> DeckFile {
    deck_file(&cardsim_testcards::decks()[1])
}

/// 自作のカードで始めた、まだ手の無い対局。
pub(crate) fn started(cards: &Arc<Cards>, seed: u64) -> Match {
    Match::from_session(cards.clone(), session(cards, seed), AgentKind::Greedy, seed)
}

/// 自作のカードで数手進めた対局の記録。
pub(crate) fn record(cards: &Cards, seed: u64, moves: usize) -> cardsim_kamo::Record {
    let mut session = session(cards, seed);
    let mut agent = cardsim_eumenides::RandomAgent::new(seed ^ 0x77);
    for _ in 0..moves {
        if session.is_over() || session.step_agent(cards, &mut agent).is_none() {
            break;
        }
    }
    session.to_record(cards).expect("the record writes")
}

/// 自作のデッキどうしの対局を始める。
fn session(cards: &Cards, seed: u64) -> Session {
    let (sword, dragon) = (test_sword(), test_dragon());
    let players: [PlayerRecord; 2] = [
        cardsim_app::deck_player(&sword, "greedy"),
        cardsim_app::deck_player(&dragon, "human"),
    ];
    let setup = GameSetup::new(
        seed,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        players,
    );
    Session::start(cards, setup).expect("valid decks")
}

/// テストのデータディレクトリ。`name` ごとに分ける。
pub(crate) fn temp_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("cardsim-records-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("a temporary root");
    root
}

/// `root` の利用者のDB。記録を入れられる。
pub(crate) fn store(root: &Path) -> UserStore {
    UserStore::open(&root.join("user").join("cardsim.db")).expect("the store opens")
}

/// 原文を入れてIDを返す。
pub(crate) fn insert(store: &mut UserStore, text: &str) -> RecordId {
    let mut write = store.write().expect("the write starts");
    let id = write.insert_record(text).expect("the record is inserted");
    write.commit().expect("the write commits");
    id
}

/// ロイヤルのデッキを2版分DBに保存し、デッキIDと古い順に並べた版IDを返す。
pub(crate) fn add_deck_with_two_versions(
    store: &mut UserStore,
    name: &str,
) -> (DeckId, [DeckVersionId; 2]) {
    let cards: [CardEntry; 0] = [];
    let format = Format::rotation(Environment::new(10, 0));
    let mut write = store.write().expect("the write starts");
    let deck = write
        .insert_deck(&NewDeck {
            name,
            class: Class::Sword,
            format,
            cards: &cards,
        })
        .expect("the deck is inserted");
    write.commit().expect("the write commits");
    let first = store
        .deck(deck)
        .expect("the deck reads")
        .expect("the deck is stored")
        .version_id;
    let mut write = store.write().expect("the write starts");
    let saved = write
        .save_deck(
            deck,
            &DeckList::from_entries(Class::Sword, [(CardId::new(1), 1)]),
            format,
        )
        .expect("the second version saves");
    write.commit().expect("the write commits");
    match saved {
        DeckSave::Saved(second) => (deck, [first, second]),
        DeckSave::Unchanged(_) => panic!("other cards make a new version"),
    }
}

/// 記録に保存したデッキの版IDを先攻、後攻の順にDBから読み出す。
pub(crate) fn deck_versions(db: &Path, id: RecordId) -> [Option<DeckVersionId>; 2] {
    UserStore::open(db)
        .expect("the store opens")
        .record(id)
        .expect("the record reads")
        .expect("the record is stored")
        .entry
        .deck_version_ids
}

/// 名前付きの記録をDBに3件登録し、記録の画面を前面に出す。
pub(crate) fn opened(
    cx: &mut TestAppContext,
    name: &str,
) -> (OpenedRecords, PathBuf, Vec<RecordIdAndName>, PathBuf) {
    let cards = test_cards();
    let root = temp_root(name);
    let mut store = self::store(&root);
    let text = write_record(&record(&cards, 7, 5));
    let ids: Vec<RecordId> = (0..3).map(|_| insert(&mut store, &text)).collect();
    let named: Vec<RecordIdAndName> = ids
        .iter()
        .zip(["A", "B", "C"])
        .map(|(id, name)| {
            let mut write = store.write().expect("the write starts");
            write
                .set_record_name(*id, name)
                .expect("the name is written");
            write.commit().expect("the write commits");
            RecordIdAndName {
                id: *id,
                name: name.to_string(),
            }
        })
        .collect();
    drop(store);
    let db = root.join("user").join("cardsim.db");
    let opened = open_records(cx, Arc::new(cards), db.clone());
    (opened, root, named, db)
}

/// 記録のIDと名前。
pub(crate) struct RecordIdAndName {
    pub(crate) id: RecordId,
    pub(crate) name: String,
}

/// 記録の画面に表示するデータを取得する。
pub(crate) fn screen(opened: &OpenedRecords, cx: &TestAppContext) -> RecordsScreen {
    cx.update(|cx| opened.view.read(cx).screen(cx))
}

/// 記録の画面を前に出した枠。対局検証も登録する（頼みの宛先）。
pub(crate) fn open_records(
    cx: &mut TestAppContext,
    cards: Arc<Cards>,
    user_db: PathBuf,
) -> OpenedRecords {
    open_records_with(cx, cards, user_db, SettingsStore::default())
}

/// `settings_path` の設定を読んで使う枠。列の幅の保存はそのファイルへ書く。
pub(crate) fn open_records_with_settings(
    cx: &mut TestAppContext,
    cards: Arc<Cards>,
    user_db: PathBuf,
    settings_path: &Path,
) -> OpenedRecords {
    let (saved, warnings) = Settings::load(settings_path);
    assert!(warnings.is_empty(), "{warnings:?}");
    let store = SettingsStore::new(saved.clone(), saved, Some(settings_path.to_path_buf()));
    open_records_with(cx, cards, user_db, store)
}

/// 記録の画面を前に出した枠。設定は `settings` を使う。
pub(crate) fn open_records_with(
    cx: &mut TestAppContext,
    cards: Arc<Cards>,
    user_db: PathBuf,
    settings: SettingsStore,
) -> OpenedRecords {
    cx.update(cardsim_gui_frame::init);
    cx.update(cardsim_gui_play::register);
    cx.update(cardsim_gui_records::register);
    let (shared, requests, settings, changes, observed) = cx.update(|cx| {
        let shared = Shared::new(cards, user_db, None, settings, cx);
        let requests = shared.requests.clone();
        let settings = shared.settings.clone();
        let changes = Rc::new(Cell::new(0));
        let counted = Rc::clone(&changes);
        let observed = cx.observe(&settings, move |_, _| counted.set(counted.get() + 1));
        (shared, requests, settings, changes, observed)
    });
    let options = PlayOptions {
        decks: Vec::new(),
        new_game: None,
        seed: None,
        gap: Gap::Normal,
        initial_match: None,
        show_hidden: false,
        record_file_name: None,
        name: None,
    };
    let screens = vec![
        ScreenEntry::new(|shared, _, cx| PlayTabs::new(shared, options, cx)),
        ScreenEntry::new(RecordsView::new),
    ];
    let bounds = cx.update(|cx| Bounds::maximized(None, cx));
    let (handle, shell) = open_window(
        cx,
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        },
        move |window, cx| cx.new(|cx| Shell::new(shared, screens, ScreenName::Records, window, cx)),
    );
    let view = cx.update(|cx| {
        shell
            .read(cx)
            .screen()
            .expect("the records screen is in front")
    });
    OpenedRecords {
        handle,
        shell,
        view,
        requests,
        settings,
        settings_changes: changes,
        _settings_observed: observed,
    }
}

/// ウィンドウを開くタスクが完了するまでテスト用の実行器を進める。
fn open_window<V: gpui_kit::Render>(
    cx: &mut TestAppContext,
    options: WindowOptions,
    build: impl FnOnce(&mut gpui_kit::Window, &mut App) -> Entity<V> + 'static,
) -> (AnyWindowHandle, Entity<V>) {
    let task = cx.update(|cx| gpui_kit::open_window(options, cx, build));
    let (window, view) = cx
        .foreground_executor()
        .block_test(task)
        .expect("open the test window");
    (window.downcast::<Root>().expect("a Base Root").into(), view)
}

/// 対局検証が開いている記録のID。
pub(crate) fn opened_record(
    opened: &OpenedRecords,
    cx: &TestAppContext,
) -> Option<cardsim_app::RecordId> {
    cx.update(|cx| {
        play(&opened.shell, cx)
            .and_then(|play| play.read(cx).game().and_then(cardsim_app::Match::record))
    })
}

/// 対局検証の前のタブ。
pub(crate) fn play(shell: &Entity<Shell>, cx: &App) -> Option<Entity<PlayView>> {
    tabs(shell, cx).map(|tabs| tabs.read(cx).front_view().clone())
}

/// 対局検証のタブの並び。
pub(crate) fn tabs(shell: &Entity<Shell>, cx: &App) -> Option<Entity<PlayTabs>> {
    shell.read(cx).screen::<PlayTabs>()
}
