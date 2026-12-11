#![expect(
    dead_code,
    reason = "the shared test helpers are not used by every test binary"
)]

//! 記録の画面のテストの入口。自作のカードで作った記録と、その記録を入れたDB。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use cardsim_app::{
    AgentKind, Annotated, Annotations, CardEntry, Cards, Class, DeckBody, DeckFile, GameSetup,
    Match, PlayerRecord, RecordId, ScreenName, Session, UserStore,
};
use cardsim_gui_frame::{Requests, ScreenEntry, SettingsStore, Shared, Shell};
use cardsim_gui_play::{PlayConfig, PlayOptions, PlayTabs, PlayView};
use cardsim_gui_records::RecordsView;
use cardsim_testcards::TestDeck;
use gpui_kit::base::Root;
use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, App, Bounds, Entity, InputEvent as _, MouseButton, MouseDownEvent,
    MouseUpEvent, Pixels, Point, ScrollDelta, TestAppContext, WindowBounds, WindowOptions, px,
    size,
};

/// 記録の画面と盤面検証を登録した、製品と同じ枠のウィンドウ。
pub(crate) struct OpenedRecords {
    pub handle: AnyWindowHandle,
    pub shell: Entity<Shell>,
    pub view: Entity<RecordsView>,
    /// 画面から別の画面への頼み。
    pub requests: Entity<Requests>,
}

impl OpenedRecords {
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

/// 記録の画面を前に出した枠。盤面検証も登録する（頼みの宛先）。
pub(crate) fn open_records(
    cx: &mut TestAppContext,
    cards: Arc<Cards>,
    user_db: PathBuf,
) -> OpenedRecords {
    cx.update(cardsim_gui_frame::init);
    cx.update(cardsim_gui_play::register);
    cx.update(cardsim_gui_records::register);
    cx.update(|cx| {
        let shared = Shared::new(cards, user_db, None, SettingsStore::default(), cx);
        let requests = shared.requests.clone();
        let options = PlayOptions {
            decks: Vec::new(),
            config: PlayConfig::default(),
            initial_match: None,
            show_hidden: false,
            record_title: None,
            name: None,
        };
        let screens = vec![
            ScreenEntry::new(|shared, _, cx| PlayTabs::new(shared, options, cx)),
            ScreenEntry::new(RecordsView::new),
        ];
        let (window, shell) = gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::maximized(None, cx))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Shell::new(shared, screens, ScreenName::Records, window, cx)),
        )
        .expect("open the test window");
        let view = shell
            .read(cx)
            .screen()
            .expect("the records screen is in front");
        OpenedRecords {
            handle: window.downcast::<Root>().expect("a Base Root").into(),
            shell,
            view,
            requests,
        }
    })
}

/// 盤面検証が開いている記録の名前。
pub(crate) fn opened_record(opened: &OpenedRecords, cx: &TestAppContext) -> Option<String> {
    cx.update(|cx| {
        play(&opened.shell, cx).and_then(|play| play.read(cx).record_title().map(str::to_string))
    })
}

/// 盤面検証の前のタブ。
pub(crate) fn play(shell: &Entity<Shell>, cx: &App) -> Option<Entity<PlayView>> {
    tabs(shell, cx).map(|tabs| tabs.read(cx).front_view().clone())
}

/// 盤面検証のタブの並び。
pub(crate) fn tabs(shell: &Entity<Shell>, cx: &App) -> Option<Entity<PlayTabs>> {
    shell.read(cx).screen::<PlayTabs>()
}
