#![expect(
    dead_code,
    reason = "the shared test helpers are not used by every test binary"
)]

//! テストのカードとデッキの入口。
//!
//! 仕組みのテストは自作のカード（`test_cards`）を使う。
//! 公式のデータを回す統合テストは `require_*` を使う。
//! `data/` は git に無い。
//! 無ければ、足りないパスと用意の仕方を出して失敗する。
//! 飛ばすと、何も確かめずに通ったように見える。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::OnceLock;

use cardsim_app::{
    Annotated, Annotations, CardEntry, Cards, Class, DataDirs, DeckBody, DeckFile, DeckId,
    DeckVersionId, PlayerRecord, ScreenName, StoredDeck, list_decks, load_deck,
};
use cardsim_gui_frame::{RecordNames, ScreenEntry, SettingsStore, Shared, Shell};
use cardsim_gui_play::{PlayOptions, PlayTabs, PlayView};
use cardsim_testcards::TestDeck;
use gpui_kit::base::Root;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Bounds, ElementId, Entity, InputEvent as _, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, TestAppContext, Window,
    WindowBounds, WindowOptions,
};

/// 対戦画面だけを登録した、製品と同じ枠のウィンドウ。
pub(crate) struct OpenedPlay {
    pub(crate) handle: AnyWindowHandle,
    pub(crate) shell: Entity<Shell>,
    /// タブの並び。
    pub(crate) tabs: Entity<PlayTabs>,
    /// 前に出ているタブ。
    pub(crate) view: Entity<PlayView>,
    /// 画面から別の画面への頼み。
    pub(crate) requests: Entity<cardsim_gui_frame::Requests>,
    /// 記録の名前が変わったことの知らせ。
    pub(crate) record_names: Entity<RecordNames>,
}

/// 対戦画面を枠ごと開く。`images_dir` が `None` なら絵を読まず、`bounds` が `None` ならウィンドウを画面いっぱいにする。
pub(crate) fn open_play(
    cx: &mut TestAppContext,
    cards: Arc<Cards>,
    options: PlayOptions,
    images_dir: Option<PathBuf>,
    user_db: PathBuf,
    bounds: Option<WindowBounds>,
) -> OpenedPlay {
    cx.update(cardsim_gui_frame::init);
    cx.update(cardsim_gui_play::register);
    cx.update(|cx| {
        let shared = Shared::new(cards, user_db, images_dir, SettingsStore::default(), cx);
        let requests = shared.requests.clone();
        let record_names = shared.record_names.clone();
        let screens = vec![ScreenEntry::new(|shared, _, cx| {
            PlayTabs::new(shared, options, cx)
        })];
        let bounds = bounds.unwrap_or_else(|| WindowBounds::Windowed(Bounds::maximized(None, cx)));
        let (window, shell) = gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(bounds),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Shell::new(shared, screens, ScreenName::Play, window, cx)),
        )
        .expect("open the test window");
        let handle = window.downcast::<Root>().expect("a Base Root").into();
        let tabs = shell
            .read(cx)
            .screen::<PlayTabs>()
            .expect("the play screen is in front");
        let view = tabs.read(cx).front_view().clone();
        OpenedPlay {
            handle,
            shell,
            tabs,
            view,
            requests,
            record_names,
        }
    })
}

/// 左クリックをイベントごとのフレームを挟まずに送る。
///
/// `gpui_kit` の `TestWindowExt::click` は、移動・押下・解放のたびにフレームを描く。
/// 押した結果を最後の1回の描画で確かめるテストでは、その3回は要らない。
/// 位置は直前のフレームの木構造から取る。
/// 画面の右のカード情報の欄は幅が固定で、開いても盤面の位置は変わらない。
pub(crate) fn click_without_rendering(window: &mut Window, id: ElementId, cx: &mut App) {
    click_without_rendering_count(window, id, 1, cx);
}

/// 1回の押下と解放を、指定した `click_count` で送る。
/// 続けて押した2回目（`click_count` が2）を、1回のイベントとして作れる。
pub(crate) fn click_without_rendering_count(
    window: &mut Window,
    id: ElementId,
    click_count: usize,
    cx: &mut App,
) {
    let position = window.find(id).bounds().center();
    click_position(window, position, click_count, cx);
}

