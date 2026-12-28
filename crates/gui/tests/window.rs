#![allow(
    clippy::disallowed_methods,
    reason = "the tests compare the screen with the game and the card data"
)]

//! 実ウィンドウの経路のテスト。
//!
//! `gui-ctl` で見えないウィンドウの `cardsim-gui` を起動し、操作・撮影・終了を別のプロセスを通して確かめる。
//! 部品どうしの見た目の比べだけは、テストのプロセスの中で見えないウィンドウを開いて撮る。
//! `cargo test` の既定からは `required-features` で外し、`control` つきのビルドだけで回す（`pnpm ward check` の `gui-control`）。
//!
//! 入力のカード・デッキ・記録は自作のカードで組み立て、`cards.json` と画像はテストの一時ディレクトリに書く。
//! テストは同時に流せる（ウィンドウとポートは起動ごとに別）。

#[path = "../../gui-play/tests/common/mod.rs"]
mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use cardsim_app::{Cards, DeckFile, GameSetup, PlayerRecord, Seat, Session};
use cardsim_core::{Action, CardKind, Class, Tribes};
use cardsim_gui_board::ids as board_ids;
use cardsim_gui_play::ids;
use image::RgbaImage;
use serde_json::{Value, json};

/// 撮影したカードの絵に置く色。画面の配色と混ざらないよう、部品の色から離した値にする。
const PICTURE_COLORS: [[u8; 3]; 4] = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 0]];

/// カードの絵の色と見なす差（それぞれの成分）。
const COLOR_TOLERANCE: i32 = 30;

/// 場の5つの枠のうち、小さいウィンドウでも盤面の欄に収まる中ほどの2つ。
const MIDDLE_SLOTS: [usize; 2] = [1, 2];

fn player(deck: &DeckFile) -> PlayerRecord {
    cardsim_app::deck_player(deck, "greedy")
}

/// 自作のカードで `steps` 手まで進めた対局。
/// スペルはプレイせず、フォロワーを出すかターンを終えるので、記録を開き直すときに能力の無い定義でも同じ盤面になる。
fn played(cards: &Cards, seed: u64, steps: usize) -> Session {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let setup = GameSetup::new(
        seed,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [player(&sword), player(&dragon)],
    );
    let mut session = Session::start(cards, setup).expect("a new game");
    while session.len() < steps {
        assert!(!session.is_over(), "the game ended before the scene");
        let action = next_action(cards, &session);
        assert!(
            session.apply(cards, action),
            "the action {action:?} is legal"
        );
    }
    session
}

/// マリガンなら交換なし、フォロワーがプレイできるならその手、それ以外はターン終了。
fn next_action(cards: &Cards, session: &Session) -> Action {
    let legal = session.game().legal_actions(cards.db());
    if let Some(action) = legal
        .iter()
        .copied()
        .find(|action| matches!(action, Action::Mulligan { swap: 0 }))
    {
        return action;
    }
    let seat = session.game().deciding_seat().expect("the game is over");
    for action in legal {
        if let Action::Play { hand } = action {
            let card = session.game().player(seat).hand[hand].card();
            if cards.db().get(card).kind == CardKind::Follower {
                return action;
            }
        }
    }
    Action::EndTurn
}

/// サイトのJSONの `class` の番号。
fn raw_class(class: Class) -> u32 {
    match class {
        Class::Neutral => 0,
        Class::Forest => 1,
        Class::Sword => 2,
        Class::Rune => 3,
        Class::Dragon => 4,
        Class::Abyss => 5,
        Class::Haven => 6,
        Class::Portal => 7,
    }
}

/// サイトのJSONの `type` の番号。クレストは別の形なので書かない。
fn raw_kind(kind: CardKind) -> Option<u32> {
    match kind {
        CardKind::Follower => Some(1),
        CardKind::Amulet => Some(2),
        CardKind::Spell => Some(4),
        CardKind::Crest => None,
    }
}

/// 自作のカードの定義を、`cardsim-gui` が読むサイトの形のJSONに書く。
/// 記録で動かすのは能力の無いフォロワーだけなので、数値と絵のキーだけを写す。
fn write_cards_json(cards: &Cards, path: &Path) {
    let mut details = serde_json::Map::new();
    let mut tribe_names = serde_json::Map::new();
    for meta in cards.catalog().iter() {
        let Some(kind) = raw_kind(meta.def.kind) else {
            continue;
        };
        let def = &meta.def;
        let tribes: Vec<u32> = (0..32)
            .filter(|id| def.tribes.matches(Tribes::from_id(*id)))
            .collect();
        if let [bit] = tribes.as_slice()
            && let [name] = meta.tribes.as_slice()
        {
            tribe_names.insert(bit.to_string(), json!(name));
        }
        let mut entry = json!({
            "common": {
                "card_id": def.id.raw(),
                "name": def.name,
                "class": raw_class(def.class),
                "type": kind,
                "cost": def.cost,
                "atk": def.atk,
                "life": def.life,
                "tribes": tribes,
                "is_token": meta.is_token,
                "is_include_rotation": meta.rotation,
                "base_card_id": def.id.raw(),
                "skill_text": cardsim_raw::markup(&meta.text),
                "flavour_text": "",
                "card_image_hash": meta.image_hash,
                "card_set_id": 10010,
            }
        });
        if let Some(text) = &meta.evo_text {
            entry["evo"] = json!({
                "skill_text": cardsim_raw::markup(text),
                "card_image_hash": meta.evo_image_hash.clone().unwrap_or_default(),
            });
        }
        details.insert(def.id.to_string(), entry);
    }
    let text = serde_json::to_vec(&json!({
        "card_details": details,
        "tribe_names": tribe_names,
    }))
    .expect("the card data serializes");
    std::fs::write(path, text).expect("the card data is written");
}

/// テストの一時ディレクトリ。前のテストのファイルを残さない。
fn scenario_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a temporary directory");
    dir
}

/// 一時ディレクトリにカードデータと記録を書く。
struct Input {
    dir: PathBuf,
    cards: Cards,
    session: Session,
}

impl Input {
    fn new(name: &str, seed: u64, steps: usize) -> Self {
        let dir = scenario_dir(name);
        let cards = common::test_cards();
        write_cards_json(&cards, &dir.join("cards.json"));
        let session = played(&cards, seed, steps);
        let record = session.to_record(&cards).expect("a record");
        cardsim_app::write_file(&dir.join("game.kamo"), &record).expect("the record is written");
        Self {
            dir,
            cards,
            session,
        }
    }

    fn cards_json(&self) -> PathBuf {
        self.dir.join("cards.json")
    }

    /// 目録の `.bin` のディレクトリ。リポジトリの `data/cache` を書き換えない。
    fn cache(&self) -> PathBuf {
        self.dir.join("cache")
    }

    fn record(&self) -> PathBuf {
        self.dir.join("game.kamo")
    }

    fn images(&self) -> PathBuf {
        let dir = self.dir.join("images");
        std::fs::create_dir_all(&dir).expect("an image directory");
        dir
    }

