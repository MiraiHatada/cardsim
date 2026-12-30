#![expect(
    dead_code,
    reason = "the shared test helpers are not used by every test binary"
)]

//! テストのカードとデッキの入口。
//!
//! 仕組みのテストは自作のカード（`test_cards`）を使う。
//! 取得したデータを読む入口は `common/fetched_data.rs` に分けてある。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::OnceLock;
use std::time::Duration;

/// 手と手の間が「ふつう」のときの長さ。
pub(crate) const NORMAL_GAP: Duration = Duration::from_millis(420);

use cardsim_app::{
    AgentKind, Annotated, Annotations, CardEntry, Cards, Class, DeckBody, DeckFile, DeckId,
    DeckVersionId, GameForm, GameSetup, Match, PlayerRecord, ScreenName, Seat, Session, StoredDeck,
    TurnOrder, load_deck,
};
use cardsim_core::{Action, Phase, Rng};
use cardsim_eumenides::{GreedyAgent, GreedyConfig};
use cardsim_gui_frame::{RecordNames, ScreenEntry, SettingsStore, Shared, Shell};
use cardsim_gui_play::{Gap, PlayOptions, PlayTabs, PlayView, ids};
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
    let (shared, requests, record_names) = cx.update(|cx| {
        let shared = Shared::new(cards, user_db, images_dir, SettingsStore::default(), cx);
        // 新しいタブでも指定した対局設定を使えるように、あらかじめ保存する。
        if let Some(new_game) = options.new_game {
            shared
                .settings
                .update(cx, |settings, cx| settings.set_new_game(new_game, cx))
                .expect("the settings are kept in memory");
        }
        let requests = shared.requests.clone();
        let record_names = shared.record_names.clone();
        (shared, requests, record_names)
    });
    let screens = vec![ScreenEntry::new(|shared, _, cx| {
        PlayTabs::new(shared, options, cx)
    })];
    let bounds = bounds.unwrap_or_else(|| {
        let bounds = cx.update(|cx| Bounds::maximized(None, cx));
        WindowBounds::Windowed(bounds)
    });
    let (handle, shell) = open_window(
        cx,
        WindowOptions {
            window_bounds: Some(bounds),
            ..Default::default()
        },
        move |window, cx| cx.new(|cx| Shell::new(shared, screens, ScreenName::Play, window, cx)),
    );
    let tabs = cx.update(|cx| {
        shell
            .read(cx)
            .screen::<PlayTabs>()
            .expect("the play screen is in front")
    });
    let view = cx.update(|cx| tabs.read(cx).front_view().clone());
    OpenedPlay {
        handle,
        shell,
        tabs,
        view,
        requests,
        record_names,
    }
}

/// 人が操作する席。
#[derive(Clone, Copy, Debug)]
pub(crate) enum Humans {
    First,
    Second,
    Both,
}

/// テストの対局の始め方。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Config {
    pub(crate) humans: Humans,
    /// 先攻・後攻のデッキID。
    pub(crate) decks: [i64; 2],
    pub(crate) agent: AgentKind,
    pub(crate) seed: u64,
    pub(crate) gap: Gap,
}

impl Config {
    /// CPUと対戦するときは左が自分なので、自分が後攻ならデッキを逆順に並べる。
    fn new_game(self) -> cardsim_app::NewGame {
        let [first, second] = self.decks.map(|index| Some(DeckId::new(index)));
        let (form, turn_order, decks) = match self.humans {
            Humans::First => (GameForm::AgainstAgent, TurnOrder::First, [first, second]),
            Humans::Second => (GameForm::AgainstAgent, TurnOrder::Second, [second, first]),
            Humans::Both => (GameForm::Manual, TurnOrder::Random, [first, second]),
        };
        cardsim_app::NewGame {
            decks,
            form,
            turn_order,
            agent: self.agent,
            ..cardsim_app::NewGame::default()
        }
    }

    /// この始め方で画面を開く設定。
    pub(crate) fn options(
        self,
        decks: Vec<StoredDeck>,
        initial_match: Option<Match>,
    ) -> PlayOptions {
        PlayOptions {
            decks,
            new_game: Some(self.new_game()),
            seed: Some(self.seed),
            gap: self.gap,
            initial_match,
            show_hidden: false,
            record_file_name: None,
            name: None,
        }
    }
}

