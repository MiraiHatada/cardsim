//! 目からappへ送る種別。

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::line::{Envelope, Field, LineError, Parsed, Writer};
use crate::reading::Reading;
use crate::scene::SceneState;

/// 目からappへの1件。
#[derive(Clone, Debug, PartialEq)]
pub struct EyeLine {
    pub envelope: Envelope,
    pub event: Event,
}

/// 目からappへ送る種別。
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// 起動して最初に出す握手。約束の版とビルドの版。
    Handshake(Handshake),
    /// フレームから判定した場面・ターンの持ち主・覆い。
    Scene(SceneState),
    /// 1回の読み。
    Reading(Reading),
    /// 目の状態。読めない理由、画面コピーで撮ったこと、保存を止めたこと。
    Status(Status),
    /// 生きている印。
    Heartbeat(Heartbeat),
    /// 文字列のエラー。
    Error(ErrorMessage),
    /// 知らない種別の行。`name` は行にあった種別。
    Unknown { name: String },
}

/// 約束の版とビルドの版。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handshake {
    /// 1行の文法と型の意味の版。
    pub protocol: u32,
    /// 目のバイナリのビルドの版。
    pub build: String,
}

/// 目の状態。読めない理由、画面コピーで撮ったこと、保存を止めたこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// ウィンドウが見つからない。
    WindowNotFound,
    /// ウィンドウが最小化されている。
    WindowMinimized,
    /// 撮れない。
    CaptureFailed,
    /// 画面コピーで撮った。ほかのウィンドウに覆われうる。
    ScreenCopied,
    /// 読むための成果物が無い。
    MissingArtifacts { missing: Vec<Artifact> },
    /// 読みを打ち切った。確定する前に次の変化が来た。
    ReadingAborted,
    /// セッションの容量の上限に届いて保存を止めた。
    SessionFull,
}

/// 読むための成果物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Artifact {
    /// カードを照合する公式の絵の見本。
    Index,
    /// 数字の見本。
    Digits,
    /// 場面と覆いの目印の見本。
    Marks,
    /// 盤面の並びを判定する重み。
    Board,
    /// 盤面のカードの【守護】と【バリア】を読む重み。
    Covers,
}

impl Artifact {
    pub fn name(self) -> &'static str {
        match self {
            Artifact::Index => "index",
            Artifact::Digits => "digits",
            Artifact::Marks => "marks",
            Artifact::Board => "board",
            Artifact::Covers => "covers",
        }
    }

    fn parse(word: &str) -> Option<Self> {
        match word {
            "index" => Some(Artifact::Index),
            "digits" => Some(Artifact::Digits),
            "marks" => Some(Artifact::Marks),
            "board" => Some(Artifact::Board),
            "covers" => Some(Artifact::Covers),
            _ => None,
        }
    }
}

/// 生きている印。最後に扱い終えたフレームの時刻と、最後に撮れたフレームの時刻。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Heartbeat {
    /// 扱い終えたフレームの時刻。読んだ、変化が無いと決めた、`stop` で捨てた、のどれかで扱い終えたものを数える。
    /// まだ1枚も扱っていなければ `None`。
    pub last_frame_ms: Option<u64>,
    /// 撮れたフレームの時刻。まだ1枚も撮れていなければ `None`。処理の時刻と比べて、処理を待つフレームがあるかを調べる。
    pub last_captured_ms: Option<u64>,
}

/// 文字列のエラー。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErrorMessage {
    pub message: String,
}

/// 目からappへの1行を書く。行の終わりにLFを1つ付ける。
pub fn write_event(envelope: Envelope, event: &Event) -> String {
    let mut writer = Writer::new(envelope, event_kind(event));
    match event {
        Event::Handshake(handshake) => {
            writer.number("protocol", handshake.protocol);
            writer.text("build", &handshake.build);
        }
        Event::Scene(scene) => scene.write(&mut writer),
        Event::Reading(reading) => crate::reading::write(&mut writer, reading),
        Event::Status(status) => write_status(&mut writer, status),
        Event::Heartbeat(heartbeat) => {
            if let Some(last_frame_ms) = heartbeat.last_frame_ms {
                writer.number("last_frame_ms", last_frame_ms);
            }
            if let Some(last_captured_ms) = heartbeat.last_captured_ms {
                writer.number("last_captured_ms", last_captured_ms);
            }
        }
        Event::Error(error) => writer.text("message", &error.message),
        // 知らない種別は欄を持たないので、種別の名前だけを書く。
        Event::Unknown { .. } => {}
    }
    writer.finish()
}

