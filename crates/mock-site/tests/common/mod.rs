//! 取得したデータが必要なテストの入口。
//!
//! `data/` は git に無い。
//! ディレクトリはほかのテストと同じAPI（`cardsim_files::DataDirs`）から解く。
//! 無ければ、足りないものと用意の仕方を出して失敗する。
//! 飛ばすと、何も確かめずに通ったように見える。

use std::path::PathBuf;
use std::sync::OnceLock;

use cardsim_data::DataLang;
use cardsim_files::DataDirs;

/// 利用者のデータディレクトリ。
/// 開発のリポジトリは `.cargo/config.toml` の `CARDSIM_DATA_ROOT` が `<リポジトリ>/data` を指す。
pub(crate) fn data_dirs() -> &'static DataDirs {
    static DIRS: OnceLock<DataDirs> = OnceLock::new();
    DIRS.get_or_init(|| {
        DataDirs::from_env(None).unwrap_or_else(|error| {
            panic!("{error}; run `cargo test` from the repository so that .cargo/config.toml sets CARDSIM_DATA_ROOT")
        })
    })
}

/// 取得したデータのルート。無ければ落ちる。
pub(crate) fn require_data_dir() -> PathBuf {
    let dirs = data_dirs();
    let cards = dirs.cards_json(DataLang::Ja);
    assert!(
        cards.is_file(),
        "{} is missing: fetch it with \
         `cargo run -p cardsim-fetch --example fetch-cards -- --images`; \
         data/ is not tracked by git, so a fresh checkout has none of it",
        cards.display()
    );
    dirs.root().to_path_buf()
}
