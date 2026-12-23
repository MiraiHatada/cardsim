//! 外部のプロセスがウィンドウを操作するためのポート（開発用、機能 `control`）。
//!
//! 操作は枠（[`Shell`]）が受け、画面ごとの状態は [`Controlled`] で前の画面に聞く。
//! `gui-ctl <command>` はJSONを1行 `127.0.0.1:<port>` へ送り、1行の応答を表示する。
//!
//! - コマンドは gpui のメインスレッドで実行する。`cx.spawn` で起動した非同期タスクが2 ms ごとにチャネルを調べ、`update_window` の中で実行する。
//!   入力の後は応答の前に1フレーム描画する（`TestWindowExt::render_frame`、テストと同じ経路）。
//! - クリックは実際のヒットテストを通る（観測した要素の中心で `pointer_move` → `pointer_down` → `pointer_up`）。
//!   キーはキーバインドを通る（`window.press`）。
//! - `click`・`hover`・`drag`・`ime` は `tree` が出力する呼び名で要素を指定する。
//!   呼び名には、観測した要素を区別できる最短のパスの接尾部を使う。区切りは `/`。
//!   末尾のIDだけで要素を区別できれば、そのIDが呼び名になる。
//! - 新しい種類のポインターの操作を足すときは `settle_before_pointer` を通す。描き終わる前の操作が意図した所に当たらず、結果が不安定になるため。
//! - 画素は `Window::render_to_image` から取る。Windows では DirectX の読み戻しを使う。
//!   画面キャプチャではないので、覆われたウィンドウや見えないウィンドウも撮れる。Linux のこの gpui には同じ経路が無い。
//! - 撮影は、画面が持つカード画像の読み込みの完了を待つ（上限 [`IMAGE_WAIT`]）。
//!   絵は描画の前に読み始めるので、見えないウィンドウでも待つだけで絵が出る。
//! - 順番を待つ間に呼び出し側が諦めたコマンドは、切断に気づいた後なら実行しない。気づくまで約20 ms。実行を始めたコマンドは取り消さない。
//!   呼び出し側からは区別できない。
//! - `quit` は、接続のスレッドが応答をソケットへ書き終えてから終える（上限 [`QUIT_WAIT`]）。
//!   応答を書く前にプロセスが終わると、呼び出し側には切断だけが見える。
//! - 見えないウィンドウは、コマンドが来ないまま [`IDLE_SECS`] 秒たつと終了する。閉じ忘れても目に見えないため。
//!   秒数は `CARDSIM_GUI_IDLE_SECS` で変える。
//! - IME：画面が [`Controlled::input`] で指定する入力に `TestInput` を使う。テストと同じで、OSのIMEではない。
//! - localhost だけで待ち受け、認証は無い。同じ利用者のプロセスならどれでもウィンドウを操作できる。`control` 機能を有効にしなければポートを開かない。
//!   リリースビルドでも `--features control` を明示すれば開く（既定では切ってある）。
//!
//! コマンド（`{"cmd": …}`）：
//! `ping`、`state`、`tree`（短い形は `format: "text"`）、`click {id}`、`click-at {x, y}`、`hover {id}`、`hover-at {x, y}`、
//! `drag {from, to, steps, interval_ms}`、`drag-at {x1, y1, x2, y2}`、`key {key}`、`type {text}`、
//! `ime {id, op, text, cursor}`、`shot {path}`、`resize {width, height}`、
//! `window {op: minimize|activate|mouse-exit|pretend-active|pretend-inactive}`、`batch {steps}`、`quit`。
//! `pretend-active`・`pretend-inactive` は、ウィンドウが前にあるかどうかの通知をアプリに送る（Windows）。
//! OSの前面やウィンドウの表示を変えずに使う。`is_window_active()` が要求した状態になってから応答する。
//! `batch` の step に `quit` と入れ子の `batch` は入れられない。
//! どの応答も `{"ok", "ms", "frames", "result" | "error"}`。

// このモジュールは開発用の `gui-ctl` のポートそのもの。
// 接続の失敗の記録はこの道具の出力なので、入口と同じく標準エラーへ書く。
// GUI本体はこのモジュールを機能 `control` でだけ読む。
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the development-only control port logs its own connection errors"
)]

#[cfg(windows)]
mod activation;
#[cfg(windows)]
mod resize;

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use gpui_kit::base::test_support;
use gpui_kit::component::h_flex;
use gpui_kit::component::input::AnyInputState;
use gpui_kit::prelude::*;
use gpui_kit::test::{TestEventExt as _, TestInput, TestWindowExt as _};
use gpui_kit::{
    AnyWindowHandle, App, AsyncApp, ElementId, ElementInputHandler, Entity, EventEmitter,
    FocusHandle, Focusable, InputEvent as _, MouseButton, MouseExitEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, PromptButton, PromptLevel, PromptResponse, Role, Size,
    TestSupportExt as _, Window, div, point, px, size,
};
use serde::Deserialize;
use serde_json::{Value, json};

use cardsim_gui_parts::id as element_id;
use cardsim_gui_parts::palette;
use cardsim_gui_parts::widgets::labelled;

use crate::{Shell, ids};

/// 撮影がカード画像の読み込みを待つ上限。
const IMAGE_WAIT: Duration = Duration::from_secs(10);
/// ウィンドウの大きさが頼んだ大きさに揃うまでの待ちの上限。
const VIEWPORT_WAIT: Duration = Duration::from_secs(10);
/// ウィンドウの大きさが届いていないときに、頼んだ大きさを頼み直す間隔。
const VIEWPORT_RETRY: Duration = Duration::from_millis(500);
/// 正の有限の大きさが頼んだ大きさに揃わないとき、OSが丸めたとみなすまで待つ時間。
const VIEWPORT_CLAMP_WAIT: Duration = Duration::from_secs(1);
/// `window pretend-active` などが `is_window_active()` の変化を待つ時間の上限。
const ACTIVATION_WAIT: Duration = Duration::from_secs(2);
/// `quit` が接続のスレッドの書き込みを待つ上限。接続が詰まってもプロセスを残さない。
const QUIT_WAIT: Duration = Duration::from_secs(5);
/// 見えないウィンドウが、コマンドを待って残る秒数。
const IDLE_SECS: u64 = 30 * 60;

/// 外部操作用APIから参照する画面の状態と入力欄。
pub trait Controlled {
    /// 画面の状態をJSONのオブジェクトで返す。要素の木構造だけでは取得できない表示文字列も含む。
    fn state(&self, cx: &App) -> Value;
    /// ドラッグ中の絵を毎フレーム描き直させるか。`drag` の `interval_ms` が0の間だけ立てる。
    fn set_drag_frames(&mut self, _on: bool, _cx: &mut Context<Self>)
    where
        Self: Sized,
    {
    }
    /// ElementId `id` のテキスト入力。`ime` が使う。入力の無い画面は `None` を返す。
    /// 1行の入力欄と、何行も書ける入力欄のどちらも返せる。
    fn input(&self, _id: &str, _cx: &App) -> Option<AnyInputState> {
        None
    }
}

