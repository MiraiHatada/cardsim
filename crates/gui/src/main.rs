//! `cardsim-gui`：記録の画面で一覧から記録を選んで開く。`--open`・`--open-record` は記録を直に開き、`--play` は人間が指す対局を始める。
//!
//! ```text
//! cardsim-gui
//! cardsim-gui --open <record.kamo> [--step N] [--hidden]
//! cardsim-gui --open-record <id> [--step N] [--hidden]
//! cardsim-gui --play [--seed N] [--gap none|short|normal|long] [--human first|second|both] [--agent greedy|random]
//! cardsim-gui --play --from <record.kamo> [--step N]
//! cardsim-gui --play --from-record <id> [--step N]
//!             [--human first|second|both] [--agent greedy|random]
//! cardsim-gui --rehash-record <record.kamo>
//! 共通：      [--data <cards.json>] [--images <dir>] [--cache <dir>] [--theme github-dark|github-dark-dimmed|github-light] [--lang ja|en]
//!             [--settings <PATH>] [--no-focus] [--control [PORT]]
//! ```
//!
//! - 引数が無ければ、記録の画面を前に出して起動する。
//! - `--open <record>`：記録を読むだけの対局を開く。誰も手を進めない。DBには入れない。
//! - `--open-record <id>`：利用者のDB（`user/cardsim.db`）の記録をIDで開く。誰も手を進めない。タブの名前は記録の名前、無ければ「無題」。
//! - `--step N`：最初に表示する盤面の位置。記録の指し手の数で数え、選択も1つと数える（0は開始時の盤面）。
//!   画面に出す「N手目」は選択とエクストラPPの有効化・解除を数えないので、`--step` の数と一致しないことがある。
//!   `--open` の既定は0、`--play --from` の既定は、値か合法手で再生が止まった記録なら止まった指し手の直前の盤面、それ以外は最後の盤面。
//! - `--hidden`：手札をすべて表にする（記録の隠れた情報を見るため）。
//! - `--play --from <record>`：記録の続きを、時刻から作った新しい乱数で指す。DBには入れない。
//! - `--play --from-record <id>`：DBの記録の続きを、時刻から作った新しい乱数で指す。
//! - `--play`：対局を始める前の画面を開く。デッキと記録は利用者のDB（`user/cardsim.db`）。
//!   デッキが1つも無ければ、画面で `.damo` を読み込む。
//!   `--seed`・`--human`・`--agent` は最初のタブの初期値。手番・対戦の形・CPUは対局開始時に保存し、シードは保存しない。
//!   `--human first` なら先攻、`--human second` なら後攻でCPUと対戦する。`both` なら全て手動。
//!   `--gap` は手と手の間の長さ（既定は `normal`）。CPUの手も、この間をあけて入る。
//! - `--from <record>`：`--play` と組で、記録の途中から対局を続ける。`--human` を書かなければ指定した盤面で行動する席を人間が操作する。
//!   明示した場合はその指定に従う。
//! - `--data-root`：利用者のデータディレクトリのルート（`fetched/`・`cache/`・`user/`）。
//!   既定は環境変数 `CARDSIM_DATA_ROOT`、設定のファイルの `data_root`、`%LOCALAPPDATA%\cardsim` の順。
//! - `--data` / `--images` / `--cache`：カードデータ・絵・目録の `.bin` のディレクトリを、ルートの下とは別に指す。
//!   既定は `<root>/fetched/cards.json`・`<root>/fetched/images`・`<root>/cache`。目録は無いか古ければ、起動のときに `cards.json` から作り直す。
//! - `--import-deck <file.damo>`：デッキを検査して利用者のDB（`user/cardsim.db`）に入れ、デッキのIDを1行で出して終了する。
//! - `--import-record <file.kamo>`：記録か仮定のシートを利用者のDBに入れ、IDを1行で出して終了する。
//!   ごみ箱の外に同じハッシュの記録があれば、入れずに `record <id> is already imported` を出して終了する。
//! - `--rehash-record <record.kamo>`：記録を流し直して `opening`・`end`・`result` の `hash` を書き直し、変わった・足した・変わらなかった区切りの数を1行で出して終了する。
//! - `--theme` / `--lang`：この起動のテーマと言語。保存した設定より優先し、保存しない。
//! - `--settings <PATH>`：読むのも書くのもこの設定のファイル。
//!   既定は `%APPDATA%\cardsim\settings.toml`。`--control` で起こしたときは、`--settings` が無ければ設定のファイルを読まず、書かない。
//! - `--no-focus`：ウィンドウを開くときにキーボードのフォーカスを取らない。
//! - `--control [PORT]`（`--features control` のときだけ。無いビルドでは起動を止める）：`gui-ctl` がウィンドウを操作するポートを開く（127.0.0.1、既定は7351、`0` は空きポート）。
//!   開いたポートを標準出力に書く。ウィンドウは見えない状態で開く。見るには `gui-ctl window activate`。
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the window entry point prints its diagnostics"
)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use clap::Parser;

