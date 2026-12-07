//! 目のプロセスを扱うAPI。目を起こし、握手を確かめ、読んだ1件を渡し、止める。
//!
//! 目はアプリに1つで、[`EyePort`] がその1つを持つ。
//! 最初の1行の握手が済むまで命令は送らず、約束の版が違えば目を止めて誤りにする。
//! 読んだ行は [`EyeUpdate`] で渡し、連番の欠けを `missing` に載せる。
//!
//! 止めるときは、標準入力を閉じ、標準出力を終わりまで読み切ってから、子を待つ。
//! `EXIT_TIMEOUT` を過ぎても終わらなければ強制的に止める。
//! 目が落ちたらログのありかを知らせ、自動で起こし直すのは続けて1回まで（10分動けばまた1回）。
//! 生きている印が来ない、または撮れた時刻が処理の時刻より先のまま処理が進まないときも、目を止めて、落ちたときと同じに扱う。
//!
//! 画面のプロセスが落ちたときに目が残らないよう、目は [`Job`] の箱に入れる。
//!
//! 時刻は [`EyePort::start_with`] に渡す時計から取る。
//! 製品は壁時計を渡し、テストはテストが進める時計を渡すので、印の途絶と処理の停滞を実際に待たずに確かめられる。

mod clock;
mod job;
mod link;
mod process;

pub use job::Job;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use cardsim_nerve::{
    Command, Envelope, Event, Handshake, PROTOCOL_VERSION, SessionMode, write_command,
};

use clock::{Clock, SystemClock};
use link::{Hang, Link};
use process::{Child, Launch, Launched, LogSink, ReadMsg, RealLaunch, start_reader};

use crate::DataDirs;

/// 握手を待つ上限。
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);

/// 標準入力を閉じてから子を待つ上限。過ぎたら止める。
const EXIT_TIMEOUT: Duration = Duration::from_secs(5);

/// 子が終わったかを確かめる間隔。
const EXIT_POLL: Duration = Duration::from_millis(20);

/// 自動で起こし直した目がこの長さ動けば、自動の起こし直しをまた1回できる。
const AUTO_RESTART_RESET: Duration = Duration::from_secs(600);

/// 目を起こすときの設定。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EyeConfig {
    /// 目の実行ファイル。無ければ、このアプリの実行ファイルと同じディレクトリの `cardsim-eye.exe`。
    pub exe: Option<PathBuf>,
    /// 目の標準エラーを書くログのディレクトリ。無ければデータのルートの `user/eye/logs`。
    pub log_dir: Option<PathBuf>,
    /// 目のデータのルート。与えたら、目の環境変数 `cardsim_files::dirs::ENV` に設定して起こす。
    /// ログのディレクトリの既定も、このルートの `user/eye/logs` にする。
    pub data_root: Option<PathBuf>,
}

/// 目が止まった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    /// 呼び手が止めた。
    Requested,
    /// 目の標準出力が閉じたか読めなくなった、または命令を書けなかった。呼び手の `quit` の後でなければ、目が自分から終わったときもこれになる。
    Lost,
    /// 生きている印が来ない。プロセスが固まった。
    Silent,
    /// 処理を待つフレームがあるのに、印に載る処理の時刻が進まない。読み手が固まった。
    Stuck,
}

/// 目から届いたもの。
#[derive(Clone, Debug, PartialEq)]
pub enum EyeUpdate {
    /// 目とつながった。目を起こすたびに1件。`restarted` は起こし直した目か。
    Opened {
        handshake: Handshake,
        pid: u32,
        log: PathBuf,
        restarted: bool,
    },
    /// 目の1件。`missing` はこの行の前に飛んだ連番の数で、捨てられた読みと、型にできなかった行を数える。
    Event { event: Event, missing: u64 },
    /// 型にできない行。読みは止めない。
    Rejected { line: String, error: String },
    /// 目が止まった。`again` は自動で起こし直そうとするか（起こし直せなければ `Problem` が続く）。
    Stopped {
        reason: StopReason,
        again: bool,
        pid: u32,
        log: PathBuf,
    },
    /// 起こし直せなかった、命令を書けなかったなどの問題。
    Problem(String),
}

/// 目のAPIの誤り。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EyeError {
    /// 目を起こせなかった。
    Spawn(String),
    /// 最初の1行が握手でなかった、読めなかった、または届かなかった。
    Handshake(String),
    /// 目のバイナリの約束の版が違う。
    Protocol { found: u32, expected: u32 },
    /// 標準入出力の読み書きに失敗した。
    Io(String),
    /// 目は止まっている。
    Stopped,
    /// 目は動いている。
    Running,
}

impl std::fmt::Display for EyeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EyeError::Spawn(message) | EyeError::Handshake(message) | EyeError::Io(message) => {
                formatter.write_str(message)
            }
            EyeError::Protocol { found, expected } => write!(
                formatter,
                "the eye binary does not match: the protocol is {found}, expected {expected}"
            ),
            EyeError::Stopped => formatter.write_str("the eye is stopped"),
            EyeError::Running => formatter.write_str("the eye is running"),
        }
    }
}

impl std::error::Error for EyeError {}

/// アプリに1つだけ持つ、目の持ち主。
///
/// [`EyePort::start`] を2回呼んでも、目を2つ起こさず同じ [`Eye`] を返す。
#[derive(Default)]
pub struct EyePort {
    eye: Mutex<Option<Eye>>,
}

impl EyePort {
    pub fn new() -> Self {
        Self::default()
    }

    /// 目を起こす。すでに起こしてあれば、`config` を使わずに同じ目を返す。
    ///
    /// 止まっている目なら、最初に渡した `config` のまま起こし直す。
    /// 自動の起こし直しの最中なら、それが済むのを待って同じ目を返す。
    pub fn start(&self, config: EyeConfig) -> Result<Eye, EyeError> {
        self.start_with(config, Arc::new(RealLaunch), Arc::new(SystemClock::new()))
    }

    fn start_with(
        &self,
        config: EyeConfig,
        launch: Arc<dyn Launch>,
        clock: Arc<dyn Clock>,
    ) -> Result<Eye, EyeError> {
        let mut eye = self.eye.lock().expect("the eye port lock is not poisoned");
        if let Some(existing) = eye.as_ref() {
            if !existing.is_running() {
                // 自動の起こし直しの最中なら、`restart` の返事は起こし直しが済んだ後に来る。
                // そのときの「動いている」の誤りは、待っている間に目が起きたためなので、同じ目を返す。
                match existing.restart() {
                    Ok(()) => {}
                    Err(EyeError::Running) if existing.is_running() => {}
                    Err(error) => return Err(error),
                }
            }
            return Ok(existing.clone());
        }
        let started = start_eye(config, launch, clock)?;
        *eye = Some(started.clone());
        Ok(started)
    }
}

/// 起こした目を操作するハンドル。
#[derive(Clone)]
pub struct Eye {
    inner: Arc<EyeInner>,
}

impl Eye {
    /// 目から届くものを1件ずつ受け取る `Receiver`。2回目は `None`。
    pub fn updates(&self) -> Option<Receiver<EyeUpdate>> {
        self.inner
            .updates
            .lock()
            .expect("the updates lock is not poisoned")
            .take()
    }

    /// 命令を目へ送る。目が止まっていても、命令は呼び手の意図として記録する。
    ///
    /// 書くのは目を回すスレッドなので、戻った時点ではまだ書いていないことがある。
    /// 書けなければ [`EyeUpdate::Problem`] で知らせる。
    pub fn send(&self, command: Command) -> Result<(), EyeError> {
        self.inner
            .requests
            .send(Request::Command(command))
            .map_err(|_| EyeError::Stopped)?;
        self.inner.clock.notify();
        Ok(())
    }

    /// 目を止める。標準入力を閉じ、標準出力を終わりまで読んでから、子を待つ。
    pub fn stop(&self) -> Result<(), EyeError> {
        self.request(Request::Stop)
    }

    /// 止まった目を起こし直す。動いていれば誤り。
    ///
    /// 最後に送った窓と間隔の設定を送り直し、落ちた時点でセッションが開いていれば `start_session` を、
    /// 撮影していれば `start` を、それぞれ送る。[`Eye::stop`] で止めた後の `restart` はどちらも送らない。
    pub fn restart(&self) -> Result<(), EyeError> {
        self.request(Request::Restart)
    }

    /// 動いているか。
    pub fn is_running(&self) -> bool {
        self.inner.published.running.load(Ordering::Acquire)
    }

    /// 最後に起こした目のプロセス番号。
    pub fn pid(&self) -> u32 {
        self.inner.published.pid.load(Ordering::Acquire)
    }

    /// 最後に起こした目の、標準エラーのログのファイル。
    pub fn log_path(&self) -> PathBuf {
        self.inner
            .published
            .log
            .lock()
            .expect("the log lock is not poisoned")
            .clone()
    }

    /// 最後に起こした目の握手。起こし直すたびに入れ替わる。
    pub fn handshake(&self) -> Option<Handshake> {
        self.inner
            .published
            .handshake
            .lock()
            .expect("the handshake lock is not poisoned")
            .clone()
    }

    fn request(
        &self,
        request: impl FnOnce(Sender<Result<(), EyeError>>) -> Request,
    ) -> Result<(), EyeError> {
        let (reply, answer) = mpsc::channel();
        self.inner
            .requests
            .send(request(reply))
            .map_err(|_| EyeError::Stopped)?;
        self.inner.clock.notify();
        answer.recv().map_err(|_| EyeError::Stopped)?
    }
}

/// 目とそのスレッドを持つ。
struct EyeInner {
    updates: Mutex<Option<Receiver<EyeUpdate>>>,
    requests: Sender<Request>,
    supervisor: Mutex<Option<JoinHandle<()>>>,
    clock: Arc<dyn Clock>,
    published: Arc<Published>,
}

impl Drop for EyeInner {
    fn drop(&mut self) {
        let _ = self.requests.send(Request::Shutdown);
        self.clock.notify();
        if let Some(supervisor) = self
            .supervisor
            .lock()
            .expect("the supervisor lock is not poisoned")
            .take()
        {
            let _ = supervisor.join();
        }
    }
}