/// コマンド。
#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "kebab-case")]
enum Command {
    Ping,
    State,
    Tree {
        #[serde(default)]
        format: Option<String>,
    },
    Click {
        id: String,
    },
    ClickAt {
        x: f32,
        y: f32,
    },
    /// 観測した要素の中心へマウスを動かす。ボタンは押さない。
    Hover {
        id: String,
    },
    /// 指定の位置へマウスを動かす。ホバーを解除するのにも使う。
    HoverAt {
        x: f32,
        y: f32,
    },
    /// `from` の要素の中心で押し、`to` の中心まで `steps` 回に分けて動かして離す。
    /// 移動のたびに `interval_ms` 待つ。
    /// 待機中もウィンドウは通常のフレーム間隔で描画する。
    Drag {
        from: String,
        to: String,
        #[serde(default)]
        steps: Option<usize>,
        #[serde(default)]
        interval_ms: Option<u64>,
    },
    /// `(x1, y1)` で押し、`(x2, y2)` まで何回かに分けて動かして離す。
    /// 要素の木構造に出ない所（表の列の境目やスクロールバー）を引くのに使う。
    DragAt {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
    },
    Type {
        text: String,
    },
    Key {
        key: String,
    },
    Ime {
        id: String,
        op: String,
        #[serde(default)]
        text: String,
        /// 変換中の文字の中のカーソル位置。UTF-16単位（既定は末尾）。
        #[serde(default)]
        cursor: Option<usize>,
    },
    Shot {
        path: String,
    },
    Resize {
        width: f32,
        height: f32,
    },
    Window {
        op: String,
    },
    Batch {
        steps: Vec<Value>,
    },
    Quit,
}

impl Command {
    /// ログに出す短い名前。中身は出さない。
    fn kind(&self) -> &'static str {
        match self {
            Command::Ping => "ping",
            Command::State => "state",
            Command::Tree { .. } => "tree",
            Command::Click { .. } => "click",
            Command::ClickAt { .. } => "click-at",
            Command::Hover { .. } => "hover",
            Command::HoverAt { .. } => "hover-at",
            Command::Drag { .. } => "drag",
            Command::DragAt { .. } => "drag-at",
            Command::Type { .. } => "type",
            Command::Key { .. } => "key",
            Command::Ime { .. } => "ime",
            Command::Shot { .. } => "shot",
            Command::Resize { .. } => "resize",
            Command::Window { .. } => "window",
            Command::Batch { .. } => "batch",
            Command::Quit => "quit",
        }
    }

    /// ウィンドウの大きさが定まってから実行するコマンドか。
    /// ウィンドウの中身を読む・描く・指すコマンドは、OSが大きさを知らせる前のレイアウトでは意味を持たない。
    fn needs_viewport(&self) -> bool {
        matches!(
            self,
            Command::State
                | Command::Tree { .. }
                | Command::Click { .. }
                | Command::ClickAt { .. }
                | Command::Hover { .. }
                | Command::HoverAt { .. }
                | Command::Drag { .. }
                | Command::DragAt { .. }
                | Command::Type { .. }
                | Command::Key { .. }
                | Command::Ime { .. }
                | Command::Shot { .. }
        )
    }
}

struct Job {
    command: Command,
    reply: Sender<String>,
    /// 接続のスレッドが応答の書き込みを終えた。失敗した場合も立てる。
    written: Arc<AtomicBool>,
    /// 応答を待つ相手がいなくなった。順番が来ても実行しない。
    abandoned: Arc<AtomicBool>,
}