    /// テストのデッキを利用者のDB（`user/cardsim.db`）に入れた、テストのデータのルート。
    /// `--play` のデッキの一覧はここから読む（`user/decks/` は作らない）。
    fn data_root(&self) -> PathBuf {
        let root = self.dir.join("data-root");
        let mut store = cardsim_app::UserStore::open(&root.join("user").join("cardsim.db"))
            .expect("the store opens");
        for deck in [common::test_sword(), common::test_dragon()] {
            let name = deck.deck.name().expect("the test decks have names");
            let source = self.dir.join(format!("{name}.damo"));
            std::fs::write(&source, cardsim_app::write_deck(&deck)).expect("the deck is written");
            cardsim_app::import_deck(&mut store, &source, &self.cards).expect("the deck imports");
        }
        root
    }

    /// 相手の場の中ほどの2枚（`MIDDLE_SLOTS`）が別の絵のキーを持つ最初の手と、その2枚の要素IDと絵のキー。
    ///
    /// OSは画面より大きいウィンドウを作らないので、小さい画面では盤面の端のカードが隣の欄に隠れる。
    /// 中ほどのカードだけを選び、画面の大きさによらず撮影に写るようにする。
    fn step_with_two_middle_cards(&self) -> (usize, [(String, String); 2]) {
        let mut session = self.session.clone();
        for step in 1..self.session.len() {
            session.goto(step);
            let board = self.cards.board(&session, session.visibility(false));
            let card_at = |slot: usize| {
                let card = board
                    .seat(Seat::Second)
                    .board
                    .iter()
                    .find(|card| card.slot == slot)?;
                let key = card.image_key.clone()?;
                Some((board_ids::board(Seat::Second, slot).to_string(), key))
            };
            let [left, right] = MIDDLE_SLOTS.map(card_at);
            if let (Some(left), Some(right)) = (left, right)
                && left.1 != right.1
            {
                return (step, [left, right]);
            }
        }
        panic!("no step shows two different cards in the middle of the board");
    }
}

/// 絵のキーのファイルに、色の縦縞を書く。中央を切り出したときに複数の色が残る幅にする。
fn write_stripes(path: &Path) {
    let width = 530;
    let height = 687;
    let mut image = RgbaImage::new(width, height);
    for (x, _, pixel) in image.enumerate_pixels_mut() {
        let stripe =
            (x as usize * PICTURE_COLORS.len() / width as usize).min(PICTURE_COLORS.len() - 1);
        let [r, g, b] = PICTURE_COLORS[stripe];
        *pixel = image::Rgba([r, g, b, 255]);
    }
    image.save(path).expect("the picture is written");
}

/// `gui-ctl` の実行ファイル。
fn gui_ctl() -> &'static str {
    env!("CARGO_BIN_EXE_gui-ctl")
}

/// `gui-ctl` を実行する。引数はコマンドとその引数（`--port` などは付けない）。
fn run_ctl(port: u16, args: &[&str]) -> Output {
    let mut command = Command::new(gui_ctl());
    command
        .arg("--port")
        .arg(port.to_string())
        .arg("--timeout")
        .arg("60")
        .args(args)
        .stdin(Stdio::null());
    command.output().expect("gui-ctl runs")
}

/// 応答が `ok` のコマンドを実行し、`result` を返す。
fn ctl(port: u16, args: &[&str]) -> Value {
    let output = run_ctl(port, args);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let answer: Value = serde_json::from_str(stdout.trim()).unwrap_or_else(|error| {
        panic!("gui-ctl {args:?} did not answer with JSON ({error}): {stdout}{stderr}")
    });
    assert_eq!(
        answer.get("ok").and_then(Value::as_bool),
        Some(true),
        "gui-ctl {args:?} failed: {stdout}{stderr}"
    );
    answer.get("result").cloned().unwrap_or(Value::Null)
}

/// 応答を確かめずに送る。`Drop` のように失敗しても構わない所で使う。
fn send_ctl(port: u16, args: &[&str]) {
    let _ = run_ctl(port, args);
}

/// 起動した `cardsim-gui`。`Drop` でその `pid` だけを止める。
struct Gui {
    pid: u32,
    port: u16,
    /// `cardsim-gui` の標準出力と標準エラーを書いたファイル。
    log: PathBuf,
    /// 既に終了を確かめた。
    stopped: bool,
}

impl Gui {
    /// 見えないウィンドウで起動する。`args` は `cardsim-gui` の引数。
    fn spawn(dir: &Path, args: &[String]) -> Self {
        Self::spawn_with(dir, args, &[])
    }

    /// 見えないウィンドウで起動し、`cardsim-gui` に環境変数を足す。
    fn spawn_with(dir: &Path, args: &[String], envs: &[(&str, &str)]) -> Self {
        let mut command = Command::new(gui_ctl());
        command
            .arg("--timeout")
            .arg("120")
            .arg("spawn")
            .args(args)
            .current_dir(dir)
            .stdin(Stdio::null());
        for (key, value) in envs {
            command.env(key, value);
        }
        let output = command.output().expect("gui-ctl runs");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let answer: Value = serde_json::from_str(stdout.trim()).unwrap_or_else(|error| {
            panic!("gui-ctl spawn did not answer with JSON ({error}): {stdout}{stderr}")
        });
        assert_eq!(
            answer.get("ok").and_then(Value::as_bool),
            Some(true),
            "gui-ctl spawn failed: {stdout}{stderr}"
        );
        let result = &answer["result"];
        Self {
            pid: result["pid"].as_u64().expect("a pid") as u32,
            port: result["port"].as_u64().expect("a port") as u16,
            log: PathBuf::from(result["log"].as_str().expect("a log path")),
            stopped: false,
        }
    }

    fn state(&self) -> Value {
        ctl(self.port, &["state"])
    }

    fn tree(&self) -> Value {
        ctl(self.port, &["tree"])
    }

    /// 要素の位置と表示の有無。見つからなければ `None`。
    fn element(&self, tree: &Value, id: &str) -> Option<Value> {
        tree["elements"]
            .as_array()?
            .iter()
            .find(|element| element["id"].as_str() == Some(id))
            .cloned()
    }

    /// 終了を確かめる。`quit` が効かなければ記録した `pid` を止める。
    fn stop(&mut self) {
        if self.stopped {
            return;
        }
        send_ctl(self.port, &["quit"]);
        if !wait_until_gone(self.pid, Duration::from_secs(10)) {
            kill_pid(self.pid);
            let _ = wait_until_gone(self.pid, Duration::from_secs(10));
        }
        self.stopped = true;
    }

    /// `quit` を送り、プロセスが終わることを確かめる。
    fn quit(mut self) {
        ctl(self.port, &["quit"]);
        assert!(
            wait_until_gone(self.pid, Duration::from_secs(10)),
            "cardsim-gui {} is still running after quit",
            self.pid
        );
        self.stopped = true;
    }
}

impl Drop for Gui {
    // 失敗してウィンドウの中の様子が要るときだけ出す記録。テストの診断なので、テストの出力として許す。
    #[expect(
        clippy::print_stderr,
        reason = "the test prints the captured log when the window failed"
    )]
    fn drop(&mut self) {
        self.stop();
        // 失敗してウィンドウの中の様子が要るときだけ、ウィンドウの側の標準出力と標準エラーを出す。
        if std::thread::panicking() {
            eprintln!("cardsim-gui {} log: {}", self.pid, self.log.display());
            match std::fs::read(&self.log) {
                Ok(bytes) => eprint!("{}", String::from_utf8_lossy(&bytes)),
                Err(error) => eprintln!("cannot read the log: {error}"),
            }
        }
    }
}

