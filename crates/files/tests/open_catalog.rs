//! `open_catalog` が `.bin` を使うのは、今の版で元の取得物が変わっていないときだけ。
//! それ以外は `cards.json` から作り直し、作り直したことを返す。

use std::path::{Path, PathBuf};

use cardsim_core::CardId;
use cardsim_data::CatalogFileError;
use cardsim_files::{CATALOG_FILE, RebuildReason, load_catalog, open_catalog};
use cardsim_raw::{CONVERT_VERSION, convert, source_key};

/// テストごとの空の作業場所。並べて走るテストが互いのファイルに触れない。
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("cardsim-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create the scratch dir");
        Self(dir)
    }

    fn cards_json(&self) -> PathBuf {
        self.0.join("cards.json")
    }

    fn cache(&self) -> PathBuf {
        self.0.join("cache")
    }

    fn bin(&self) -> PathBuf {
        self.cache().join(CATALOG_FILE)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 1枚のカードの取得物。`name` でカードの名前を変える。
fn site(name: &str) -> String {
    format!(
        r#"{{
        "fetched_at": "2026-11-01T00:00:00+00:00",
        "card_details": {{
            "100": {{
                "common": {{
                    "card_id": 100, "name": "{name}", "class": 3, "type": 4, "cost": 1,
                    "atk": 0, "life": 0, "is_token": false, "is_include_rotation": true,
                    "skill_text": "<color=Keyword>Xは2</color>", "card_set_id": 10001, "rarity": 1
                }}
            }}
        }}
    }}"#
    )
}

fn name_of(catalog: &cardsim_data::CardCatalog) -> &str {
    &catalog.get(CardId::new(100)).expect("card 100").def.name
}

fn write(path: &Path, bytes: impl AsRef<[u8]>) {
    std::fs::write(path, bytes).expect("write the test file");
}

#[test]
fn the_first_open_builds_the_cache_and_the_next_reads_it() {
    let scratch = Scratch::new("first");
    write(&scratch.cards_json(), site("A"));

    let first = open_catalog(&scratch.cards_json(), &scratch.cache()).expect("open");
    assert_eq!(first.rebuilt, Some(RebuildReason::Missing));
    assert_eq!(first.cache_warning, None);
    assert!(scratch.bin().is_file(), "the cache was not written");

    let second = open_catalog(&scratch.cards_json(), &scratch.cache()).expect("open");
    assert_eq!(second.rebuilt, None, "the fresh cache was not used");
    let direct = load_catalog(&scratch.cards_json()).expect("load");
    assert_eq!(second.catalog, direct);
    assert_eq!(first.catalog, direct);
    assert_eq!(
        second.catalog.fetched_at(),
        Some("2026-11-01T00:00:00+00:00")
    );
}

#[test]
fn a_changed_cards_json_rebuilds_and_never_serves_the_old_catalog() {
    let scratch = Scratch::new("changed");
    write(&scratch.cards_json(), site("A"));
    open_catalog(&scratch.cards_json(), &scratch.cache()).expect("open");

    write(&scratch.cards_json(), site("B"));
    let opened = open_catalog(&scratch.cards_json(), &scratch.cache()).expect("open");
    assert_eq!(opened.rebuilt, Some(RebuildReason::SourceChanged));
    assert_eq!(name_of(&opened.catalog), "B");
    // 書き直した `.bin` は次から使う。
    let again = open_catalog(&scratch.cards_json(), &scratch.cache()).expect("open");
    assert_eq!(again.rebuilt, None);
    assert_eq!(name_of(&again.catalog), "B");
}

#[test]
fn another_format_version_rebuilds() {
    let scratch = Scratch::new("version");
    write(&scratch.cards_json(), site("A"));
    open_catalog(&scratch.cards_json(), &scratch.cache()).expect("open");

    let mut bytes = std::fs::read(scratch.bin()).expect("read the cache");
    let found = cardsim_data::CATALOG_FORMAT_VERSION + 1;
    bytes[8..12].copy_from_slice(&found.to_le_bytes());
    write(&scratch.bin(), &bytes);
    let opened = open_catalog(&scratch.cards_json(), &scratch.cache()).expect("open");
    assert_eq!(
        opened.rebuilt,
        Some(RebuildReason::File(CatalogFileError::Version {
            found,
            want: cardsim_data::CATALOG_FORMAT_VERSION,
        }))
    );
    assert_eq!(
        open_catalog(&scratch.cards_json(), &scratch.cache())
            .expect("open")
            .rebuilt,
        None,
        "the rebuilt cache was not written back"
    );
}

#[test]
fn a_broken_or_cut_cache_rebuilds() {
    let scratch = Scratch::new("broken");
    write(&scratch.cards_json(), site("A"));
    open_catalog(&scratch.cards_json(), &scratch.cache()).expect("open");
    let good = std::fs::read(scratch.bin()).expect("read the cache");

    // 本体の名前の1バイトを変える（チェックサムが合わなくなる）。
    let mut broken = good.clone();
    let last = broken.len() - 1;
    broken[last] ^= 0xff;
    write(&scratch.bin(), &broken);
    let opened = open_catalog(&scratch.cards_json(), &scratch.cache()).expect("open");
    assert!(
        matches!(
            opened.rebuilt,
            Some(RebuildReason::File(CatalogFileError::Corrupt(_)))
        ),
        "{:?}",
        opened.rebuilt
    );
    assert_eq!(name_of(&opened.catalog), "A");

    write(&scratch.bin(), &good[..good.len() / 2]);
    let opened = open_catalog(&scratch.cards_json(), &scratch.cache()).expect("open");
    assert!(
        matches!(
            opened.rebuilt,
            Some(RebuildReason::File(CatalogFileError::Truncated { .. }))
        ),
        "{:?}",
        opened.rebuilt
    );
    assert_eq!(name_of(&opened.catalog), "A");
}

#[test]
fn an_unwritable_cache_still_returns_the_catalog_with_a_warning() {
    let scratch = Scratch::new("unwritable");
    write(&scratch.cards_json(), site("A"));
    // ディレクトリの名前のファイルがあると、ディレクトリを作れない。
    write(&scratch.cache(), "not a directory");
    let opened = open_catalog(&scratch.cards_json(), &scratch.cache()).expect("open");
    assert!(opened.rebuilt.is_some());
    assert!(
        opened.cache_warning.is_some(),
        "no warning for the unwritten cache"
    );
    assert_eq!(name_of(&opened.catalog), "A");
}

#[test]
fn a_cache_from_another_conversion_version_rebuilds() {
    let scratch = Scratch::new("convert-version");
    write(&scratch.cards_json(), site("A"));
    let source = std::fs::read(scratch.cards_json()).expect("read cards.json");
    let (imported, _) = convert(source.as_slice()).expect("convert");
    std::fs::create_dir_all(scratch.cache()).expect("create the cache dir");
    let cache_with = |convert_version: u32| {
        let bytes = cardsim_data::encode_catalog(source_key(convert_version, &source), &imported)
            .expect("encode to memory");
        write(&scratch.bin(), &bytes);
    };

    // 同じ取得物から、変換の版だけが違う変換で書いた `.bin` は使わない。
    cache_with(CONVERT_VERSION + 1);
    let opened = open_catalog(&scratch.cards_json(), &scratch.cache()).expect("open");
    assert_eq!(opened.rebuilt, Some(RebuildReason::SourceChanged));

    // 今の変換の版の `.bin` は使う。
    cache_with(CONVERT_VERSION);
    let opened = open_catalog(&scratch.cards_json(), &scratch.cache()).expect("open");
    assert_eq!(opened.rebuilt, None);
}