/// `127.0.0.1:port` で待ち受け、実際のポート番号を返す。`0` は空きポートを割り当てる。
///
/// 見えないウィンドウは表示するまで大きさが定まらないので、ここで `WINDOW_SIZE` にする。
pub fn serve(
    port: u16,
    window: AnyWindowHandle,
    view: Entity<Shell>,
    cx: &mut App,
) -> Result<u16, String> {
    let listener = TcpListener::bind(("127.0.0.1", port))
        .map_err(|error| format!("bind 127.0.0.1:{port}: {error}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|error| format!("nonblocking: {error}"))?;
    let port = listener
        .local_addr()
        .map_err(|error| format!("local_addr: {error}"))?
        .port();
    let (width, height) = crate::WINDOW_SIZE;
    let mut requested = RequestedSize {
        size: size(px(width), px(height)),
        from_resize: false,
    };
    window
        .update(cx, |_, window, cx| request_size(window, cx, requested.size))
        .map_err(|error| format!("resize: {error}"))??;
    let (sender, receiver) = mpsc::channel::<Job>();
    std::thread::Builder::new()
        .name("gui-control".to_string())
        .spawn(move || accept_loop(listener, sender))
        .map_err(|error| format!("thread: {error}"))?;
    cx.spawn(async move |cx: &mut AsyncApp| {
        pump(cx, port, window, view, &mut requested, receiver).await;
    })
    .detach();
    Ok(port)
}

fn accept_loop(
    #[expect(
        clippy::needless_pass_by_value,
        reason = "the listener is moved into the accept thread"
    )]
    listener: TcpListener,
    #[expect(
        clippy::needless_pass_by_value,
        reason = "the sender is moved into the accept thread"
    )]
    sender: Sender<Job>,
) {
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                // Windows では受け付けたソケットが待ち受けの非ブロッキング設定を受け継ぐ。
                // そのままだと読み取りがすぐ WouldBlock を返し、接続が切れる。
                let _ = stream.set_nonblocking(false);
                let sender = sender.clone();
                std::thread::spawn(move || handle_connection(stream, sender));
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

/// 接続からJSONを1行受信し、メインスレッドへコマンドを渡して応答を1行返す。
/// 応答の書き込みと flush を試みた後に `Job::written` を立てる。
fn handle_connection(
    stream: TcpStream,
    #[expect(
        clippy::needless_pass_by_value,
        reason = "the sender is moved into the connection thread"
    )]
    sender: Sender<Job>,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));
    let mut reader = match stream.try_clone() {
        Ok(clone) => BufReader::new(clone),
        Err(error) => {
            eprintln!("[gui] control: clone failed: {error}");
            return;
        }
    };
    let mut line = String::new();
    match reader.read_line(&mut line) {
        Ok(0) => {
            eprintln!("[gui] control: connection closed before a command");
            return;
        }
        Ok(_) => {}
        Err(error) => {
            eprintln!("[gui] control: read failed: {error}");
            return;
        }
    }
    let mut stream = stream;
    let command = match serde_json::from_str::<Command>(line.trim()) {
        Ok(command) => command,
        Err(error) => {
            let reply = json!({ "ok": false, "error": format!("bad command: {error}") });
            let _ = writeln!(stream, "{reply}");
            return;
        }
    };
    let (reply_sender, reply_receiver) = mpsc::channel::<String>();
    let abandoned = Arc::new(AtomicBool::new(false));
    let written = Arc::new(AtomicBool::new(false));
    let quit = matches!(command, Command::Quit);
    if sender
        .send(Job {
            command,
            reply: reply_sender,
            written: written.clone(),
            abandoned: abandoned.clone(),
        })
        .is_err()
    {
        eprintln!("[gui] control: the app loop is gone");
        return;
    }
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1)));
    let started = Instant::now();
    let reply = loop {
        match reply_receiver.recv_timeout(Duration::from_millis(20)) {
            Ok(reply) => break reply,
            Err(RecvTimeoutError::Disconnected) => {
                eprintln!("[gui] control: the app loop is gone");
                return;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if client_closed(&stream) {
            abandoned.store(true, Ordering::Relaxed);
            eprintln!("[gui] control: the client left before the answer");
            return;
        }
        if started.elapsed() >= Duration::from_secs(60) {
            abandoned.store(true, Ordering::Relaxed);
            eprintln!("[gui] control: no answer from the app loop");
            break json!({ "ok": false, "error": "the app did not answer within 60 s" })
                .to_string();
        }
    };
    if quit {
        // 応答を書く前にプロセスが終わる順をテストで確実に再現するための待ち。
        let delay = quit_write_delay();
        if !delay.is_zero() {
            std::thread::sleep(delay);
        }
    }
    if let Err(error) = writeln!(stream, "{reply}").and_then(|()| stream.flush()) {
        eprintln!("[gui] control: write failed: {error}");
    }
    written.store(true, Ordering::Release);
}

/// `quit` の応答を書き始める前の待ち（`CARDSIM_GUI_CONTROL_QUIT_DELAY_MS`、ミリ秒）。
/// テストだけが使う。
/// 既定は0。
fn quit_write_delay() -> Duration {
    std::env::var("CARDSIM_GUI_CONTROL_QUIT_DELAY_MS")
        .ok()
        .and_then(|value| value.parse().ok())
        .map(Duration::from_millis)
        .unwrap_or(Duration::ZERO)
}

/// 相手が接続を閉じた。相手はコマンドの後に何も送らないので、読めるなら閉じている。
fn client_closed(stream: &TcpStream) -> bool {
    let mut byte = [0];
    match stream.peek(&mut byte) {
        Ok(_) => true,
        Err(error) => !matches!(
            error.kind(),
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
        ),
    }
}

async fn pump(
    cx: &mut AsyncApp,
    port: u16,
    window: AnyWindowHandle,
    view: Entity<Shell>,
    requested: &mut RequestedSize,
    receiver: Receiver<Job>,
) {
    let idle_limit = Duration::from_secs(
        std::env::var("CARDSIM_GUI_IDLE_SECS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(IDLE_SECS),
    );
    let mut last_command = Instant::now();
    loop {
        let mut jobs = Vec::new();
        while let Ok(job) = receiver.try_recv() {
            jobs.push(job);
        }
        if jobs.is_empty() {
            if last_command.elapsed() >= idle_limit
                && cx
                    .update_window(window, |_, window, _| !window.is_visible())
                    .unwrap_or(false)
            {
                eprintln!("[gui] control: no command for {idle_limit:?}, quitting");
                cx.update(|cx| cx.quit());
                return;
            }
            cx.background_executor()
                .timer(Duration::from_millis(2))
                .await;
            continue;
        }
        for job in jobs {
            last_command = Instant::now();
            if job.abandoned.load(Ordering::Relaxed) {
                eprintln!("[gui] control: skipped {}", job.command.kind());
                continue;
            }
            let started = Instant::now();
            let quit = matches!(job.command, Command::Quit);
            eprintln!("[gui] control: {}", job.command.kind());
            let result = match job.command {
                Command::Batch { steps } => batch(cx, port, window, &view, requested, steps).await,
                command => execute(cx, port, window, &view, requested, command).await,
            };
            last_command = Instant::now();
            let frames = cx.read_entity(&view, |view, _| view.frames());
            let ms = started.elapsed().as_secs_f64() * 1000.0;
            let reply = match result {
                Ok(result) => json!({ "ok": true, "ms": ms, "frames": frames, "result": result }),
                Err(error) => json!({ "ok": false, "ms": ms, "frames": frames, "error": error }),
            };
            let delivered = job.reply.send(reply.to_string()).is_ok();
            if quit {
                // 応答がソケットへ出るまで待ってから終える。
                // 待たずに終えると、接続のスレッドが書く前にプロセスが消え、呼び出し側には切断だけが見える。
                // 相手が先に切れていれば待たない（応答を渡せなかったので、書く相手もいない）。
                if delivered {
                    let deadline = Instant::now() + QUIT_WAIT;
                    while !job.written.load(Ordering::Acquire) && Instant::now() < deadline {
                        cx.background_executor()
                            .timer(Duration::from_millis(1))
                            .await;
                    }
                }
                cx.update(|cx| cx.quit());
                return;
            }
        }
    }
}

/// `steps` を順に実行する。
/// バッチはアプリを終わらせながら応答を返すことはできないので、`quit` は単独で送らせ、入れ子の `batch` と同じく断る（断らないと、アプリが終わらないのに成功に見える）。
/// `quit` を含むバッチが何も変えないよう、実行の前にすべての step を読む。
async fn batch(
    cx: &mut AsyncApp,
    port: u16,
    window: AnyWindowHandle,
    view: &Entity<Shell>,
    requested: &mut RequestedSize,
    steps: Vec<Value>,
) -> Result<Value, String> {
    let commands = steps
        .into_iter()
        .map(|step| serde_json::from_value(step).map_err(|error| format!("bad step: {error}")))
        .collect::<Result<Vec<Command>, String>>()?;
    // `quit` も入れ子の `batch` も、どの step も実行する前に断る。
    if commands
        .iter()
        .any(|command| matches!(command, Command::Quit))
    {
        return Err("a batch cannot contain a quit; send quit as its own command".to_string());
    }
    if commands
        .iter()
        .any(|command| matches!(command, Command::Batch { .. }))
    {
        return Err("a batch cannot contain a batch".to_string());
    }
    let mut results = Vec::new();
    for command in commands {
        results.push(execute(cx, port, window, view, requested, command).await?);
    }
    Ok(json!({ "steps": results }))
}

/// ウィンドウの大きさが定まっているか。OSが大きさを知らせる前は `Pixels::MAX` 相当の値になる。
fn viewport_ready(viewport: Size<Pixels>) -> bool {
    let (width, height) = (viewport.width.as_f32(), viewport.height.as_f32());
    width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0
}

/// 頼んでいる大きさと、その出どころ。
#[derive(Clone, Copy, Debug)]
struct RequestedSize {
    size: Size<Pixels>,
    /// `resize` のコマンドで頼まれたか。起動のときの `WINDOW_SIZE` は `false`。
    from_resize: bool,
}

/// 揃わない大きさを誤りにするか。
/// 起動のときの `WINDOW_SIZE` は、画面が小さければOSが丸めるので黙って受け入れる。
/// `resize` で頼まれた大きさは誤りにする。
fn rejects_mismatch(requested: &RequestedSize) -> bool {
    requested.from_resize
}

/// ウィンドウに `requested` の大きさを頼む。
/// 同じ大きさの `SetWindowPos` は `WM_SIZE` を送らないことがあるので、一度違う大きさにしてから戻す。
/// Windows では、隠したウィンドウが前面を取らないよう `SWP_NOACTIVATE` の `SetWindowPos` を使い、ウィンドウハンドルが取れなければ誤りを返す（`control::resize`）。
pub fn request_size(window: &mut Window, cx: &App, requested: Size<Pixels>) -> Result<(), String> {
    #[cfg(windows)]
    {
        resize::request(window, cx, requested)
    }
    #[cfg(not(windows))]
    {
        let _ = cx;
        window.resize(size(requested.width + px(64.), requested.height + px(64.)));
        window.resize(requested);
        Ok(())
    }
}

/// ウィンドウの大きさが `requested` に揃っているか。1pxの丸めを許す。
fn viewport_matches(viewport: Size<Pixels>, requested: Size<Pixels>) -> bool {
    viewport_ready(viewport)
        && (viewport.width.as_f32() - requested.width.as_f32()).abs() <= 1.0
        && (viewport.height.as_f32() - requested.height.as_f32()).abs() <= 1.0
}

/// ウィンドウの大きさが `requested` に揃うまで、更新をまたいで待つ。
/// OSの通知は1回の更新の中では処理されないので、待つ間にイベントループを回す。
/// 大きさが届いていないときはフレームを描き、プラットフォームが持っている大きさで viewport を作り直し、大きさを定期的に頼み直す。
/// 正の有限の大きさが頼んだ大きさに揃わないときは、最初の1回と大きさが変わったときにだけ頼み直し、1秒変わらなければOSが丸めたとみなす。
/// 丸めた大きさは、起動のときに頼んだものなら黙って受け入れ、`resize` で頼まれたものなら誤りにする。
/// どちらも `requested` を実際の大きさに置き換え、以後のコマンドが待たないようにする。
async fn wait_for_viewport(
    cx: &mut AsyncApp,
    window: AnyWindowHandle,
    requested: &mut RequestedSize,
) -> Result<(), String> {
    let started = Instant::now();
    let mut last_request = started;
    // 頼んだ大きさに揃わない正の有限の大きさと、それを見始めた時刻。
    let mut clamped: Option<(Instant, Size<Pixels>)> = None;
    loop {
        let viewport = cx
            .update_window(window, |_, window, cx| {
                if viewport_ready(window.viewport_size()) {
                    return window.viewport_size();
                }
                // 描いてスクロールの確定を進め、プラットフォームの大きさを読み直す。
                settle(window, cx);
                window.bounds_changed(cx);
                window.viewport_size()
            })
            .map_err(|error| error.to_string())?;
        if viewport_matches(viewport, requested.size) {
            return Ok(());
        }
        if viewport_ready(viewport) {
            // OSは画面より大きい大きさを丸める。頼み直して1秒変わらなければ丸めたとみなす。
            match clamped {
                Some((since, observed))
                    if observed == viewport && since.elapsed() >= VIEWPORT_CLAMP_WAIT =>
                {
                    return accept_or_reject_mismatch(viewport, requested);
                }
                Some((_, observed)) if observed != viewport => {
                    // 大きさが変わった。頼み直し、新しい大きさから1秒を数え直す。
                    cx.update_window(window, |_, window, cx| {
                        request_size(window, cx, requested.size)
                    })
                    .map_err(|error| error.to_string())??;
                    last_request = Instant::now();
                    clamped = Some((Instant::now(), viewport));
                }
                Some(_) => {}
                None => {
                    cx.update_window(window, |_, window, cx| {
                        request_size(window, cx, requested.size)
                    })
                    .map_err(|error| error.to_string())??;
                    last_request = Instant::now();
                    clamped = Some((Instant::now(), viewport));
                }
            }
        } else if last_request.elapsed() >= VIEWPORT_RETRY {
            // 見えないウィンドウでは、頼んだ大きさが届かないことがある。
            // 違う大きさを挟んでもう一度頼む。
            cx.update_window(window, |_, window, cx| {
                request_size(window, cx, requested.size)
            })
            .map_err(|error| error.to_string())??;
            last_request = Instant::now();
        }
        if started.elapsed() >= VIEWPORT_WAIT {
            if !viewport_ready(viewport) {
                return Err(format!(
                    "the window has no size after {VIEWPORT_WAIT:?}: viewport {viewport:?}"
                ));
            }
            return accept_or_reject_mismatch(viewport, requested);
        }
        cx.background_executor()
            .timer(Duration::from_millis(10))
            .await;
    }
}

/// 頼んだ大きさに揃わない実際の大きさを受け入れるか、誤りにするか。
/// `requested` は実際の大きさに置き換える。
fn accept_or_reject_mismatch(
    viewport: Size<Pixels>,
    requested: &mut RequestedSize,
) -> Result<(), String> {
    let wanted = requested.size;
    requested.size = viewport;
    if rejects_mismatch(requested) {
        Err(format!(
            "the window is {viewport:?}, not the requested {wanted:?}; using the window's size"
        ))
    } else {
        Ok(())
    }
}

/// `batch` 以外のコマンドを実行する。待つコマンドはメインスレッドを止めない。
async fn execute(
    cx: &mut AsyncApp,
    port: u16,
    window: AnyWindowHandle,
    view: &Entity<Shell>,
    requested: &mut RequestedSize,
    command: Command,
) -> Result<Value, String> {
    if command.needs_viewport() {
        wait_for_viewport(cx, window, requested).await?;
    }
    match command {
        Command::Drag {
            from,
            to,
            steps,
            interval_ms,
        } => {
            // 移動のたびに次のフレームを待つ測定では、ドラッグの絵に毎フレーム描き直させる。
            let every_frame = interval_ms == Some(0);
            if every_frame {
                view.update(cx, |view, cx| view.set_drag_frames(true, cx));
            }
            let result = drag(
                cx,
                window,
                &from,
                &to,
                steps.unwrap_or(12).max(1),
                Duration::from_millis(interval_ms.unwrap_or(16)),
            )
            .await;
            if every_frame {
                view.update(cx, |view, cx| view.set_drag_frames(false, cx));
            }
            result
        }
        Command::Shot { path } => shot(cx, window, view, &path).await,
        Command::Window { op } if op == "pretend-active" => pretend_active(cx, window, true).await,
        Command::Window { op } if op == "pretend-inactive" => {
            pretend_active(cx, window, false).await
        }
        Command::DragAt { x1, y1, x2, y2 } => {
            drag_at(cx, window, point(px(x1), px(y1)), point(px(x2), px(y2))).await
        }
        command => run(cx, port, window, view, requested, command),
    }
}

/// アプリにウィンドウをアクティブまたは非アクティブと見なさせる。
/// 状態が変わるときは描画してから応答する。非アクティブになった入力欄へ `Blur` が届くのは次の描画時。
/// 見えないウィンドウだけに使う。表示中か、本当に前にあるウィンドウには何もせずエラーを返す（無効にすると、ユーザーのフォーカスを失わせる）。
/// OSから見たウィンドウの状態が変わっていれば、通知に失敗したときもエラーで知らせる。
#[cfg(windows)]
async fn pretend_active(
    cx: &mut AsyncApp,
    window: AnyWindowHandle,
    active: bool,
) -> Result<Value, String> {
    let op = if active {
        "pretend-active"
    } else {
        "pretend-inactive"
    };
    let (handle, was_active) = cx
        .update_window(window, |_, window, _| {
            crate::hwnd::of(window).map(|handle| (handle, window.is_window_active()))
        })
        .map_err(|error| error.to_string())??;
    let before = activation::desktop(handle);
    if before != activation::HIDDEN {
        return Err(format!("{op} is only for a hidden window: {before:?}"));
    }
    if was_active == active {
        return Ok(json!({ "op": op, "active": active }));
    }
    activation::set_enabled(handle, false);
    let told = tell_active(cx, window, handle, active).await;
    activation::set_enabled(handle, true);
    let settled = cx.update_window(window, |_, window, cx| settle(window, cx));
    let after = activation::desktop(handle);
    if after != activation::HIDDEN {
        return Err(format!("{op} changed the desktop: {after:?} ({told:?})"));
    }
    told.map_err(|error| format!("{op}: {error}"))?;
    settled.map_err(|error| error.to_string())?;
    Ok(json!({ "op": op, "active": active }))
}

/// アクティブ状態の通知を送り、`is_window_active()` が要求した状態になるまで待つ。
#[cfg(windows)]
async fn tell_active(
    cx: &mut AsyncApp,
    window: AnyWindowHandle,
    handle: isize,
    active: bool,
) -> Result<(), String> {
    activation::post(handle, active)?;
    let started = Instant::now();
    while cx
        .update_window(window, |_, window, _| window.is_window_active())
        .map_err(|error| error.to_string())?
        != active
    {
        if started.elapsed() >= ACTIVATION_WAIT {
            return Err(format!(
                "no change of the active state within {ACTIVATION_WAIT:?}"
            ));
        }
        cx.background_executor()
            .timer(Duration::from_millis(2))
            .await;
    }
    Ok(())
}

#[cfg(not(windows))]
async fn pretend_active(_: &mut AsyncApp, _: AnyWindowHandle, _: bool) -> Result<Value, String> {
    Err("pretend-active and pretend-inactive are only supported on Windows".to_string())
}

/// 画面の読み込み中のカード画像が終わるのを待ってから撮る。
async fn shot(
    cx: &mut AsyncApp,
    window: AnyWindowHandle,
    view: &Entity<Shell>,
    path: &str,
) -> Result<Value, String> {
    let started = Instant::now();
    loop {
        let answer = cx
            .update_window(window, |_, window, cx| {
                capture(view, window, path, started, cx)
            })
            .map_err(|error| error.to_string())??;
        if let Some(answer) = answer {
            return Ok(answer);
        }
        while cx.read_entity(view, Shell::images_pending) > 0 && started.elapsed() < IMAGE_WAIT {
            cx.background_executor()
                .timer(Duration::from_millis(2))
                .await;
        }
    }
}

/// 描いて、画像が揃っていれば撮る。
/// 描画と判定と撮影の間に待ちを挟まないので、待つ間に進んだ相手の手の画像も判定に入る。
/// 読み込み中なら `None`（上限を過ぎていれば撮る）。
fn capture(
    view: &Entity<Shell>,
    window: &mut Window,
    path: &str,
    started: Instant,
    cx: &mut App,
) -> Result<Option<Value>, String> {
    // スクロールと読み込んだ画像を描画へ反映する。
    settle(window, cx);
    let images_pending = view.read(cx).images_pending(cx);
    if images_pending > 0 && started.elapsed() < IMAGE_WAIT {
        return Ok(None);
    }
    let image = window
        .render_to_image()
        .map_err(|error| format!("render_to_image: {error}"))?;
    if let Some(parent) = Path::new(path).parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| format!("create_dir_all: {error}"))?;
    }
    image
        .save(path)
        .map_err(|error| format!("save {path}: {error}"))?;
    Ok(Some(json!({
        "path": path,
        "width": image.width(),
        "height": image.height(),
        "images_pending": images_pending,
        "ms": started.elapsed().as_secs_f64() * 1000.0,
    })))
}

