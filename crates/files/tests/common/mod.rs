//! 取得したデータが必要なテストの入口。
//!
//! `data/` は git に無い。無ければ、足りないパスと用意の仕方を出して失敗する。飛ばすと、何も確かめずに通ったように見える。

use std::path::PathBuf;
use std::sync::OnceLock;

use cardsim_data::DataLang;
use cardsim_files::DataDirs;

/// 取得したカード一覧と、その隣にある用語集・キーワード・FAQの用意の仕方。
const FETCH: &str = "fetch it with `cargo run -p cardsim-fetch --example fetch-cards -- --images` and \
                     `cargo run -p cardsim-fetch --example fetch-faq -- fetch`";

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

/// 取得したカード一覧 `fetched/cards.json`。
pub(crate) fn require_cards_json() -> PathBuf {
    let path = data_dirs().cards_json(DataLang::Ja);
    assert!(
        path.is_file(),
        "{} is missing: {FETCH}; data/ is not tracked by git, so a fresh checkout has none of it",
        path.display()
    );
    path
}
