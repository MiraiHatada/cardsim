//! 読み手の組み立てと、数字の見本の中身の扱い。

use std::borrow::Cow;

use cardsim_files::DataDirs;
use cardsim_nerve::{Artifact, Hud};
use cardsim_vision::reader::ReaderConfig;
use cardsim_vision::serve::Frame;

/// テストの一時ディレクトリ。データディレクトリのルートにする。
fn data_root(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "cardsim-vision-reader-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos())
    ));
    match std::fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => panic!("cannot remove {}: {error}", root.display()),
    }
    std::fs::create_dir_all(&root).expect("the temporary data root");
    root
}

/// 画面と同じ縦横比の、何も写っていないフレーム。
fn empty_frame() -> Frame {
    let image = image::RgbaImage::from_pixel(1920, 1080, image::Rgba([10, 20, 30, 255]));
    let (width, height) = image.dimensions();
    Frame {
        width,
        height,
        rgba: image.into_raw(),
        time_ms: 0,
    }
}

/// 見本を渡さなければ成果物の不足に数え、誤りにしない。数字を読まずに組み立てと読みを続ける。
#[test]
fn a_missing_digit_sample_is_a_missing_artifact_not_an_error() {
    let root = data_root("missing");
    let dirs = DataDirs::new(&root);
    let built = ReaderConfig {
        no_hand: true,
        no_board: true,
        no_crests: true,
        ..ReaderConfig::default()
    }
    .build(&dirs, Box::new(std::io::sink()));
    let missing = built.reader.missing_artifacts();
    assert!(missing.contains(&Artifact::Digits), "{missing:?}");
    assert!(built.error.is_none(), "{:?}", built.error);

    let mut reader = built.reader;
    let reading = reader.read(&empty_frame()).expect("read continues");
    assert_eq!(reading.hud, Hud::default());
    std::fs::remove_dir_all(&root).expect("the temporary directory is removed");
}

/// 目印の見本を渡さなければ成果物の不足に数え、誤りにしない。
#[test]
fn a_missing_mark_sample_is_a_missing_artifact_not_an_error() {
    let root = data_root("missing-marks");
    let dirs = DataDirs::new(&root);
    let built = ReaderConfig {
        no_hand: true,
        no_board: true,
        no_crests: true,
        ..ReaderConfig::default()
    }
    .build(&dirs, Box::new(std::io::sink()));
    let missing = built.reader.missing_artifacts();
    assert!(missing.contains(&Artifact::Marks), "{missing:?}");
    assert!(built.error.is_none(), "{:?}", built.error);
    std::fs::remove_dir_all(&root).expect("the temporary directory is removed");
}

/// 形の合わない目印の見本は成果物の不足に数え、読みを止めない。
#[test]
fn broken_mark_samples_are_a_missing_artifact() {
    let root = data_root("broken-marks");
    let dirs = DataDirs::new(&root);
    let built = ReaderConfig {
        marks: Some(Cow::Borrowed(&b"not a marks file"[..])),
        no_hand: true,
        no_board: true,
        no_crests: true,
        ..ReaderConfig::default()
    }
    .build(&dirs, Box::new(std::io::sink()));
    assert!(built.reader.missing_artifacts().contains(&Artifact::Marks));
    assert!(built.error.is_none(), "{:?}", built.error);
    std::fs::remove_dir_all(&root).expect("the temporary directory is removed");
}

/// 2×2のフレームは panic せず、空の読みになる。
#[test]
fn a_tiny_frame_reads_without_panicking() {
    let root = data_root("tiny");
    let dirs = DataDirs::new(&root);
    let built = ReaderConfig {
        no_hand: true,
        no_board: true,
        no_crests: true,
        ..ReaderConfig::default()
    }
    .build(&dirs, Box::new(std::io::sink()));
    let mut reader = built.reader;
    let frame = Frame {
        width: 2,
        height: 2,
        rgba: vec![10; 16],
        time_ms: 0,
    };
    let reading = reader.read(&frame).expect("the tiny frame reads");
    assert_eq!(reading.hud, Hud::default());
    assert_eq!(reading.hand, None);
    assert_eq!(reading.board, None);
    std::fs::remove_dir_all(&root).expect("the temporary directory is removed");
}

/// 形の合わない見本は誤りとして返し、成果物の不足にも数える。
#[test]
fn broken_digit_samples_are_an_error_and_a_missing_artifact() {
    let root = data_root("broken");
    let dirs = DataDirs::new(&root);
    let built = ReaderConfig {
        digits: Some(Cow::Borrowed(&b"not a digits file"[..])),
        no_hand: true,
        no_board: true,
        no_crests: true,
        ..ReaderConfig::default()
    }
    .build(&dirs, Box::new(std::io::sink()));
    assert!(built.reader.missing_artifacts().contains(&Artifact::Digits));
    let error = built.error.expect("a broken digit sample is an error");
    assert!(error.contains("bad magic"), "{error}");
    std::fs::remove_dir_all(&root).expect("the temporary directory is removed");
}