/// `pid` のプロセスが無くなるまで待つ。上限を過ぎたら `false`。
fn wait_until_gone(pid: u32, timeout: Duration) -> bool {
    let started = Instant::now();
    loop {
        if !process_exists(pid) {
            return true;
        }
        if started.elapsed() >= timeout {
            return false;
        }
        sleep(Duration::from_millis(50));
    }
}

#[cfg(windows)]
fn process_exists(pid: u32) -> bool {
    let output = Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
        .stdin(Stdio::null())
        .output();
    let Ok(output) = output else {
        return false;
    };
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines().any(|line| line.starts_with('"'))
}

#[cfg(not(windows))]
fn process_exists(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(windows)]
fn kill_pid(pid: u32) {
    let _ = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(not(windows))]
fn kill_pid(pid: u32) {
    let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
}

/// `tree` の要素の範囲を、撮影の画素の範囲に直す。
fn pixel_bounds(element: &Value, scale: f64) -> [f64; 4] {
    let bounds = element["bounds"].as_array().expect("bounds");
    let value = |index: usize| bounds[index].as_f64().expect("a bound") * scale;
    [value(0), value(1), value(2), value(3)]
}

/// `tree` を1回読んで得た、ログの今の手の行とログの枠の位置。
struct LogRow {
    /// 行の要素ID。
    id: String,
    /// 行が描かれている（スクロールで切られていない）か。行が無ければ `None`。
    visible: Option<bool>,
    /// 行の上端と高さ。
    bound: Option<(f64, f64)>,
    /// ログの枠の上端と高さ。
    log_bound: Option<(f64, f64)>,
}

impl LogRow {
    /// 行が描かれていて、ログの枠の上端に揃っているか。
    fn at_top(&self) -> bool {
        let (Some(true), Some((top, _)), Some((log_top, _))) =
            (self.visible, self.bound, self.log_bound)
        else {
            return false;
        };
        (top - log_top).abs() <= 1.0
    }
}

/// ログの今の手の行とログの枠を、`tree` から読む。
fn read_log_row(gui: &Gui, step: usize) -> LogRow {
    let tree = gui.tree();
    let id = ids::play_step(step).to_string();
    let bound = |element: &Value| {
        let bounds = element["bounds"].as_array().expect("bounds");
        (
            bounds[1].as_f64().expect("the top"),
            bounds[3].as_f64().expect("the height"),
        )
    };
    let row = gui.element(&tree, &id);
    let log = gui.element(&tree, ids::PLAY_LOG);
    LogRow {
        id,
        visible: row.as_ref().and_then(|row| row["visible"].as_bool()),
        bound: row.as_ref().map(bound),
        log_bound: log.as_ref().map(bound),
    }
}

/// ログの今の手の行が枠の上端に出るまで待つ。
/// `tree` を読み直すたびにフレームを描くので、ウィンドウの大きさが届いた直後のスクロールの遅れがその間に進む。
/// 上限を過ぎたら、最後に読んだ行と枠の位置を出して落ちる。
fn wait_for_log_row_at_top(gui: &Gui, step: usize) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let row = read_log_row(gui, step);
        if row.at_top() {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "{} is not at the top of the battle log: row {:?}, log {:?}, visible {:?}",
            row.id,
            row.bound,
            row.log_bound,
            row.visible
        );
    }
}

/// カードの絵の中央の画素。重ねた数の丸い印を避ける。
fn central_pixels(image: &RgbaImage, bounds: [f64; 4]) -> Vec<[u8; 3]> {
    let [x, y, width, height] = bounds;
    let left = (x + width * 0.25).round().max(0.) as u32;
    let right = (x + width * 0.75).round().min(f64::from(image.width())) as u32;
    let top = (y + height * 0.15).round().max(0.) as u32;
    let bottom = (y + height * 0.60).round().min(f64::from(image.height())) as u32;
    let mut pixels = Vec::new();
    for py in top..bottom {
        for px in left..right {
            let [red, green, blue, _] = image.get_pixel(px, py).0;
            pixels.push([red, green, blue]);
        }
    }
    pixels
}

/// カードの絵の中央に、絵に置いた色が現れたかを返す。
fn picture_colors_in(image: &RgbaImage, bounds: [f64; 4]) -> BTreeSet<usize> {
    let mut found = BTreeSet::new();
    for pixel in central_pixels(image, bounds) {
        for (index, color) in PICTURE_COLORS.iter().enumerate() {
            let close = pixel
                .iter()
                .zip(color)
                .all(|(&a, &b)| (i32::from(a) - i32::from(b)).abs() <= COLOR_TOLERANCE);
            if close {
                found.insert(index);
            }
        }
    }
    found
}

/// カードの絵の中央に文字のような色の違いがあるか。色だけの代用なら1色になる。
fn has_marks_in(image: &RgbaImage, bounds: [f64; 4]) -> bool {
    let pixels = central_pixels(image, bounds);
    pixels.iter().any(|pixel| Some(pixel) != pixels.first())
}

#[test]
fn the_control_port_spawns_pings_clicks_shoots_and_quits_a_window() {
    let input = Input::new("control-route", 3, 12);
    let gui = Gui::spawn(
        common::root(),
        &[
            "--data".to_string(),
            input.cards_json().display().to_string(),
            "--cache".to_string(),
            input.cache().display().to_string(),
            "--open".to_string(),
            input.record().display().to_string(),
        ],
    );

    let ping = ctl(gui.port, &["ping"]);
    assert_eq!(ping["screen"].as_str(), Some("play"));
    assert_eq!(ping["pid"].as_u64(), Some(u64::from(gui.pid)));

    let state = gui.state();
    assert_eq!(state["screen"].as_str(), Some("game"));
    assert_eq!(state["current"].as_u64(), Some(0));
    assert!(
        state["last"].as_u64().expect("the last step") > 0,
        "the record has steps"
    );

    ctl(gui.port, &["click", "play-next"]);
    let state = gui.state();
    assert_eq!(
        state["current"].as_u64(),
        Some(1),
        "the click moved the game"
    );

    let shot_path = input.dir.join("shot.png");
    let shot = ctl(gui.port, &["shot", &shot_path.display().to_string()]);
    assert_eq!(shot["images_pending"].as_u64(), Some(0));
    let image = image::open(&shot_path)
        .expect("the shot is a PNG")
        .into_rgba8();
    let scale = state["scale"].as_f64().expect("a scale factor");
    let viewport = state["viewport"].as_array().expect("a viewport");
    let width = (viewport[0].as_f64().expect("a width") * scale).round();
    let height = (viewport[1].as_f64().expect("a height") * scale).round();
    assert!(
        (f64::from(image.width()) - width).abs() <= 1.0,
        "the shot is {} wide, the window is {width}",
        image.width()
    );
    assert!(
        (f64::from(image.height()) - height).abs() <= 1.0,
        "the shot is {} high, the window is {height}",
        image.height()
    );

    gui.quit();
}

