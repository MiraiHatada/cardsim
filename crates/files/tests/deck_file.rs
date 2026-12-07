//! `.damo` の読み込みと、ディレクトリの一覧。

use std::path::{Path, PathBuf};

use cardsim_files::{list_decks, load_deck};

/// テストごとの一時ディレクトリ。前回の残りを消してから作る。
fn directory(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a place to write");
    dir
}

fn write(dir: &Path, name: &str, text: &str) {
    std::fs::write(dir.join(name), text).expect("write a deck");
}

#[test]
fn the_list_reads_damo_files_in_file_name_order() {
    let dir = directory("deck-file-list");
    write(
        &dir,
        "b.damo",
        "damo 1\ndeck-name \"b\"\nclass sword\ncard 1 count:40\n",
    );
    write(
        &dir,
        "a.damo",
        "damo 1\ndeck-name \"a\"\nclass forest\ncard 2 count:40\n",
    );
    write(&dir, "notes.txt", "not a deck");

    let decks = list_decks(&dir).expect("the deck files are readable");
    let names: Vec<String> = decks
        .iter()
        .map(|(path, _)| {
            path.file_name()
                .expect("a file name")
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(names, ["a.damo", "b.damo"]);
    assert_eq!(decks[0].1.deck.name(), Some("a"));
    assert_eq!(decks[1].1.deck.name(), Some("b"));
}

#[test]
fn a_broken_damo_stops_the_list() {
    let dir = directory("deck-file-broken");
    write(&dir, "a.damo", "damo 1\nclass sword\ncard 1 count:40\n");
    write(&dir, "b.damo", "damo 1\nclass sword\ncard 1\n");

    let error = list_decks(&dir).expect_err("a deck without a count");
    assert!(error.contains("b.damo"), "{error}");
}

#[test]
fn a_deck_is_read_from_its_file() {
    let dir = directory("deck-file-load");
    let path = dir.join("deck.damo");
    write(
        &dir,
        "deck.damo",
        "damo 1\ndeck-name \"名前\"\nclass rune\ncard 3 [名前] count:2\n",
    );

    let deck = load_deck(&path).expect("the deck is readable");
    assert_eq!(deck.deck.name(), Some("名前"));
    assert_eq!(deck.deck.cards.len(), 1);
    assert_eq!(deck.deck.cards[0].value.id.raw(), 3);
    assert_eq!(deck.deck.cards[0].value.count, 2);
}
