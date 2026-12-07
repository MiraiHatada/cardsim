//! `--deck` の `.damo` の読み込み。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use cardsim_vision::names::load_deck_ids;

/// テストごとの一時ディレクトリ。前回の残りを消してから作る。
fn directory(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a place to write");
    dir
}

#[test]
fn a_damo_deck_gives_its_card_ids() {
    let dir = directory("eye-deck-damo");
    let path = dir.join("deck.damo");
    std::fs::write(
        &path,
        "damo 1\ndeck-name \"テスト\"\nclass sword\ncard 100 count:2\ncard 200 count:1\n",
    )
    .expect("write a deck");

    let ids = load_deck_ids(&path).expect("the deck is readable");
    assert_eq!(ids, HashSet::from([100, 200]));
}

#[test]
fn a_json_deck_is_not_read() {
    let dir = directory("eye-deck-json");
    let path = dir.join("deck.json");
    std::fs::write(&path, "{\"cards\":[{\"id\":100,\"count\":3}]}").expect("write a deck");

    let error = load_deck_ids(&path).expect_err("a JSON deck is not a .damo");
    assert!(error.contains("failed to parse deck"), "{error}");
}