/// `gui-ctl` のポートは、ウィンドウの大きさを頼み、定まるまで中身を読ませない。
/// 起動直後の `state` の大きさが正の有限の値になる。
#[test]
fn the_control_port_answers_after_the_window_has_a_size() {
    let input = Input::new("viewport-ready", 3, 4);
    let gui = Gui::spawn(
        common::root(),
        &[
            "--data".to_string(),
            input.cards_json().display().to_string(),
            "--cache".to_string(),
            input.cache().display().to_string(),
            "--open".to_string(),
            input.record().display().to_string(),
        ],
    );

    let state = gui.state();
    let viewport = state["viewport"].as_array().expect("a viewport");
    for (axis, value) in ["width", "height"].into_iter().zip(viewport) {
        let value = value.as_f64().expect("a viewport size");
        assert!(
            value.is_finite() && value > 0.0,
            "the window's {axis} is {value}"
        );
    }

    gui.quit();
}

/// 画面より大きい大きさを頼むと、OSはその大きさに揃えない。
/// 1回目の `state` は揃わないことを返し、そのとき実際の大きさを受け入れるので、2回目の `state` は待たずに答える。
#[test]
fn the_control_port_accepts_the_size_the_os_clamped_to() {
    let input = Input::new("clamped-window", 3, 4);
    let gui = Gui::spawn(
        common::root(),
        &[
            "--data".to_string(),
            input.cards_json().display().to_string(),
            "--cache".to_string(),
            input.cache().display().to_string(),
            "--open".to_string(),
            input.record().display().to_string(),
        ],
    );

    // 画面より大きい大きさ。OSが画面に合わせて丸める。
    ctl(gui.port, &["resize", "100000", "100000"]);

    let answer = |args: &[&str]| {
        let output = run_ctl(gui.port, args);
        let stdout = String::from_utf8_lossy(&output.stdout);
        serde_json::from_str::<Value>(stdout.trim()).unwrap_or_else(|error| {
            panic!("gui-ctl {args:?} did not answer with JSON ({error}): {stdout}")
        })
    };
    let first = answer(&["state"]);
    assert_eq!(
        first["ok"].as_bool(),
        Some(false),
        "the first state is told the size does not match: {first}"
    );
    let error = first["error"].as_str().expect("an error");
    assert!(
        error.contains("not the requested") && error.contains("100000"),
        "the error names the requested size: {error}"
    );
    assert!(
        first["ms"].as_f64().expect("a time") < 3_000.0,
        "the first state does not wait for the 10s cap: {first}"
    );

    let second = answer(&["state"]);
    assert_eq!(
        second["ok"].as_bool(),
        Some(true),
        "the second state answers with the size the OS gave: {second}"
    );
    // 揃わない誤りは、頼んだ大きさと並べて実際の大きさも出す。
    let width = second["result"]["viewport"][0].as_f64().expect("a width");
    assert!(
        error.contains(&format!("{}px", width as f32)),
        "the error names the size the OS gave ({width}): {error}"
    );
    assert!(
        second["ms"].as_f64().expect("a time") < 2_000.0,
        "the second state does not wait: {second}"
    );

    gui.quit();
}

/// 応答の書き込みが遅れても、quit の応答は呼び出し側に届いてからプロセスが終わる。
#[test]
fn the_quit_answer_reaches_the_client_before_the_window_process_ends() {
    let input = Input::new("quit-race", 3, 4);
    // 応答を書く前にプロセスが終わる順なら、この待ちの間にプロセスが消えて応答は届かない。
    let gui = Gui::spawn_with(
        common::root(),
        &[
            "--data".to_string(),
            input.cards_json().display().to_string(),
            "--cache".to_string(),
            input.cache().display().to_string(),
            "--open".to_string(),
            input.record().display().to_string(),
        ],
        &[("CARDSIM_GUI_CONTROL_QUIT_DELAY_MS", "500")],
    );
    gui.quit();
}

/// `batch` の中の `quit` は断り、アプリは動き続ける。閉じるときは `quit` を単独で送る。
#[test]
fn a_quit_inside_a_batch_is_refused_and_the_window_keeps_running() {
    let input = Input::new("batch-quit", 3, 4);
    let gui = Gui::spawn(
        common::root(),
        &[
            "--data".to_string(),
            input.cards_json().display().to_string(),
            "--cache".to_string(),
            input.cache().display().to_string(),
            "--open".to_string(),
            input.record().display().to_string(),
        ],
    );

    let output = run_ctl(
        gui.port,
        &[
            "batch",
            r#"[{"cmd":"click","id":"play-next"},{"cmd":"quit"}]"#,
        ],
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let answer: Value = serde_json::from_str(stdout.trim()).unwrap_or_else(|error| {
        panic!("gui-ctl batch did not answer with JSON ({error}): {stdout}")
    });
    assert_eq!(answer["ok"].as_bool(), Some(false), "{stdout}");
    let error = answer["error"].as_str().expect("an error");
    assert!(error.contains("quit"), "{error}");
    assert_ne!(output.status.code(), Some(0));

    // 断ったバッチは何もせず、アプリは次のコマンドに答える。
    assert_eq!(gui.state()["current"].as_u64(), Some(0));
    gui.quit();
}

/// `--play` のデッキは利用者のDBから読み、`user/decks/` は読まない。
#[test]
fn the_play_screen_reads_its_decks_from_the_user_store() {
    let input = Input::new("store-decks", 3, 4);
    let root = input.data_root();
    assert!(
        !root.join("user").join("decks").exists(),
        "the play screen must not need a deck folder"
    );
    let gui = Gui::spawn(
        common::root(),
        &[
            "--play".to_string(),
            "--data-root".to_string(),
            root.display().to_string(),
            "--data".to_string(),
            input.cards_json().display().to_string(),
            "--cache".to_string(),
            input.cache().display().to_string(),
        ],
    );

    let state = gui.state();
    assert_eq!(state["screen"].as_str(), Some("setup"));
    let tree = gui.tree();
    // 未使用のデッキは作成日時の新しい順に並ぶ。先頭を左、次を右に入れる。
    for (side, name) in ["test dragon", "test sword"].into_iter().enumerate() {
        let id = ids::play_change(side).to_string();
        let element = gui
            .element(&tree, &id)
            .unwrap_or_else(|| panic!("{id} is observed"));
        assert_eq!(element["label"].as_str(), Some(name), "{id}");
    }

    gui.quit();
}

/// `--import-record` は記録と仮定のシートをDBに入れ、そのIDを1行で出して終了する。
#[test]
fn the_import_record_flag_prints_the_id() {
    let input = Input::new("import-record", 3, 4);
    let root = input.data_root();
    let run = |source: &Path| {
        Command::new(env!("CARGO_BIN_EXE_cardsim-gui"))
            .args([
                "--import-record",
                &source.display().to_string(),
                "--data-root",
                &root.display().to_string(),
                "--data",
                &input.cards_json().display().to_string(),
                "--cache",
                &input.cache().display().to_string(),
            ])
            .output()
            .expect("cardsim-gui runs")
    };
    let output = run(&input.record());
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.starts_with("imported record "), "{stdout}");
    let id: i64 = stdout
        .trim_start_matches("imported record ")
        .trim_end()
        .parse()
        .expect("the record id is printed");
    let store = cardsim_app::UserStore::open(&root.join("user").join("cardsim.db"))
        .expect("the store opens");
    let records = store.list_records().expect("the records are listed");
    assert_eq!(records.len(), 1);
    assert_eq!(
        records[0].id.raw(),
        id,
        "the printed id is the stored row's id"
    );

    // その記録を指す仮定のシートを、同じ口で取り込む。
    let entry = store
        .record(records[0].id)
        .expect("the record reads")
        .expect("the record is stored")
        .entry;
    let guess_text = format!(
        "kamo 1 guess\nformat rotation environment:{}.{}\nrecord {}\n\n\
         deck second source:assumed\ncard 201 count:1\nend-deck\n",
        entry.card_set, entry.revision, entry.hash
    );
    let guess_path = input.dir.join("guess.kamo");
    std::fs::write(&guess_path, guess_text).expect("the guess writes");
    let output = run(&guess_path);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.starts_with("imported guess "), "{stdout}");
    let (guess_id, record_id) = stdout
        .trim_start_matches("imported guess ")
        .trim_end()
        .split_once(" for record ")
        .expect("the guess and its record are printed");
    let guess_id: i64 = guess_id.parse().expect("the guess id is printed");
    assert_eq!(record_id, records[0].id.to_string());
    let guesses = store
        .guesses(records[0].id)
        .expect("the guesses are listed");
    assert_eq!(guesses.len(), 1);
    assert_eq!(guesses[0].id.raw(), guess_id);
}

