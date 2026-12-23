//! `gui-ctl`: `--control` 付きで起動した `cardsim-gui` のウィンドウを操作する（機能 `control`）。
//!
//! コマンドごとにTCP接続を1本張る。
//! JSONを1行送り、1行の応答をそのまま表示する。`ok` が偽なら終了コード1、使い方か接続の誤りなら2。
//! `tree --text` が成功したときだけ、テキストを改行も含めて表示する。
//! 使い方は `gui-ctl --help`。
//!
//! ポートは `--port`、次に `CARDSIM_GUI_PORT`、どちらも無ければ7351。
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the command line entry point prints the reply"
)]
#![expect(
    unsafe_code,
    reason = "the Windows handle API is called through unsafe extern"
)]

use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use clap::{Parser, Subcommand, ValueEnum};
use serde_json::{Value, json};

#[derive(Parser)]
#[command(
    name = "gui-ctl",
    args_override_self = true,
    about = "Drives the window of a cardsim-gui started with --control",
    long_about = "Drives the window of a cardsim-gui started with --control.\n\nEach command opens one TCP connection, sends one line of JSON and prints the one-line answer. The exit code is 0 when the answer says ok, 1 when it does not, and 2 for a usage or connection error.\n\nThe port is --port, then the environment variable CARDSIM_GUI_PORT, then 7351."
)]
struct Cli {
    #[arg(
        long,
        value_name = "N",
        help = "Port of the app (default: $CARDSIM_GUI_PORT, then 7351); write it before the command"
    )]
    port: Option<u16>,
    #[arg(
        long,
        value_name = "SEC",
        default_value_t = 60,
        help = "Seconds to wait for an answer, or for the port of `spawn` to open; write it before the command"
    )]
    timeout: u64,
    #[command(subcommand)]
    command: Request,
}

#[derive(Subcommand)]
enum Request {
    #[command(
        disable_help_flag = true,
        about = "Start cardsim-gui with an invisible window and answer its pid, port and log",
        long_about = "Start cardsim-gui next to this program with an invisible window and answer its pid, port and log. Everything after `spawn` is passed to cardsim-gui as it is (`--control 0` is added when there is no --control). `--help` is passed on too; see `gui-ctl help spawn` for this text."
    )]
    Spawn {
        #[arg(
            value_name = "GUI_ARGS",
            trailing_var_arg = true,
            allow_hyphen_values = true,
            help = "Arguments of cardsim-gui"
        )]
        args: Vec<String>,
    },
    #[command(about = "Check that the app answers")]
    Ping,
    #[command(about = "Print the state of the app")]
    State,
    #[command(
        about = "Print the tree of the observed elements",
        args_override_self = true
    )]
    Tree {
        #[arg(long, help = "Print the tree as text")]
        text: bool,
    },
    #[command(about = "Click an element, e.g. play-next or play-step-12")]
    Click {
        #[arg(
            value_name = "ID",
            allow_hyphen_values = true,
            help = "Address shown by tree"
        )]
        id: String,
    },
    #[command(name = "click-at", about = "Click at a position")]
    #[command(allow_negative_numbers = true)]
    ClickAt {
        #[arg(value_name = "X")]
        x: f32,
        #[arg(value_name = "Y")]
        y: f32,
    },
    #[command(about = "Move the mouse to the center of an observed element without pressing")]
    Hover {
        #[arg(
            value_name = "ID",
            allow_hyphen_values = true,
            help = "Address shown by tree"
        )]
        id: String,
    },
    #[command(
        name = "hover-at",
        about = "Move the mouse to a position (also clears a hover)",
        allow_negative_numbers = true
    )]
    HoverAt {
        #[arg(value_name = "X")]
        x: f32,
        #[arg(value_name = "Y")]
        y: f32,
    },
    #[command(about = "Drag an element onto another, e.g. drag hand-first-0 field-first")]
    Drag {
        #[arg(
            value_name = "FROM",
            allow_hyphen_values = true,
            help = "Address of the element to drag"
        )]
        from: String,
        #[arg(
            value_name = "TO",
            allow_hyphen_values = true,
            help = "Address of the element to drop onto"
        )]
        to: String,
        #[arg(value_name = "STEPS", help = "Number of moves on the way")]
        steps: Option<usize>,
        #[arg(value_name = "INTERVAL_MS", help = "Milliseconds between the moves")]
        interval_ms: Option<u64>,
    },
    #[command(
        name = "drag-at",
        about = "Press at a position, move to another position and release"
    )]
    #[command(allow_negative_numbers = true)]
    DragAt {
        #[arg(value_name = "X1")]
        x1: f32,
        #[arg(value_name = "Y1")]
        y1: f32,
        #[arg(value_name = "X2")]
        x2: f32,
        #[arg(value_name = "Y2")]
        y2: f32,
    },
    #[command(about = "Press a key, e.g. right or home")]
    Key {
        #[arg(value_name = "KEY", allow_hyphen_values = true, help = "Key name")]
        key: String,
    },
    #[command(name = "type", about = "Type text")]
    Type {
        #[arg(value_name = "TEXT", allow_hyphen_values = true)]
        text: String,
    },
    #[command(about = "Drive the input method of a text input")]
    Ime {
        #[arg(
            value_name = "ID",
            allow_hyphen_values = true,
            help = "Address of the input, shown by tree"
        )]
        id: String,
        #[command(subcommand)]
        op: ImeOp,
    },
    #[command(
        about = "Save a PNG of the window",
        long_about = "Save a PNG of the window. The path is relative to the working directory of the app."
    )]
    Shot {
        #[arg(
            value_name = "PATH",
            allow_hyphen_values = true,
            help = "Where to save the PNG"
        )]
        path: String,
    },
    #[command(about = "Resize the window")]
    #[command(allow_negative_numbers = true)]
    Resize {
        #[arg(value_name = "WIDTH")]
        width: f32,
        #[arg(value_name = "HEIGHT")]
        height: f32,
    },
    #[command(
        about = "Minimize, activate, pretend the window is active or tell it that the mouse left it"
    )]
    Window {
        #[arg(value_enum, value_name = "OP")]
        op: WindowOp,
    },
    #[command(
        about = "Run a JSON array of commands in one request",
        long_about = "Run a JSON array of commands in one request, in order, and answer one result per step. A step cannot be quit: send quit as its own command."
    )]
    Batch {
        #[arg(
            value_name = "JSON",
            allow_hyphen_values = true,
            help = "JSON array of commands"
        )]
        steps: String,
    },
    #[command(about = "Send one JSON command as it is")]
    Raw {
        #[arg(value_name = "JSON", allow_hyphen_values = true, help = "JSON command")]
        json: String,
    },
    #[command(about = "Close the window and end the app")]
    Quit,
}