/// ポインターを動かす前に、描画と hover の反映を別の更新で終わらせる。
/// gpui は描画の最中に見つけた hover の変化を、その更新の終わりに反映する。
/// 同じ更新の中で描画のあとにポインターを動かすと、動かす前の位置で見つけた古い変化が動かしたあとに反映され、hover を巻き戻す（開いた別のメニューを、前の見出しが開き直す）。
/// 人の操作はイベントごとに別の更新なので起きない。
/// そのため操作の道具で描画と反映を終わらせる。
fn settle_before_pointer(cx: &mut AsyncApp, window: AnyWindowHandle) -> Result<(), String> {
    cx.update_window(window, |_, window, cx| settle(window, cx))
        .map_err(|error| error.to_string())
}

fn run(
    cx: &mut AsyncApp,
    port: u16,
    window: AnyWindowHandle,
    view: &Entity<Shell>,
    requested: &mut RequestedSize,
    command: Command,
) -> Result<Value, String> {
    let in_window =
        |cx: &mut AsyncApp, f: &mut dyn FnMut(&mut Window, &mut App) -> Result<Value, String>| {
            cx.update_window(window, |_, window, cx| f(window, cx))
                .map_err(|error| error.to_string())?
        };
    if matches!(
        command,
        Command::Click { .. }
            | Command::ClickAt { .. }
            | Command::Hover { .. }
            | Command::HoverAt { .. }
    ) {
        settle_before_pointer(cx, window)?;
    }
    match command {
        Command::Ping => in_window(cx, &mut |window, cx| {
            Ok(json!({
                "pid": std::process::id(),
                "port": port,
                "screen": ids::screen_key(view.read(cx).front()),
                "active": window.is_window_active(),
            }))
        }),
        Command::State => in_window(cx, &mut |window, cx| {
            let mut state = view.read(cx).state(cx);
            if let Value::Object(map) = &mut state {
                map.insert("active".into(), json!(window.is_window_active()));
                map.insert("scale".into(), json!(window.scale_factor()));
                map.insert(
                    "viewport".into(),
                    json!([
                        window.viewport_size().width.as_f32(),
                        window.viewport_size().height.as_f32()
                    ]),
                );
            }
            Ok(state)
        }),
        Command::Tree { format } => in_window(cx, &mut |window, cx| {
            settle(window, cx);
            if format.as_deref() == Some("text") {
                Ok(json!({ "text": tree_text(window) }))
            } else {
                Ok(json!({ "elements": tree_elements(window), "state": view.read(cx).state(cx) }))
            }
        }),
        Command::Click { id } => in_window(cx, &mut |window, cx| click_element(window, &id, cx)),
        Command::ClickAt { x, y } => in_window(cx, &mut |window, cx| {
            click_at(window, point(px(x), px(y)), cx);
            Ok(json!({ "x": x, "y": y }))
        }),
        Command::Hover { id } => in_window(cx, &mut |window, cx| hover_element(window, &id, cx)),
        Command::HoverAt { x, y } => in_window(cx, &mut |window, cx| {
            hover_at(window, point(px(x), px(y)), cx);
            Ok(json!({ "x": x, "y": y }))
        }),
        Command::Type { text } => in_window(cx, &mut |window, cx| {
            settle(window, cx);
            window.input(&text, cx);
            Ok(json!({ "typed": text }))
        }),
        Command::Key { key } => in_window(cx, &mut |window, cx| {
            window.press(&key, cx);
            Ok(json!({ "key": key }))
        }),
        Command::Ime {
            id,
            op,
            text,
            cursor,
        } => in_window(cx, &mut |window, cx| {
            settle(window, cx);
            let element = find_element(window, &id)
                .ok_or_else(|| format!("the input {id:?} is not observed"))?;
            // 画面は呼び名ではなく末尾のIDで入力欄を管理する。
            let name = element
                .path()
                .last()
                .map(ToString::to_string)
                .unwrap_or_default();
            let input = view
                .read(cx)
                .input(&name, cx)
                .ok_or_else(|| format!("the screen has no input {name:?}"))?;
            ime(window, element.bounds(), input, &op, &text, cursor, cx)
        }),
        Command::Resize { width, height } => in_window(cx, &mut |window, cx| {
            requested.size = size(px(width), px(height));
            requested.from_resize = true;
            request_size(window, cx, requested.size)?;
            settle(window, cx);
            Ok(json!({ "width": width, "height": height }))
        }),
        Command::Window { op } => in_window(cx, &mut |window, cx| match op.as_str() {
            "minimize" => {
                window.minimize_window();
                Ok(json!({ "op": "minimize" }))
            }
            "activate" => {
                window.activate_window();
                Ok(json!({ "op": "activate" }))
            }
            // OSがマウスのウィンドウ外への移動を知らせる経路。位置は変えずに hover だけを外す。
            "mouse-exit" => {
                let exit = MouseExitEvent {
                    position: window.mouse_position(),
                    pressed_button: None,
                    modifiers: window.modifiers(),
                };
                window.dispatch_event(exit.to_platform_input(), cx);
                Ok(json!({ "op": "mouse-exit" }))
            }
            other => Err(format!("unknown window op: {other}")),
        }),
        Command::Batch { .. } => Err("a batch cannot contain a batch".to_string()),
        Command::Drag { .. } | Command::DragAt { .. } | Command::Shot { .. } => {
            unreachable!("`execute` runs the commands that wait")
        }
        Command::Quit => Ok(json!({ "quit": true })),
    }
}