/// 目からappへの1行を読む。知らない種別は [`Event::Unknown`] で返し、行は捨てない。
pub fn read_event(line: &str) -> Result<EyeLine, LineError> {
    let parsed = crate::line::parse(line)?;
    let event = match parsed.kind {
        "handshake" => Event::Handshake(read_handshake(&parsed)?),
        "scene" => Event::Scene(SceneState::read(&parsed)?),
        "reading" => Event::Reading(crate::reading::read(&parsed)?),
        "status" => Event::Status(read_status(&parsed)?),
        "heartbeat" => Event::Heartbeat(read_heartbeat(&parsed)?),
        "error" => Event::Error(read_error(&parsed)?),
        name => Event::Unknown {
            name: name.to_string(),
        },
    };
    Ok(EyeLine {
        envelope: parsed.envelope,
        event,
    })
}

fn event_kind(event: &Event) -> &str {
    match event {
        Event::Handshake(_) => "handshake",
        Event::Scene(_) => "scene",
        Event::Reading(_) => "reading",
        Event::Status(_) => "status",
        Event::Heartbeat(_) => "heartbeat",
        Event::Error(_) => "error",
        Event::Unknown { name } => name,
    }
}

fn read_handshake(parsed: &Parsed<'_>) -> Result<Handshake, LineError> {
    Ok(Handshake {
        protocol: required(parsed, "protocol", Field::number)?,
        build: required(parsed, "build", Field::text)?.to_string(),
    })
}

fn write_status(writer: &mut Writer, status: &Status) {
    match status {
        Status::WindowNotFound => writer.word("status", "window_not_found"),
        Status::WindowMinimized => writer.word("status", "window_minimized"),
        Status::CaptureFailed => writer.word("status", "capture_failed"),
        Status::ScreenCopied => writer.word("status", "screen_copied"),
        Status::MissingArtifacts { missing } => {
            writer.word("status", "missing_artifacts");
            if !missing.is_empty() {
                let names: Vec<&str> = missing.iter().map(|artifact| artifact.name()).collect();
                writer.list("missing", &names);
            }
        }
        Status::ReadingAborted => writer.word("status", "reading_aborted"),
        Status::SessionFull => writer.word("status", "session_full"),
    }
}

fn read_status(parsed: &Parsed<'_>) -> Result<Status, LineError> {
    let status = required(parsed, "status", Field::word)?;
    let missing = optional(parsed, "missing", Field::words)?.unwrap_or_default();
    let artifacts = || {
        missing
            .iter()
            .map(|word| {
                Artifact::parse(word)
                    .ok_or_else(|| parsed.bad(format!("unknown artifact '{word}'")))
            })
            .collect::<Result<Vec<_>, _>>()
    };
    match status {
        "window_not_found" => no_missing(parsed, &missing, Status::WindowNotFound),
        "window_minimized" => no_missing(parsed, &missing, Status::WindowMinimized),
        "capture_failed" => no_missing(parsed, &missing, Status::CaptureFailed),
        "screen_copied" => no_missing(parsed, &missing, Status::ScreenCopied),
        "missing_artifacts" => Ok(Status::MissingArtifacts {
            missing: artifacts()?,
        }),
        "reading_aborted" => no_missing(parsed, &missing, Status::ReadingAborted),
        "session_full" => no_missing(parsed, &missing, Status::SessionFull),
        word => Err(parsed.bad(format!("unknown status '{word}'"))),
    }
}

fn no_missing(parsed: &Parsed<'_>, missing: &[&str], status: Status) -> Result<Status, LineError> {
    if missing.is_empty() {
        Ok(status)
    } else {
        Err(parsed.bad("the field 'missing' is only for 'missing_artifacts'"))
    }
}

fn read_heartbeat(parsed: &Parsed<'_>) -> Result<Heartbeat, LineError> {
    Ok(Heartbeat {
        last_frame_ms: optional(parsed, "last_frame_ms", Field::number)?,
        last_captured_ms: optional(parsed, "last_captured_ms", Field::number)?,
    })
}

fn read_error(parsed: &Parsed<'_>) -> Result<ErrorMessage, LineError> {
    Ok(ErrorMessage {
        message: required(parsed, "message", Field::text)?.to_string(),
    })
}

fn required<'p, 'a, T>(
    parsed: &'p Parsed<'a>,
    name: &str,
    read: impl Fn(&'p Field<'a>) -> Result<T, LineError>,
) -> Result<T, LineError> {
    match parsed.field(name) {
        Some(field) => read(field),
        None => Err(parsed.missing(name)),
    }
}

fn optional<'p, 'a, T>(
    parsed: &'p Parsed<'a>,
    name: &str,
    read: impl Fn(&'p Field<'a>) -> Result<T, LineError>,
) -> Result<Option<T>, LineError> {
    match parsed.field(name) {
        Some(field) => read(field).map(Some),
        None => Ok(None),
    }
}