/// 目を回すスレッドへの依頼。
enum Request {
    Command(Command),
    Stop(Sender<Result<(), EyeError>>),
    Restart(Sender<Result<(), EyeError>>),
    Shutdown,
}

/// 目について、ほかのスレッドから読める値。
#[derive(Default)]
struct Published {
    running: AtomicBool,
    pid: AtomicU32,
    log: Mutex<PathBuf>,
    handshake: Mutex<Option<Handshake>>,
}

impl Published {
    fn live(&self, live: &Live) {
        self.running.store(true, Ordering::Release);
        self.pid.store(live.pid, Ordering::Release);
        *self.log.lock().expect("the log lock is not poisoned") = live.log.clone();
        *self
            .handshake
            .lock()
            .expect("the handshake lock is not poisoned") = Some(live.handshake.clone());
    }

    fn stopped(&self) {
        self.running.store(false, Ordering::Release);
    }
}

/// 目を起こして、[`Eye`] を作る。
fn start_eye(
    config: EyeConfig,
    launch: Arc<dyn Launch>,
    clock: Arc<dyn Clock>,
) -> Result<Eye, EyeError> {
    let data_root = config.data_root;
    let exe = resolve_exe(config.exe)?;
    let log_dir = resolve_log_dir(config.log_dir, data_root.as_deref())?;
    let (updates, update_receiver) = mpsc::channel();
    let (requests, request_receiver) = mpsc::channel();
    let published = Arc::new(Published::default());
    let live = Live::open(&exe, &log_dir, data_root.as_deref(), &*launch, &clock)?;
    published.live(&live);
    let _ = updates.send(EyeUpdate::Opened {
        handshake: live.handshake.clone(),
        pid: live.pid,
        log: live.log.clone(),
        restarted: false,
    });
    let supervisor = Supervisor {
        launch,
        exe,
        log_dir,
        data_root,
        clock: clock.clone(),
        updates,
        requests: request_receiver,
        published: published.clone(),
        live: Some(live),
        settings: Settings::default(),
        auto_restarted: false,
        auto_restarted_at: None,
    };
    let supervisor = std::thread::Builder::new()
        .name("eye-supervisor".to_string())
        .spawn(move || supervisor.run())
        .map_err(|error| EyeError::Spawn(format!("cannot start the eye supervisor: {error}")))?;
    Ok(Eye {
        inner: Arc::new(EyeInner {
            updates: Mutex::new(Some(update_receiver)),
            requests,
            supervisor: Mutex::new(Some(supervisor)),
            clock,
            published,
        }),
    })
}

/// 目の実行ファイルを決める。
fn resolve_exe(exe: Option<PathBuf>) -> Result<PathBuf, EyeError> {
    if let Some(exe) = exe {
        return Ok(exe);
    }
    let current = std::env::current_exe()
        .map_err(|error| EyeError::Spawn(format!("cannot find the app's executable: {error}")))?;
    Ok(current.with_file_name(format!("cardsim-eye{}", std::env::consts::EXE_SUFFIX)))
}

/// ログのディレクトリを決める。
/// `dir` があればそれ、無ければ `root` の下の `user/eye/logs`、どちらも無ければ環境から解くデータディレクトリの下。
fn resolve_log_dir(dir: Option<PathBuf>, root: Option<&Path>) -> Result<PathBuf, EyeError> {
    match dir {
        Some(dir) => Ok(dir),
        None => match root {
            Some(root) => Ok(DataDirs::new(root).eye_captures().join("logs")),
            None => {
                let dirs = DataDirs::from_env(None).map_err(|error| {
                    EyeError::Spawn(format!("cannot find the data directories: {error}"))
                })?;
                Ok(dirs.eye_captures().join("logs"))
            }
        },
    }
}

/// 呼び手が最後に送った設定。起こし直すときに送り直す。
#[derive(Default)]
struct Settings {
    running: bool,
    interval: Option<u64>,
    window: Option<String>,
    session: Option<SessionMode>,
    /// 呼び手が `quit` を送った。次に目が終わったら、落ちたのではなく止めたものとして扱う。
    quit: bool,
}

impl Settings {
    fn record(&mut self, command: &Command) {
        match command {
            Command::Start => self.running = true,
            Command::Stop => self.running = false,
            Command::SetInterval { ms } => self.interval = Some(*ms),
            Command::SelectWindow { title } => self.window = Some(title.clone()),
            Command::StartSession { mode } => self.session = Some(*mode),
            Command::StopSession => self.session = None,
            Command::Quit => {
                self.running = false;
                self.session = None;
                self.quit = true;
            }
            Command::Unknown { .. } => {}
        }
    }

    /// 起こし直した目に送り直す命令。窓と間隔を送り、セッションが開いていれば開き、撮影していれば始める。
    fn replay(&self) -> Vec<Command> {
        let mut commands = Vec::new();
        if let Some(ms) = self.interval {
            commands.push(Command::SetInterval { ms });
        }
        if let Some(title) = &self.window {
            commands.push(Command::SelectWindow {
                title: title.clone(),
            });
        }
        if let Some(mode) = self.session {
            commands.push(Command::StartSession { mode });
        }
        if self.running {
            commands.push(Command::Start);
        }
        commands
    }
}

/// 目のプロセス1つと、その入出力。
struct Live {
    child: Box<dyn Child>,
    stdin: Option<Box<dyn Write + Send>>,
    reader: Receiver<ReadMsg>,
    reader_thread: JoinHandle<()>,
    log_sink: Box<dyn LogSink>,
    /// この目を起こした時の時計の値。命令の封筒の時刻の起点。
    started: Duration,
    pid: u32,
    log: PathBuf,
    handshake: Handshake,
    command_seq: u64,
    link: Link,
}

impl Live {
    /// 目を起こし、最初の1行の握手を確かめる。
    fn open(
        exe: &Path,
        log_dir: &Path,
        data_root: Option<&Path>,
        launch: &dyn Launch,
        clock: &Arc<dyn Clock>,
    ) -> Result<Self, EyeError> {
        let started = clock.now();
        let Launched {
            child,
            stdin,
            stdout,
            log,
            log_sink,
            pid,
        } = launch.launch(exe, log_dir, data_root)?;
        let (reader, reader_thread) = start_reader(stdout, clock.clone());
        let Ok(first) = receive_handshake(&reader, &**clock) else {
            abort(child, stdin, log_sink, reader_thread);
            return Err(EyeError::Handshake(format!(
                "no handshake within {HANDSHAKE_TIMEOUT:?}"
            )));
        };
        let (handshake, handshake_seq) = match first {
            ReadMsg::Line { line, .. } => match &line.event {
                Event::Handshake(handshake) if handshake.protocol == PROTOCOL_VERSION => {
                    (handshake.clone(), line.envelope.seq)
                }
                Event::Handshake(handshake) => {
                    abort(child, stdin, log_sink, reader_thread);
                    return Err(EyeError::Protocol {
                        found: handshake.protocol,
                        expected: PROTOCOL_VERSION,
                    });
                }
                event => {
                    abort(child, stdin, log_sink, reader_thread);
                    return Err(EyeError::Handshake(format!(
                        "the first line is not a handshake: {event:?}"
                    )));
                }
            },
            ReadMsg::Rejected { line, error } => {
                abort(child, stdin, log_sink, reader_thread);
                return Err(EyeError::Handshake(format!(
                    "the first line is unreadable ({error}): {line}"
                )));
            }
            ReadMsg::Ended => {
                abort(child, stdin, log_sink, reader_thread);
                return Err(EyeError::Handshake(
                    "the eye closed before the handshake".to_string(),
                ));
            }
            ReadMsg::Failed(message) => {
                abort(child, stdin, log_sink, reader_thread);
                return Err(EyeError::Handshake(message));
            }
        };
        Ok(Self {
            child,
            stdin: Some(stdin),
            reader,
            reader_thread,
            log_sink,
            started,
            pid,
            log,
            handshake,
            command_seq: 0,
            link: Link::new(started, handshake_seq),
        })
    }

    /// 命令を1行書く。
    fn write(&mut self, clock: &dyn Clock, command: &Command) -> Result<(), EyeError> {
        let Some(stdin) = self.stdin.as_mut() else {
            return Err(EyeError::Stopped);
        };
        let time_ms =
            u64::try_from(clock.now().saturating_sub(self.started).as_millis()).unwrap_or(u64::MAX);
        let line = write_command(
            Envelope {
                seq: self.command_seq,
                time_ms,
            },
            command,
        );
        self.command_seq = self.command_seq.saturating_add(1);
        stdin
            .write_all(line.as_bytes())
            .and_then(|()| stdin.flush())
            .map_err(|error| EyeError::Io(format!("writing a command failed: {error}")))
    }
}

/// 握手に失敗した目を、止めて片付ける。
fn abort(
    mut child: Box<dyn Child>,
    stdin: Box<dyn Write + Send>,
    log_sink: Box<dyn LogSink>,
    reader_thread: JoinHandle<()>,
) {
    drop(stdin);
    let _ = child.kill();
    let _ = child.wait();
    let _ = reader_thread.join();
    log_sink.join();
}

/// 最初の1行を、渡された時計で [`HANDSHAKE_TIMEOUT`] まで待つ。
///
/// 読むスレッドは行を送った後に時計を起こすので、待ちはその合図でも返る。
/// 読むスレッドが終わったら、終わりとして返す。
fn receive_handshake(reader: &Receiver<ReadMsg>, clock: &dyn Clock) -> Result<ReadMsg, ()> {
    let deadline = clock.now().saturating_add(HANDSHAKE_TIMEOUT);
    loop {
        // 合図の番号は読む前に読む。読んだ後に届いた合図は `wait_until` がすぐ返す。
        let ticket = clock.ticket();
        match reader.try_recv() {
            Ok(message) => return Ok(message),
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => return Ok(ReadMsg::Ended),
        }
        if clock.now() >= deadline {
            return Err(());
        }
        clock.wait_until(ticket, deadline);
    }
}