/// `Command::Drag` を実行する。
/// 移動には `MouseMoveEvent` を直接送り、描画は通常のフレーム更新に任せる。
/// `pointer_move` が強制する描画を避け、ドラッグ中のフレーム間隔を計測する。
async fn drag(
    cx: &mut AsyncApp,
    window: AnyWindowHandle,
    from: &str,
    to: &str,
    steps: usize,
    interval: Duration,
) -> Result<Value, String> {
    settle_before_pointer(cx, window)?;
    let (start, end) = cx
        .update_window(window, |_, window, cx| -> Result<_, String> {
            if interval.is_zero() && !window.is_visible() {
                return Err(
                    "interval 0 waits for frames, which a hidden window never draws".to_string(),
                );
            }
            settle(window, cx);
            let start = visible_center(window, from)?;
            let end = visible_center(window, to)?;
            window.pointer_move(start, None, cx);
            window.pointer_down(start, MouseButton::Left, cx);
            Ok((start, end))
        })
        .map_err(|error| error.to_string())??;
    let (polls, move_ms) = drag_between(cx, window, start, end, steps, interval).await?;
    Ok(json!({
        "from": from,
        "to": to,
        "steps": steps,
        "polls": polls,
        "move_ms": move_ms,
    }))
}

/// `Command::DragAt` を実行する。
/// 要素の木構造に出ない所（表の列の境目やスクロールバー）を、指定の座標から引く。
async fn drag_at(
    cx: &mut AsyncApp,
    window: AnyWindowHandle,
    start: Point<Pixels>,
    end: Point<Pixels>,
) -> Result<Value, String> {
    settle_before_pointer(cx, window)?;
    cx.update_window(window, |_, window, cx| {
        window.pointer_move(start, None, cx);
        window.pointer_down(start, MouseButton::Left, cx);
    })
    .map_err(|error| error.to_string())?;
    let (_, move_ms) = drag_between(cx, window, start, end, 12, Duration::from_millis(16)).await?;
    Ok(json!({
        "x1": start.x.as_f32(),
        "y1": start.y.as_f32(),
        "x2": end.x.as_f32(),
        "y2": end.y.as_f32(),
        "move_ms": move_ms,
    }))
}

