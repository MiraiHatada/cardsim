//! テストが共有するカードIDテーブルと、リポジトリのデッキ。

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use cardsim_cards::{CardIdTable, card_db_at};
use cardsim_core::{CardDb, CardSet};
use cardsim_kamo::{DeckFile, parse_deck};
use cardsim_loadout::Environment;

/// リポジトリのルート。
pub fn root() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("crates/deckcheck is under the repository root")
            .to_path_buf()
    })
}

/// ビルドのカードIDテーブル。
pub fn table() -> CardIdTable {
    cardsim_cards::card_id_table()
}

/// カードIDテーブルの最新の環境。
pub fn newest_environment(table: &CardIdTable) -> Environment {
    let number = table.latest_card_set();
    Environment::new(number, cardsim_cards::last_serial(CardSet::new(number)))
}

/// `environment` の `CardDb`。`None` は最新。
pub fn db_at(environment: Option<Environment>, table: &CardIdTable) -> CardDb {
    card_db_at(environment, table).unwrap_or_else(|error| panic!("{error:?}"))
}

/// `dir` の直下のディレクトリ。
pub fn child_dirs(dir: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    dirs
}

/// `dir` の `*.damo` をファイル名順に読む。
pub fn decks_in(dir: &Path) -> Vec<(PathBuf, DeckFile)> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "damo")
        })
        .collect();
    paths.sort();
    paths
        .into_iter()
        .map(|path| {
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            let deck =
                parse_deck(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            (path, deck)
        })
        .collect()
}

/// ディレクトリ名 `<prefix><数>` の数。
pub fn number_after(dir: &Path, prefix: &str) -> Option<u8> {
    dir.file_name()?
        .to_str()?
        .strip_prefix(prefix)?
        .parse()
        .ok()
}
