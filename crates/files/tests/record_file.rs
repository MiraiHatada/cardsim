//! `.kamo` の記録のファイルの読み書き。1ファイル1局。

use std::path::PathBuf;

use cardsim_files::{RecordFileError, read_file, replace_file, write_file};
use cardsim_kamo::{Record, parse_record, write_record};

/// 読み書きする記録。カード名を持たない、手で書いた最小の記録。
fn sample_record() -> Record {
    const TEXT: &str = r#"kamo 1 record full
format rotation environment:10.3
seat first player:"first" agent:human class:sword
seat second player:"second" agent:human class:dragon
viewpoint none
hand first:visible second:visible

deck first source:declared
card 11111110 count:40
end-deck

deck second source:declared
card 11112110 count:40
end-deck

opening
mulligan first return:-
mulligan second return:-
result draw
"#;
    parse_record(TEXT).expect("the sample record parses")
}

/// `CARGO_TARGET_TMPDIR` 内のテスト用パス。
fn temp_path(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir.join(name)
}

#[test]
fn a_record_round_trips_through_a_file() {
    let record = sample_record();
    let path = temp_path("one.kamo");
    write_file(&path, &record).expect("write");
    let read = read_file(&path).expect("read");
    assert_eq!(read, record);
    std::fs::remove_file(&path).ok();
}

#[test]
fn a_kamo_file_with_a_line_that_does_not_parse_is_an_error() {
    let path = temp_path("broken.kamo");
    std::fs::write(&path, "not a record\n").expect("write");
    match read_file(&path) {
        Err(RecordFileError::Parse(_)) => {}
        other => panic!("expected a parse error, got {other:?}"),
    }
    std::fs::remove_file(&path).ok();
}

#[test]
fn a_file_with_another_extension_is_refused() {
    let record = sample_record();
    let path = temp_path("old.json");
    std::fs::write(&path, write_record(&record)).expect("write");
    match read_file(&path) {
        Err(RecordFileError::Extension { .. }) => {}
        other => panic!("expected an extension error, got {other:?}"),
    }
    std::fs::remove_file(&path).ok();
}

#[test]
fn a_record_is_replaced_in_place() {
    let record = sample_record();
    let path = temp_path("replace.kamo");
    write_file(&path, &record).expect("write");
    let mut changed = record.clone();
    changed.format.value.environment.revision += 1;
    replace_file(&path, &changed).expect("replace");
    assert_eq!(read_file(&path).expect("read"), changed);
    std::fs::remove_file(&path).ok();
}

#[test]
fn writing_with_another_extension_is_refused() {
    let record = sample_record();
    let path = temp_path("written.json");
    match write_file(&path, &record) {
        Err(RecordFileError::Extension { .. }) => {}
        other => panic!("expected an extension error, got {other:?}"),
    }
    match replace_file(&path, &record) {
        Err(RecordFileError::Extension { .. }) => {}
        other => panic!("expected an extension error, got {other:?}"),
    }
    assert!(!path.exists(), "nothing is written");
}

#[test]
fn a_read_failure_and_a_write_failure_say_which_they_are() {
    // 無いファイルは開けないので `Read`。
    let missing = temp_path("missing-record.kamo");
    std::fs::remove_file(&missing).ok();
    match read_file(&missing) {
        Err(error @ RecordFileError::Read { .. }) => {
            assert!(error.to_string().starts_with("cannot read "), "{error}");
        }
        other => panic!("expected a read error, got {other:?}"),
    }

    // 親のパスがファイルなので、親のディレクトリを作れず `Write`。
    let parent = temp_path("not-a-directory");
    std::fs::write(&parent, "a file").expect("write");
    match write_file(&parent.join("one.kamo"), &sample_record()) {
        Err(error @ RecordFileError::Write { .. }) => {
            assert!(error.to_string().starts_with("cannot write "), "{error}");
        }
        other => panic!("expected a write error, got {other:?}"),
    }
    std::fs::remove_file(&parent).ok();
}