/// 押したまま `start` から `end` へ `steps` 回に分けて動かして離す。
/// `interval` が0なら、移動のたびに次のフレームを待つ。
///
/// 待った回数と、動かし始めてから離すまでのミリ秒を返す。
async fn drag_between(
    cx: &mut AsyncApp,
    window: AnyWindowHandle,
    start: Point<Pixels>,
    end: Point<Pixels>,
    steps: usize,
    interval: Duration,
) -> Result<(usize, f64), String> {
    let started = Instant::now();
    let mut polls = 0usize;
    for step in 1..=steps {
        let fraction = step as f32 / steps as f32;
        let position = point(
            start.x + (end.x - start.x) * fraction,
            start.y + (end.y - start.y) * fraction,
        );
        let drawn = std::rc::Rc::new(std::cell::Cell::new(false));
        let flag = drawn.clone();
        cx.update_window(window, |_, window, cx| {
            window.dispatch_event(
                MouseMoveEvent {
                    position,
                    pressed_button: Some(MouseButton::Left),
                    modifiers: window.modifiers(),
                }
                .to_platform_input(),
                cx,
            );
            window.on_next_frame(move |_, _| flag.set(true));
        })
        .map_err(|error| error.to_string())?;
        if interval.is_zero() {
            // 待ち時間が0なら、移動のたびに次のフレームを待つ。
            for _ in 0..1000 {
                if drawn.get() {
                    break;
                }
                polls += 1;
                cx.background_executor()
                    .timer(Duration::from_micros(200))
                    .await;
            }
        } else {
            cx.background_executor().timer(interval).await;
        }
    }
    cx.update_window(window, |_, window, cx| {
        window.dispatch_event(
            MouseUpEvent {
                button: MouseButton::Left,
                position: end,
                modifiers: window.modifiers(),
                click_count: 1,
            }
            .to_platform_input(),
            cx,
        );
    })
    .map_err(|error| error.to_string())?;
    Ok((polls, started.elapsed().as_secs_f64() * 1000.0))
}

fn visible_center(window: &Window, name: &str) -> Result<Point<Pixels>, String> {
    let snapshot =
        find_element(window, name).ok_or_else(|| format!("no observed element {name:?}"))?;
    if !snapshot.visible() {
        return Err(format!("element {name:?} is not visible"));
    }
    Ok(snapshot.bounds().center())
}

/// 最後のフレームで観測した要素（`.test_support()` と gpui-component の部品）。
pub fn tree_elements(window: &Window) -> Vec<Value> {
    let snapshots = sorted_snapshots(window);
    let addresses = addresses_of(&snapshots);
    snapshots
        .iter()
        .zip(&addresses)
        .map(|(snapshot, address)| {
            let bounds = snapshot.bounds();
            json!({
                "id": snapshot.path().last().map(ToString::to_string).unwrap_or_default(),
                "address": address,
                "role": snapshot.role().map(role_name),
                "label": snapshot.label(),
                "value": snapshot.value(),
                "selected": snapshot.selected(),
                "checked": snapshot.checked(),
                "disabled": snapshot.disabled(),
                "visible": snapshot.visible(),
                "bounds": [
                    bounds.origin.x.as_f32(),
                    bounds.origin.y.as_f32(),
                    bounds.size.width.as_f32(),
                    bounds.size.height.as_f32(),
                ],
            })
        })
        .collect()
}

/// 要素の情報を `- <role> #<address> "<label>" @x,y WxH <flags>` の形式で1行ずつ出力する。
///
/// `#` に続くのは `click` が受け取る呼び名。
/// ラベルが値と同じなら省く。自前の id を持たない部品の中身（ボタンの内側のラベル）も省く。
pub fn tree_text(window: &Window) -> String {
    let snapshots = sorted_snapshots(window);
    let addresses = addresses_of(&snapshots);
    let mut out = format!("elements {}\n", snapshots.len());
    for (snapshot, address) in snapshots.iter().zip(&addresses) {
        if address.is_empty() {
            continue;
        }
        let bounds = snapshot.bounds();
        let role = snapshot.role().map(role_name).unwrap_or("unknown");
        let mut flags = String::new();
        if !snapshot.visible() {
            flags.push_str(" hidden");
        }
        if snapshot.disabled() == Some(true) {
            flags.push_str(" disabled");
        }
        if snapshot.selected() == Some(true) {
            flags.push_str(" selected");
        }
        if snapshot.checked() == Some(true) {
            flags.push_str(" checked");
        }
        let label = snapshot.label().or(snapshot.value()).unwrap_or_default();
        out.push_str(&format!(
            "- {role} #{address} \"{label}\" @{:.0},{:.0} {:.0}x{:.0}{flags}\n",
            bounds.origin.x.as_f32(),
            bounds.origin.y.as_f32(),
            bounds.size.width.as_f32(),
            bounds.size.height.as_f32(),
        ));
    }
    out
}

