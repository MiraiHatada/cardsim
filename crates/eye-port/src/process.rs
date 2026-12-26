//! 目を子のプロセスとして起こし、標準入出力を無名のパイプでつなぐ。
//!
//! 製品は [`RealLaunch`] が本物の `cardsim-eye.exe` を起こし、標準エラーをログのファイルへ写す。
//! テストは同じ trait を、パイプの代わりにテストが読み書きする偽物で実装する。
//! 読む側は別のスレッドで1行ずつ読み、行を型にして [`ReadMsg`] で渡す。

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use cardsim_nerve::{EyeLine, read_event};

use super::clock::Clock;
use super::job::Job;

/// 目の標準出力から読んだもの。
pub(crate) enum ReadMsg {
    /// 1行を読めた。`at` は読んだ時の時計の値。
    Line { at: Duration, line: EyeLine },
    /// 型にできない行。読みは止めない。
    Rejected { line: String, error: String },
    /// 標準出力が終わった。
    Ended,
    /// 標準出力を読めなくなった。
    Failed(String),
}

/// 目を起こして、標準入出力とログの行き先を返す。
pub(crate) trait Launch: Send + Sync {
    fn launch(
        &self,
        exe: &Path,
        log_dir: &Path,
        env: &[(OsString, OsString)],
    ) -> Result<Launched, super::EyeError>;
}

/// 親プロセスが保持する目のプロセスのハンドルと入出力。
pub(crate) struct Launched {
    pub child: Box<dyn Child>,
    pub stdin: Box<dyn Write + Send>,
    pub stdout: Box<dyn BufRead + Send>,
    pub log: PathBuf,
    pub log_sink: Box<dyn LogSink>,
    pub pid: u32,
}

/// 起こした子のプロセス。
pub(crate) trait Child: Send {
    /// 子を止める。
    fn kill(&mut self) -> std::io::Result<()>;
    /// 子が終わっていれば真。
    fn exited(&mut self) -> std::io::Result<bool>;
    /// 子が終わるまで待つ。
    fn wait(&mut self) -> std::io::Result<()>;
}

/// 子の標準エラーをログのファイルへ書き終わるまで待つための trait。
pub(crate) trait LogSink: Send {
    fn join(self: Box<Self>);
}

/// 本物の目を起こす。
pub(crate) struct RealLaunch;

impl Launch for RealLaunch {
    fn launch(
        &self,
        exe: &Path,
        log_dir: &Path,
        env: &[(OsString, OsString)],
    ) -> Result<Launched, super::EyeError> {
        std::fs::create_dir_all(log_dir).map_err(|error| {
            super::EyeError::Spawn(format!(
                "cannot make the log directory {}: {error}",
                log_dir.display()
            ))
        })?;
        let mut command = std::process::Command::new(exe);
        command
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        for (name, value) in env {
            command.env(name, value);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            /// 目のプロセスにウィンドウを作らせない。
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            /// 同じマシンで動く画面と実機のゲームを遅らせないため。
            const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
            command.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
        }
        let mut child = command.spawn().map_err(|error| {
            super::EyeError::Spawn(format!("cannot start {}: {error}", exe.display()))
        })?;
        let pid = child.id();
        // 画面が落ちたら目も止まるように、起こした直後に箱へ入れる。
        let job = match Job::create().and_then(|job| job.assign(&child).map(|()| job)) {
            Ok(job) => job,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(super::EyeError::Spawn(format!(
                    "cannot put the eye in a job object: {error}"
                )));
            }
        };
        let log = log_dir.join(format!("cardsim-eye-{pid}.log"));
        // ログの名前に子のプロセス番号を入れるため、標準エラーはいったんパイプで受け、
        // 番号が分かってからファイルへ写す。
        let file = match std::fs::File::create(&log) {
            Ok(file) => file,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(super::EyeError::Spawn(format!(
                    "cannot make the log file {}: {error}",
                    log.display()
                )));
            }
        };
        let Some(stderr) = child.stderr.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(super::EyeError::Spawn(
                "the eye's standard error is not piped".to_string(),
            ));
        };
        let Some(stdin) = child.stdin.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(super::EyeError::Spawn(
                "the eye's standard input is not piped".to_string(),
            ));
        };
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(super::EyeError::Spawn(
                "the eye's standard output is not piped".to_string(),
            ));
        };
        let log_thread = std::thread::Builder::new()
            .name("eye-log".to_string())
            .spawn(move || copy_log(stderr, file))
            .expect("the log thread starts");
        Ok(Launched {
            child: Box::new(RealChild {
                child,
                // 箱は子と同じだけ生きる。子を待ち終えてから箱を閉じると、もう止めるプロセスは無い。
                _job: job,
            }),
            stdin: Box::new(stdin),
            stdout: Box::new(BufReader::new(stdout)),
            log,
            log_sink: Box::new(RealLog { thread: log_thread }),
            pid,
        })
    }
}