/// 目を回すスレッド。命令と読みと時計を見る。
struct Supervisor {
    launch: Arc<dyn Launch>,
    exe: PathBuf,
    log_dir: PathBuf,
    /// 目に渡すデータのルート。起こし直すときも同じ値を渡す。
    data_root: Option<PathBuf>,
    clock: Arc<dyn Clock>,
    updates: Sender<EyeUpdate>,
    requests: Receiver<Request>,
    published: Arc<Published>,
    live: Option<Live>,
    settings: Settings,
    /// 自動で起こし直したか。真の間は、次に目が落ちても起こし直さない。
    /// 10分動いたとき、`restart`、動いている目の `stop` で偽に戻す。
    auto_restarted: bool,
    /// 自動で起こし直した目が動き始めた時刻。
    auto_restarted_at: Option<Duration>,
}

impl Supervisor {
    fn run(mut self) {
        loop {
            if self.live.is_none() {
                match self.requests.recv() {
                    Ok(request) => {
                        if !self.handle(request) {
                            break;
                        }
                    }
                    Err(_) => break,
                }
                continue;
            }
            let ticket = self.clock.ticket();
            loop {
                match self.requests.try_recv() {
                    Ok(request) => {
                        if !self.handle(request) {
                            return;
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => return,
                }
            }
            if self.live.is_none() {
                continue;
            }
            self.drain_output();
            if self.live.is_none() {
                continue;
            }
            let now = self.clock.now();
            let hang = self.live.as_ref().and_then(|live| live.link.hang(now));
            if let Some(hang) = hang {
                let reason = match hang {
                    Hang::Silent => StopReason::Silent,
                    Hang::Stuck => StopReason::Stuck,
                };
                self.lost(reason, false);
                continue;
            }
            let deadline = self
                .live
                .as_ref()
                .map_or(now, |live| live.link.next_deadline());
            self.clock.wait_until(ticket, deadline);
        }
    }

    /// 依頼を1つ扱う。スレッドを終えるなら偽。
    fn handle(&mut self, request: Request) -> bool {
        match request {
            Request::Command(command) => {
                self.command(&command);
                true
            }
            Request::Stop(reply) => {
                let result = self.stop();
                let _ = reply.send(result);
                true
            }
            Request::Restart(reply) => {
                let result = self.restart();
                let _ = reply.send(result);
                true
            }
            Request::Shutdown => {
                let _ = self.stop();
                false
            }
        }
    }

    /// 命令を書く。書けなければ、落ちたときと同じに扱う。
    ///
    /// 書く前に呼び手の意図として記録する。書けずに落ちても、`stop` の後の撮影を再開せず、
    /// `quit` の後に起こし直さないため。
    fn command(&mut self, command: &Command) {
        let now = self.clock.now();
        // 目が止まっていても、受け付けた命令は呼び手の意図として記録する。
        self.settings.record(command);
        let Some(live) = self.live.as_mut() else {
            let _ = self
                .updates
                .send(EyeUpdate::Problem(EyeError::Stopped.to_string()));
            return;
        };
        match live.write(&*self.clock, command) {
            Ok(()) => match command {
                Command::Start => live.link.arm_progress(now),
                Command::Stop | Command::Quit => live.link.disarm_progress(),
                _ => {}
            },
            Err(error) => {
                let _ = self.updates.send(EyeUpdate::Problem(error.to_string()));
                self.lost(StopReason::Lost, false);
            }
        }
    }

    /// 読んで溜まっているものを、待たずにすべて渡す。標準出力が終わっていたら、目が落ちたものとして扱う。
    fn drain_output(&mut self) {
        let Some(mut live) = self.live.take() else {
            return;
        };
        let mut ended = false;
        loop {
            match live.reader.try_recv() {
                Ok(message) => {
                    if self.forward(&mut live, message) {
                        ended = true;
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    ended = true;
                    break;
                }
            }
        }
        self.live = Some(live);
        if ended {
            self.lost(StopReason::Lost, true);
        }
    }

    /// 読んだ1件を呼び手に渡す。標準出力が終わったら真。
    fn forward(&self, live: &mut Live, message: ReadMsg) -> bool {
        match message {
            ReadMsg::Line { at, line } => {
                let missing = live.link.event(&line, at);
                let _ = self.updates.send(EyeUpdate::Event {
                    event: line.event,
                    missing,
                });
                false
            }
            ReadMsg::Rejected { line, error } => {
                let _ = self.updates.send(EyeUpdate::Rejected { line, error });
                false
            }
            ReadMsg::Ended => true,
            ReadMsg::Failed(message) => {
                let _ = self.updates.send(EyeUpdate::Problem(message));
                true
            }
        }
    }

    /// 目が落ちた。ログのありかを知らせ、続けて1回までは起こし直す。
    ///
    /// 呼び手が `quit` を送った後の終わりは、落ちたのではなく止めたものとして扱い、起こし直さない。
    fn lost(&mut self, reason: StopReason, graceful: bool) {
        let Some(live) = self.live.take() else {
            return;
        };
        let pid = live.pid;
        let log = live.log.clone();
        let quit = std::mem::take(&mut self.settings.quit);
        self.terminate(live, graceful, graceful);
        self.published.stopped();
        // 起こし直した目が十分に動いていたなら、自動の起こし直しをまた1回できる。
        if self
            .auto_restarted_at
            .is_some_and(|at| self.clock.now().saturating_sub(at) >= AUTO_RESTART_RESET)
        {
            self.auto_restarted = false;
            self.auto_restarted_at = None;
        }
        let reason = if quit { StopReason::Requested } else { reason };
        let again = !quit && !self.auto_restarted && reason != StopReason::Requested;
        let _ = self.updates.send(EyeUpdate::Stopped {
            reason,
            again,
            pid,
            log,
        });
        if again {
            self.auto_restarted = true;
            match self.open_live(true) {
                Ok(()) => self.auto_restarted_at = Some(self.clock.now()),
                Err(error) => {
                    let _ = self.updates.send(EyeUpdate::Problem(error.to_string()));
                }
            }
        }
    }

    /// 呼び手の依頼で目を止める。
    fn stop(&mut self) -> Result<(), EyeError> {
        let Some(live) = self.live.take() else {
            // 止まっている目でも、呼び手が止めたことは記録する。次の起こし直しで撮影もセッションも再開しないように。
            self.settings.running = false;
            self.settings.session = None;
            self.settings.quit = false;
            self.published.stopped();
            return Ok(());
        };
        let pid = live.pid;
        let log = live.log.clone();
        self.terminate(live, true, false);
        self.published.stopped();
        let _ = self.updates.send(EyeUpdate::Stopped {
            reason: StopReason::Requested,
            again: false,
            pid,
            log,
        });
        self.auto_restarted = false;
        self.auto_restarted_at = None;
        self.settings.running = false;
        self.settings.session = None;
        self.settings.quit = false;
        Ok(())
    }

    /// 止まった目を起こし直す。
    fn restart(&mut self) -> Result<(), EyeError> {
        if self.live.is_some() {
            return Err(EyeError::Running);
        }
        self.open_live(true)?;
        self.auto_restarted = false;
        self.auto_restarted_at = None;
        Ok(())
    }

    /// 目を起こし、最後の設定を送り直す。
    fn open_live(&mut self, restarted: bool) -> Result<(), EyeError> {
        let live = Live::open(
            &self.exe,
            &self.log_dir,
            self.data_root.as_deref(),
            &*self.launch,
            &self.clock,
        )?;
        self.published.live(&live);
        let _ = self.updates.send(EyeUpdate::Opened {
            handshake: live.handshake.clone(),
            pid: live.pid,
            log: live.log.clone(),
            restarted,
        });
        self.live = Some(live);
        let commands = self.settings.replay();
        let result = {
            let live = self.live.as_mut().expect("the live eye is set");
            let mut result = Ok(());
            for command in commands {
                if let Err(error) = live.write(&*self.clock, &command) {
                    result = Err(error);
                    break;
                }
                match command {
                    Command::Start => live.link.arm_progress(self.clock.now()),
                    Command::Stop => live.link.disarm_progress(),
                    _ => {}
                }
            }
            result
        };
        if let Err(error) = result {
            let Some(live) = self.live.take() else {
                return Err(error);
            };
            let pid = live.pid;
            let log = live.log.clone();
            self.terminate(live, false, false);
            self.published.stopped();
            let _ = self.updates.send(EyeUpdate::Stopped {
                reason: StopReason::Lost,
                again: false,
                pid,
                log,
            });
            return Err(error);
        }
        self.settings.quit = false;
        Ok(())
    }

    /// 目を片付ける。
    ///
    /// `output_ended` は、呼ぶ側がすでに標準出力の終わり（または読めない終わり）を受け取ったこと。
    /// そのときは終わりを待ち直さない。終わりを受け取った時点では、読むスレッドがまだ送り手を落としていないことがあり、
    /// 送り手が落ちても時計は起こされないので、切断を待つと終わりを取り逃がす。
    /// `graceful` なら標準入力を閉じ、そうでなければ子を止める。どちらも残りの出力を読み、呼び手へ渡す。
    /// `EXIT_TIMEOUT` を過ぎても終わらなければ止める。
    fn terminate(&mut self, mut live: Live, graceful: bool, output_ended: bool) {
        if graceful {
            live.stdin = None;
        } else if let Err(error) = live.child.kill() {
            let _ = self.updates.send(EyeUpdate::Problem(format!(
                "stopping the eye failed: {error}"
            )));
        }
        let deadline = self.clock.now().saturating_add(EXIT_TIMEOUT);
        // 子を止めたときも、止めればパイプが閉じるので、残っていた行を読んでから終わる。
        let mut ended = output_ended;
        while !ended {
            // 合図の番号は読む前に読む。読んだ後に届いた合図は `wait_until` がすぐ返す。
            let ticket = self.clock.ticket();
            loop {
                match live.reader.try_recv() {
                    Ok(message) => {
                        if self.forward(&mut live, message) {
                            ended = true;
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        ended = true;
                        break;
                    }
                }
            }
            if ended {
                break;
            }
            let now = self.clock.now();
            if now >= deadline {
                break;
            }
            self.clock.wait_until(ticket, deadline);
        }
        loop {
            let ticket = self.clock.ticket();
            match live.child.exited() {
                Ok(true) | Err(_) => break,
                Ok(false) => {}
            }
            let now = self.clock.now();
            if now >= deadline {
                if let Err(error) = live.child.kill() {
                    let _ = self.updates.send(EyeUpdate::Problem(format!(
                        "stopping the eye failed: {error}"
                    )));
                }
                break;
            }
            let slice = now.saturating_add(EXIT_POLL).min(deadline);
            self.clock.wait_until(ticket, slice);
        }
        let _ = live.child.wait();
        let _ = live.reader_thread.join();
        live.log_sink.join();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::io::{BufReader, Read};
    use std::sync::Condvar;

    use cardsim_nerve::{Heartbeat, Status, read_command, write_event};

    /// 詰まったときに落とすための待ちの上限。結果はこの長さに左右されない。
    const GUARD: Duration = Duration::from_secs(10);

    // ---- テストが進める時計 ----

    #[derive(Default)]
    struct ManualState {
        now: Duration,
        ticket: u64,
        waiting: usize,
    }

    /// テストが進めた分だけ進む時計。
    struct ManualClock {
        state: Mutex<ManualState>,
        changed: Condvar,
    }

    impl ManualClock {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                state: Mutex::new(ManualState::default()),
                changed: Condvar::new(),
            })
        }

        fn advance(&self, milliseconds: u64) {
            let mut state = self.state.lock().expect("the clock lock");
            state.now = state
                .now
                .saturating_add(Duration::from_millis(milliseconds));
            self.changed.notify_all();
        }

        /// `count` 本のスレッドが `wait_until` で待つまで待つ。
        fn wait_for_waiters(&self, count: usize, limit: Duration) -> bool {
            let state = self.state.lock().expect("the clock lock");
            let (state, _) = self
                .changed
                .wait_timeout_while(state, limit, |state| state.waiting < count)
                .expect("the clock lock");
            state.waiting >= count
        }
    }

    impl Clock for ManualClock {
        fn now(&self) -> Duration {
            self.state.lock().expect("the clock lock").now
        }

        fn ticket(&self) -> u64 {
            self.state.lock().expect("the clock lock").ticket
        }

        fn wait_until(&self, ticket: u64, at: Duration) {
            let mut state = self.state.lock().expect("the clock lock");
            if state.ticket != ticket || state.now >= at {
                return;
            }
            state.waiting += 1;
            self.changed.notify_all();
            while state.ticket == ticket && state.now < at {
                state = self.changed.wait(state).expect("the clock lock");
            }
            state.waiting -= 1;
        }

        fn notify(&self) {
            let mut state = self.state.lock().expect("the clock lock");
            state.ticket = state.ticket.wrapping_add(1);
            self.changed.notify_all();
        }
    }

    // ---- パイプの代わりの偽物 ----

    #[derive(Default)]
    struct FakeState {
        output: VecDeque<Vec<u8>>,
        eof: bool,
        killed: bool,
        exited: bool,
        stdin: Vec<u8>,
        stdin_closed: bool,
        broken_stdin: bool,
        commands: Vec<String>,
        waits: u32,
        /// 子を止めるときに、標準出力へ最後に書く行。
        on_kill: Option<String>,
    }

    /// テストが読み書きする、目のプロセスの偽物。
    struct FakeEye {
        pid: u32,
        state: Mutex<FakeState>,
        changed: Condvar,
        /// 標準入力を閉じたらプロセスが終わるか。止めるまでの待ちを試すテストは偽にする。
        exit_on_stdin_close: AtomicBool,
    }

    impl FakeEye {
        fn new(pid: u32) -> Arc<Self> {
            Arc::new(Self {
                pid,
                state: Mutex::new(FakeState::default()),
                changed: Condvar::new(),
                exit_on_stdin_close: AtomicBool::new(true),
            })
        }

        fn push(&self, text: &str) {
            let mut state = self.state.lock().expect("the fake lock");
            state.output.push_back(text.as_bytes().to_vec());
            self.changed.notify_all();
        }

        fn close_output(&self) {
            let mut state = self.state.lock().expect("the fake lock");
            state.eof = true;
            state.exited = true;
            self.changed.notify_all();
        }

        fn keep_alive_when_the_input_closes(&self) {
            self.exit_on_stdin_close.store(false, Ordering::Release);
        }

        /// これからの書き込みを失敗させる。目が先に落ちたときの入力を真似る。
        fn break_stdin(&self) {
            let mut state = self.state.lock().expect("the fake lock");
            state.broken_stdin = true;
            self.changed.notify_all();
        }

        /// 子を止めるときに、標準出力へ最後に書く行を決める。
        fn say_on_kill(&self, text: &str) {
            let mut state = self.state.lock().expect("the fake lock");
            state.on_kill = Some(text.to_string());
        }

        fn killed(&self) -> bool {
            self.state.lock().expect("the fake lock").killed
        }

        fn waits(&self) -> u32 {
            self.state.lock().expect("the fake lock").waits
        }

        fn commands(&self) -> Vec<String> {
            self.state.lock().expect("the fake lock").commands.clone()
        }

        fn wait_for_stdin_closed(&self, limit: Duration) -> bool {
            let state = self.state.lock().expect("the fake lock");
            let (state, _) = self
                .changed
                .wait_timeout_while(state, limit, |state| !state.stdin_closed)
                .expect("the fake lock");
            state.stdin_closed
        }

        fn wait_for_commands(&self, count: usize, limit: Duration) -> bool {
            let state = self.state.lock().expect("the fake lock");
            let (state, _) = self
                .changed
                .wait_timeout_while(state, limit, |state| state.commands.len() < count)
                .expect("the fake lock");
            state.commands.len() >= count
        }
    }

    /// 目へ書く標準入力。
    struct FakeStdin {
        eye: Arc<FakeEye>,
    }

    impl Write for FakeStdin {
        fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
            let mut state = self.eye.state.lock().expect("the fake lock");
            if state.broken_stdin {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::BrokenPipe,
                    "the fake input is broken",
                ));
            }
            state.stdin.extend_from_slice(buffer);
            while let Some(position) = state.stdin.iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = state.stdin.drain(..=position).collect();
                state
                    .commands
                    .push(String::from_utf8_lossy(&line).into_owned());
            }
            self.eye.changed.notify_all();
            Ok(buffer.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Drop for FakeStdin {
        fn drop(&mut self) {
            let mut state = self.eye.state.lock().expect("the fake lock");
            state.stdin_closed = true;
            if self.eye.exit_on_stdin_close.load(Ordering::Acquire) {
                // 本物は標準入力の終わりで残りを書いて終わるので、標準出力も閉じる。
                state.exited = true;
                state.eof = true;
            }
            self.eye.changed.notify_all();
        }
    }

    /// 目から読む標準出力。
    struct FakeStdout {
        eye: Arc<FakeEye>,
    }

    impl Read for FakeStdout {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            let mut state = self.eye.state.lock().expect("the fake lock");
            loop {
                if let Some(front) = state.output.front_mut() {
                    let length = front.len().min(buffer.len());
                    buffer[..length].copy_from_slice(&front[..length]);
                    front.drain(..length);
                    if front.is_empty() {
                        state.output.pop_front();
                    }
                    return Ok(length);
                }
                if state.eof {
                    return Ok(0);
                }
                state = self.eye.changed.wait(state).expect("the fake lock");
            }
        }
    }