/// 観測した要素の呼び名を `snapshots` の順に返す。
fn addresses_of(snapshots: &[test_support::ElementSnapshot]) -> Vec<String> {
    let paths: Vec<Vec<ElementId>> = snapshots
        .iter()
        .map(|snapshot| snapshot.path().to_vec())
        .collect();
    addresses(&paths)
}

/// `tree --text` で `#` に続く呼び名を `test_support::snapshots` の順に返す。
pub fn observed_addresses(window: &Window) -> Vec<String> {
    addresses_of(&test_support::snapshots(window))
}

/// 各要素の呼び名を `paths` の順に返す。
///
/// 要素を区別できる最短のパスの接尾部を選び、IDを `/` でつなぐ。
/// 接尾部で区別できなければパス全体を使う。空のパスは空文字列になる。
fn addresses(paths: &[Vec<ElementId>]) -> Vec<String> {
    let parts: Vec<Vec<String>> = paths
        .iter()
        .map(|path| path.iter().map(ToString::to_string).collect())
        .collect();
    // 長さごとに接尾部の数を表で数える。要素どうしを総当たりで比べると、観測が多い画面（長い記録の再生のログ）で2乗になる。
    let mut lengths: Vec<Option<usize>> = vec![None; parts.len()];
    let longest = parts.iter().map(Vec::len).max().unwrap_or(0);
    for length in 1..=longest {
        if lengths
            .iter()
            .zip(&parts)
            .all(|(found, path)| found.is_some() || path.len() < length)
        {
            break;
        }
        let mut counts: BTreeMap<&[String], usize> = BTreeMap::new();
        for path in parts.iter().filter(|path| path.len() >= length) {
            *counts.entry(&path[path.len() - length..]).or_default() += 1;
        }
        for (found, path) in lengths.iter_mut().zip(&parts) {
            if found.is_none() && path.len() >= length && counts[&path[path.len() - length..]] == 1
            {
                *found = Some(length);
            }
        }
    }
    lengths
        .iter()
        .zip(&parts)
        .map(|(found, path)| {
            found.map_or_else(
                || path.join("/"),
                |length| path[path.len() - length..].join("/"),
            )
        })
        .collect()
}

/// ツリーと同じ方法で呼び名を作り、`name` に一致する要素を探す。
///
/// 空の呼び名と、2つ以上の要素に付いた呼び名（パス全体の表示が同じ要素）では指さない。
/// どれを押すかを取り違えるより、見つからないと断るほうがよい。
fn find_element(window: &Window, name: &str) -> Option<test_support::ElementSnapshot> {
    let mut snapshots = test_support::snapshots(window);
    let index = unique_address(&addresses_of(&snapshots), name)?;
    Some(snapshots.swap_remove(index))
}

/// `name` がちょうど1つの呼び名に当たるときだけ、その位置を返す。空の `name` は当たらない。
fn unique_address(addresses: &[String], name: &str) -> Option<usize> {
    if name.is_empty() {
        return None;
    }
    let mut matches = addresses
        .iter()
        .enumerate()
        .filter(|(_, address)| *address == name);
    let (index, _) = matches.next()?;
    matches.next().is_none().then_some(index)
}

/// スクロールをレイアウトへ反映させるため、撮影や要素の観測の前に数フレーム描画する。
/// `render_frame` は `on_next_frame` の予約を実行しないため、明示的に描画を進める。
fn settle(window: &mut Window, cx: &mut App) {
    for _ in 0..3 {
        window.render_frame(cx);
    }
}