/// 画面の「記録を保存」は利用者のDBに入り、`--open-record` でそのIDから開ける。
#[test]
fn a_saved_game_opens_from_the_user_store_by_id() {
    let input = Input::new("record-store", 3, 6);
    let root = input.data_root();
    let args = |extra: &[&str]| {
        let mut args: Vec<String> = vec![
            "--data-root".to_string(),
            root.display().to_string(),
            "--data".to_string(),
            input.cards_json().display().to_string(),
            "--cache".to_string(),
            input.cache().display().to_string(),
        ];
        args.extend(extra.iter().map(ToString::to_string));
        args
    };
    let from = input.record().display().to_string();
    let gui = Gui::spawn(
        common::root(),
        &args(&["--play", "--from", &from, "--human", "first"]),
    );
    assert_eq!(gui.state()["screen"].as_str(), Some("game"));

    ctl(gui.port, &["click", "play-save"]);
    let notice = gui.state()["notice"]
        .as_str()
        .expect("the save shows a notice")
        .to_string();
    assert!(notice.starts_with("記録を保存した（ID "), "{notice}");
    let id: i64 = notice
        .trim_start_matches("記録を保存した（ID ")
        .trim_end_matches('）')
        .parse()
        .expect("the notice names the record id");

    // 画面のプロセスが開いたままでも、別の接続から保存した行を読める。
    let store = cardsim_app::UserStore::open(&root.join("user").join("cardsim.db"))
        .expect("the store opens");
    let records = store.list_records().expect("the records are listed");
    assert_eq!(records.len(), 1, "the save made one row");
    assert_eq!(records[0].id.raw(), id);
    gui.quit();

    let reopened = Gui::spawn(common::root(), &args(&["--open-record", &id.to_string()]));
    let state = reopened.state();
    assert_eq!(state["screen"].as_str(), Some("game"));
    assert!(
        state["last"].as_u64().expect("the last step") > 0,
        "the stored record has steps"
    );
    reopened.quit();

    // 同じ行から、続きを指す画面も開ける。
    let resumed = Gui::spawn(
        common::root(),
        &args(&[
            "--play",
            "--from-record",
            &id.to_string(),
            "--human",
            "first",
        ]),
    );
    let state = resumed.state();
    assert_eq!(state["screen"].as_str(), Some("game"));
    assert!(
        state["last"].as_u64().expect("the last step") > 0,
        "the resumed record has steps"
    );
    resumed.quit();
}

#[test]
fn the_menu_headings_open_and_close_with_clicks_and_hover() {
    let input = Input::new("menu-hover", 7, 12);
    let gui = Gui::spawn(
        common::root(),
        &[
            "--play".to_string(),
            "--data-root".to_string(),
            input.data_root().display().to_string(),
            "--data".to_string(),
            input.cards_json().display().to_string(),
            "--cache".to_string(),
            input.cache().display().to_string(),
        ],
    );

    let state = gui.state();
    assert_eq!(state["screen"].as_str(), Some("setup"));
    assert_eq!(
        state["menu_open"],
        Value::Null,
        "the setup screen reports no open menu"
    );

    let tree = gui.tree();
    let menu = gui
        .element(&tree, "shell-menu-file")
        .expect("the menu heading is observed");
    assert_eq!(menu["role"].as_str(), Some("button"));
    assert_eq!(menu["label"].as_str(), Some("ファイル(F)"));

    ctl(gui.port, &["click", "shell-menu-file"]);
    assert_eq!(gui.state()["menu_open"].as_str(), Some("file"));

    ctl(gui.port, &["click", "shell-menu-file"]);
    assert_eq!(gui.state()["menu_open"], Value::Null);

    // 閉じているときは、見出しにマウスを置いても開かない。
    ctl(gui.port, &["hover", "shell-menu-screen"]);
    assert_eq!(gui.state()["menu_open"], Value::Null);

    // 開いたまま別の見出しへ動かすと、そちらが開く。`batch` の中でも効く。
    let batch = ctl(
        gui.port,
        &[
            "batch",
            r#"[{"cmd":"click","id":"shell-menu-file"},{"cmd":"hover","id":"shell-menu-screen"},{"cmd":"state"}]"#,
        ],
    );
    assert_eq!(batch["steps"][2]["menu_open"].as_str(), Some("screen"));

    gui.quit();
}

/// OSが「マウスがウィンドウから出た」と知らせた直後は、見出しの上にマウスがあるのに見出しの hover だけが外れている。
/// その状態から別の見出しに `hover` しても、前のメニューを開き直さない。
/// 実機の揺れは、ウィンドウの大きさ・位置の通知がマウスの位置だけを書き換えて同じ状態を作る。
#[test]
fn a_pointer_exit_does_not_let_a_stale_hover_reopen_the_previous_menu() {
    let input = Input::new("menu-exit", 7, 12);
    let gui = Gui::spawn(
        common::root(),
        &[
            "--play".to_string(),
            "--data-root".to_string(),
            input.data_root().display().to_string(),
            "--data".to_string(),
            input.cards_json().display().to_string(),
            "--cache".to_string(),
            input.cache().display().to_string(),
        ],
    );

    // 1回の `batch` にまとめる。別々の呼び出しにすると、間の更新で食い違いが先に解消される。
    let batch = ctl(
        gui.port,
        &[
            "batch",
            r#"[{"cmd":"click","id":"shell-menu-file"},{"cmd":"window","op":"mouse-exit"},{"cmd":"hover","id":"shell-menu-screen"},{"cmd":"state"}]"#,
        ],
    );
    assert_eq!(batch["steps"][3]["menu_open"].as_str(), Some("screen"));

    gui.quit();
}

