//! 撮影の元の trait と、保存したセッションの元。本物の窓の元は入口の `cardsim-eye` が実装する。
//!
//! `serve` はこの trait だけを使う。
//! 本物の窓を渡せばリアルタイムに、保存したセッションを渡せば後からの検証に、同じ約束で回る。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use cardsim_nerve::Status;

use super::Clock;
use crate::timefmt;

/// 撮った1枚。
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// 幅（画素）。
    pub width: u32,
    /// 高さ（画素）。
    pub height: u32,
    /// 行優先のRGBA。長さは `width * height * 4`。
    pub rgba: Vec<u8>,
    /// フレームの時刻（ミリ秒）。
    /// 本物の窓は `serve` の開始からの経過、保存したセッションは最初のフレームからの相対時刻（ファイル名の時刻の差）。
    pub time_ms: u64,
}

impl Frame {
    /// `image` の画像にする。画素の長さが `width * height * 4` と一致しなければ理由を返す。
    pub fn image(&self) -> Result<image::RgbaImage, String> {
        image::RgbaImage::from_raw(self.width, self.height, self.rgba.clone())
            .ok_or_else(|| format!("the frame is not {}x{} RGBA", self.width, self.height))
    }
}

/// 撮れなかった理由。`Status` に写せる。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureError {
    /// 撮る窓が見つからない。
    WindowNotFound,
    /// 窓が最小化されている。
    WindowMinimized,
    /// 撮れない。
    CaptureFailed(String),
    /// 終わりの印を受けて、撮るのをやめた。
    Stopped,
    /// 撮る間隔の待ちの間に命令が届いた。`serve` は命令を処理してから撮り直す。
    Interrupted,
    /// 元が尽きた（保存したセッションの終わり）。
    End,
}

impl CaptureError {
    /// nerve の状態に写す。`Stopped`・`Interrupted`・`End` は状態を持たない。
    pub fn status(&self) -> Option<Status> {
        match self {
            CaptureError::WindowNotFound => Some(Status::WindowNotFound),
            CaptureError::WindowMinimized => Some(Status::WindowMinimized),
            CaptureError::CaptureFailed(_) => Some(Status::CaptureFailed),
            CaptureError::Stopped | CaptureError::Interrupted | CaptureError::End => None,
        }
    }
}

/// 撮った1枚と、撮り方の注意。
#[derive(Clone, Debug, PartialEq)]
pub struct Captured {
    pub frame: Frame,
    /// `PrintWindow` がだめで画面コピー（`BitBlt`）に落ちた。ほかの窓に覆われうる。
    pub screen_copied: bool,
}

/// 撮影の元。次のフレームを返す trait。
pub trait Capture: Send {
    /// 次の1枚。撮る間隔を守るのは本物の窓の実装。元が尽きたら [`CaptureError::End`]。
    fn next(&mut self) -> Result<Captured, CaptureError>;
    /// 撮る間隔を変える。
    fn set_interval(&mut self, _ms: u64) {}
    /// 撮る窓を選ぶ。
    fn select_window(&mut self, _title: &str) {}
    /// 撮影のスレッドの支度。`serve` が撮影のスレッドの先頭で1回呼ぶ。
    ///
    /// スレッドの優先度を下げるなど、撮る側が自分の都合で行うことをここに置く。
    fn prepare(&mut self) {}
    /// 1枚を読み終えてから次を撮るか。
    ///
    /// 保存したセッションは `true`。
    /// 後からの検証は待てばよく、変化の判定で選ばれたフレームを1枚も落とさずに読める。
    /// 本物の窓は `false` で、読んでいる間も撮り続ける。
    fn one_by_one(&self) -> bool {
        false
    }
    /// 終わりの印を受け取る。撮る間隔の待ちの途中でも、これが立ったら待つのをやめる。
    fn set_halt(&mut self, _halt: Arc<AtomicBool>) {}
    /// 命令が届いたことを知らせる印を受け取る。
    ///
    /// 撮る間隔の待ちの途中でこれが立ったら、撮らずに [`CaptureError::Interrupted`] を返す。
    /// `serve` は命令を処理してから撮り直すので、`stop` の後のフレームを撮らない。
    fn set_command_wake(&mut self, _wake: Arc<AtomicBool>) {}
    /// 時刻と待ちを受け取る。本物の窓だけが使う。
    fn set_clock(&mut self, _clock: Arc<dyn Clock>) {}
    /// フレームの時刻の基準（`serve` の開始）を受け取る。本物の窓だけが使う。
    fn set_start(&mut self, _start: Duration) {}
}

/// 保存したセッションのPNGを、時刻と保存の順（同じミリ秒は `-2`・`-10` の数）に返す元。
///
/// `index.jsonl` は読まない。
/// 古いセッションの `path` には古いディレクトリ名が残っている。
/// 大きさはPNGから、時刻はファイル名 `YYYYMMDD-HHMMSS-mmm` から読む。
pub struct SessionSource {
    files: Vec<PathBuf>,
    next: usize,
    start_ms: Option<u64>,
    last_ms: u64,
}

/// 保存したフレームの並び順。時刻と、同じミリ秒に保存した2枚目以降の添え字。
///
/// 添え字は保存のときに付ける `-2`・`-10`。ファイル名の文字列で比べると `-10` が `-2` の前に来る。
fn frame_order(path: &Path) -> (u64, u32, std::ffi::OsString) {
    let name = path
        .file_name()
        .map_or_else(std::ffi::OsString::new, std::ffi::OsStr::to_os_string);
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let time = timefmt::parse_file_name(&stem).unwrap_or(u64::MAX);
    let suffix = stem
        .split('-')
        .nth(3)
        .and_then(|suffix| suffix.parse::<u32>().ok())
        .unwrap_or(1);
    (time, suffix, name)
}