#[derive(Subcommand)]
enum ImeOp {
    #[command(about = "Set the text being composed")]
    Compose {
        #[arg(value_name = "TEXT", allow_hyphen_values = true)]
        text: String,
        #[arg(value_name = "CURSOR", help = "Cursor position in the composed text")]
        cursor: Option<usize>,
    },
    #[command(about = "Commit text")]
    Commit {
        #[arg(value_name = "TEXT", allow_hyphen_values = true)]
        text: String,
    },
    #[command(about = "Drop the text being composed")]
    Unmark,
}

// `activate` は見えない状態で開いたウィンドウを表示する。
// `mouse-exit` はマウスの位置を変えずにウィンドウから出たことを伝える。
// `pretend-active`・`pretend-inactive` は、OSの前面やウィンドウの表示を変えずに、アプリが参照するウィンドウのアクティブ状態を切り替えるために使う。
#[derive(Clone, Copy, ValueEnum)]
enum WindowOp {
    #[value(help = "Minimize the window")]
    Minimize,
    #[value(help = "Show a window that was opened invisible")]
    Activate,
    #[value(help = "Tell the window that the mouse left it, without moving the mouse")]
    MouseExit,
    #[value(help = "Make the app act as if the window were active, without showing or raising it")]
    PretendActive,
    #[value(
        help = "Make the app act as if the window were inactive, without showing or raising it"
    )]
    PretendInactive,
}

impl WindowOp {
    /// アプリへ送る操作の名前。
    fn name(self) -> &'static str {
        match self {
            Self::Minimize => "minimize",
            Self::Activate => "activate",
            Self::MouseExit => "mouse-exit",
            Self::PretendActive => "pretend-active",
            Self::PretendInactive => "pretend-inactive",
        }
    }
}

