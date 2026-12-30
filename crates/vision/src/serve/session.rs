//! 撮ったフレームの保存。1枚ずつのPNGと、メタデータの `index.jsonl`。
//!
//! 保存は別のスレッドで回し、撮影と読みを止めない。
//! 容量の上限に届いたら保存を止め、状態 `SessionFull` を1回出す。

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use cardsim_nerve::Status;

use super::Shared;
use super::source::Frame;
use crate::timefmt;

/// セッションの容量の上限（10GiB）。
pub const SESSION_CAPACITY_BYTES: u64 = 10 * 1024 * 1024 * 1024;

/// 保存する1枚。
pub(super) struct SaveJob {
    pub frame: Arc<Frame>,
    /// `index.jsonl` の `reason` 欄に書く語。
    pub reason: &'static str,
    /// 撮った時刻の、ファイル名の形とISOの形。保存が遅れても撮った時刻で名づける。
    pub stem: String,
    pub iso: String,
}

enum Job {
    Save(SaveJob),
    Stop,
}

/// 保存のスレッド。
pub(super) struct SessionHandle {
    tx: std::sync::mpsc::Sender<Job>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl SessionHandle {
    /// セッションのディレクトリを作り、保存のスレッドを起こす。
    pub(super) fn start(dir: &Path, capacity: u64, shared: Arc<Shared>) -> Result<Self, String> {
        std::fs::create_dir_all(dir)
            .map_err(|error| format!("failed to create '{}': {error}", dir.display()))?;
        let (tx, rx) = std::sync::mpsc::channel();
        let path = dir.to_path_buf();
        let join = std::thread::Builder::new()
            .name("eye-session".to_string())
            .spawn(move || write_loop(&path, capacity, &rx, &shared))
            .map_err(|error| format!("failed to start the session thread: {error}"))?;
        Ok(Self {
            tx,
            join: Some(join),
        })
    }

    /// 撮影のスレッドが撮った直後に呼ぶ。時刻はここで取る。
    pub(super) fn save(&self, frame: Arc<Frame>, reason: &'static str) {
        let (stem, iso) = timefmt::now_pair();
        let _ = self.tx.send(Job::Save(SaveJob {
            frame,
            reason,
            stem,
            iso,
        }));
    }

    /// 残っている保存を書き切って止める。
    pub(super) fn stop(mut self) {
        let _ = self.tx.send(Job::Stop);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for SessionHandle {
    fn drop(&mut self) {
        let _ = self.tx.send(Job::Stop);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn write_loop(dir: &Path, capacity: u64, rx: &std::sync::mpsc::Receiver<Job>, shared: &Shared) {
    let index_path = dir.join("index.jsonl");
    let mut index = match OpenOptions::new()
        .create(true)
        .append(true)
        .open(&index_path)
    {
        Ok(file) => file,
        Err(error) => {
            shared.error(format!(
                "failed to open '{}': {error}",
                index_path.display()
            ));
            return;
        }
    };
    let mut total: u64 = 0;
    let mut full = false;
    while let Ok(job) = rx.recv() {
        let Job::Save(job) = job else { break };
        if full {
            continue;
        }
        let png = match encode_png(&job.frame) {
            Ok(png) => png,
            Err(error) => {
                shared.error(error);
                continue;
            }
        };
        if total.saturating_add(png.len() as u64) > capacity {
            full = true;
            shared.status(Status::SessionFull);
            shared.log("the session reached its capacity; stopped saving");
            continue;
        }
        let path = unique_path(dir, &job.stem);
        if let Err(error) = std::fs::write(&path, &png) {
            shared.error(format!("failed to write '{}': {error}", path.display()));
            continue;
        }
        let path = path.to_string_lossy().replace('\\', "/");
        let line = format!(
            "{{\"time\":\"{}\",\"frame_ms\":{},\"path\":\"{}\",\"width\":{},\"height\":{},\"reason\":\"{}\"}}\n",
            json_escape(&job.iso),
            job.frame.time_ms,
            json_escape(&path),
            job.frame.width,
            job.frame.height,
            job.reason
        );
        if let Err(error) = index
            .write_all(line.as_bytes())
            .and_then(|()| index.flush())
        {
            shared.error(format!(
                "failed to append to '{}': {error}",
                index_path.display()
            ));
            continue;
        }
        total = total.saturating_add(png.len() as u64 + line.len() as u64);
    }
}

/// 同じミリ秒に2枚保存しても上書きしない名前。
fn unique_path(dir: &Path, stem: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.png"));
    if !first.exists() {
        return first;
    }
    for number in 2u32.. {
        let path = dir.join(format!("{stem}-{number}.png"));
        if !path.exists() {
            return path;
        }
    }
    unreachable!("the counter has no end")
}

fn encode_png(frame: &Frame) -> Result<Vec<u8>, String> {
    use image::ImageEncoder;
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(
            &frame.rgba,
            frame.width,
            frame.height,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|error| format!("failed to encode a frame: {error}"))?;
    Ok(bytes)
}

/// JSONの文字列と同じエスケープ（`serde_json` を依存に足さないため、手で書く）。
fn json_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temporary_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "cardsim-session-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        remove_leftover(&dir);
        std::fs::create_dir_all(&dir).expect("the temporary directory");
        dir
    }

    /// 前の実行で作ったディレクトリが残っていれば削除する。削除に失敗したら panic する。
    fn remove_leftover(dir: &Path) {
        match std::fs::remove_dir_all(dir) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => panic!("cannot remove {}: {error}", dir.display()),
        }
    }

    /// 同じミリ秒でも名前を分け、上書きしない。
    #[test]
    fn a_save_name_does_not_overwrite_an_earlier_frame() {
        let dir = temporary_dir("unique");
        let first = unique_path(&dir, "20260102-030405-006");
        assert!(std::fs::write(&first, b"x").is_ok());
        let second = unique_path(&dir, "20260102-030405-006");
        assert_ne!(first, second);
        assert!(second.to_string_lossy().contains("-2.png"));
        std::fs::remove_dir_all(&dir).expect("the temporary directory is removed");
    }
}