/// `humans` で人が操作する席を指定し、手と手の間をなくす。
pub(crate) fn config(humans: Humans) -> Config {
    Config {
        humans,
        decks: [0, 1],
        agent: AgentKind::Greedy,
        seed: 1,
        gap: Gap::None,
    }
}
/// 対局を始める前の画面を開く。
pub(crate) fn open_setup(
    cx: &mut TestAppContext,
    cards: Arc<Cards>,
    decks: Vec<StoredDeck>,
    config: Config,
    user_db: PathBuf,
) -> OpenedPlay {
    let options = config.options(decks, None);
    open_play(cx, cards, options, None, user_db, None)
}

/// ウィンドウを1回描く。
pub(crate) fn frame(cx: &mut TestAppContext, handle: AnyWindowHandle) {
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .expect("the window is open");
}

/// ウィンドウを描き直してから指定した要素をクリックする。
pub(crate) fn click(opened: &OpenedPlay, cx: &mut TestAppContext, id: gpui_kit::ElementId) {
    frame(cx, opened.handle);
    cx.update_window(opened.handle, |_, window, cx| window.click(id, cx))
        .expect("the window is open");
}

/// ウィンドウを描き直してから指定したキーを押す。
pub(crate) fn press(opened: &OpenedPlay, cx: &mut TestAppContext, key: &str) {
    frame(cx, opened.handle);
    cx.update_window(opened.handle, |_, window, cx| window.press(key, cx))
        .expect("the window is open");
}

/// 開始画面のボタンで対局を始める。
pub(crate) fn start(opened: &OpenedPlay, cx: &mut TestAppContext) {
    click(opened, cx, ids::PLAY_START.into());
}

/// ウィンドウを開くタスクが完了するまでテスト用の実行器を進める。
fn open_window<V: gpui_kit::Render>(
    cx: &mut TestAppContext,
    options: WindowOptions,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> (AnyWindowHandle, Entity<V>) {
    let task = cx.update(|cx| gpui_kit::open_window(options, cx, build));
    let (window, view) = cx
        .foreground_executor()
        .block_test(task)
        .expect("open the test window");
    (window.downcast::<Root>().expect("a Base Root").into(), view)
}

/// 左クリックをイベントごとのフレームを挟まずに送る。
///
/// `gpui_kit` の `TestWindowExt::click` は、移動・押下・解放のたびにフレームを描く。
/// 押した結果を最後の1回の描画で確かめるテストでは、その3回は要らない。
/// 位置は直前のフレームの木構造から取る。
/// カード情報の欄は幅が固定で、開いても盤面の位置は変わらない。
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

/// テスト用の対局を指すエージェント。見えない情報の候補を1つに絞る。
pub(crate) fn greedy_agent(seed: u64) -> GreedyAgent {
    GreedyAgent::with_config(
        seed,
        GreedyConfig {
            candidates: 1,
            ..GreedyConfig::default()
        },
    )
}

/// `setup` で対局を始め、終局するか初期盤面を含む履歴の長さが `limit` に達するまで貪欲法で指す。
pub(crate) fn played_greedy(cards: &Cards, setup: GameSetup, seed: u64, limit: usize) -> Session {
    let mut session = Session::start(cards, setup).expect("a new game");
    let mut agent = greedy_agent(seed);
    while !session.is_over() && session.len() < limit {
        session
            .step_agent(cards, &mut agent)
            .expect("the agent acts");
    }
    session
}

/// 絵の内容や大きさを問わないテスト用。小さなPNGを1回だけ作り、`keys` の各キーをファイル名にして `dir` に書き込む。
pub(crate) fn write_pngs<'a>(dir: &Path, keys: impl IntoIterator<Item = &'a str>) {
    let buffer = image::RgbaImage::from_pixel(8, 8, image::Rgba([200, 40, 40, 255]));
    let mut encoded = Vec::new();
    image::DynamicImage::ImageRgba8(buffer)
        .write_to(
            &mut std::io::Cursor::new(&mut encoded),
            image::ImageFormat::Png,
        )
        .expect("the PNG is encoded");
    for key in keys {
        std::fs::write(dir.join(format!("{key}.png")), &encoded).expect("the PNG is written");
    }
}

