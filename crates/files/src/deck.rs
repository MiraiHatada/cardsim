//! デッキのファイル（`.damo`）の読み込みと、表示に使うデッキ名。
//!
//! デッキの検査そのものは `cardsim-deckcheck` が持つ。

use std::path::{Path, PathBuf};

use cardsim_kamo::{DeckFile, parse_deck};

/// `path` の `.damo` を読む。
pub fn load_deck(path: &Path) -> Result<DeckFile, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse_deck(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// `dir` 内の `*.damo` をファイル名順に読み込む。読めないファイルがあればエラーにする。
///
/// 開発の道具とテストが `fixtures/decks/` のようなフォルダからデッキを読むための口。
/// 製品のデッキは利用者のDB（`cardsim-store`）が持つ。
pub fn list_decks(dir: &Path) -> Result<Vec<(PathBuf, DeckFile)>, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut paths = Vec::new();
    for entry in entries {
        let path = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
        if path.extension().is_some_and(|ext| ext == "damo") {
            paths.push(path);
        }
    }
    paths.sort();
    paths
        .into_iter()
        .map(|path| load_deck(&path).map(|deck| (path, deck)))
        .collect()
}

/// 画面に出すデッキ名。
/// デッキ名があればそれ、無ければ拡張子を除いたファイル名。
/// ファイル名も無ければパスをそのまま使う。
pub fn deck_display_name(file: &DeckFile, path: &Path) -> String {
    if let Some(name) = file.deck.name().filter(|name| !name.is_empty()) {
        return name.to_string();
    }
    path.file_stem().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}