use cardsim_app::{
    AgentKind, Cards, DataDirs, DataLang, Environment, GameForm, LocalTime, Locale, Match,
    NewGame as NewGameSettings, OpenedRecord, RecordId, ScreenName, Settings, Theme, TurnOrder,
    UserStore,
};
use cardsim_gui_frame::{ScreenEntry, SettingsStore, Shared, Shell, WindowMode};
use cardsim_gui_play::{Gap, PlayOptions, PlayTabs, seed_from_time};
use cardsim_gui_records::RecordsView;

struct Args {
    open: Option<PathBuf>,
    open_record: Option<RecordId>,
    from: Option<PathBuf>,
    from_record: Option<RecordId>,
    play: bool,
    step: Option<usize>,
    hidden: bool,
    seed: Option<u64>,
    gap: Gap,
    /// `--human` に書かれた席。書かれていなければ `None`。
    human: Option<HumanSeat>,
    agent: Option<AgentKind>,
    data_root: Option<PathBuf>,
    data: Option<PathBuf>,
    images: Option<PathBuf>,
    cache: Option<PathBuf>,
    import_deck: Option<PathBuf>,
    import_record: Option<PathBuf>,
    rehash_record: Option<PathBuf>,
    focus: bool,
    control: Option<u16>,
    /// この起動のテーマ。保存した設定より優先する。
    theme: Option<Theme>,
    /// この起動の言語。保存した設定より優先する。
    lang: Option<Locale>,
    /// この起動が読み書きする設定のファイル。
    settings: Option<PathBuf>,
}

/// 開く記録の場所。外から受け取ったファイルか、利用者のDBのID。
enum RecordSource {
    File(PathBuf),
    Stored(RecordId),
}

impl RecordSource {
    /// 通知と再生の出どころに出す名前。
    fn label(&self) -> String {
        match self {
            Self::File(path) => path.display().to_string(),
            Self::Stored(id) => format!("record {id}"),
        }
    }

    /// ファイルから開いた記録のファイル名。DBの記録では `None`。
    fn file_name(&self) -> Option<String> {
        match self {
            Self::File(path) => Some(path.file_name().map_or_else(
                || path.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            )),
            Self::Stored(_) => None,
        }
    }
}