/// 観測した要素。上から下、左から右の順（記録は順序を持たない）。
fn sorted_snapshots(window: &Window) -> Vec<test_support::ElementSnapshot> {
    let mut snapshots = test_support::snapshots(window);
    snapshots.sort_by(|a, b| {
        let (a, b) = (a.bounds().origin, b.bounds().origin);
        (a.y, a.x)
            .partial_cmp(&(b.y, b.x))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    snapshots
}

fn role_name(role: gpui_kit::Role) -> &'static str {
    use gpui_kit::Role;
    match role {
        Role::Button => "button",
        Role::TextInput | Role::MultilineTextInput => "textbox",
        Role::Table => "table",
        Role::Row => "row",
        Role::Cell => "cell",
        Role::Label => "label",
        Role::List => "list",
        Role::ListItem => "listitem",
        Role::Menu => "menu",
        Role::MenuItem => "menuitem",
        Role::CheckBox => "checkbox",
        Role::Dialog => "dialog",
        Role::Group => "group",
        Role::Image => "image",
        Role::Status => "status",
        _ => "other",
    }
}

/// 観測した要素の中心をクリックする（テストの `window.click`）。
/// `name` は [`tree_text`] が出力する呼び名。
fn click_element(window: &mut Window, name: &str, cx: &mut App) -> Result<Value, String> {
    settle(window, cx);
    let snapshot = find_element(window, name)
        .ok_or_else(|| format!("no observed element {name:?} (does it have .test_support()?)"))?;
    if !snapshot.visible() {
        return Err(format!(
            "element {name:?} is not visible (scrolled out or covered)"
        ));
    }
    if snapshot.disabled() == Some(true) {
        return Err(format!("element {name:?} is disabled"));
    }
    let position = snapshot.bounds().center();
    click_at(window, position, cx);
    Ok(json!({ "id": name, "x": position.x.as_f32(), "y": position.y.as_f32() }))
}

/// テストから `gui-ctl click` と同じ経路で要素をクリックする。
pub fn click(window: &mut Window, name: &str, cx: &mut App) -> Result<(), String> {
    click_element(window, name, cx).map(|_| ())
}

/// 観測した要素の中心へマウスを動かす（テストの `window.pointer_move`）。
/// ボタンは押さない。
/// 無い要素と見えない要素は `click` と同じく断る。
/// 無効な要素は実際のマウスと同じく断らない。
fn hover_element(window: &mut Window, name: &str, cx: &mut App) -> Result<Value, String> {
    settle(window, cx);
    let snapshot = find_element(window, name)
        .ok_or_else(|| format!("no observed element {name:?} (does it have .test_support()?)"))?;
    if !snapshot.visible() {
        return Err(format!(
            "element {name:?} is not visible (scrolled out or covered)"
        ));
    }
    let position = snapshot.bounds().center();
    hover_at(window, position, cx);
    Ok(json!({ "id": name, "x": position.x.as_f32(), "y": position.y.as_f32() }))
}

fn hover_at(window: &mut Window, position: Point<Pixels>, cx: &mut App) {
    window.pointer_move(position, None, cx);
}

fn click_at(window: &mut Window, position: Point<Pixels>, cx: &mut App) {
    hover_at(window, position, cx);
    window.pointer_down(position, MouseButton::Left, cx);
    window.pointer_up(position, MouseButton::Left, cx);
}

fn ime(
    window: &mut Window,
    bounds: gpui_kit::Bounds<Pixels>,
    state: AnyInputState,
    op: &str,
    text: &str,
    cursor: Option<usize>,
    cx: &mut App,
) -> Result<Value, String> {
    match state {
        AnyInputState::Input(state) => ime_text(window, bounds, state, op, text, cursor, cx),
        AnyInputState::Textarea(state) => ime_text(window, bounds, state, op, text, cursor, cx),
        AnyInputState::Editor(_) | AnyInputState::Otp(_) => {
            Err("the input is not a plain text field".to_string())
        }
    }
}

/// 文字を打てる入力欄（`EntityInputHandler` を持つ型）に、変換の操作を送る。
fn ime_text<V: gpui_kit::EntityInputHandler>(
    window: &mut Window,
    bounds: gpui_kit::Bounds<Pixels>,
    state: Entity<V>,
    op: &str,
    text: &str,
    cursor: Option<usize>,
    cx: &mut App,
) -> Result<Value, String> {
    let mut input = TestInput::new(ElementInputHandler::new(bounds, state), window);
    match op {
        "compose" => {
            let end = text.encode_utf16().count();
            let at = cursor.unwrap_or(end);
            input.compose_text(None, text, Some(at..at), cx);
            Ok(json!({ "op": "compose", "text": text }))
        }
        "commit" => {
            input.commit_text(text, cx);
            Ok(json!({ "op": "commit", "text": text }))
        }
        "unmark" => {
            input.unmark_text(cx);
            Ok(json!({ "op": "unmark" }))
        }
        other => Err(format!("unknown ime op: {other}")),
    }
}

/// 確認のダイアログを、ウィンドウの中に描く形に替える。
///
/// OSのダイアログは、見えないウィンドウから出すとユーザーのほかのアプリを止める。
/// ボタンには `shell-prompt-0` からのIDを付け、`gui-ctl click` で押せるようにする。
pub fn use_window_prompts(cx: &mut App) {
    cx.set_prompt_builder(|level, message, detail, answers, handle, window, cx| {
        let view = cx.new(|cx| PromptView {
            level,
            message: message.to_string(),
            detail: detail.map(ToString::to_string),
            answers: answers.to_vec(),
            focus: cx.focus_handle(),
        });
        handle.with_view(view, window, cx)
    });
}

/// ウィンドウの中に描く確認のダイアログ。
struct PromptView {
    level: PromptLevel,
    message: String,
    detail: Option<String>,
    answers: Vec<PromptButton>,
    focus: FocusHandle,
}

impl EventEmitter<PromptResponse> for PromptView {}

impl Focusable for PromptView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for PromptView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = palette::current(cx);
        // gpui がOSのダイアログに付ける題名と同じ語にする。
        let heading = match self.level {
            PromptLevel::Info => "Info",
            PromptLevel::Warning => "Warning",
            PromptLevel::Critical => "Critical",
        };
        let message = self.message.clone();
        let mut panel = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .w(px(440.))
            .p(px(16.))
            .rounded(px(6.))
            .border_1()
            .border_color(palette.border)
            .bg(palette.panel)
            .text_color(palette.text)
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(palette.muted)
                    .child(heading),
            )
            .child(
                labelled(ids::SHELL_PROMPT_MESSAGE, Role::Label, message.clone())
                    .child(message)
                    .test_support(),
            );
        if let Some(detail) = &self.detail {
            panel = panel.child(
                div()
                    .text_size(px(12.))
                    .text_color(palette.muted)
                    .child(detail.clone()),
            );
        }
        let answers = self.answers.clone();
        let buttons = answers.into_iter().enumerate().map(|(index, answer)| {
            let label = answer.label().to_string();
            let primary = index == 0;
            labelled(ids::prompt(index), Role::Button, label.clone())
                .h(px(26.))
                .px(px(12.))
                .flex()
                .items_center()
                .rounded(px(4.))
                .border_1()
                .border_color(if primary {
                    palette.accent
                } else {
                    palette.border
                })
                .bg(if primary {
                    palette.panel_active
                } else {
                    palette.panel
                })
                .text_size(px(13.))
                .text_color(if primary {
                    palette.accent
                } else {
                    palette.text
                })
                .hover(|style| style.bg(palette.hover))
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(PromptResponse(index));
                    cx.stop_propagation();
                }))
                .child(label)
                .test_support()
        });
        div()
            .id(element_id("shell-prompt"))
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(palette.overlay)
            .occlude()
            .child(panel.child(h_flex().justify_end().gap(px(6.)).children(buttons)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(text: &str) -> ElementId {
        ElementId::Name(text.into())
    }

    /// 起動のときの大きさはOSが丸めても黙って受け入れ、`resize` で頼まれた大きさは誤りにする。
    #[test]
    fn a_clamped_size_is_accepted_for_the_startup_and_reported_for_a_resize() {
        let requested = size(px(1600.), px(1000.));
        assert!(!rejects_mismatch(&RequestedSize {
            size: requested,
            from_resize: false,
        }));
        assert!(rejects_mismatch(&RequestedSize {
            size: requested,
            from_resize: true,
        }));
    }

    /// 末尾のIDだけで要素を区別できれば、そのIDが呼び名になる。
    #[test]
    fn a_name_that_only_one_element_has_is_the_address() {
        let paths = [
            vec![name("shell"), name("shell-nav-records")],
            vec![name("records"), name("records-open")],
            vec![name("records"), name("records-import")],
        ];
        assert_eq!(
            addresses(&paths),
            ["shell-nav-records", "records-open", "records-import"]
        );
    }

    /// 項目の番号が別のメニューと重なるときは、区別できる階層まで遡る。
    #[test]
    fn the_same_number_in_two_menus_goes_back_to_the_parent() {
        let paths = [
            vec![
                name("filter"),
                name("popup-menu"),
                name("items"),
                ElementId::Integer(0),
            ],
            vec![
                name("detail"),
                name("popup-menu"),
                name("items"),
                ElementId::Integer(0),
            ],
            vec![
                name("filter"),
                name("popup-menu"),
                name("items"),
                ElementId::Integer(1),
            ],
        ];
        assert_eq!(
            addresses(&paths),
            [
                "filter/popup-menu/items/0",
                "detail/popup-menu/items/0",
                "1",
            ]
        );
    }

    /// 整数のIDは10進で書く。
    #[test]
    fn an_integer_id_is_written_in_decimal() {
        let paths = [
            vec![name("first"), ElementId::Integer(12)],
            vec![name("second"), ElementId::Integer(12)],
        ];
        assert_eq!(addresses(&paths), ["first/12", "second/12"]);
    }

    /// 空のパスの呼び名は空文字列。
    #[test]
    fn an_empty_path_has_no_address() {
        let paths = [Vec::new(), vec![name("play-start")]];
        assert_eq!(addresses(&paths), ["", "play-start"]);
    }

    /// 短いパスが長いパスの末尾と同じなら、短い方はパス全体、長い方は区別できるまで遡る。
    #[test]
    fn a_path_that_ends_another_keeps_its_whole_path() {
        let paths = [vec![name("row")], vec![name("table"), name("row")]];
        assert_eq!(addresses(&paths), ["row", "table/row"]);
    }

    /// 表示が同じパス（名前の `"0"` と整数の `0`）は同じ呼び名になり、その呼び名では指さない。
    #[test]
    fn an_address_shared_by_two_elements_points_to_nothing() {
        let paths = [
            vec![name("menu"), name("0")],
            vec![name("menu"), ElementId::Integer(0)],
            vec![name("menu"), ElementId::Integer(1)],
        ];
        let found = addresses(&paths);
        assert_eq!(found, ["menu/0", "menu/0", "1"]);
        assert_eq!(unique_address(&found, "menu/0"), None);
        assert_eq!(unique_address(&found, "1"), Some(2));
    }

    /// 空の呼び名（空のパス）では指さない。
    #[test]
    fn an_empty_address_points_to_nothing() {
        let found = addresses(&[Vec::new(), vec![name("play-start")]]);
        assert_eq!(unique_address(&found, ""), None);
        assert_eq!(unique_address(&found, "play-start"), Some(1));
    }
}
