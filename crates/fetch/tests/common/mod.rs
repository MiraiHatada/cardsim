#![expect(
    dead_code,
    reason = "the shared test helpers are not used by every test binary"
)]

//! 取得したデータが必要なテストの入口。
//!
//! `data/` は git に無い。
//! 無ければ、足りないパスと用意の仕方を出して失敗する。
//! 飛ばすと、何も確かめずに通ったように見える。

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use cardsim_data::{CardCatalog, DataLang};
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

/// リポジトリのルート（`crates/fetch` の2つ上）。
pub(crate) fn root() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("crates/fetch is under the repository root")
            .to_path_buf()
    })
}

/// `fetched/<name>`。無ければ落ちる。
pub(crate) fn require_raw_file(name: &str) -> PathBuf {
    let path = data_dirs().fetched().join(name);
    assert!(
        path.is_file(),
        "{} is missing: {FETCH}; data/ is not tracked by git, so a fresh checkout has none of it",
        path.display()
    );
    path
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

/// `fetched/cards.json` を読んだカタログ。無ければ落ちる。
pub(crate) fn require_catalog() -> CardCatalog {
    let path = require_cards_json();
    cardsim_files::load_catalog(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()))
}

/// 弾 `number` の環境で使える弾の番号 [rule:deck.rotation]。`CardSet::card_sets` と同じ読み方。
pub(crate) fn rotation_card_sets(number: u8) -> Vec<u8> {
    let first = number.saturating_sub(5).max(1);
    let mut card_sets = vec![0];
    card_sets.extend(first..=number);
    card_sets
}