#[derive(Parser)]
#[command(
    name = "cardsim-gui",
    about = "Opens the list of the saved records. --open and --open-record show one record to read, and --play starts a game a human plays",
    group(clap::ArgGroup::new("game").args(["open", "open_record", "play"]).multiple(true))
)]
struct Cli {
    #[arg(
        long,
        value_name = "record",
        conflicts_with = "open_record",
        help = "Open a record (.kamo) to read; nobody moves"
    )]
    open: Option<PathBuf>,
    #[arg(
        long,
        value_name = "ID",
        conflicts_with = "open",
        help = "Open a record in the user store (user/cardsim.db) by id to read; nobody moves"
    )]
    open_record: Option<RecordId>,
    #[arg(
        long,
        value_name = "record",
        requires = "play",
        conflicts_with = "from_record",
        help = "Continue a game from the middle of a record (with --play); the seat that acts on the given board is played by the human unless --human says otherwise"
    )]
    from: Option<PathBuf>,
    #[arg(
        long,
        value_name = "ID",
        requires = "play",
        conflicts_with = "from",
        help = "Continue a game from the middle of a record in the user store (with --play); the seat that acts on the given board is played by the human unless --human says otherwise"
    )]
    from_record: Option<RecordId>,
    #[arg(
        long,
        help = "Open the screen before a game starts (decks and records in the user store user/cardsim.db)"
    )]
    play: bool,
    #[arg(
        long,
        value_name = "N",
        requires = "game",
        help = "Move number of the board to show first (0 is the start; default: 0 for --open, the stopped move of a stopped record or the last move for --play --from)"
    )]
    step: Option<usize>,
    #[arg(
        long,
        requires = "game",
        help = "Show every hand face up (to see the hidden information of a record)"
    )]
    hidden: bool,
    #[arg(
        long,
        value_name = "N",
        help = "Initial seed on the play screen (default: random)"
    )]
    seed: Option<u64>,
    #[arg(long, value_name = "GAP", value_parser = parse_gap, help = "Wait between moves: none, short, normal or long (default: normal)")]
    gap: Option<Gap>,
    #[arg(long, value_name = "SEAT", value_parser = parse_human, help = "Seat the human plays: first or second against the CPU, or both")]
    human: Option<HumanSeat>,
    #[arg(long, value_name = "KIND", value_parser = parse_agent, help = "CPU: greedy or random")]
    agent: Option<AgentKind>,
    #[arg(
        long,
        value_name = "dir",
        help = "Root of the user's data (fetched/, cache/ and user/); default: CARDSIM_DATA_ROOT, the data_root of the settings, then %LOCALAPPDATA%\\cardsim"
    )]
    data_root: Option<PathBuf>,
    #[arg(
        long,
        value_name = "cards.json",
        help = "Card data (default: fetched/cards.json under the data root)"
    )]
    data: Option<PathBuf>,
    #[arg(
        long,
        value_name = "dir",
        help = "Card images (default: fetched/images under the data root)"
    )]
    images: Option<PathBuf>,
    #[arg(
        long,
        value_name = "dir",
        help = "Where the .bin of the card catalog is kept (default: cache under the data root); rebuilt from cards.json at start when missing or stale"
    )]
    cache: Option<PathBuf>,
    #[arg(
        long,
        value_name = "file.damo",
        help = "Check a deck and add it to the user store (user/cardsim.db), then exit; the deck id is printed"
    )]
    import_deck: Option<PathBuf>,
    #[arg(
        long,
        value_name = "file.kamo",
        help = "Add a record or a guess to the user store (user/cardsim.db), then exit; the id is printed"
    )]
    import_record: Option<PathBuf>,
    #[arg(
        long,
        value_name = "file.kamo",
        help = "Rewrite the opening, end and result hashes of a record from a replay, then exit"
    )]
    rehash_record: Option<PathBuf>,
    #[arg(long, value_name = "THEME", value_parser = parse_theme, help = "Theme for this launch: github-dark, github-dark-dimmed or github-light (not saved)")]
    theme: Option<Theme>,
    #[arg(long, value_name = "LANG", value_parser = parse_lang, help = "Language for this launch: ja or en (not saved)")]
    lang: Option<Locale>,
    #[arg(
        long,
        value_name = "PATH",
        help = "Settings file to read and save (default: %APPDATA%\\cardsim\\settings.toml; with --control, none unless this is given)"
    )]
    settings: Option<PathBuf>,
    #[arg(long, help = "Do not take the keyboard focus when the window opens")]
    no_focus: bool,
    #[arg(
        long,
        value_name = "PORT",
        num_args = 0..=1,
        default_missing_value = DEFAULT_CONTROL_PORT_TEXT, help = "Open the port `gui-ctl` drives the window through (127.0.0.1; only in a build with --features control; the window opens hidden; 0 picks a free port)")]
    control: Option<u16>,
}

/// `--control` だけのときのポート（`cardsim_gui_frame::DEFAULT_CONTROL_PORT` と同じ数）。
const DEFAULT_CONTROL_PORT_TEXT: &str = "7351";

/// `--human` で指定する人間の席。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HumanSeat {
    First,
    Second,
    Both,
}

impl HumanSeat {
    /// 人が操作する席（先攻・後攻の順）。
    fn seats(self) -> [bool; 2] {
        match self {
            Self::First => [true, false],
            Self::Second => [false, true],
            Self::Both => [true, true],
        }
    }

