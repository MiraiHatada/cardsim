//! `.kamo` の記録のファイルの読み書き。1ファイル1局。
//!
//! 記録の文法は `cardsim-kamo`、記録と対局の対応は `cardsim-record`。
//! ファイルの読み書きは shell のこの crate が持つ。

use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use cardsim_kamo::{Record, parse_record, write_record};

/// `.kamo` の記録のファイルを読めなかった、または書き込めなかった。
#[derive(Debug)]
pub enum RecordFileError {
    /// ファイルを開けない、または読めない。
    Read { path: String, message: String },
    /// ファイルを書き込めないか、親のディレクトリを作れない。
    Write { path: String, message: String },
    /// `.kamo` でないファイル。
    Extension { path: String },
    /// `.kamo` の行を読めない。
    Parse(cardsim_kamo::ReadError),
}

impl std::fmt::Display for RecordFileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Read { path, message } => write!(f, "cannot read {path}: {message}"),
            Self::Write { path, message } => write!(f, "cannot write {path}: {message}"),
            Self::Extension { path } => write!(f, "{path}: a record file has the .kamo extension"),
            Self::Parse(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for RecordFileError {}

/// `path` の `.kamo` の記録を読む。`.kamo` でないファイルは明示的なエラーにする。
pub fn read_file(path: &Path) -> Result<Record, RecordFileError> {
    if !has_kamo_extension(path) {
        return Err(RecordFileError::Extension {
            path: path.display().to_string(),
        });
    }
    let text = fs::read_to_string(path).map_err(|error| RecordFileError::Read {
        path: path.display().to_string(),
        message: error.to_string(),
    })?;
    parse_record(&text).map_err(RecordFileError::Parse)
}

/// `record` を `path` に `.kamo` として書き込む。親のディレクトリが無ければ作る。
pub fn write_file(path: &Path, record: &Record) -> Result<(), RecordFileError> {
    if !has_kamo_extension(path) {
        return Err(RecordFileError::Extension {
            path: path.display().to_string(),
        });
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|error| RecordFileError::Write {
            path: parent.display().to_string(),
            message: error.to_string(),
        })?;
    }
    fs::write(path, write_record(record)).map_err(|error| RecordFileError::Write {
        path: path.display().to_string(),
        message: error.to_string(),
    })
}

/// `path` の `.kamo` の記録を `record` で置き換える。
/// 同じディレクトリの一時のファイルに書いてから `rename` で置き換えるので、途中で失敗しても `path` の元のファイルは壊れない。
pub fn replace_file(path: &Path, record: &Record) -> Result<(), RecordFileError> {
    if !has_kamo_extension(path) {
        return Err(RecordFileError::Extension {
            path: path.display().to_string(),
        });
    }
    let (temp, mut file) = create_temporary(path)?;
    let written = file
        .write_all(write_record(record).as_bytes())
        .and_then(|()| file.sync_all());
    drop(file);
    if let Err(error) = written.and_then(|()| fs::rename(&temp, path)) {
        let _ = fs::remove_file(&temp);
        return Err(RecordFileError::Write {
            path: path.display().to_string(),
            message: error.to_string(),
        });
    }
    Ok(())
}

/// `path` と同じディレクトリに、どのファイルとも重ならない一時のファイルを新しく作る。
///
/// 既にある名前は使わない（`create_new`）ので、同時に走る別の書き直しや残った一時のファイルを切り詰めない。
fn create_temporary(path: &Path) -> Result<(PathBuf, fs::File), RecordFileError> {
    let error = |message: String| RecordFileError::Write {
        path: path.display().to_string(),
        message,
    };
    let Some(name) = path.file_name() else {
        return Err(error(
            "the path has no file name to write beside".to_string(),
        ));
    };
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    for attempt in 0..100u32 {
        let mut temp = OsString::from(name);
        temp.push(format!(".{}.{attempt}.tmp", std::process::id()));
        let temp = parent.map_or_else(|| PathBuf::from(&temp), |parent| parent.join(&temp));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
        {
            Ok(file) => return Ok((temp, file)),
            Err(failure) if failure.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(failure) => return Err(error(failure.to_string())),
        }
    }
    Err(error(
        "no free name for a temporary file beside the record".to_string(),
    ))
}

/// ファイル名が `.kamo` で終わるか（大文字と小文字を区別しない）。
fn has_kamo_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("kamo"))
}