/// 本物の子のプロセスと、その子を入れた箱。
struct RealChild {
    child: std::process::Child,
    _job: Job,
}

impl Child for RealChild {
    fn kill(&mut self) -> std::io::Result<()> {
        self.child.kill()
    }

    fn exited(&mut self) -> std::io::Result<bool> {
        self.child.try_wait().map(|status| status.is_some())
    }

    fn wait(&mut self) -> std::io::Result<()> {
        self.child.wait().map(|_| ())
    }
}

/// 標準エラーをログのファイルへ写す。
///
/// ファイルへ書けなくなっても読み続ける。読むのをやめると、標準エラーのパイプが詰まって目が止まる。
fn copy_log(mut stderr: impl Read, file: std::fs::File) {
    let mut file = file;
    let mut logging = true;
    let mut chunk = [0u8; 8192];
    loop {
        match stderr.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(length) => {
                if logging && file.write_all(&chunk[..length]).is_err() {
                    logging = false;
                }
            }
        }
    }
}

/// 標準エラーを写すスレッド。
struct RealLog {
    thread: std::thread::JoinHandle<()>,
}

impl LogSink for RealLog {
    fn join(self: Box<Self>) {
        let _ = self.thread.join();
    }
}

/// 目の標準出力を別のスレッドで読み、1行ずつ型にして送る。
///
/// 読めない行も送って読み続ける。標準出力が終わったら [`ReadMsg::Ended`] を送って終わる。
/// 送ったら時計を起こすので、待っている側はすぐに受け取れる。
pub(crate) fn start_reader(
    stdout: Box<dyn BufRead + Send>,
    clock: std::sync::Arc<dyn Clock>,
) -> (Receiver<ReadMsg>, std::thread::JoinHandle<()>) {
    let (sender, receiver) = mpsc::channel();
    let thread = std::thread::Builder::new()
        .name("eye-output".to_string())
        .spawn(move || read_loop(stdout, &sender, &*clock))
        .expect("the output thread starts");
    (receiver, thread)
}

fn read_loop(
    mut stdout: Box<dyn BufRead + Send>,
    sender: &mpsc::Sender<ReadMsg>,
    clock: &dyn Clock,
) {
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        match stdout.read_until(b'\n', &mut bytes) {
            Ok(0) => {
                let _ = sender.send(ReadMsg::Ended);
                break;
            }
            Ok(_) => {}
            Err(error) => {
                let _ = sender.send(ReadMsg::Failed(format!(
                    "reading the eye's output failed: {error}"
                )));
                break;
            }
        }
        let at = clock.now();
        match std::str::from_utf8(&bytes) {
            Err(error) => {
                let _ = sender.send(ReadMsg::Rejected {
                    line: String::from_utf8_lossy(&bytes).into_owned(),
                    error: format!("the line is not UTF-8: {error}"),
                });
            }
            Ok(text) => match read_event(text) {
                Ok(line) => {
                    let _ = sender.send(ReadMsg::Line { at, line });
                }
                Err(error) => {
                    let _ = sender.send(ReadMsg::Rejected {
                        line: text.trim_end_matches('\n').to_string(),
                        error: error.to_string(),
                    });
                }
            },
        }
        clock.notify();
    }
    clock.notify();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Instant;

    static NEXT_LOG: AtomicU32 = AtomicU32::new(0);

    /// 1行返した後、解放されるまで止まる標準エラー。
    struct OneLine {
        sent: bool,
        release: mpsc::Receiver<()>,
    }

    impl Read for OneLine {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            if self.sent {
                let _ = self.release.recv();
                return Ok(0);
            }
            self.sent = true;
            let text = b"the eye failed while it ran\n";
            buffer[..text.len()].copy_from_slice(text);
            Ok(text.len())
        }
    }

    /// 目が終わる前に、標準エラーの行がログのファイルへ出ている。
    #[test]
    fn the_log_is_visible_before_the_eye_ends() {
        let path = std::env::temp_dir().join(format!(
            "cardsim-eye-log-{}-{}.log",
            std::process::id(),
            NEXT_LOG.fetch_add(1, Ordering::AcqRel)
        ));
        let file = std::fs::File::create(&path).expect("the log file is made");
        let (release, gate) = mpsc::channel();
        let reader = OneLine {
            sent: false,
            release: gate,
        };
        let logger = std::thread::spawn(move || copy_log(reader, file));
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            if text == "the eye failed while it ran\n" {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "the log line is not visible while the eye is running: {text:?}"
            );
            std::thread::yield_now();
        }
        release.send(()).expect("the reader is released");
        logger.join().expect("the log thread finishes");
        std::fs::remove_file(&path).expect("the log file is removed");
    }
}