#[test]
fn hovering_an_action_row_reports_it_and_hovering_away_clears_it() {
    let input = Input::new("action-hover", 9, 20);
    let gui = Gui::spawn(
        common::root(),
        &[
            "--play".to_string(),
            "--data-root".to_string(),
            input.data_root().display().to_string(),
            "--data".to_string(),
            input.cards_json().display().to_string(),
            "--cache".to_string(),
            input.cache().display().to_string(),
            "--from".to_string(),
            input.record().display().to_string(),
        ],
    );

    let state = gui.state();
    assert_eq!(state["screen"].as_str(), Some("game"));
    assert_eq!(state["operable"].as_bool(), Some(true));
    let tree = gui.tree();
    assert!(
        gui.element(&tree, "play-action-0").is_some(),
        "the actions list is drawn"
    );

    // 起動した直後は、本物のマウスが行の上にあることがある。先に行の外（対戦ログの欄の中心）へ動かす。
    // 1回の `batch` にまとめる。別々の呼び出しにすると、間に届くウィンドウの通知が本物のマウスの位置へ戻しうる。
    let log = gui.element(&tree, ids::PLAY_LOG).expect("the log pane");
    let bound = |index: usize| log["bounds"][index].as_f64().expect("a bound");
    let x = bound(0) + bound(2) / 2.0;
    let y = bound(1) + bound(3) / 2.0;
    let away = format!(r#"{{"cmd":"hover-at","x":{x:.1},"y":{y:.1}}}"#);
    let state = r#"{"cmd":"state"}"#;
    let on_row = r#"{"cmd":"hover","id":"play-action-0"}"#;
    let steps = format!("[{away},{state},{on_row},{state},{away},{state}]");
    let batch = ctl(gui.port, &["batch", &steps]);
    let hovered = |step: usize| &batch["steps"][step]["hovered_action"];
    assert_eq!(*hovered(1), Value::Null, "the pointer is outside the rows");
    assert!(
        hovered(3).is_string(),
        "hovering an action row reports the action: {batch}"
    );
    assert_eq!(*hovered(5), Value::Null, "hovering away clears it");
    // 無い要素への hover は click と同じく失敗する。
    let output = run_ctl(gui.port, &["hover", "no-such-element"]);
    let answer: Value = serde_json::from_str(String::from_utf8_lossy(&output.stdout).trim())
        .expect("an answer with JSON");
    assert_eq!(answer["ok"].as_bool(), Some(false));
    assert_ne!(output.status.code(), Some(0));

    gui.quit();
}

#[test]
fn the_log_puts_the_current_step_at_its_top_when_opened_and_after_a_resize() {
    let input = Input::new("resize-log", 5, 70);
    let step = (input.session.len() - 1) * 2 / 3;
    let gui = Gui::spawn(
        common::root(),
        &[
            "--data".to_string(),
            input.cards_json().display().to_string(),
            "--cache".to_string(),
            input.cache().display().to_string(),
            "--open".to_string(),
            input.record().display().to_string(),
            "--step".to_string(),
            step.to_string(),
        ],
    );

    let state = gui.state();
    assert_eq!(state["current"].as_u64(), Some(step as u64));
    wait_for_log_row_at_top(&gui, step);

    ctl(gui.port, &["resize", "900", "620"]);
    let state = gui.state();
    let viewport = state["viewport"].as_array().expect("a viewport");
    assert_eq!(viewport[0].as_f64(), Some(900.0));
    assert_eq!(viewport[1].as_f64(), Some(620.0));
    wait_for_log_row_at_top(&gui, step);

    gui.quit();
}

#[test]
fn art_draws_pictures_where_loaded_and_emblems_where_missing() {
    let input = Input::new("art-pixels", 1, 80);
    let (step, [(picture_id, picture_key), (name_id, _)]) = input.step_with_two_middle_cards();
    let images = input.images();
    write_stripes(&images.join(format!("{picture_key}.png")));
    let gui = Gui::spawn(
        common::root(),
        &[
            "--data".to_string(),
            input.cards_json().display().to_string(),
            "--cache".to_string(),
            input.cache().display().to_string(),
            "--images".to_string(),
            images.display().to_string(),
            "--open".to_string(),
            input.record().display().to_string(),
            "--step".to_string(),
            step.to_string(),
        ],
    );

    let shot_path = input.dir.join("art.png");
    let shot = ctl(gui.port, &["shot", &shot_path.display().to_string()]);
    assert_eq!(shot["images_pending"].as_u64(), Some(0));
    let state = gui.state();
    let scale = state["scale"].as_f64().expect("a scale factor");
    let screen = state["art"].as_array().expect("the cards of the screen");
    let drawn = |id: &str| {
        screen
            .iter()
            .find(|card| card["id"].as_str() == Some(id))
            .and_then(|card| card["drawn"].as_str())
    };
    assert_eq!(
        drawn(&picture_id),
        Some("picture"),
        "the card with a picture is drawn as a picture"
    );
    assert_eq!(
        drawn(&name_id),
        Some("emblem"),
        "the card without a picture falls back to the emblem"
    );

    let image = image::open(&shot_path)
        .expect("the shot is a PNG")
        .into_rgba8();
    let tree = gui.tree();
    let bounds_of = |id: &str| {
        let element = gui.element(&tree, id).expect("the card's element");
        pixel_bounds(&element, scale)
    };
    let found = picture_colors_in(&image, bounds_of(&picture_id));
    assert!(
        found.len() >= 2,
        "{picture_id} draws {found:?} but not a multi-coloured picture"
    );
    let found = picture_colors_in(&image, bounds_of(&name_id));
    assert!(
        found.is_empty(),
        "{name_id} draws the emblem but shows the picture's colours {found:?}"
    );
    assert!(
        has_marks_in(&image, bounds_of(&name_id)),
        "{name_id} should draw the emblem, not a blank colour"
    );

    gui.quit();
}

/// `gui-ctl` の引数の解析。ウィンドウは開かない。
mod cli {
    use std::io::{BufRead as _, BufReader};
    use std::net::TcpListener;
    use std::process::Command;

    use super::gui_ctl;

    /// 環境変数 `CARDSIM_GUI_PORT` を取り除いて `gui-ctl` を実行する。
    fn run(args: &[&str]) -> std::process::Output {
        run_with_port_env(args, None)
    }

    fn run_with_port_env(args: &[&str], port_env: Option<u16>) -> std::process::Output {
        let mut command = Command::new(gui_ctl());
        command.args(args).env_remove("CARDSIM_GUI_PORT");
        if let Some(port) = port_env {
            command.env("CARDSIM_GUI_PORT", port.to_string());
        }
        command.output().expect("gui-ctl runs")
    }

    /// 誰も待ち受けていないポートの番号を、手放さずに持つソケット。
    ///
    /// `bind` だけして `listen` しないので、接続はOSが断る。
    /// `listen` したソケットは `accept` しなくても接続を受け付けてしまい、`gui-ctl` の `cannot connect` にならない。
    /// 番号を持ったままなので、別のプロセスが同じ番号で待ち受けることはない。
    #[cfg(windows)]
    mod held_port {
        #![expect(
            unsafe_code,
            reason = "the Windows socket API is called through unsafe extern"
        )]

        const AF_INET: i32 = 2;
        const SOCK_STREAM: i32 = 1;
        const IPPROTO_TCP: i32 = 6;
        const SOL_SOCKET: i32 = 0xffff;
        /// `~SO_REUSEADDR`。ほかのソケットが `SO_REUSEADDR` で同じ番号を取るのも断る。
        const SO_EXCLUSIVEADDRUSE: i32 = -5;
        const INVALID_SOCKET: usize = usize::MAX;

        /// `sockaddr_in`。ポートとアドレスはネットワークバイトオーダー。
        #[repr(C)]
        struct SockAddrIn {
            family: u16,
            port: u16,
            address: [u8; 4],
            zero: [u8; 8],
        }

        /// `WSAStartup` が書き込む `WSADATA`（408バイト）を受けるバッファ。中身は読まない。
        #[repr(C, align(8))]
        struct WsaData {
            _data: [u8; 512],
        }

        #[link(name = "ws2_32")]
        unsafe extern "system" {
            #[link_name = "WSAStartup"]
            fn wsa_startup(version: u16, data: *mut WsaData) -> i32;
            fn socket(af: i32, kind: i32, protocol: i32) -> usize;
            fn setsockopt(
                socket: usize,
                level: i32,
                name: i32,
                value: *const u8,
                length: i32,
            ) -> i32;
            fn bind(socket: usize, address: *const SockAddrIn, length: i32) -> i32;
            fn getsockname(socket: usize, address: *mut SockAddrIn, length: *mut i32) -> i32;
            fn closesocket(socket: usize) -> i32;
            #[link_name = "WSAGetLastError"]
            fn wsa_last_error() -> i32;
        }

        /// このスレッドで直前に呼んだソケットの関数のエラーコード。
        fn last_error() -> i32 {
            // SAFETY: このスレッドで直前に呼んだソケットの関数のエラーコードを読むだけ。
            unsafe { wsa_last_error() }
        }

        pub(super) struct UnusedPort {
            socket: usize,
            port: u16,
        }

        impl UnusedPort {
            /// 空いている番号を1つ `bind` し、`listen` しないまま持つ。
            pub(super) fn hold() -> Self {
                let mut data = WsaData { _data: [0; 512] };
                // SAFETY: `data` は `WSADATA` を受けるのに足りる大きさのスタック上のバッファ。
                let started = unsafe { wsa_startup(0x0202, &raw mut data) };
                assert_eq!(started, 0, "WSAStartup failed: {started}");

                // SAFETY: 引数は定数だけで、TCPソケットを作る。
                let socket = unsafe { socket(AF_INET, SOCK_STREAM, IPPROTO_TCP) };
                assert_ne!(socket, INVALID_SOCKET, "socket failed: {}", last_error());

                let exclusive: i32 = 1;
                let value = std::mem::size_of_val(&exclusive);
                // SAFETY: `exclusive` は読める4バイトの `i32` で、その大きさを渡す。
                let ok = unsafe {
                    setsockopt(
                        socket,
                        SOL_SOCKET,
                        SO_EXCLUSIVEADDRUSE,
                        std::ptr::from_ref(&exclusive).cast(),
                        i32::try_from(value).expect("the option value fits an i32"),
                    )
                };
                assert_eq!(
                    ok,
                    0,
                    "setsockopt(SO_EXCLUSIVEADDRUSE) failed: {}",
                    last_error()
                );

                let mut address = SockAddrIn {
                    family: u16::try_from(AF_INET).expect("AF_INET fits a u16"),
                    port: 0,
                    address: [127, 0, 0, 1],
                    zero: [0; 8],
                };
                let length = i32::try_from(std::mem::size_of::<SockAddrIn>())
                    .expect("sockaddr_in fits an i32");
                // SAFETY: `address` は `sockaddr_in` で、その大きさを渡す。
                // ポート0はOSに空いている番号を選ばせる。
                let ok = unsafe { bind(socket, &raw const address, length) };
                assert_eq!(ok, 0, "bind failed: {}", last_error());

                let mut length = length;
                // SAFETY: `address` は書き込み先で、`length` はその大きさ。
                // `getsockname` は番号を書き込み、`length` を書き込んだ大きさにする。
                let ok = unsafe { getsockname(socket, &raw mut address, &raw mut length) };
                assert_eq!(ok, 0, "getsockname failed: {}", last_error());

                Self {
                    socket,
                    port: u16::from_be(address.port),
                }
            }

            /// 持っている番号。
            pub(super) fn number(&self) -> u16 {
                self.port
            }
        }

        impl Drop for UnusedPort {
            fn drop(&mut self) {
                // SAFETY: `self.socket` は `hold` が作り、この値だけが持つソケット。
                unsafe {
                    closesocket(self.socket);
                }
            }
        }
    }

    /// 1行を受け取って何も答えずに閉じるサーバー。
    /// そのポートを聞き続けるので、別のテストのサーバーが先に番号を取ることはない。
    fn a_server_that_closes_without_an_answer() -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
        let port = listener.local_addr().expect("an address").port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let mut line = String::new();
                let _ = BufReader::new(&stream).read_line(&mut line);
            }
        });
        port
    }

    fn stderr(output: &std::process::Output) -> String {
        String::from_utf8_lossy(&output.stderr).into_owned()
    }

    /// 引数の解析の誤り：終了コード2で、標準エラーに `expected`（clap の誤りの文）が出る。
    /// 接続の失敗も終了コード2なので、`cannot connect` が出ていないことも確かめる。
    fn assert_usage_error(args: &[&str], expected: &str) {
        let output = run(args);
        let message = stderr(&output);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {message}");
        assert!(
            message.contains(expected),
            "{args:?} should say {expected:?}: {message}"
        );
        assert!(
            !message.contains("cannot connect"),
            "{args:?} must fail while parsing, not while connecting: {message}"
        );
    }

    #[test]
    fn help_exits_with_zero() {
        let output = run(&["--help"]);
        assert_eq!(output.status.code(), Some(0));
        assert!(String::from_utf8_lossy(&output.stdout).contains("spawn"));
    }

    #[test]
    fn an_unknown_command_exits_with_two() {
        assert_usage_error(
            &["no-such-command"],
            "unrecognized subcommand 'no-such-command'",
        );
    }

    #[test]
    fn values_that_start_with_a_hyphen_reach_the_connection() {
        // ハイフンで始まる値は解析を通って接続まで進み、1行を受け取って答えずに閉じるサーバーで `the app closed the connection without an answer` になる。
        let port = a_server_that_closes_without_an_answer().to_string();
        for args in [
            &["type", "-5"][..],
            &["click", "-example"],
            &["hover", "-example"],
            &["drag", "-from", "-to"],
            &["key", "-"],
            &["key", "-minus"],
            &["ime", "-input", "compose", "-text", "2"],
            &["ime", "-input", "commit", "-text"],
            &["ime", "-input", "unmark"],
            &["shot", "-out.png"],
            &["batch", "-1"],
            &["raw", "-1"],
            &["click-at", "-5", "-6"],
            &["resize", "-1", "-2"],
        ] {
            let mut full = vec!["--port", port.as_str(), "--timeout", "5"];
            full.extend_from_slice(args);
            let output = run(&full);
            let message = stderr(&output);
            assert_eq!(output.status.code(), Some(2), "{args:?}: {message}");
            // `batch` と `raw` の `-1` はJSONとして読めるので、解析の後の処理も接続まで進む。
            assert!(
                message.contains("the app closed the connection without an answer"),
                "{args:?}: {message}"
            );
        }
    }

    /// 持ったままの番号は、ほかの誰も待ち受けに使えない（手放してから使う形に戻すと落ちる）。
    #[test]
    #[cfg(windows)]
    fn a_held_port_cannot_be_taken_by_another_listener() {
        let port = held_port::UnusedPort::hold();
        let taken = TcpListener::bind(("127.0.0.1", port.number()));
        assert!(
            taken.is_err(),
            "127.0.0.1:{} was taken while held",
            port.number()
        );
    }

    #[test]
    #[cfg(windows)]
    fn a_port_nobody_listens_on_exits_with_two() {
        let port = held_port::UnusedPort::hold();
        let output = run(&[
            "--port",
            &port.number().to_string(),
            "--timeout",
            "5",
            "ping",
        ]);
        assert_eq!(output.status.code(), Some(2));
        let message = stderr(&output);
        assert!(message.contains("cannot connect"), "{message}");
        assert!(
            message.contains(&format!("127.0.0.1:{}", port.number())),
            "{message}"
        );
    }

    #[test]
    #[cfg(windows)]
    fn the_port_option_wins_over_the_environment_variable() {
        // 使うはずのポートだけを待ち受けさせる。誰も待ち受けないポートへの接続は、断られるまで約2秒かかる。
        let listening = a_server_that_closes_without_an_answer();
        let unused = held_port::UnusedPort::hold();
        let reached = |args: &[&str], port_env: u16| {
            let output = run_with_port_env(args, Some(port_env));
            let message = stderr(&output);
            assert!(
                message.contains("the app closed the connection without an answer"),
                "{args:?}: {message}"
            );
        };
        reached(&["--port", &listening.to_string(), "ping"], unused.number());
        // オプションが無ければ環境変数のポートを使う。
        reached(&["ping"], listening);
    }

    #[test]
    fn spawn_passes_help_on_to_the_app() {
        // `--help` は `gui-ctl` が読まず、`cardsim-gui` の引数として渡る。
        // `cardsim-gui` はヘルプを出して終わるので、`spawn` は誤りの応答（終了コード1）にその文を入れる。
        let output = run(&["--timeout", "60", "spawn", "--help"]);
        assert_eq!(output.status.code(), Some(1));
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("cardsim-gui exited"), "{stdout}");
        assert!(
            stdout.contains("--open"),
            "the help of cardsim-gui: {stdout}"
        );
    }
}

