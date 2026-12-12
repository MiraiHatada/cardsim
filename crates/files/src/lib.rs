//! 利用者のデータディレクトリと、目録を開く所、記録とデッキのファイル。
//!
//! `fetched/`・`cache/`・`user/` の場所を決める（[`DataDirs`]）。
//! 目録の `.bin`（既定は `cache/catalog.bin`）が今の変換の版と `cards.json` のバイト列に適合すればそれを読み、それ以外は `cards.json` から作り直す（[`open_catalog`]）。
//! 変換だけをする [`load_catalog`] も持つ。
//!
//! `.kamo` の記録の読み書き（[`read_file`]・[`write_file`]・[`replace_file`]）と、その誤り [`RecordFileError`] を持つ。
//! `.damo` の読み込み（[`load_deck`]・[`list_decks`]・[`deck_display_name`]）と、記録のファイル名に使う時刻（[`file_stamp`]）も持つ。
//! 記録の文法は `cardsim-kamo`、記録と対局の対応は `cardsim-record`、デッキの検査は `cardsim-deckcheck` が持つ。
//!
//! 画面の設定のファイル（`settings.toml`）の読み書き（[`settings`]）も持つ。値はこの crate の型でやり取りし、`toml` の型を外へ出さない。
//!
//! 取得物（`fetched/`）の `cards.json` の欄・効果文の記法と、言語ごとに変わる名前は `cardsim-raw` が持つ。
//! この crate は通信と取得の手順を持たず、ライブラリは生のJSONの欄を直接読まない。
//! `card` の例だけは、英語名を並べるために `cards_en.json` の欄を直に読む。

mod catalog;
mod deck;
pub mod dirs;
mod record_file;
pub mod settings;
mod time;

pub use catalog::{
    CATALOG_FILE, FilesError, OpenedCatalog, RebuildReason, load_catalog, open_catalog,
};
pub use deck::{deck_display_name, list_decks, load_deck};
pub use dirs::DataDirs;
pub use record_file::{RecordFileError, read_file, replace_file, write_file};
pub use time::file_stamp;