    /// 始める前の画面の初期値にする。
    fn apply(self, new_game: &mut NewGameSettings) {
        let (form, turn_order) = match self {
            Self::First => (GameForm::AgainstAgent, Some(TurnOrder::First)),
            Self::Second => (GameForm::AgainstAgent, Some(TurnOrder::Second)),
            Self::Both => (GameForm::Manual, None),
        };
        new_game.form = form;
        if let Some(turn_order) = turn_order {
            new_game.turn_order = turn_order;
        }
    }
}

fn parse_human(raw: &str) -> Result<HumanSeat, String> {
    match raw {
        "first" => Ok(HumanSeat::First),
        "second" => Ok(HumanSeat::Second),
        "both" => Ok(HumanSeat::Both),
        _ => Err("needs first, second or both".to_string()),
    }
}

/// 保存した対局設定に起動引数を反映する。
fn initial_new_game(
    mut saved: NewGameSettings,
    human: Option<HumanSeat>,
    agent: Option<AgentKind>,
) -> NewGameSettings {
    if let Some(human) = human {
        human.apply(&mut saved);
    }
    if let Some(agent) = agent {
        saved.agent = agent;
    }
    saved
}

fn parse_agent(raw: &str) -> Result<AgentKind, String> {
    AgentKind::parse(raw).ok_or_else(|| "needs greedy or random".to_string())
}

fn parse_gap(raw: &str) -> Result<Gap, String> {
    match raw {
        "none" => Ok(Gap::None),
        "short" => Ok(Gap::Short),
        "normal" => Ok(Gap::Normal),
        "long" => Ok(Gap::Long),
        _ => Err("needs none, short, normal or long".to_string()),
    }
}

fn parse_theme(raw: &str) -> Result<Theme, String> {
    Theme::parse(raw)
        .ok_or_else(|| "needs github-dark, github-dark-dimmed or github-light".to_string())
}

fn parse_lang(raw: &str) -> Result<Locale, String> {
    Locale::parse(raw).ok_or_else(|| "needs ja or en".to_string())
}

fn parse_args() -> Args {
    let cli = Cli::parse();
    if cli.control.is_some() && !cfg!(feature = "control") {
        fail("--control needs a build with --features control");
    }
    Args {
        open: cli.open,
        open_record: cli.open_record,
        from: cli.from,
        from_record: cli.from_record,
        play: cli.play,
        step: cli.step,
        hidden: cli.hidden,
        seed: cli.seed,
        gap: cli.gap.unwrap_or(Gap::Normal),
        human: cli.human,
        agent: cli.agent,
        data_root: cli.data_root,
        data: cli.data,
        images: cli.images,
        cache: cli.cache,
        import_deck: cli.import_deck,
        import_record: cli.import_record,
        rehash_record: cli.rehash_record,
        focus: !cli.no_focus,
        control: cli.control,
        theme: cli.theme,
        lang: cli.lang,
        settings: cli.settings,
    }
}

fn fail(message: &str) -> ! {
    eprintln!("cardsim-gui: {message}");
    std::process::exit(2);
}

/// 記録を読み、その記録の環境に合うカードデータを選ぶ。
///
/// カードIDテーブルの最新より古い環境まで巻き戻したときは、選んだ版を標準エラーに1行で書く。
fn open_record(cards: Cards, path: &Path) -> Result<OpenedRecord, String> {
    let opened = cards.for_record_file(path)?;
    if let Some(notice) = rolled_back_notice(opened.rolled_back) {
        eprintln!("{notice}");
    }
    Ok(opened)
}

/// 利用者のDBの記録をIDで読み、その記録の環境に合うカードデータを選ぶ。
/// 返す名前は、このときDBにある記録の名前。空の名前は `None`。
/// 対戦日時（無ければ取り込んだ日時）をローカル時刻で返す。日時を取得できなければ `None`。
fn open_stored_record(
    cards: Cards,
    db: &Path,
    id: RecordId,
) -> Result<(OpenedRecord, Option<String>, Option<LocalTime>), String> {
    if !db.is_file() {
        return Err(format!("{}: no user store", db.display()));
    }
    let store = UserStore::open(db)?;
    let stored = store
        .record(id)?
        .ok_or_else(|| format!("{}: no record {id}", db.display()))?;
    let name = (!stored.entry.name.is_empty()).then(|| stored.entry.name.clone());
    let seconds = stored.entry.played_at.unwrap_or(stored.entry.added_at);
    let time = store.local_time(seconds).ok();
    let opened = cards.for_record_text(&stored.text)?;
    if let Some(notice) = rolled_back_notice(opened.rolled_back) {
        eprintln!("{notice}");
    }
    Ok((opened, name, time))
}