/// メニューだけを左上に描く画面。
struct MenuOnly(gpui_kit::Entity<gpui_kit::component::menu::PopupMenu>);

impl gpui_kit::Render for MenuOnly {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        use gpui_kit::{ParentElement as _, Styled as _};
        gpui_kit::div()
            .size_full()
            .bg(cardsim_gui_parts::palette::current(cx).background)
            .child(self.0.clone())
    }
}

/// 名前つきの項目は中身を自分で描くので、部品が項目の描き方を変えるとずれる。
/// 部品そのままの項目と同じメニューを撮り、すべての画素が同じことを確かめる。
#[test]
fn a_named_menu_item_looks_the_same_as_the_item_of_the_component() {
    use cardsim_app::Theme;
    use cardsim_gui_frame::Quit;
    use cardsim_gui_parts::{id, palette, widgets::named_menu_item};
    use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
    use gpui_kit::{
        AppContext as _, MouseMoveEvent, PlatformInput, WindowOptions, point, px, size,
    };

    const LONG: &str = "a label that is much too long for the width of this narrow menu";

    /// 部品そのままの項目と、名前つきの項目の作り方。
    const ITEMS: [fn(&'static str, bool) -> PopupMenuItem; 2] = [
        |label, disabled| PopupMenuItem::new(label).disabled(disabled),
        |label, disabled| named_menu_item(id(label), label, disabled, None),
    ];

    /// 押せる・押せない・チェックつき・ショートカットつき・省略される長い文の項目を並べる。
    fn menu(
        item: fn(&'static str, bool) -> PopupMenuItem,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::App,
    ) -> gpui_kit::Entity<PopupMenu> {
        PopupMenu::build(window, cx, |menu, _, _| {
            menu.min_w(px(240.))
                .max_w(px(240.))
                .item(item("記録 enabled", false))
                .item(item("記録 disabled", true))
                .item(item("checked", false).checked(true))
                .item(item("shortcut", false).action(Box::new(Quit)))
                .item(item(LONG, false))
        })
    }

    let shots = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let taken = shots.clone();
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            cardsim_gui_frame::init(cx);
            cx.bind_keys([gpui_kit::KeyBinding::new("ctrl-q", Quit, None)]);
            cx.spawn(async move |cx| {
                for theme in Theme::ALL {
                    cx.update(|cx| palette::set_theme(theme, cx));
                    let mut images = Vec::new();
                    for item in ITEMS {
                        let options = WindowOptions {
                            focus: false,
                            show: false,
                            ..Default::default()
                        };
                        let window = cx
                            .update(|cx| {
                                cx.open_window(options, move |window, cx| {
                                    let menu = menu(item, window, cx);
                                    cx.new(|_| MenuOnly(menu))
                                })
                            })
                            .await
                            .expect("a hidden window");
                        // 見えないウィンドウは、作るときに渡した大きさにならない。
                        let wanted = size(px(480.), px(320.));
                        cx.update_window(window.into(), |_, window, cx| {
                            cardsim_gui_frame::control::request_size(window, cx, wanted)
                        })
                        .expect("the window is open")
                        .expect("the size is asked for");
                        let started = Instant::now();
                        while cx
                            .update_window(window.into(), |_, window, cx| {
                                window.bounds_changed(cx);
                                window.viewport_size()
                            })
                            .expect("the window is open")
                            != wanted
                        {
                            assert!(started.elapsed() < Duration::from_secs(5), "no size");
                            cx.background_executor()
                                .timer(Duration::from_millis(5))
                                .await;
                        }
                        images.push(
                            cx.update_window(window.into(), |_, window, cx| {
                                // 本物のマウスの下に項目が来ても選ばれないよう、ポインターを外へ出す。
                                window.dispatch_event(
                                    PlatformInput::MouseMove(MouseMoveEvent {
                                        position: point(px(-1.), px(-1.)),
                                        ..Default::default()
                                    }),
                                    cx,
                                );
                                window.draw(cx).clear(cx);
                                window.render_to_image().expect("the drawn menu")
                            })
                            .expect("the window is open"),
                        );
                    }
                    taken.borrow_mut().push((theme, images));
                }
                cx.update(|cx| cx.quit());
            })
            .detach();
        });

    let shots = shots.borrow();
    assert_eq!(shots.len(), Theme::ALL.len());
    for (theme, images) in shots.iter() {
        let [plain, named] = images.as_slice() else {
            panic!("one image for each way to make an item");
        };
        let colors: BTreeSet<_> = plain.pixels().map(|pixel| pixel.0).collect();
        assert!(colors.len() > 10, "{theme:?}: the menu is drawn");
        assert_eq!(plain.dimensions(), named.dimensions());
        let differing: Vec<_> = plain
            .enumerate_pixels()
            .filter(|(x, y, pixel)| named.get_pixel(*x, *y) != *pixel)
            .map(|(x, y, _)| (x, y))
            .collect();
        assert!(
            differing.is_empty(),
            "{theme:?}: {} pixels differ, first at {:?}",
            differing.len(),
            differing[0]
        );
    }
}