    /// 偽物の子のプロセス。
    struct FakeChild {
        eye: Arc<FakeEye>,
    }

    impl Child for FakeChild {
        fn kill(&mut self) -> std::io::Result<()> {
            let mut state = self.eye.state.lock().expect("the fake lock");
            state.killed = true;
            if let Some(line) = state.on_kill.take() {
                state.output.push_back(line.into_bytes());
            }
            state.eof = true;
            state.exited = true;
            self.eye.changed.notify_all();
            Ok(())
        }

        fn exited(&mut self) -> std::io::Result<bool> {
            let mut state = self.eye.state.lock().expect("the fake lock");
            state.waits = state.waits.saturating_add(1);
            Ok(state.exited)
        }

        fn wait(&mut self) -> std::io::Result<()> {
            let mut state = self.eye.state.lock().expect("the fake lock");
            while !state.exited {
                state = self.eye.changed.wait(state).expect("the fake lock");
            }
            Ok(())
        }
    }

    /// 偽物の標準エラーの書き出し。写す先は無い。
    struct FakeLog;

    impl LogSink for FakeLog {
        fn join(self: Box<Self>) {}
    }

    /// 偽物の目に付けるプロセス番号。テストを並べても重ならないよう、テストのプロセス全体で共有するカウンタから振る。
    static NEXT_PID: AtomicU32 = AtomicU32::new(100);

    /// 目を起こす偽物。起こすたびに新しい [`FakeEye`] を作る。
    struct FakeLaunch {
        eyes: Mutex<Vec<Arc<FakeEye>>>,
        changed: Condvar,
        protocols: Mutex<VecDeque<u32>>,
        /// 次に起こす目の最初の1行。`None` なら何も書かない。
        first_lines: Mutex<VecDeque<Option<String>>>,
        /// 起こすたびに受け取ったデータのルートとログのディレクトリ。
        roots: Mutex<Vec<Option<PathBuf>>>,
        log_dirs: Mutex<Vec<PathBuf>>,
    }