fn main() {
    let cli = Cli::parse();
    let port = cli.port.unwrap_or_else(|| {
        std::env::var("CARDSIM_GUI_PORT")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(cardsim_gui_frame::DEFAULT_CONTROL_PORT)
    });
    let timeout = Duration::from_secs(cli.timeout);
    if let Request::Spawn { args } = &cli.command {
        spawn(args, timeout);
        return;
    }
    let command = build_command(&cli.command);

    let address = format!("127.0.0.1:{port}");
    let stream = TcpStream::connect(&address).unwrap_or_else(|error| {
        fail(&format!(
            "cannot connect to {address}: {error} (is cardsim-gui running with --control?)"
        ))
    });
    stream.set_read_timeout(Some(timeout)).ok();
    stream.set_write_timeout(Some(timeout)).ok();
    let mut writer = stream.try_clone().expect("clone stream");
    writeln!(writer, "{command}").expect("send command");
    let mut line = String::new();
    BufReader::new(stream)
        .read_line(&mut line)
        .unwrap_or_else(|error| {
            // 待ちの上限に達したのか、接続が切れたのかで文を分ける（切断を時間切れと読ませない）。
            let reason = match error.kind() {
                std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => {
                    format!("no answer within {timeout:?}")
                }
                _ => "the connection failed before an answer".to_string(),
            };
            fail(&format!("{reason}: {error}"))
        });
    let line = line.trim();
    if line.is_empty() {
        fail("the app closed the connection without an answer");
    }
    let answer: Value = serde_json::from_str(line)
        .unwrap_or_else(|error| fail(&format!("bad answer ({error}): {line}")));
    match raw_text(&cli.command, &answer) {
        Some(text) => print!("{text}"),
        None => println!("{line}"),
    }
    if answer.get("ok").and_then(Value::as_bool) != Some(true) {
        std::process::exit(1);
    }
}

/// JSONの代わりに出力するテキスト。`tree --text` への応答からだけ取り出す。
///
/// `ime` なども `result.text` を返すため、欄の有無だけで出力形式を決めない。
fn raw_text<'a>(request: &Request, answer: &'a Value) -> Option<&'a str> {
    match request {
        Request::Tree { text: true } => answer.pointer("/result/text").and_then(Value::as_str),
        _ => None,
    }
}

/// 同じディレクトリの `cardsim-gui` を起動し、ポートが開くのを `timeout` まで待つ。
/// 標準出力と標準エラーはログのファイルへ向ける。
/// 起動に失敗すればログの中身を答える。
// ウィンドウを残して終わるのが目的なので、起動できた子プロセスは待たない。
#[expect(
    clippy::zombie_processes,
    reason = "the child is meant to outlive this process"
)]
fn spawn(gui_args: &[String], timeout: Duration) {
    let exe = std::env::current_exe()
        .unwrap_or_else(|error| fail(&format!("current_exe: {error}")))
        .with_file_name(format!("cardsim-gui{}", std::env::consts::EXE_SUFFIX));
    let log = std::env::temp_dir().join(format!("cardsim-gui-{}.log", std::process::id()));
    let out = File::create(&log)
        .unwrap_or_else(|error| fail(&format!("create {}: {error}", log.display())));
    let err = out
        .try_clone()
        .unwrap_or_else(|error| fail(&format!("clone the log: {error}")));
    let mut command = Command::new(&exe);
    command.args(gui_args);
    if !gui_args.iter().any(|arg| arg == "--control") {
        command.args(["--control", "0"]);
    }
    command.stdin(Stdio::null()).stdout(out).stderr(err);
    detach(&mut command);
    let mut child = command
        .spawn()
        .unwrap_or_else(|error| fail(&format!("start {}: {error}", exe.display())));
    let started = Instant::now();
    loop {
        let text = String::from_utf8_lossy(&std::fs::read(&log).unwrap_or_default()).into_owned();
        if let Some(port) = listening_port(&text) {
            let answer = json!({
                "ok": true,
                "result": { "pid": child.id(), "port": port, "log": log },
            });
            println!("{answer}");
            return;
        }
        let exited = child
            .try_wait()
            .unwrap_or_else(|error| fail(&format!("wait: {error}")));
        let error = match exited {
            Some(status) => Some(format!("cardsim-gui exited with {status}: {}", text.trim())),
            None if started.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                Some(format!("no port within {timeout:?}: {}", text.trim()))
            }
            None => None,
        };
        if let Some(error) = error {
            println!("{}", json!({ "ok": false, "error": error }));
            std::process::exit(1);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// `cardsim-gui` が標準出力に書くポート番号。
fn listening_port(text: &str) -> Option<u16> {
    text.lines()
        .find_map(|line| line.strip_prefix("[gui] control listening on 127.0.0.1:"))
        .and_then(|port| port.trim().parse().ok())
}

/// コンソールを開かず、`gui-ctl` の標準入出力を受け継がせない。
/// 受け継ぐと、ウィンドウが閉じるまで呼び出し元のシェルが `gui-ctl` の出力の終わりを待ち続ける。
#[cfg(windows)]
fn detach(command: &mut Command) {
    use std::os::windows::io::AsRawHandle as _;
    use std::os::windows::process::CommandExt as _;
    use std::os::windows::raw::HANDLE;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const HANDLE_FLAG_INHERIT: u32 = 1;
    unsafe extern "system" {
        fn SetHandleInformation(handle: HANDLE, mask: u32, flags: u32) -> i32;
    }
    command.creation_flags(CREATE_NO_WINDOW);
    let handles = [
        std::io::stdin().as_raw_handle(),
        std::io::stdout().as_raw_handle(),
        std::io::stderr().as_raw_handle(),
    ];
    for handle in handles {
        // SAFETY: 標準入出力のハンドルはこのプロセスが持つ。無効なハンドルなら失敗を返すだけ。
        unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) };
    }
}