impl SessionSource {
    /// ディレクトリの `.png` を、時刻と保存の順（同じミリ秒の `-2`・`-10`）に並べる。
    pub fn open(dir: &Path) -> Result<Self, String> {
        let entries = std::fs::read_dir(dir)
            .map_err(|error| format!("failed to list '{}': {error}", dir.display()))?;
        let mut files = Vec::new();
        for entry in entries {
            let path = entry
                .map_err(|error| format!("failed to list '{}': {error}", dir.display()))?
                .path();
            let is_png = path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("png"));
            if is_png && path.is_file() {
                files.push(path);
            }
        }
        files.sort_by_key(|path| frame_order(path));
        Ok(Self {
            files,
            next: 0,
            start_ms: None,
            last_ms: 0,
        })
    }

    /// 元の枚数。
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// 1枚も無いか。
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

impl Capture for SessionSource {
    fn next(&mut self) -> Result<Captured, CaptureError> {
        let Some(path) = self.files.get(self.next) else {
            return Err(CaptureError::End);
        };
        self.next += 1;
        let image = image::open(path)
            .map_err(|error| {
                CaptureError::CaptureFailed(format!("failed to open '{}': {error}", path.display()))
            })?
            .into_rgba8();
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("");
        let time_ms = match timefmt::parse_file_name(stem) {
            Some(raw) => raw.saturating_sub(*self.start_ms.get_or_insert(raw)),
            // 時刻の読めない名前は、並びだけを保つ。
            None => self.last_ms.saturating_add(1000),
        };
        // ファイル名の時刻が前に戻っても、フレームの時刻は単調に保つ。
        let time_ms = time_ms.max(self.last_ms);
        self.last_ms = time_ms;
        let (width, height) = image.dimensions();
        Ok(Captured {
            frame: Frame {
                width,
                height,
                rgba: image.into_raw(),
                time_ms,
            },
            screen_copied: false,
        })
    }

    fn one_by_one(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 前の実行で作ったディレクトリが残っていれば削除する。削除に失敗したら panic する。
    fn remove_leftover(dir: &Path) {
        match std::fs::remove_dir_all(dir) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => panic!("cannot remove {}: {error}", dir.display()),
        }
    }

    /// 時刻と保存の順に返し、時刻はファイル名の差、終わりは `End`。
    #[test]
    fn a_saved_session_returns_frames_in_time_order() {
        let dir = std::env::temp_dir().join(format!(
            "cardsim-session-source-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        remove_leftover(&dir);
        std::fs::create_dir_all(&dir).expect("the temporary directory");
        let image = image::RgbaImage::from_pixel(2, 3, image::Rgba([1, 2, 3, 4]));
        // 名前の順と作った順を変えて、並びを確かめる。
        for name in ["20260102-030405-006", "20260102-030405-005", "not-a-time"] {
            image
                .save(dir.join(format!("{name}.png")))
                .expect("the frame is saved");
        }
        std::fs::write(dir.join("index.jsonl"), "").expect("the index");
        let mut source = SessionSource::open(&dir).expect("the session opens");
        assert_eq!(source.len(), 3);
        let first = source.next().expect("the first frame").frame;
        assert_eq!((first.width, first.height), (2, 3));
        assert_eq!(first.time_ms, 0);
        let second = source.next().expect("the second frame").frame;
        assert_eq!(second.time_ms, 1);
        let third = source.next().expect("the third frame").frame;
        assert_eq!(third.time_ms, 1001);
        assert_eq!(source.next(), Err(CaptureError::End));
        std::fs::remove_dir_all(&dir).expect("the temporary directory is removed");
    }

    /// 同じミリ秒に保存した `-2`・`-10` も、保存した順に返す。
    #[test]
    fn frames_saved_in_the_same_millisecond_keep_their_save_order() {
        let dir = std::env::temp_dir().join(format!(
            "cardsim-session-order-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        remove_leftover(&dir);
        std::fs::create_dir_all(&dir).expect("the temporary directory");
        // 値をそのまま、返してほしい順の印にする。
        for (name, value) in [
            ("20260102-030405-006", 10u8),
            ("20260102-030405-006-10", 40),
            ("20260102-030405-006-2", 20),
            ("20260102-030405-006-3", 30),
        ] {
            image::RgbaImage::from_pixel(1, 1, image::Rgba([value, 0, 0, 255]))
                .save(dir.join(format!("{name}.png")))
                .expect("the frame is saved");
        }
        let mut source = SessionSource::open(&dir).expect("the session opens");
        let mut got = Vec::new();
        while let Ok(captured) = source.next() {
            got.push(captured.frame.rgba[0]);
        }
        assert_eq!(got, [10, 20, 30, 40]);
        std::fs::remove_dir_all(&dir).expect("the temporary directory is removed");
    }

    /// 状態に写せる理由は、最小化と見つからないを分ける。
    #[test]
    fn capture_errors_name_minimized_and_missing_windows() {
        assert_eq!(
            CaptureError::WindowMinimized.status(),
            Some(Status::WindowMinimized)
        );
        assert_eq!(
            CaptureError::WindowNotFound.status(),
            Some(Status::WindowNotFound)
        );
    }
}
