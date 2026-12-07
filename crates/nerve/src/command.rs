//! appから目へ送る命令。

use alloc::string::{String, ToString};

use crate::line::{Envelope, Field, LineError, Parsed, Writer};

/// appから目への1件。
#[derive(Clone, Debug, PartialEq)]
pub struct CommandLine {
    pub envelope: Envelope,
    pub command: Command,
}

/// appから目へ送る種別。
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// 読みを始める。
    Start,
    /// 読みを止める。
    Stop,
    /// 撮る間隔を変える。
    SetInterval { ms: u64 },
    /// 撮るウィンドウを選ぶ。`title` はウィンドウのタイトル。
    SelectWindow { title: String },
    /// セッションの保存を始める。
    StartSession { mode: SessionMode },
    /// セッションの保存を止める。
    StopSession,
    /// 目のプロセスを終える。
    Quit,
    /// 知らない種別の行。`name` は行にあった種別。
    Unknown { name: String },
}

/// セッションの残し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionMode {
    /// 撮ったフレームを全部残す。
    All,
    /// 変化したフレームだけ残す。
    Changes,
}

impl SessionMode {
    pub fn name(self) -> &'static str {
        match self {
            SessionMode::All => "all",
            SessionMode::Changes => "changes",
        }
    }

    fn parse(word: &str) -> Option<Self> {
        match word {
            "all" => Some(SessionMode::All),
            "changes" => Some(SessionMode::Changes),
            _ => None,
        }
    }
}

/// appから目への1行を書く。行の終わりにLFを1つ付ける。
pub fn write_command(envelope: Envelope, command: &Command) -> String {
    let mut writer = Writer::new(envelope, command_kind(command));
    match command {
        Command::Start
        | Command::Stop
        | Command::StopSession
        | Command::Quit
        | Command::Unknown { .. } => {}
        Command::SetInterval { ms } => writer.number("ms", ms),
        Command::SelectWindow { title } => writer.text("title", title),
        Command::StartSession { mode } => writer.word("mode", mode.name()),
    }
    writer.finish()
}

/// appから目への1行を読む。知らない種別は [`Command::Unknown`] で返し、行は捨てない。
pub fn read_command(line: &str) -> Result<CommandLine, LineError> {
    let parsed = crate::line::parse(line)?;
    let command = match parsed.kind {
        "start" => Command::Start,
        "stop" => Command::Stop,
        "set_interval" => Command::SetInterval {
            ms: required(&parsed, "ms", Field::number)?,
        },
        "select_window" => Command::SelectWindow {
            title: required(&parsed, "title", Field::text)?.to_string(),
        },
        "start_session" => Command::StartSession {
            mode: required(&parsed, "mode", |field| {
                enum_word(field, SessionMode::parse, "session mode")
            })?,
        },
        "stop_session" => Command::StopSession,
        "quit" => Command::Quit,
        name => Command::Unknown {
            name: name.to_string(),
        },
    };
    Ok(CommandLine {
        envelope: parsed.envelope,
        command,
    })
}

fn command_kind(command: &Command) -> &str {
    match command {
        Command::Start => "start",
        Command::Stop => "stop",
        Command::SetInterval { .. } => "set_interval",
        Command::SelectWindow { .. } => "select_window",
        Command::StartSession { .. } => "start_session",
        Command::StopSession => "stop_session",
        Command::Quit => "quit",
        Command::Unknown { name } => name,
    }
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

fn enum_word<T>(
    field: &Field<'_>,
    parse: impl Fn(&str) -> Option<T>,
    what: &str,
) -> Result<T, LineError> {
    let word = field.word()?;
    parse(word).ok_or_else(|| LineError::new(alloc::format!("unknown {what} '{word}'"), field.at()))
}