#[cfg(not(windows))]
fn detach(_command: &mut Command) {}

fn build_command(request: &Request) -> Value {
    match request {
        Request::Spawn { .. } => unreachable!("spawn does not send a command"),
        Request::Ping => json!({ "cmd": "ping" }),
        Request::State => json!({ "cmd": "state" }),
        Request::Tree { text } => {
            if *text {
                json!({ "cmd": "tree", "format": "text" })
            } else {
                json!({ "cmd": "tree" })
            }
        }
        Request::Click { id } => json!({ "cmd": "click", "id": id }),
        Request::ClickAt { x, y } => json!({ "cmd": "click-at", "x": x, "y": y }),
        Request::Hover { id } => json!({ "cmd": "hover", "id": id }),
        Request::HoverAt { x, y } => json!({ "cmd": "hover-at", "x": x, "y": y }),
        Request::Drag {
            from,
            to,
            steps,
            interval_ms,
        } => {
            let mut command = json!({ "cmd": "drag", "from": from, "to": to });
            if let Some(steps) = steps {
                command["steps"] = json!(steps);
            }
            if let Some(interval) = interval_ms {
                command["interval_ms"] = json!(interval);
            }
            command
        }
        Request::Key { key } => json!({ "cmd": "key", "key": key }),
        Request::DragAt { x1, y1, x2, y2 } => {
            json!({ "cmd": "drag-at", "x1": x1, "y1": y1, "x2": x2, "y2": y2 })
        }
        Request::Type { text } => json!({ "cmd": "type", "text": text }),
        Request::Ime { id, op } => match op {
            ImeOp::Compose { text, cursor } => match cursor {
                Some(cursor) => json!({
                    "cmd": "ime", "id": id, "op": "compose", "text": text, "cursor": cursor,
                }),
                None => json!({ "cmd": "ime", "id": id, "op": "compose", "text": text }),
            },
            ImeOp::Commit { text } => {
                json!({ "cmd": "ime", "id": id, "op": "commit", "text": text })
            }
            ImeOp::Unmark => json!({ "cmd": "ime", "id": id, "op": "unmark" }),
        },
        Request::Shot { path } => json!({ "cmd": "shot", "path": path }),
        Request::Resize { width, height } => {
            json!({ "cmd": "resize", "width": width, "height": height })
        }
        Request::Window { op } => json!({ "cmd": "window", "op": op.name() }),
        Request::Batch { steps } => {
            let steps: Value = serde_json::from_str(steps)
                .unwrap_or_else(|error| fail(&format!("batch needs JSON: {error}")));
            json!({ "cmd": "batch", "steps": steps })
        }
        Request::Raw { json } => serde_json::from_str(json)
            .unwrap_or_else(|error| fail(&format!("raw needs JSON: {error}"))),
        Request::Quit => json!({ "cmd": "quit" }),
    }
}
fn fail(message: &str) -> ! {
    eprintln!("gui-ctl: {message}");
    std::process::exit(2);
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    /// clap の宣言の整合を確かめる（組み合わせごとには叩かない）。
    #[test]
    fn the_argument_declaration_is_consistent() {
        Cli::command().debug_assert();
    }

    /// JSONをそのまま出さないのは `tree --text` が成功したときだけ。
    #[test]
    fn only_the_text_tree_prints_the_answer_text_as_it_is() {
        let text = json!({ "ok": true, "result": { "text": "elements 0\n" } });
        let printed = |args: &[&str], answer: &Value| {
            let cli = Cli::parse_from(std::iter::once("gui-ctl").chain(args.iter().copied()));
            raw_text(&cli.command, answer).map(str::to_owned)
        };
        assert_eq!(
            printed(&["tree", "--text"], &text),
            Some("elements 0\n".to_string())
        );
        // 応答に `result.text` があっても、ほかのコマンドはJSONのまま。
        for args in [
            &["tree"][..],
            &["ime", "records-name", "commit", "abc"][..],
            &["type", "abc"][..],
            &["raw", r#"{"cmd":"tree","format":"text"}"#][..],
            &["batch", r#"[{"cmd":"tree","format":"text"}]"#][..],
        ] {
            assert_eq!(printed(args, &text), None, "{args:?}");
        }
        // `tree --text` が失敗したときもJSONを出す。
        let failed = json!({ "ok": false, "error": "no size" });
        assert_eq!(printed(&["tree", "--text"], &failed), None);
    }
}