/// 対局を記録に変換して再生用に開き直す。
pub(crate) fn reopened(cards: &Cards, session: &Session) -> Session {
    let record = session.to_record(cards).expect("a record");
    let mut opened = Session::default();
    opened
        .open(cards, &record, "test.kamo")
        .expect("the record replays");
    opened
}

/// 後攻がエクストラPPを有効化する直前と直後の対局を返す。相手には有効化が見えない。
#[expect(
    clippy::disallowed_methods,
    reason = "the helper plays the game to reach a position the screen hides"
)]
pub(crate) fn armed_tail(cards: &Cards) -> (Session, Session) {
    for seed in 0..40u64 {
        let (sword, dragon) = (test_sword(), test_dragon());
        let setup = GameSetup::new(
            seed,
            [sword.deck_list().expand(), dragon.deck_list().expand()],
            [player(&sword, "random"), player(&dragon, "random")],
        );
        let mut session = Session::start(cards, setup).expect("a new game");
        let mut rng = Rng::new(seed ^ 0x1234_5678);
        for _ in 0..4_000 {
            if can_arm(session.game(), cards) {
                let without = session.clone();
                assert!(session.apply(cards, Action::ArmExtraPp));
                return (without, session);
            }
            if session.is_over() {
                break;
            }
            let legal = session.game().legal_actions(cards.db());
            if legal.is_empty() {
                break;
            }
            let action = legal[rng.below(legal.len())];
            if !session.apply(cards, action) {
                break;
            }
        }
    }
    panic!("no position where the second player may arm the extra PP");
}

#[expect(
    clippy::disallowed_methods,
    reason = "the helper plays the game to reach a position the screen hides"
)]
fn can_arm(game: &cardsim_core::Game, cards: &Cards) -> bool {
    matches!(game.phase, Phase::Main(Seat::Second))
        && game.legal_actions(cards.db()).contains(&Action::ArmExtraPp)
}

/// 対局を開き、ウィンドウのハンドルと画面のエンティティを返す。
pub(crate) fn open_in(
    cx: &mut TestAppContext,
    cards: Arc<Cards>,
    session: Session,
    show_hidden: bool,
    decks: Vec<StoredDeck>,
    user_db: PathBuf,
) -> (AnyWindowHandle, Entity<PlayView>) {
    let opened = open_tabs(cx, cards, session, show_hidden, decks, user_db);
    (opened.handle, opened.view)
}

/// 対局を開き、タブも操作できる `OpenedPlay` を返す。
pub(crate) fn open_tabs(
    cx: &mut TestAppContext,
    cards: Arc<Cards>,
    session: Session,
    show_hidden: bool,
    decks: Vec<StoredDeck>,
    user_db: PathBuf,
) -> OpenedPlay {
    let config = config(Humans::First);
    let initial_match = Match::from_session(cards.clone(), session, config.agent, config.seed);
    let options = PlayOptions {
        show_hidden,
        ..config.options(decks, Some(initial_match))
    };
    open_play(cx, cards, options, None, user_db, None)
}

/// 対局を直接開く。
pub(crate) fn open_session(
    cx: &mut TestAppContext,
    cards: Arc<Cards>,
    session: Session,
    show_hidden: bool,
) -> (AnyWindowHandle, Entity<PlayView>) {
    let user_db = Path::new(env!("CARGO_TARGET_TMPDIR")).join("opened-record-unused");
    open_in(cx, cards, session, show_hidden, Vec::new(), user_db)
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
                saved_at: 0,
                tags: Vec::new(),
                memo: String::new(),
                archetype: None,
            }
        })
        .collect()
}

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

/// デッキを問わないテスト用の見本。第10弾環境で組んだロイヤルとドラゴン。
pub(crate) const SWORD_DECK: &str = "env10/r1/sword_rally";
pub(crate) const DRAGON_DECK: &str = "env10/r1/dragon_ramp";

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
