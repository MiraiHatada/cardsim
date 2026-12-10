#![allow(
    dead_code,
    reason = "the shared test helpers are not used by every test binary; the probe tests use them each"
)]

//! 振る舞いのテストの入口。カードIDテーブルとスクリプトだけを読み、取得したデータは読まない。
//!
//! 取得したデータを読む入口は `common/fetched_data.rs` に分けてある。
//! 振る舞いのテストはこちらだけを取り込み、データの入口を呼べない。

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use cardsim_core::CardDb;

/// ビルドのカードIDテーブルとスクリプトから作った `CardDb`。名前は `card-<id>`。
pub(crate) fn card_db() -> CardDb {
    cardsim_cards::card_db()
}

/// リポジトリのルート（`crates/probe` の2つ上）。
pub(crate) fn root() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("crates/probe is under the repository root")
            .to_path_buf()
    })
}
