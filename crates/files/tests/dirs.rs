//! 利用者のデータディレクトリの解決。
//!
//! 解決の順は、起動の引数・環境変数・設定・既定。
//! 環境変数を触らないよう、[`DataDirs::resolve`] に4つの出どころをすべて渡して確かめる。

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use cardsim_files::DataDirs;

/// 引数・環境変数・設定・既定の順に、最初の値を使う。
#[test]
fn the_first_source_with_a_value_decides_the_root() {
    let settings = PathBuf::from("from-settings");
    let env = OsStr::new("from-env");
    let local = OsStr::new("local-app-data");
    let default = Path::new("local-app-data").join("cardsim");

    let dirs = DataDirs::resolve(
        Some(Path::new("from-argument")),
        Some(&settings),
        Some(env),
        Some(local),
    )
    .expect("the argument");
    assert_eq!(dirs.root(), Path::new("from-argument"));

    let dirs =
        DataDirs::resolve(None, Some(&settings), Some(env), Some(local)).expect("the environment");
    assert_eq!(dirs.root(), Path::new("from-env"));

    let dirs = DataDirs::resolve(None, Some(&settings), None, Some(local)).expect("the settings");
    assert_eq!(dirs.root(), settings);

    let dirs = DataDirs::resolve(None, None, None, Some(local)).expect("the default");
    assert_eq!(dirs.root(), default);
}

/// 既定は `%LOCALAPPDATA%\cardsim`、その下は3つに分かれる。
#[test]
fn the_default_root_has_the_three_places() {
    let dirs = DataDirs::resolve(None, None, None, Some(OsStr::new("local"))).expect("the default");
    assert_eq!(dirs.root(), Path::new("local").join("cardsim"));
    assert_eq!(dirs.fetched(), Path::new("local").join("cardsim/fetched"));
    assert_eq!(dirs.cache(), Path::new("local").join("cardsim/cache"));
    assert_eq!(dirs.user(), Path::new("local").join("cardsim/user"));
}

/// `LOCALAPPDATA` も無ければ、どこを見たかを含むエラーにする。
#[test]
fn no_source_at_all_is_an_error_that_names_the_sources() {
    let error = DataDirs::resolve(None, None, None, None).expect_err("no source");
    for source in [
        "--data-root",
        "CARDSIM_DATA_ROOT",
        "data_root",
        "LOCALAPPDATA",
    ] {
        assert!(error.contains(source), "{error}");
    }
}

/// 開発の設定（`.cargo/config.toml` の `CARDSIM_DATA_ROOT`）は、`relative = true` で設定のファイルがあるリポジトリの `data` を指す。
///
/// 予行などで環境変数が別のルートを指しているときは、実行時の値ではなく設定の値だけを確かめる。
#[test]
fn the_development_config_points_at_this_checkout() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(".cargo/config.toml");
    let config = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let mut in_env = false;
    let mut entry = None;
    for line in config.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_env = line == "[env]";
            continue;
        }
        if in_env && line.starts_with("CARDSIM_DATA_ROOT") {
            entry = Some(line.to_string());
        }
    }
    let entry = entry.unwrap_or_else(|| panic!("{} has no CARDSIM_DATA_ROOT", path.display()));
    assert!(entry.contains("value = \"data\""), "{entry}");
    assert!(entry.contains("relative = true"), "{entry}");

    // 実行時は、cargo が設定から置いた環境変数（か、呼んだ側の上書き）に従う。
    if let Some(value) = std::env::var_os("CARDSIM_DATA_ROOT") {
        let dirs = DataDirs::from_env(None).expect("the data root from the environment");
        assert_eq!(dirs.root(), Path::new(&value));
    }
}
