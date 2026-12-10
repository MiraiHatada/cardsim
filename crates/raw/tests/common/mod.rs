#![expect(
    dead_code,
    reason = "the shared test helpers are not used by every test binary"
)]

//! 取得物の変換のテストの入口。
//!
//! `data/` は git に無い。
//! 取得したデータが要るテストは、無ければ足りないパスと用意の仕方を出して失敗する。
//! 飛ばすと、何も確かめずに通ったように見える。

use std::path::PathBuf;
use std::sync::OnceLock;

use cardsim_data::{CardCatalog, DataLang};
use cardsim_files::DataDirs;
use cardsim_raw::{ConvertError, convert};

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

/// 取得の形のJSONを変換して目録にする。目録の検査のエラーは変換のエラーに寄せる。
pub(crate) fn catalog_from(json: &[u8]) -> Result<CardCatalog, ConvertError> {
    let (imported, _) = convert(json)?;
    match CardCatalog::from_import(imported) {
        Ok(catalog) => Ok(catalog),
        Err(cardsim_data::CatalogError::Invalid(msg)) => Err(ConvertError::Invalid(msg)),
    }
}
