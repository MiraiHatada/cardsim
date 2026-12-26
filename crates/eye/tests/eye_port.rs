//! 本物の `cardsim-eye` を `cardsim-eye-port` から起こす結合テスト。
//!
//! 握手・連番・読めない行・印・処理の停滞・起こし直しの上限・終わりの順は、`cardsim-eye-port` の単体テストが確かめる。
//! ここでは本物のプロセスに環境変数が届くこと、握手・読み・停止ができること、Job Object を閉じると目が止まることを確かめる。
#![cfg(windows)]
#![expect(
    unsafe_code,
    reason = "the test asks the Windows API whether the child process is gone"
)]

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use cardsim_eye_port::{EyeConfig, EyePort, EyeUpdate, Job};
use cardsim_nerve::{Event, PROTOCOL_VERSION};

/// 詰まったときに落とすための待ちの上限。結果はこの長さに左右されない。
const GUARD: Duration = Duration::from_secs(30);

fn eye_exe() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_cardsim-eye"))
}

fn log_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join("cardsim-eye-tests")
        .join(format!("{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the log directory is made");
    dir
}

/// プロセスが終わるまで待つ。終わっていれば真。開けないプロセスは、終わったとみなす。
fn wait_for_exit(pid: u32, limit: Duration) -> bool {
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };

    // SAFETY: `pid` はこのテストが起こした子のプロセス番号。同期の権利だけを取る。
    let Ok(handle) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }) else {
        return true;
    };
    // SAFETY: `handle` は `OpenProcess` が返したこの関数の生きたハンドル。
    let wait = unsafe {
        WaitForSingleObject(handle, u32::try_from(limit.as_millis()).unwrap_or(u32::MAX))
    };
    // SAFETY: `handle` はここで1回だけ閉じる。
    let _ = unsafe { CloseHandle(handle) };
    wait == WAIT_OBJECT_0
}

/// `EyePort` から本物の目を起こし、握手と印を受け取って止める。環境変数が目に届いたことをログで確かめる。
#[test]
fn the_eye_port_handshakes_reads_and_stops_the_real_eye() {
    let log_dir = log_dir("handshake");
    // カードの見本が無いと、目は見本を探したパスをログに書く。
    let root = log_dir.join("empty-data-root");
    let port = EyePort::new();
    let eye = port
        .start(EyeConfig {
            exe: Some(eye_exe()),
            log_dir: log_dir.clone(),
            env: vec![("CARDSIM_DATA_ROOT".into(), root.clone().into_os_string())],
        })
        .expect("the eye starts");
    let updates = eye.updates().expect("the updates are not taken");
    match updates.recv_timeout(GUARD).expect("the handshake arrives") {
        EyeUpdate::Opened {
            handshake,
            pid,
            log,
            restarted,
        } => {
            assert_eq!(handshake.protocol, PROTOCOL_VERSION);
            assert!(!restarted);
            assert_eq!(eye.pid(), pid);
            assert_eq!(eye.log_path(), log);
            assert!(
                log.file_name()
                    .is_some_and(|name| name.to_string_lossy().contains(&pid.to_string())),
                "the log file name has the process number: {}",
                log.display()
            );
        }
        other => panic!("the first update is not Opened: {other:?}"),
    }
    let pid = eye.pid();
    let log = eye.log_path();
    loop {
        match updates.recv_timeout(GUARD).expect("the eye sends a line") {
            EyeUpdate::Event {
                event: Event::Heartbeat(_),
                ..
            } => break,
            EyeUpdate::Event { .. } => {}
            other => panic!("an unexpected update arrives: {other:?}"),
        }
    }
    eye.stop().expect("the eye stops");
    assert!(!eye.is_running());
    assert!(wait_for_exit(pid, GUARD), "the eye process is gone");
    let written = std::fs::read_to_string(&log).expect("the log file is made");
    assert!(
        written.contains(&root.display().to_string()),
        "the eye looks under the given data root: {written}"
    );
    let _ = std::fs::remove_dir_all(&log_dir);
}

/// 箱を閉じると、入れた本物の目が止まる。
#[test]
fn closing_the_job_object_stops_the_real_eye() {
    let mut child = Command::new(eye_exe())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the eye starts");
    let pid = child.id();
    let job = Job::create().expect("the job object is made");
    job.assign(&child)
        .expect("the eye is put in the job object");
    assert!(
        child.try_wait().expect("the eye is checked").is_none(),
        "the eye is running"
    );
    drop(job);
    if !wait_for_exit(pid, GUARD) {
        let _ = child.kill();
        let _ = child.wait();
        panic!("closing the job object did not stop the eye");
    }
    let _ = child.wait();
}