/// 巻き戻したデータで開いたことを知らせる1行。巻き戻していなければ `None`。
fn rolled_back_notice(environment: Option<Environment>) -> Option<String> {
    environment.map(|environment| {
        format!(
            "opened with the card data of environment {}.{}",
            environment.card_set.number(),
            environment.revision
        )
    })
}

/// 保存した設定に、起動の引数のテーマと言語を重ねる。重ねた値は保存しない。
fn with_overrides(mut settings: Settings, theme: Option<Theme>, lang: Option<Locale>) -> Settings {
    if let Some(theme) = theme {
        settings.theme = theme;
    }
    if let Some(lang) = lang {
        settings.lang = lang;
    }
    settings
}

/// この起動が読み書きする設定のファイル。
///
/// `--settings` があればそのファイル。
/// `--control` で起こしたときは、`--settings` が無ければユーザーの設定を読まず、書かない（`None`）。
/// そうでなければ `%APPDATA%\cardsim\settings.toml`（`APPDATA` が無ければ `None`）。
fn settings_path(control: Option<u16>, settings: Option<PathBuf>) -> Option<PathBuf> {
    match settings {
        Some(path) => Some(path),
        None if control.is_some() => None,
        None => Settings::path(),
    }
}

fn main() {
    let args = parse_args();
    // 保存した設定に、起動の引数を重ねる。引数の値は保存しない。
    let settings_path = settings_path(args.control, args.settings.clone());
    let (saved, warnings) = settings_path
        .as_deref()
        .map_or_else(|| (Settings::default(), Vec::new()), Settings::load);
    for warning in warnings {
        eprintln!("{warning}");
    }
    let dirs = DataDirs::from_environment(args.data_root.as_deref(), saved.data_root.as_deref())
        .unwrap_or_else(|error| fail(&error));
    let data = args
        .data
        .clone()
        .unwrap_or_else(|| dirs.cards_json(DataLang::Ja));
    let images = args.images.clone().unwrap_or_else(|| dirs.images());
    let cache = args
        .cache
        .clone()
        .unwrap_or_else(|| dirs.catalog_dir().to_path_buf());
    let (cards, opening) = Cards::open(&data, &cache, None).unwrap_or_else(|error| fail(&error));
    // 画面の新しい対局は、カードIDテーブルの最新のローテーションを遊ぶ形式にする。
    // 記録を開いたときは、その記録の形式に選び直す。
    let play = cardsim_app::newest_format(cardsim_app::FormatWord::Rotation, cards.table());
    let cards = cards
        .for_format(play)
        .unwrap_or_else(|error| fail(&error.to_string()));
    if let Some(reason) = &opening.rebuilt {
        eprintln!(
            "rebuilt the card catalog from {} ({reason})",
            data.display()
        );
    }
    if let Some(warning) = &opening.cache_warning {
        eprintln!("warning: {warning}");
    }
    if let Some(source) = &args.import_deck {
        let mut store = UserStore::open(&dirs.user_db())
            .unwrap_or_else(|error| fail(&format!("cannot open the user store: {error}")));
        match cardsim_app::import_deck(&mut store, source, &cards) {
            Ok(id) => {
                println!("imported deck {id}");
                return;
            }
            Err(error) => fail(&error),
        }
    }
    if let Some(source) = &args.import_record {
        let mut store = UserStore::open(&dirs.user_db())
            .unwrap_or_else(|error| fail(&format!("cannot open the user store: {error}")));
        match cardsim_app::import_kamo(&mut store, source) {
            Ok(cardsim_app::Imported::Record(id)) => {
                println!("imported record {id}");
                return;
            }
            Ok(cardsim_app::Imported::Guess { guess, record }) => {
                println!("imported guess {guess} for record {record}");
                return;
            }
            Ok(cardsim_app::Imported::Existing(id)) => {
                println!("record {id} is already imported");
                return;
            }
            Err(error) => fail(&format!("{}: {error}", source.display())),
        }
    }
    if let Some(path) = &args.rehash_record {
        match cardsim_app::rehash_record_file(cards, path) {
            Ok(result) => {
                println!(
                    "rewrote the hashes of {}: {} changed, {} added, {} unchanged",
                    path.display(),
                    result.changed,
                    result.added,
                    result.unchanged
                );
                return;
            }
            Err(error) => fail(&format!("cannot rehash the record: {error}")),
        }
    }
    // 記録を開くときは、その記録の環境に合うデータを先に選ぶ。
    // 対戦画面はそのデータを持ち、ほかの画面は最新の環境のデータを使う。
    let source = if args.play {
        args.from
            .clone()
            .map(RecordSource::File)
            .or_else(|| args.from_record.map(RecordSource::Stored))
    } else {
        args.open
            .clone()
            .map(RecordSource::File)
            .or_else(|| args.open_record.map(RecordSource::Stored))
    };
    let latest = Arc::new(cards.clone());
    let (cards, record, stored_name, stored_time) = match &source {
        Some(RecordSource::File(path)) => {
            let action = if args.play { "continue" } else { "open" };
            let opened = open_record(cards, path)
                .unwrap_or_else(|error| fail(&format!("cannot {action} the record: {error}")));
            (Arc::new(opened.cards), Some(opened.record), None, None)
        }
        Some(RecordSource::Stored(id)) => {
            let action = if args.play { "continue" } else { "open" };
            let (opened, name, time) = open_stored_record(cards, &dirs.user_db(), *id)
                .unwrap_or_else(|error| fail(&format!("cannot {action} record {id}: {error}")));
            (Arc::new(opened.cards), Some(opened.record), name, time)
        }
        None => (latest.clone(), None, None, None),
    };
    let settings = with_overrides(saved.clone(), args.theme, args.lang);
    let mode = WindowMode {
        focus: args.focus,
        // 開発用の口で動かすウィンドウは、ユーザーの作業の前に出さない。
        show: args.control.is_none(),
    };
    let record_file_name = if args.play {
        None
    } else {
        source.as_ref().and_then(RecordSource::file_name)
    };
    let name = match (&source, args.play) {
        (Some(RecordSource::Stored(_)), false) => stored_name,
        _ => None,
    };

    // `--open`・`--open-record`・`--play` のどれも無ければ、記録の画面を前に出して起動する。
    let first = if args.play || source.is_some() {
        ScreenName::Play
    } else {
        ScreenName::Records
    };
    let new_game = initial_new_game(saved.new_game, args.human, args.agent);
    let options = if args.play {
        let decks = UserStore::open(&dirs.user_db())
            .and_then(|store| store.list_decks())
            .unwrap_or_else(|error| {
                fail(&format!(
                    "cannot read the decks in {}: {error}",
                    dirs.user_db().display()
                ))
            });
        let initial_match = match &source {
            Some(source) => {
                let record = record.as_ref().expect("the record is read");
                let humans = args.human.map(HumanSeat::seats);
                let matched = Match::resume_record(
                    cards.clone(),
                    record,
                    &source.label(),
                    args.step,
                    humans,
                    new_game.agent,
                    seed_from_time(),
                )
                .unwrap_or_else(|error| {
                    eprintln!("cardsim-gui: cannot continue the record: {error}");
                    std::process::exit(1);
                });
                Some(matched)
            }
            None => None,
        };
        PlayOptions {
            decks,
            new_game: Some(new_game),
            seed: args.seed,
            gap: args.gap,
            initial_match,
            show_hidden: false,
            record_file_name,
            name,
        }
    } else {
        let initial_match = source.as_ref().map(|source| {
            let record = record.as_ref().expect("the record is read");
            let game = Match::open(
                cards.clone(),
                record,
                &source.label(),
                args.step.unwrap_or(0),
                new_game.agent,
                args.seed.unwrap_or_default(),
            )
            .unwrap_or_else(|error| fail(&format!("cannot open the record: {error}")));
            match source {
                RecordSource::Stored(id) => game.with_record(*id).with_record_time(stored_time),
                RecordSource::File(_) => game,
            }
        });
        // デッキは「新しい対局」へ移るときだけ使うので、DBが無ければ作らずに空で開く。
        let decks = if dirs.user_db().is_file() {
            UserStore::open(&dirs.user_db())
                .and_then(|store| store.list_decks())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        PlayOptions {
            decks,
            new_game: None,
            seed: None,
            gap: args.gap,
            initial_match,
            show_hidden: args.hidden,
            record_file_name,
            name,
        }
    };
    let settings = SettingsStore::new(saved, settings, settings_path);
    let user_db = dirs.user_db();
    let control = args.control;

    // メニューの印などの、部品が使うアイコン。
    let app = gpui_kit::application().with_assets(gpui_kit::assets::Assets);
    app.run(move |cx| {
        cardsim_gui_frame::init(cx);
        cardsim_gui_play::register(cx);
        cardsim_gui_records::register(cx);
        // 見えないウィンドウからOSのダイアログを出すと、ユーザーのほかのアプリを止める。
        #[cfg(feature = "control")]
        if control.is_some() {
            cardsim_gui_frame::control::use_window_prompts(cx);
        }
        let shared = Shared::new(latest, user_db, Some(images), settings, cx);
        // 作った画面はここに足す。対局検証は、対局の無い状態（開始画面）でも登録する。
        let screens = vec![
            ScreenEntry::new(|shared, _, cx| PlayTabs::new(shared, options, cx)),
            ScreenEntry::new(RecordsView::new),
        ];
        let opening = cardsim_gui_frame::open(shared, screens, first, mode, cx);
        cx.spawn(async move |cx| match opening.await {
            Ok((window, shell)) => cx.update(|cx| serve(control, window, shell, cx)),
            Err(error) => fail(&format!("failed to open the window: {error}")),
        })
        .detach();
    });
}

#[cfg(feature = "control")]
fn serve(
    control: Option<u16>,
    window: gpui_kit::AnyWindowHandle,
    shell: gpui_kit::Entity<Shell>,
    cx: &mut gpui_kit::App,
) {
    if let Some(port) = control {
        // 見えないウィンドウには閉じる手段が口しか無いので、口が開かなければ起動を止める。
        let port = cardsim_gui_frame::control::serve(port, window, shell, cx)
            .unwrap_or_else(|error| fail(&format!("control failed: {error}")));
        println!("[gui] control listening on 127.0.0.1:{port}");
    }
}

#[cfg(not(feature = "control"))]
fn serve(
    control: Option<u16>,
    _window: gpui_kit::AnyWindowHandle,
    _shell: gpui_kit::Entity<Shell>,
    _cx: &mut gpui_kit::App,
) {
    debug_assert!(control.is_none());
}

#[cfg(test)]
mod tests {
    use super::*;
    use cardsim_app::Session;

    /// 起動の引数のテーマは保存した設定より優先し、ファイルには書き戻さない。
    #[test]
    fn the_command_line_overrides_the_saved_theme_without_saving_it() {
        let dir = std::env::temp_dir().join(format!("cardsim-main-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a temporary directory");
        let path = dir.join("settings.toml");
        Settings {
            theme: Theme::GitHubDark,
            lang: Locale::Ja,
            ..Settings::default()
        }
        .save(&path)
        .expect("the settings are written");
        let (saved, warnings) = Settings::load(&path);
        assert!(warnings.is_empty(), "{warnings:?}");

        let effective = with_overrides(saved.clone(), Some(Theme::GitHubLight), Some(Locale::En));
        assert_eq!(effective.theme, Theme::GitHubLight);
        assert_eq!(effective.lang, Locale::En);
        // ファイルは変わらない。
        assert_eq!(Settings::load(&path).0, saved);
        assert_eq!(Settings::load(&path).0.theme, Theme::GitHubDark);
    }

    /// `--human` と `--agent` で対戦の形・手番・CPUを指定する。全て手動なら保存した手番を残す。
    #[test]
    fn the_human_and_agent_arguments_override_only_their_values() {
        let saved = NewGameSettings {
            turn_order: TurnOrder::Second,
            ..NewGameSettings::default()
        };
        assert_eq!(initial_new_game(saved, None, None), saved);
        let both = initial_new_game(saved, Some(HumanSeat::Both), Some(AgentKind::Random));
        assert_eq!(both.form, GameForm::Manual);
        assert_eq!(both.turn_order, TurnOrder::Second);
        assert_eq!(both.agent, AgentKind::Random);
        let first = initial_new_game(both, Some(HumanSeat::First), None);
        assert_eq!(first.form, GameForm::AgainstAgent);
        assert_eq!(first.turn_order, TurnOrder::First);
        assert_eq!(first.agent, AgentKind::Random);
    }

    /// `--control` だけのときの文字列の既定が、`gui-ctl` の既定のポートと食い違わない。
    #[test]
    fn the_bare_control_flag_uses_the_default_port() {
        assert_eq!(
            super::DEFAULT_CONTROL_PORT_TEXT.parse::<u16>(),
            Ok(cardsim_gui_frame::DEFAULT_CONTROL_PORT)
        );
    }

    /// 試しの窓は、`--settings` が無ければユーザーの設定を読まず、書かない。
    #[test]
    fn the_control_window_without_settings_leaves_the_users_settings_alone() {
        assert_eq!(settings_path(Some(7351), None), None);
    }

    /// `--settings` は、読むのも書くのもそのファイル。
    #[test]
    fn a_named_settings_file_is_used_for_reading_and_writing() {
        let path = PathBuf::from("out").join("scratch").join("settings.toml");
        assert_eq!(settings_path(None, Some(path.clone())), Some(path.clone()));
        assert_eq!(settings_path(Some(7351), Some(path.clone())), Some(path));
    }

    /// `--control` の無い起動は `%APPDATA%` の設定のファイルを使う。
    #[test]
    fn a_plain_launch_uses_the_users_settings_file() {
        assert_eq!(settings_path(None, None), Settings::path());
    }

    /// 自作のカードの `Cards` で2手進めた記録。
    fn a_record(cards: &Cards) -> cardsim_kamo::Record {
        let [sword, dragon] = cardsim_testcards::decks();
        let player = || {
            cardsim_app::PlayerRecord::new(
                None,
                cardsim_app::SeatClass::Class(cardsim_app::Class::Sword),
                cardsim_app::AgentRecord::new("random"),
            )
        };
        let setup =
            cardsim_app::GameSetup::new(7, [sword.ids(), dragon.ids()], [player(), player()]);
        let mut session = Session::start(cards, setup).expect("the test decks are valid");
        assert!(session.apply(cards, cardsim_app::Action::Mulligan { swap: 0 }));
        assert!(session.apply(cards, cardsim_app::Action::Mulligan { swap: 0 }));
        session.to_record(cards).expect("the record is written")
    }

    /// 起動のときに、記録を読んでその記録の版のカードデータを選ぶ。カードIDテーブルより新しい記録は開かない。
    #[test]
    fn the_start_selects_the_card_data_of_the_record() {
        let db = cardsim_testcards::db();
        let catalog = cardsim_testcards::catalog_of(&db);
        let table = cardsim_testcards::table_of(&db);
        let cards = Cards::from_parts(db, catalog, table);
        let record = a_record(&cards);
        let dir = std::env::temp_dir().join(format!("cardsim-record-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a temporary directory");
        let path = dir.join("game.kamo");
        cardsim_app::write_file(&path, &record).expect("the record is written");

        let opened = open_record(cards.clone(), &path).expect("the record opens");
        assert_eq!(opened.cards.data_environment(), cards.data_environment());
        assert_eq!(opened.rolled_back, None);
        assert_eq!(opened.record, record);

        // カードIDテーブルの環境より新しい記録は、再生する前に断る。
        let mut newer = record.clone();
        newer.format.value.environment.card_set =
            cardsim_app::CardSet::new(cards.card_set().number() + 1);
        let newer_path = dir.join("newer.kamo");
        cardsim_app::write_file(&newer_path, &newer).expect("the record is written");
        let error = open_record(cards, &newer_path).expect_err("the environment is newer");
        assert!(error.contains("newer than the card data"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 巻き戻したデータで開いたことを知らせる1行。巻き戻していなければ出さない。
    #[test]
    fn the_rolled_back_notice_names_the_environment() {
        assert_eq!(rolled_back_notice(None), None);
        assert_eq!(
            rolled_back_notice(Some(Environment::new(9, 0))).as_deref(),
            Some("opened with the card data of environment 9.0")
        );
    }

    /// clap の宣言の整合を確かめる（組み合わせごとには叩かない）。
    #[test]
    fn the_argument_declaration_is_consistent() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }
}
