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
use std::sync::OnceLock;

use cardsim_app::{
    Annotated, Annotations, CardEntry, Cards, Class, DataDirs, DeckBody, DeckFile, DeckId,
    PlayerRecord, StoredDeck, list_decks, load_deck,
};
use cardsim_testcards::TestDeck;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    App, ElementId, InputEvent as _, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Window,
};

/// 左クリックをイベントごとのフレームを挟まずに送る。
///
/// `gpui_kit` の `TestWindowExt::click` は、移動・押下・解放のたびにフレームを描く。
/// 押した結果を最後の1回の描画で確かめるテストでは、その3回は要らない。
/// 位置は直前のフレームの木構造から取る。
/// 画面の右のカード情報の欄は幅が固定で、開いても盤面の位置は変わらない。
pub fn click_without_rendering(window: &mut Window, id: ElementId, cx: &mut App) {
    let position = window.find(id).bounds().center();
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
        click_count: 1,
        first_mouse: false,
    };
    window.dispatch_event(down.to_platform_input(), cx);
    let up = MouseUpEvent {
        button: MouseButton::Left,
        position,
        modifiers,
        click_count: 1,
    };
    window.dispatch_event(up.to_platform_input(), cx);
}

/// 自作のカードの `Cards`。スクリプトは組み込まない。
pub fn test_cards() -> Cards {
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
pub fn player(deck: &DeckFile, agent: &str) -> PlayerRecord {
    cardsim_app::deck_player(deck, agent)
}

/// 自作のカードのロイヤルのデッキ。
pub fn test_sword() -> DeckFile {
    deck_file(&cardsim_testcards::decks()[0])
}

/// 自作のカードのドラゴンのデッキ。
pub fn test_dragon() -> DeckFile {
    deck_file(&cardsim_testcards::decks()[1])
}

/// 開始画面のデッキの一覧。DBからは読まないので、IDはこの並びの番号にする。
pub fn test_decks() -> Vec<StoredDeck> {
    let mut spare = test_sword();
    spare.deck.name = Some(Annotated::new("test spare sword".to_string()));
    [test_sword(), test_dragon(), spare]
        .into_iter()
        .enumerate()
        .map(|(index, file)| StoredDeck {
            id: DeckId::new(i64::try_from(index).expect("a small index")),
            file,
        })
        .collect()
}

/// 取得したカード一覧の用意の仕方。
const FETCH: &str = "fetch it with `cargo run -p cardsim-fetch --example fetch-cards -- --images`";

/// リポジトリのルート（`crates/gui` の2つ上）。
pub fn root() -> &'static Path {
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
pub fn data_dirs() -> &'static DataDirs {
    static DIRS: OnceLock<DataDirs> = OnceLock::new();
    DIRS.get_or_init(|| {
        DataDirs::from_env(None).unwrap_or_else(|error| {
            panic!("{error}; run `cargo test` from the repository so that .cargo/config.toml sets CARDSIM_DATA_ROOT")
        })
    })
}

/// 取得したカード一覧 `fetched/cards.json`。無ければ落ちる。
pub fn require_cards() -> Cards {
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
pub fn require_decks() -> Vec<(PathBuf, DeckFile)> {
    let dir = root().join("fixtures/decks");
    assert!(
        dir.is_dir(),
        "{} is missing: the deck files are tracked by git, so check the checkout",
        dir.display()
    );
    list_decks(&dir).unwrap_or_else(|err| panic!("{}: {err}", dir.display()))
}

/// リポジトリのデッキ `fixtures/decks/<name>.damo`。無ければ落ちる。
pub fn require_deck(name: &str) -> DeckFile {
    let path = root().join(format!("fixtures/decks/{name}.damo"));
    assert!(
        path.is_file(),
        "{} is missing: the deck files are tracked by git, so check the checkout",
        path.display()
    );
    load_deck(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()))
}