    impl FakeLaunch {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                eyes: Mutex::new(Vec::new()),
                changed: Condvar::new(),
                protocols: Mutex::new(VecDeque::new()),
                first_lines: Mutex::new(VecDeque::new()),
                roots: Mutex::new(Vec::new()),
                log_dirs: Mutex::new(Vec::new()),
            })
        }

        fn protocol(&self, protocol: u32) {
            self.protocols
                .lock()
                .expect("the launch lock")
                .push_back(protocol);
        }

        fn first_line(&self, line: String) {
            self.first_lines
                .lock()
                .expect("the launch lock")
                .push_back(Some(line));
        }

        /// 次の目は握手を書かない。握手の待ちの上限を試すため。
        fn no_first_line(&self) {
            self.first_lines
                .lock()
                .expect("the launch lock")
                .push_back(None);
        }

        fn eyes(&self) -> Vec<Arc<FakeEye>> {
            self.eyes.lock().expect("the launch lock").clone()
        }

        fn wait_for_eyes(&self, count: usize, limit: Duration) -> bool {
            let eyes = self.eyes.lock().expect("the launch lock");
            let (eyes, _) = self
                .changed
                .wait_timeout_while(eyes, limit, |eyes| eyes.len() < count)
                .expect("the launch lock");
            eyes.len() >= count
        }

        fn last(&self) -> Arc<FakeEye> {
            self.eyes().last().expect("an eye was launched").clone()
        }

        fn roots(&self) -> Vec<Option<PathBuf>> {
            self.roots.lock().expect("the launch lock").clone()
        }

        fn log_dirs(&self) -> Vec<PathBuf> {
            self.log_dirs.lock().expect("the launch lock").clone()
        }
    }

    impl Launch for FakeLaunch {
        fn launch(
            &self,
            _exe: &Path,
            log_dir: &Path,
            data_root: Option<&Path>,
        ) -> Result<Launched, EyeError> {
            let pid = NEXT_PID.fetch_add(1, Ordering::AcqRel);
            let eye = FakeEye::new(pid);
            let protocol = self
                .protocols
                .lock()
                .expect("the launch lock")
                .pop_front()
                .unwrap_or(PROTOCOL_VERSION);
            let first = self
                .first_lines
                .lock()
                .expect("the launch lock")
                .pop_front()
                .unwrap_or_else(|| Some(handshake_line(protocol)));
            if let Some(first) = first {
                eye.push(&first);
            }
            self.eyes.lock().expect("the launch lock").push(eye.clone());
            self.changed.notify_all();
            self.roots
                .lock()
                .expect("the launch lock")
                .push(data_root.map(Path::to_path_buf));
            self.log_dirs
                .lock()
                .expect("the launch lock")
                .push(log_dir.to_path_buf());
            Ok(Launched {
                child: Box::new(FakeChild { eye: eye.clone() }),
                stdin: Box::new(FakeStdin { eye: eye.clone() }),
                stdout: Box::new(BufReader::new(FakeStdout { eye: eye.clone() })),
                log: log_dir.join(format!("cardsim-eye-{pid}.log")),
                log_sink: Box::new(FakeLog),
                pid,
            })
        }
    }

    // ---- 組み立て ----

    fn handshake_line(protocol: u32) -> String {
        write_event(
            Envelope { seq: 0, time_ms: 0 },
            &Event::Handshake(Handshake {
                protocol,
                build: "test".to_string(),
            }),
        )
    }

    fn heartbeat_line(seq: u64, processed: Option<u64>, captured: Option<u64>) -> String {
        write_event(
            Envelope { seq, time_ms: 0 },
            &Event::Heartbeat(Heartbeat {
                last_frame_ms: processed,
                last_captured_ms: captured,
            }),
        )
    }

    fn status_line(seq: u64, status: Status) -> String {
        write_event(Envelope { seq, time_ms: 0 }, &Event::Status(status))
    }

    fn config() -> EyeConfig {
        EyeConfig {
            exe: Some(PathBuf::from("cardsim-eye.exe")),
            log_dir: Some(PathBuf::from("logs")),
            data_root: None,
        }
    }

    struct Running {
        port: EyePort,
        eye: Eye,
        updates: Receiver<EyeUpdate>,
        launch: Arc<FakeLaunch>,
        clock: Arc<ManualClock>,
    }

    fn start(launch: Arc<FakeLaunch>, clock: Arc<ManualClock>) -> Running {
        let port = EyePort::new();
        let eye = port
            .start_with(config(), launch.clone(), clock.clone())
            .expect("the fake eye starts");
        let updates = eye.updates().expect("the updates are not taken");
        Running {
            port,
            eye,
            updates,
            launch,
            clock,
        }
    }

    fn start_default() -> Running {
        start(FakeLaunch::new(), ManualClock::new())
    }

    fn next(updates: &Receiver<EyeUpdate>) -> EyeUpdate {
        updates.recv_timeout(GUARD).expect("an update arrives")
    }

    fn open(updates: &Receiver<EyeUpdate>) {
        match next(updates) {
            EyeUpdate::Opened {
                restarted: false,
                handshake,
                ..
            } => assert_eq!(handshake.protocol, PROTOCOL_VERSION),
            other => panic!("the first update is not Opened: {other:?}"),
        }
    }

    /// `port` のロックが別のスレッドに持たれるまで待つ。`start` が起こし直しの返事を待っていることの目印。
    fn wait_until_the_port_is_busy(port: &EyePort, limit: Duration) {
        let deadline = std::time::Instant::now() + limit;
        while port.eye.try_lock().is_ok() {
            assert!(
                std::time::Instant::now() < deadline,
                "the port is not held by the starting thread"
            );
            std::thread::yield_now();
        }
    }

    fn command(line: &str) -> Command {
        read_command(line)
            .expect("a written command line is readable")
            .command
    }

    /// 起こし直すときに送り直す設定を送る。
    fn send_settings(eye: &Eye) {
        eye.send(Command::SetInterval { ms: 250 })
            .expect("set_interval is sent");
        eye.send(Command::SelectWindow {
            title: "Game".to_string(),
        })
        .expect("select_window is sent");
        eye.send(Command::StartSession {
            mode: SessionMode::Changes,
        })
        .expect("start_session is sent");
        eye.send(Command::Start).expect("start is sent");
    }

    /// 送り直す設定の命令。順も見る。
    fn settings_commands() -> Vec<Command> {
        vec![
            Command::SetInterval { ms: 250 },
            Command::SelectWindow {
                title: "Game".to_string(),
            },
            Command::StartSession {
                mode: SessionMode::Changes,
            },
            Command::Start,
        ]
    }

    /// データのルートを、目を起こす [`Launch`] へ渡し、ログの既定をその下から解く。
    #[test]
    fn a_data_root_reaches_the_launch_and_the_log_directory() {
        let launch = FakeLaunch::new();
        let clock = ManualClock::new();
        let port = EyePort::new();
        let root = PathBuf::from("data-root");
        let eye = port
            .start_with(
                EyeConfig {
                    exe: Some(PathBuf::from("cardsim-eye.exe")),
                    log_dir: None,
                    data_root: Some(root.clone()),
                },
                launch.clone(),
                clock,
            )
            .expect("the fake eye starts");
        let updates = eye.updates().expect("the updates are not taken");
        match next(&updates) {
            EyeUpdate::Opened { .. } => {}
            other => panic!("the first update is not Opened: {other:?}"),
        }
        assert_eq!(launch.roots(), vec![Some(root.clone())]);
        assert_eq!(
            launch.log_dirs(),
            vec![root.join("user").join("eye").join("logs")]
        );
        eye.stop().expect("the eye stops");
    }

    // ---- テスト ----

    /// 最初の1行が握手でなければ、目を止めて誤りにする。
    #[test]
    fn the_first_line_must_be_the_handshake() {
        let launch = FakeLaunch::new();
        launch.first_line(heartbeat_line(0, None, None));
        let clock = ManualClock::new();
        let port = EyePort::new();
        let error = port
            .start_with(config(), launch.clone(), clock)
            .err()
            .expect("a line that is not a handshake is an error");
        assert!(matches!(error, EyeError::Handshake(_)), "{error:?}");
        assert!(launch.last().killed());
    }

    /// 約束の版が違えば目を止め、命令を1つも送らない。
    #[test]
    fn a_different_protocol_stops_the_eye_before_commands() {
        let launch = FakeLaunch::new();
        launch.protocol(PROTOCOL_VERSION.saturating_add(1));
        let clock = ManualClock::new();
        let port = EyePort::new();
        let error = port
            .start_with(config(), launch.clone(), clock)
            .err()
            .expect("a different protocol is an error");
        assert_eq!(
            error,
            EyeError::Protocol {
                found: PROTOCOL_VERSION.saturating_add(1),
                expected: PROTOCOL_VERSION,
            }
        );
        let fake = launch.last();
        assert!(fake.killed());
        assert!(fake.commands().is_empty());
    }

    /// 握手を書かない目は、渡された時計の [`HANDSHAKE_TIMEOUT`] で誤りにし、目を止める。
    #[test]
    fn a_missing_handshake_times_out_with_the_clock() {
        let launch = FakeLaunch::new();
        launch.no_first_line();
        let clock = ManualClock::new();
        let (done, result) = mpsc::channel();
        {
            let launch = launch.clone();
            let clock = clock.clone();
            std::thread::spawn(move || {
                let port = EyePort::new();
                let _ = done.send(port.start_with(config(), launch, clock).map(|_| ()));
            });
        }
        assert!(clock.wait_for_waiters(1, GUARD));
        let milliseconds = u64::try_from(HANDSHAKE_TIMEOUT.as_millis())
            .expect("the handshake timeout fits in milliseconds");
        clock.advance(milliseconds);
        let error = result
            .recv_timeout(GUARD)
            .expect("start returns after the handshake timeout")
            .expect_err("a missing handshake is an error");
        assert!(matches!(error, EyeError::Handshake(_)), "{error:?}");
        assert!(launch.last().killed());
    }

    /// 連番の欠けを数えて、呼び手に渡す。
    #[test]
    fn the_updates_report_missing_sequence_numbers() {
        let running = start_default();
        open(&running.updates);
        let fake = running.launch.last();
        fake.push(&heartbeat_line(2, None, None));
        match next(&running.updates) {
            EyeUpdate::Event {
                event: Event::Heartbeat(_),
                missing,
            } => assert_eq!(missing, 1),
            other => panic!("the update is not a heartbeat: {other:?}"),
        }
        fake.push(&heartbeat_line(5, None, None));
        match next(&running.updates) {
            EyeUpdate::Event {
                event: Event::Heartbeat(_),
                missing,
            } => assert_eq!(missing, 2),
            other => panic!("the update is not a heartbeat: {other:?}"),
        }
    }

    /// 読めない行は誤りとして渡し、読みは止めない。
    #[test]
    fn an_unreadable_line_is_reported_and_reading_continues() {
        let running = start_default();
        open(&running.updates);
        let fake = running.launch.last();
        fake.push("this is not a line\n");
        match next(&running.updates) {
            EyeUpdate::Rejected { line, .. } => assert!(line.contains("this is not a line")),
            other => panic!("the update is not a rejected line: {other:?}"),
        }
        fake.push(&heartbeat_line(1, Some(10), Some(10)));
        match next(&running.updates) {
            EyeUpdate::Event {
                event: Event::Heartbeat(_),
                ..
            } => {}
            other => panic!("reading did not continue: {other:?}"),
        }
    }

    /// 呼び手が読むのが遅れても、印と状態を捨てない。
    #[test]
    fn the_caller_can_read_late_without_losing_lines() {
        const COUNT: u64 = 1000;
        let running = start_default();
        open(&running.updates);
        let fake = running.launch.last();
        // 呼び手はまだ1件も読まない。読むのは全部積んだ後。
        for seq in 1..=COUNT {
            if seq % 2 == 0 {
                fake.push(&status_line(seq, Status::ScreenCopied));
            } else {
                fake.push(&heartbeat_line(seq, Some(seq), Some(seq)));
            }
        }
        for seq in 1..=COUNT {
            match next(&running.updates) {
                EyeUpdate::Event { event, missing } => {
                    assert_eq!(missing, 0, "the line {seq} is dropped");
                    if seq % 2 == 0 {
                        assert_eq!(event, Event::Status(Status::ScreenCopied));
                    } else {
                        match event {
                            Event::Heartbeat(Heartbeat {
                                last_frame_ms: Some(frame),
                                ..
                            }) => assert_eq!(frame, seq),
                            other => panic!("the heartbeat at {seq} is wrong: {other:?}"),
                        }
                    }
                }
                other => panic!("the update at {seq} is not an event: {other:?}"),
            }
        }
    }

    /// 印が10秒来なければ止まり、1回だけ起こし直す。続けて落ちたら止めたままにする。
    #[test]
    fn a_silent_eye_is_stopped_and_restarted_once() {
        let running = start_default();
        open(&running.updates);
        let first = running.eye.pid();
        running.clock.advance(10_000);
        match next(&running.updates) {
            EyeUpdate::Stopped {
                reason: StopReason::Silent,
                again: true,
                pid,
                ..
            } => assert_eq!(pid, first),
            other => panic!("the first stop is not the silent one: {other:?}"),
        }
        match next(&running.updates) {
            EyeUpdate::Opened {
                restarted: true,
                pid,
                ..
            } => assert_ne!(pid, first),
            other => panic!("the eye is not restarted: {other:?}"),
        }
        assert_eq!(running.launch.eyes().len(), 2);
        assert!(running.launch.eyes()[0].killed());
        running.clock.advance(10_000);
        match next(&running.updates) {
            EyeUpdate::Stopped {
                reason: StopReason::Silent,
                again: false,
                ..
            } => {}
            other => panic!("the second stop is not final: {other:?}"),
        }
        assert_eq!(running.launch.eyes().len(), 2);
    }

    /// 印は来ても、撮れたフレームが処理されないまま30秒たてば、止める。
    #[test]
    fn a_stalled_reader_is_stopped() {
        let running = start_default();
        open(&running.updates);
        running.eye.send(Command::Start).expect("start is sent");
        let fake = running.launch.last();
        assert!(fake.wait_for_commands(1, GUARD));
        let mut seq = 1;
        fake.push(&heartbeat_line(seq, Some(100), Some(200)));
        seq += 1;
        let _ = next(&running.updates);
        for _ in 0..3 {
            running.clock.advance(9_000);
            fake.push(&heartbeat_line(seq, Some(100), Some(200)));
            seq += 1;
            match next(&running.updates) {
                EyeUpdate::Event {
                    event: Event::Heartbeat(_),
                    ..
                } => {}
                other => panic!("the heartbeat is not delivered: {other:?}"),
            }
        }
        running.clock.advance(3_000);
        match next(&running.updates) {
            EyeUpdate::Stopped {
                reason: StopReason::Stuck,
                again: true,
                ..
            } => {}
            other => panic!("the stop is not the stalled reader: {other:?}"),
        }
    }

    /// 固まった目の子を止めた後も、パイプに残っていた行を呼び手へ渡す。
    #[test]
    fn a_stuck_eye_delivers_the_lines_left_in_the_pipe() {
        let running = start_default();
        open(&running.updates);
        running.eye.send(Command::Start).expect("start is sent");
        let fake = running.launch.last();
        assert!(fake.wait_for_commands(1, GUARD));
        let mut seq = 1;
        fake.push(&heartbeat_line(seq, Some(100), Some(200)));
        seq += 1;
        let _ = next(&running.updates);
        for _ in 0..3 {
            running.clock.advance(9_000);
            fake.push(&heartbeat_line(seq, Some(100), Some(200)));
            seq += 1;
            match next(&running.updates) {
                EyeUpdate::Event {
                    event: Event::Heartbeat(_),
                    ..
                } => {}
                other => panic!("the heartbeat is not delivered: {other:?}"),
            }
        }
        fake.say_on_kill(&status_line(100, Status::ScreenCopied));
        running.clock.advance(3_000);
        match next(&running.updates) {
            EyeUpdate::Event {
                event: Event::Status(Status::ScreenCopied),
                ..
            } => {}
            other => panic!("the line left in the pipe is not delivered: {other:?}"),
        }
        match next(&running.updates) {
            EyeUpdate::Stopped {
                reason: StopReason::Stuck,
                again: true,
                ..
            } => {}
            other => panic!("the stop is not the stalled reader: {other:?}"),
        }
    }

    /// フレームが撮れていない間は、印だけが来ていても読みの停滞と数えない。
    #[test]
    fn heartbeats_without_a_captured_frame_do_not_stall() {
        let running = start_default();
        open(&running.updates);
        running.eye.send(Command::Start).expect("start is sent");
        let fake = running.launch.last();
        assert!(fake.wait_for_commands(1, GUARD));
        // 処理の停滞の期限（30秒）の2倍を過ぎるまで、印だけを送る。
        for seq in (1u64..).take(7) {
            running.clock.advance(9_000);
            fake.push(&heartbeat_line(seq, None, None));
            match next(&running.updates) {
                EyeUpdate::Event {
                    event: Event::Heartbeat(_),
                    ..
                } => {}
                other => panic!("the heartbeat is not delivered: {other:?}"),
            }
        }
        assert!(
            running.updates.try_recv().is_err(),
            "a window without frames is not a stalled reader"
        );
    }

    /// 止めるときは、標準入力を閉じ、標準出力を終わりまで読んでから、子を待つ。
    #[test]
    fn the_stop_order_is_close_input_drain_output_then_wait() {
        let running = start_default();
        open(&running.updates);
        let fake = running.launch.last();
        // 標準入力の終わりで終わらず、最後の行を書いてから標準出力を閉じる。
        fake.keep_alive_when_the_input_closes();
        let stopper = {
            let eye = running.eye.clone();
            std::thread::spawn(move || eye.stop())
        };
        assert!(fake.wait_for_stdin_closed(GUARD));
        assert_eq!(
            fake.waits(),
            0,
            "the child is waited for before the output ends"
        );
        fake.push(&status_line(1, Status::ScreenCopied));
        fake.close_output();
        stopper
            .join()
            .expect("the stopping thread finishes")
            .expect("the eye stops");
        let mut seen = Vec::new();
        while let Ok(update) = running.updates.try_recv() {
            seen.push(update);
        }
        assert!(
            matches!(
                seen.first(),
                Some(EyeUpdate::Event {
                    event: Event::Status(Status::ScreenCopied),
                    ..
                })
            ),
            "the last line is read before the stop: {seen:?}"
        );
        assert!(
            matches!(
                seen.last(),
                Some(EyeUpdate::Stopped {
                    reason: StopReason::Requested,
                    ..
                })
            ),
            "the stop comes after the reading: {seen:?}"
        );
    }

    /// 待っても終わらなければ、目を止める。
    #[test]
    fn a_stop_that_times_out_kills_the_eye() {
        let running = start_default();
        open(&running.updates);
        let fake = running.launch.last();
        fake.keep_alive_when_the_input_closes();
        let stopper = {
            let eye = running.eye.clone();
            std::thread::spawn(move || eye.stop())
        };
        assert!(fake.wait_for_stdin_closed(GUARD));
        assert!(!fake.killed());
        // 止める側が期限を決めて待ちに入るまで待つ。時計を先に進めると、期限の起点がずれる。
        assert!(running.clock.wait_for_waiters(1, GUARD));
        running.clock.advance(5_000);
        if !fake.killed() {
            running.clock.advance(5_000);
        }
        stopper
            .join()
            .expect("the stopping thread finishes")
            .expect("the eye stops");
        assert!(fake.killed());
        match next(&running.updates) {
            EyeUpdate::Stopped {
                reason: StopReason::Requested,
                ..
            } => {}
            other => panic!("the stop is not the requested one: {other:?}"),
        }
    }

    /// 呼び手が `quit` を送って目が終わっても、落ちたのではなく止めたものとして扱う。
    #[test]
    fn a_quit_by_the_caller_is_not_restarted() {
        let running = start_default();
        open(&running.updates);
        let fake = running.launch.last();
        running.eye.send(Command::Quit).expect("quit is sent");
        assert!(fake.wait_for_commands(1, GUARD));
        fake.close_output();
        match next(&running.updates) {
            EyeUpdate::Stopped {
                reason: StopReason::Requested,
                again: false,
                ..
            } => {}
            other => panic!("the quit is not a requested stop: {other:?}"),
        }
        assert_eq!(running.launch.eyes().len(), 1);
        assert!(!running.eye.is_running());
        assert!(
            running.updates.try_recv().is_err(),
            "the eye is restarted after quit"
        );
    }

    /// 2つ目を起こそうとしても、目は1つで同じものを返す。
    #[test]
    fn one_port_returns_the_same_eye() {
        let launch = FakeLaunch::new();
        let clock = ManualClock::new();
        let port = EyePort::new();
        let first = port
            .start_with(config(), launch.clone(), clock.clone())
            .expect("the first eye starts");
        let second = port
            .start_with(config(), launch.clone(), clock)
            .expect("the same eye is returned");
        assert_eq!(first.pid(), second.pid());
        assert_eq!(launch.last().pid, first.pid());
        assert_eq!(launch.eyes().len(), 1);
    }

    /// 止まった目に `start` を呼ぶと、同じ目を起こし直す。
    #[test]
    fn starting_a_stopped_eye_restarts_it() {
        let launch = FakeLaunch::new();
        let clock = ManualClock::new();
        let port = EyePort::new();
        let first = port
            .start_with(config(), launch.clone(), clock.clone())
            .expect("the first eye starts");
        let updates = first.updates().expect("the updates are not taken");
        open(&updates);
        let first_pid = first.pid();
        first.stop().expect("the eye stops");
        match next(&updates) {
            EyeUpdate::Stopped {
                reason: StopReason::Requested,
                ..
            } => {}
            other => panic!("the stop is not the requested one: {other:?}"),
        }
        assert!(!first.is_running());
        let second = port
            .start_with(config(), launch.clone(), clock)
            .expect("the stopped eye restarts");
        assert!(second.is_running());
        assert_ne!(second.pid(), first_pid);
        assert_eq!(first.pid(), second.pid());
        assert_eq!(launch.eyes().len(), 2);
        match next(&updates) {
            EyeUpdate::Opened {
                restarted: true,
                pid,
                ..
            } => assert_eq!(pid, second.pid()),
            other => panic!("the restart is not Opened: {other:?}"),
        }
    }

    /// 自動の起こし直しの最中に `start` を呼ぶと、済むのを待って同じ目を返す。
    #[test]
    fn starting_during_the_automatic_restart_returns_the_same_eye() {
        let running = start_default();
        let first_pid = match next(&running.updates) {
            EyeUpdate::Opened {
                pid,
                restarted: false,
                ..
            } => pid,
            other => panic!("the first update is not Opened: {other:?}"),
        };
        send_settings(&running.eye);
        let first = running.launch.last();
        assert!(first.wait_for_commands(4, GUARD));
        // 自動の起こし直しの握手を止めておく。
        running.launch.no_first_line();
        first.close_output();
        match next(&running.updates) {
            EyeUpdate::Stopped {
                reason: StopReason::Lost,
                again: true,
                ..
            } => {}
            other => panic!("the stop is not the lost one: {other:?}"),
        }
        assert!(
            running.launch.wait_for_eyes(2, GUARD),
            "the automatic restart launches a second eye"
        );
        let started = std::thread::scope(|scope| {
            let handle = scope.spawn(|| {
                running
                    .port
                    .start_with(config(), running.launch.clone(), running.clock.clone())
            });
            wait_until_the_port_is_busy(&running.port, GUARD);
            running
                .launch
                .last()
                .push(&handshake_line(PROTOCOL_VERSION));
            handle
                .join()
                .expect("the starting thread finishes")
                .expect("start returns the restarting eye")
        });
        assert!(started.is_running());
        assert_eq!(started.pid(), running.eye.pid());
        assert_ne!(started.pid(), first_pid);
        assert_eq!(running.launch.eyes().len(), 2);
    }

    /// 呼び手が止めた目の `restart` は、窓と間隔だけを送り、撮影を始めない。
    #[test]
    fn a_restart_after_a_caller_stop_does_not_start_the_session() {
        let running = start_default();
        open(&running.updates);
        send_settings(&running.eye);
        let first = running.launch.last();
        assert!(first.wait_for_commands(4, GUARD));
        running.eye.stop().expect("the eye stops");
        match next(&running.updates) {
            EyeUpdate::Stopped {
                reason: StopReason::Requested,
                ..
            } => {}
            other => panic!("the stop is not the requested one: {other:?}"),
        }
        assert!(!running.eye.is_running());
        running.eye.restart().expect("the stopped eye restarts");
        match next(&running.updates) {
            EyeUpdate::Opened {
                restarted: true, ..
            } => {}
            other => panic!("the restart does not open an eye: {other:?}"),
        }
        let second = running.launch.last();
        assert!(second.wait_for_commands(2, GUARD));
        assert_eq!(
            second
                .commands()
                .iter()
                .map(|line| command(line))
                .collect::<Vec<_>>(),
            vec![
                Command::SetInterval { ms: 250 },
                Command::SelectWindow {
                    title: "Game".to_string()
                },
            ]
        );
        assert!(running.eye.is_running());
        assert_eq!(running.launch.eyes().len(), 2);
    }

    /// 呼び手の `stop` が書けずに目が落ちても、起こし直した目で撮影を始めない。
    #[test]
    fn a_stop_that_cannot_be_written_does_not_restart_the_capture() {
        let running = start_default();
        open(&running.updates);
        send_settings(&running.eye);
        let first = running.launch.last();
        assert!(first.wait_for_commands(4, GUARD));
        first.break_stdin();
        first.say_on_kill(&status_line(100, Status::ScreenCopied));
        running.eye.send(Command::Stop).expect("stop is accepted");
        match next(&running.updates) {
            EyeUpdate::Problem(_) => {}
            other => panic!("the write error is not reported: {other:?}"),
        }
        match next(&running.updates) {
            EyeUpdate::Event {
                event: Event::Status(Status::ScreenCopied),
                ..
            } => {}
            other => panic!("the line left in the pipe is not delivered: {other:?}"),
        }
        match next(&running.updates) {
            EyeUpdate::Stopped {
                reason: StopReason::Lost,
                again: true,
                ..
            } => {}
            other => panic!("the lost eye is not restarted: {other:?}"),
        }
        match next(&running.updates) {
            EyeUpdate::Opened {
                restarted: true, ..
            } => {}
            other => panic!("the restart does not open an eye: {other:?}"),
        }
        let second = running.launch.last();
        assert!(second.wait_for_commands(3, GUARD));
        assert_eq!(
            second
                .commands()
                .iter()
                .map(|line| command(line))
                .collect::<Vec<_>>(),
            vec![
                Command::SetInterval { ms: 250 },
                Command::SelectWindow {
                    title: "Game".to_string()
                },
                Command::StartSession {
                    mode: SessionMode::Changes
                },
            ]
        );
        assert_eq!(running.launch.eyes().len(), 2);
    }

    /// 呼び手の `quit` が書けずに目が落ちても、起こし直さない。
    #[test]
    fn a_quit_that_cannot_be_written_is_not_restarted() {
        let running = start_default();
        open(&running.updates);
        let fake = running.launch.last();
        fake.break_stdin();
        running.eye.send(Command::Quit).expect("quit is accepted");
        match next(&running.updates) {
            EyeUpdate::Problem(_) => {}
            other => panic!("the write error is not reported: {other:?}"),
        }
        match next(&running.updates) {
            EyeUpdate::Stopped {
                reason: StopReason::Requested,
                again: false,
                ..
            } => {}
            other => panic!("the failed quit is not a requested stop: {other:?}"),
        }
        assert_eq!(running.launch.eyes().len(), 1);
        assert!(!running.eye.is_running());
        assert!(running.updates.try_recv().is_err());
    }

    /// 自動で起こし直した目が10分動いた後に落ちたら、もう一度だけ起こし直す。
    #[test]
    fn an_automatic_restart_that_ran_long_enough_restarts_again() {
        let running = start_default();
        open(&running.updates);
        running.launch.last().close_output();
        match next(&running.updates) {
            EyeUpdate::Stopped {
                reason: StopReason::Lost,
                again: true,
                ..
            } => {}
            other => panic!("the first stop is not restartable: {other:?}"),
        }
        match next(&running.updates) {
            EyeUpdate::Opened {
                restarted: true, ..
            } => {}
            other => panic!("the first restart does not open an eye: {other:?}"),
        }
        let second = running.launch.last();
        // 10分（600秒）を過ぎるまで、印で生かす。
        for seq in 1u64..=68 {
            running.clock.advance(9_000);
            second.push(&heartbeat_line(seq, Some(seq), Some(seq)));
            match next(&running.updates) {
                EyeUpdate::Event {
                    event: Event::Heartbeat(_),
                    ..
                } => {}
                other => panic!("the heartbeat is not delivered: {other:?}"),
            }
        }
        second.close_output();
        match next(&running.updates) {
            EyeUpdate::Stopped {
                reason: StopReason::Lost,
                again: true,
                ..
            } => {}
            other => panic!("the long-running eye is not restarted: {other:?}"),
        }
        match next(&running.updates) {
            EyeUpdate::Opened {
                restarted: true, ..
            } => {}
            other => panic!("the second restart does not open an eye: {other:?}"),
        }
        assert_eq!(running.launch.eyes().len(), 3);
    }

    /// 自動で起こし直した目が10分たつ前に落ちたら、そこで止めたままにする。
    #[test]
    fn an_automatic_restart_that_dies_before_the_limit_is_not_restarted_again() {
        let running = start_default();
        open(&running.updates);
        running.launch.last().close_output();
        match next(&running.updates) {
            EyeUpdate::Stopped { again: true, .. } => {}
            other => panic!("the first stop is not restartable: {other:?}"),
        }
        match next(&running.updates) {
            EyeUpdate::Opened {
                restarted: true, ..
            } => {}
            other => panic!("the first restart does not open an eye: {other:?}"),
        }
        let second = running.launch.last();
        running.clock.advance(9_000);
        second.push(&heartbeat_line(1, Some(1), Some(1)));
        match next(&running.updates) {
            EyeUpdate::Event {
                event: Event::Heartbeat(_),
                ..
            } => {}
            other => panic!("the heartbeat is not delivered: {other:?}"),
        }
        second.close_output();
        match next(&running.updates) {
            EyeUpdate::Stopped {
                reason: StopReason::Lost,
                again: false,
                ..
            } => {}
            other => panic!("the second stop is not final: {other:?}"),
        }
        assert_eq!(running.launch.eyes().len(), 2);
        assert!(running.updates.try_recv().is_err());
    }

    /// 落ちたら、最後に送った設定を送り直してから始める。止まった目のログのありかも知らせる。
    #[test]
    fn a_lost_eye_is_restarted_with_the_last_settings() {
        let running = start_default();
        let (first_pid, opened_log) = match next(&running.updates) {
            EyeUpdate::Opened {
                pid,
                log,
                restarted: false,
                ..
            } => (pid, log),
            other => panic!("the first update is not Opened: {other:?}"),
        };
        send_settings(&running.eye);
        let first = running.launch.last();
        assert!(first.wait_for_commands(4, GUARD));
        first.close_output();
        match next(&running.updates) {
            EyeUpdate::Stopped {
                reason: StopReason::Lost,
                again: true,
                pid,
                log,
            } => {
                assert_eq!(pid, first_pid);
                assert_eq!(log, opened_log);
                assert_eq!(
                    log,
                    PathBuf::from("logs").join(format!("cardsim-eye-{first_pid}.log"))
                );
            }
            other => panic!("the stop is not the lost one: {other:?}"),
        }
        match next(&running.updates) {
            EyeUpdate::Opened {
                restarted: true,
                pid,
                ..
            } => assert_ne!(pid, first_pid),
            other => panic!("the eye is not restarted: {other:?}"),
        }
        let second = running.launch.last();
        assert!(second.wait_for_commands(4, GUARD));
        assert_eq!(
            second
                .commands()
                .iter()
                .map(|line| command(line))
                .collect::<Vec<_>>(),
            settings_commands()
        );
    }

    /// 自動の起こし直しを使い切った後でも、呼び手は起こし直せる。設定は送り直す。
    #[test]
    fn an_explicit_restart_replays_the_last_settings() {
        let running = start_default();
        open(&running.updates);
        send_settings(&running.eye);
        let first = running.launch.last();
        assert!(first.wait_for_commands(4, GUARD));
        first.close_output();
        match next(&running.updates) {
            EyeUpdate::Stopped { again: true, .. } => {}
            other => panic!("the first stop is not restartable: {other:?}"),
        }
        match next(&running.updates) {
            EyeUpdate::Opened {
                restarted: true, ..
            } => {}
            other => panic!("the eye is not restarted: {other:?}"),
        }
        let second = running.launch.last();
        second.close_output();
        match next(&running.updates) {
            EyeUpdate::Stopped { again: false, .. } => {}
            other => panic!("the second stop is not final: {other:?}"),
        }
        assert_eq!(running.launch.eyes().len(), 2);
        assert!(!running.eye.is_running());
        running.eye.restart().expect("the eye restarts");
        assert!(running.eye.is_running());
        match next(&running.updates) {
            EyeUpdate::Opened {
                restarted: true,
                pid,
                ..
            } => assert_eq!(pid, running.eye.pid()),
            other => panic!("the explicit restart is not Opened: {other:?}"),
        }
        let third = running.launch.last();
        assert!(third.wait_for_commands(4, GUARD));
        assert_eq!(
            third
                .commands()
                .iter()
                .map(|line| command(line))
                .collect::<Vec<_>>(),
            settings_commands()
        );
        assert_eq!(running.launch.eyes().len(), 3);
    }

    /// 止まっている目に呼び手が `Eye::stop` を呼んでから起こし直しても、撮影を始めない。
    #[test]
    fn a_stop_on_a_stopped_eye_keeps_the_restart_from_starting_the_session() {
        let running = start_default();
        open(&running.updates);
        send_settings(&running.eye);
        let first = running.launch.last();
        assert!(first.wait_for_commands(4, GUARD));
        first.close_output();
        match next(&running.updates) {
            EyeUpdate::Stopped { again: true, .. } => {}
            other => panic!("the first stop is not restartable: {other:?}"),
        }
        match next(&running.updates) {
            EyeUpdate::Opened {
                restarted: true, ..
            } => {}
            other => panic!("the eye is not restarted: {other:?}"),
        }
        let second = running.launch.last();
        assert!(second.wait_for_commands(4, GUARD));
        second.close_output();
        match next(&running.updates) {
            EyeUpdate::Stopped { again: false, .. } => {}
            other => panic!("the second stop is not final: {other:?}"),
        }
        running.eye.stop().expect("stopping a stopped eye is fine");
        running.eye.restart().expect("the eye restarts");
        match next(&running.updates) {
            EyeUpdate::Opened {
                restarted: true, ..
            } => {}
            other => panic!("the restart does not open an eye: {other:?}"),
        }
        let third = running.launch.last();
        assert!(third.wait_for_commands(2, GUARD));
        assert_eq!(
            third
                .commands()
                .iter()
                .map(|line| command(line))
                .collect::<Vec<_>>(),
            vec![
                Command::SetInterval { ms: 250 },
                Command::SelectWindow {
                    title: "Game".to_string()
                },
            ]
        );
    }

    /// 呼び手が `Eye::stop` で閉じたセッションは、起こし直しても開き直さない。
    #[test]
    fn a_session_closed_by_stop_is_not_reopened_by_a_restart() {
        let running = start_default();
        open(&running.updates);
        running
            .eye
            .send(Command::StartSession {
                mode: SessionMode::Changes,
            })
            .expect("start_session is sent");
        running.eye.send(Command::Start).expect("start is sent");
        let first = running.launch.last();
        assert!(first.wait_for_commands(2, GUARD));
        running.eye.stop().expect("the eye stops");
        match next(&running.updates) {
            EyeUpdate::Stopped {
                reason: StopReason::Requested,
                ..
            } => {}
            other => panic!("the stop is not the requested one: {other:?}"),
        }
        running.eye.restart().expect("the stopped eye restarts");
        match next(&running.updates) {
            EyeUpdate::Opened {
                restarted: true, ..
            } => {}
            other => panic!("the restart does not open an eye: {other:?}"),
        }
        let second = running.launch.last();
        // セッションも撮影も閉じたので、送り直す命令は無い。
        assert!(second.commands().is_empty());
        running.eye.send(Command::Start).expect("start is sent");
        assert!(second.wait_for_commands(1, GUARD));
        second.close_output();
        match next(&running.updates) {
            EyeUpdate::Stopped { again: true, .. } => {}
            other => panic!("the lost eye is not restarted: {other:?}"),
        }
        match next(&running.updates) {
            EyeUpdate::Opened {
                restarted: true, ..
            } => {}
            other => panic!("the eye is not restarted: {other:?}"),
        }
        let third = running.launch.last();
        assert!(third.wait_for_commands(1, GUARD));
        assert_eq!(
            third
                .commands()
                .iter()
                .map(|line| command(line))
                .collect::<Vec<_>>(),
            vec![Command::Start]
        );
    }

    /// 撮影だけを止めて目が落ちたら、セッションは開いたまま送り直し、撮影は始めない。
    #[test]
    fn a_lost_eye_after_a_capture_stop_reopens_the_session_but_not_the_capture() {
        let running = start_default();
        open(&running.updates);
        running
            .eye
            .send(Command::StartSession {
                mode: SessionMode::Changes,
            })
            .expect("start_session is sent");
        running.eye.send(Command::Start).expect("start is sent");
        let first = running.launch.last();
        assert!(first.wait_for_commands(2, GUARD));
        running.eye.send(Command::Stop).expect("stop is sent");
        assert!(first.wait_for_commands(3, GUARD));
        first.close_output();
        match next(&running.updates) {
            EyeUpdate::Stopped {
                reason: StopReason::Lost,
                again: true,
                ..
            } => {}
            other => panic!("the lost eye is not restarted: {other:?}"),
        }
        match next(&running.updates) {
            EyeUpdate::Opened {
                restarted: true, ..
            } => {}
            other => panic!("the eye is not restarted: {other:?}"),
        }
        let second = running.launch.last();
        assert!(second.wait_for_commands(1, GUARD));
        assert_eq!(
            second
                .commands()
                .iter()
                .map(|line| command(line))
                .collect::<Vec<_>>(),
            vec![Command::StartSession {
                mode: SessionMode::Changes
            }]
        );
    }

    /// 止まった目に `send(Command::Stop)` しても、その意図で次の起こし直しは撮影を始めない。
    #[test]
    fn a_stop_sent_to_a_stopped_eye_keeps_the_restart_from_starting_the_capture() {
        let running = start_default();
        open(&running.updates);
        send_settings(&running.eye);
        let first = running.launch.last();
        assert!(first.wait_for_commands(4, GUARD));
        first.close_output();
        match next(&running.updates) {
            EyeUpdate::Stopped { again: true, .. } => {}
            other => panic!("the first stop is not restartable: {other:?}"),
        }
        match next(&running.updates) {
            EyeUpdate::Opened {
                restarted: true, ..
            } => {}
            other => panic!("the eye is not restarted: {other:?}"),
        }
        let second = running.launch.last();
        assert!(second.wait_for_commands(4, GUARD));
        second.close_output();
        match next(&running.updates) {
            EyeUpdate::Stopped { again: false, .. } => {}
            other => panic!("the second stop is not final: {other:?}"),
        }
        assert!(!running.eye.is_running());
        running
            .eye
            .send(Command::Stop)
            .expect("a stop is accepted even while the eye is stopped");
        match next(&running.updates) {
            EyeUpdate::Problem(_) => {}
            other => panic!("the stopped command is not reported: {other:?}"),
        }
        running.eye.restart().expect("the stopped eye restarts");
        match next(&running.updates) {
            EyeUpdate::Opened {
                restarted: true, ..
            } => {}
            other => panic!("the restart does not open an eye: {other:?}"),
        }
        let third = running.launch.last();
        assert!(third.wait_for_commands(3, GUARD));
        assert_eq!(
            third
                .commands()
                .iter()
                .map(|line| command(line))
                .collect::<Vec<_>>(),
            vec![
                Command::SetInterval { ms: 250 },
                Command::SelectWindow {
                    title: "Game".to_string()
                },
                Command::StartSession {
                    mode: SessionMode::Changes
                },
            ]
        );
    }

    /// 印の途絶、処理の停滞、止めるまでの待ちの上限は10秒・30秒・5秒。自動の起こし直しの回数を戻すのは10分。
    #[test]
    fn the_timeouts_are_named_constants() {
        assert_eq!(super::link::HEARTBEAT_TIMEOUT, Duration::from_secs(10));
        assert_eq!(super::link::PROGRESS_TIMEOUT, Duration::from_secs(30));
        assert_eq!(EXIT_TIMEOUT, Duration::from_secs(5));
        assert_eq!(AUTO_RESTART_RESET, Duration::from_secs(600));
    }
}