/// 要素ではなく、ウィンドウの中の位置を押す。
pub(crate) fn click_position(
    window: &mut Window,
    position: Point<Pixels>,
    click_count: usize,
    cx: &mut App,
) {
    let modifiers = window.modifiers();
    let move_event = MouseMoveEvent {
        position,
        pressed_button: None,
        modifiers,
    };
    window.dispatch_event(move_event.to_platform_input(), cx);
    let down = MouseDownEvent {
        button: MouseButton::Left,
        position,
        modifiers,
        click_count,
        first_mouse: false,
    };
    window.dispatch_event(down.to_platform_input(), cx);
    let up = MouseUpEvent {
        button: MouseButton::Left,
        position,
        modifiers,
        click_count,
    };
    window.dispatch_event(up.to_platform_input(), cx);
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

/// 自作のデッキのクラスの語（`Sword`・`Dragon`）。
fn class(name: &str) -> Class {
    match name {
        "Sword" => Class::Sword,
        "Dragon" => Class::Dragon,
        other => panic!("the test cards have no class {other}"),
    }
}

/// デッキと操作担当の種類から、記録の見出し用のプレイヤー情報を作る。
pub(crate) fn player(deck: &DeckFile, agent: &str) -> PlayerRecord {
    cardsim_app::deck_player(deck, agent)
}

/// 自作のカードのロイヤルのデッキ。
pub(crate) fn test_sword() -> DeckFile {
    deck_file(&cardsim_testcards::decks()[0])
}

/// 自作のカードのドラゴンのデッキ。
pub(crate) fn test_dragon() -> DeckFile {
    deck_file(&cardsim_testcards::decks()[1])
}

/// 開始画面のデッキの一覧。DBからは読まないので、IDはこの並びの番号にする。
pub(crate) fn test_decks() -> Vec<StoredDeck> {
    let mut spare = test_sword();
    spare.deck.name = Some(Annotated::new("test spare sword".to_string()));
    stored([test_sword(), test_dragon(), spare])
}

/// デッキを、並びの番号をIDにした開始画面の一覧にする。
pub(crate) fn stored(decks: impl IntoIterator<Item = DeckFile>) -> Vec<StoredDeck> {
    decks
        .into_iter()
        .enumerate()
        .map(|(index, file)| {
            let index = i64::try_from(index).expect("a small index");
            StoredDeck {
                id: DeckId::new(index),
                file,
                version_id: DeckVersionId::new(index),
                version_number: 1,
                tags: Vec::new(),
                memo: String::new(),
            }
        })
        .collect()
}

/// 取得したカード一覧の用意の仕方。
const FETCH: &str = "fetch it with `cargo run -p cardsim-fetch --example fetch-cards -- --images`";

/// リポジトリのルート（`crates/gui` の2つ上）。
pub(crate) fn root() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("crates/gui is under the repository root")
            .to_path_buf()
    })
}

/// 利用者のデータディレクトリ。
/// 開発のリポジトリは `.cargo/config.toml` の `CARDSIM_DATA_ROOT` が `<リポジトリ>/data` を指す。
pub(crate) fn data_dirs() -> &'static DataDirs {
    static DIRS: OnceLock<DataDirs> = OnceLock::new();
    DIRS.get_or_init(|| {
        DataDirs::from_env(None).unwrap_or_else(|error| {
            panic!("{error}; run `cargo test` from the repository so that .cargo/config.toml sets CARDSIM_DATA_ROOT")
        })
    })
}

/// 取得したカード一覧 `fetched/cards.json`。無ければ落ちる。
pub(crate) fn require_cards() -> Cards {
    let path = data_dirs().cards_json(cardsim_app::DataLang::Ja);
    assert!(
        path.is_file(),
        "{} is missing: {FETCH}; data/ is not tracked by git, so a fresh checkout has none of it",
        path.display()
    );
    let catalog = cardsim_files::load_catalog(&path)
        .unwrap_or_else(|err| panic!("{}: {err}", path.display()));
    Cards::from_catalog(catalog, None).unwrap_or_else(|err| panic!("{}: {err}", path.display()))
}

/// `fixtures/decks/` のすべてのデッキ。無ければ落ちる。
pub(crate) fn require_decks() -> Vec<(PathBuf, DeckFile)> {
    let dir = root().join("fixtures/decks");
    assert!(
        dir.is_dir(),
        "{} is missing: the deck files are tracked by git, so check the checkout",
        dir.display()
    );
    list_decks(&dir).unwrap_or_else(|err| panic!("{}: {err}", dir.display()))
}

/// リポジトリのデッキ `fixtures/decks/<name>.damo`。無ければ落ちる。
pub(crate) fn require_deck(name: &str) -> DeckFile {
    let path = root().join(format!("fixtures/decks/{name}.damo"));
    assert!(
        path.is_file(),
        "{} is missing: the deck files are tracked by git, so check the checkout",
        path.display()
    );
    load_deck(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()))
}
