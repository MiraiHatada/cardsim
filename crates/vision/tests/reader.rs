//! 読み手の組み立てと、データディレクトリの数字の見本の扱い。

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

/// 見本が無ければ成果物の不足として記録し、数字を読まずに組み立てと読みを続ける。
#[test]
fn a_missing_digits_file_is_missing_not_an_error() {
    let root = data_root("missing");
    let dirs = DataDirs::new(&root);
    let built = ReaderConfig {
        no_hand: true,
        no_board: true,
        no_ncc: true,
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

/// 有るのに壊れた見本は、誤りとして返る。数字を読めない成果物にも数える。
#[test]
fn a_broken_digits_file_is_an_error() {
    let root = data_root("broken");
    let dirs = DataDirs::new(&root);
    std::fs::create_dir_all(dirs.recognition()).expect("the recognition directory");
    std::fs::write(dirs.recognition().join("digits.bin"), b"not a digits file")
        .expect("the broken digits file");
    let built = ReaderConfig {
        no_hand: true,
        no_board: true,
        no_ncc: true,
        ..ReaderConfig::default()
    }
    .build(&dirs, Box::new(std::io::sink()));
    assert!(built.reader.missing_artifacts().contains(&Artifact::Digits));
    let error = built.error.expect("a broken digits file is an error");
    assert!(error.contains("bad magic"), "{error}");
    std::fs::remove_dir_all(&root).expect("the temporary directory is removed");
}

/// 名指した見本のパスに無いのは、打ち間違いを黙って通さないよう誤りにする。
#[test]
fn a_named_digits_file_that_is_missing_is_an_error() {
    let root = data_root("named");
    let dirs = DataDirs::new(&root);
    let named = root.join("no-such-digits.bin");
    let built = ReaderConfig {
        digits: Some(named.clone()),
        no_hand: true,
        no_board: true,
        no_ncc: true,
        ..ReaderConfig::default()
    }
    .build(&dirs, Box::new(std::io::sink()));
    let error = built
        .error
        .expect("a named digits file that is missing is an error");
    assert!(error.contains(&named.display().to_string()), "{error}");
    std::fs::remove_dir_all(&root).expect("the temporary directory is removed");
}
