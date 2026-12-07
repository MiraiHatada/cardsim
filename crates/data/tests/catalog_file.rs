//! 目録の `.bin` の書きと読み：書いたものがそのまま戻り、版の違い・切れ・壊れを明示のエラーにする。

use cardsim_core::{CardKind, Class, Rarity};
use cardsim_data::{
    CATALOG_FORMAT_VERSION, CardText, CatalogFileError, ImportedCard, ImportedCatalog,
    ImportedStyle, TextLine, TextScope, TextSection, encode_catalog, read_catalog,
};

/// 欄をひととおり埋めた小さな目録。`None` と空の並びも混ぜる。
fn sample() -> ImportedCatalog {
    ImportedCatalog {
        fetched_at: Some("2026-11-01T00:00:00+00:00".to_string()),
        cards: vec![
            ImportedCard {
                id: 10_001_110,
                base_card_id: 10_001_110,
                name: "試験用のフォロワー".to_string(),
                class: Class::Haven,
                kind: CardKind::Follower,
                cost: 3,
                atk: 2,
                life: -1,
                rarity: Some(Rarity::Legend),
                tribes: vec![(8, "土の印".to_string()), (21, "証拠".to_string())],
                is_token: false,
                rotation: true,
                card_set_id: 10_001,
                text: CardText {
                    sections: vec![
                        TextSection {
                            lines: vec![
                                TextLine {
                                    text: "本体".to_string(),
                                    ..TextLine::default()
                                },
                                TextLine {
                                    text: "（2）選ぶ".to_string(),
                                    scope: TextScope::Always,
                                    option: Some(1),
                                },
                            ],
                        },
                        TextSection {
                            lines: vec![
                                TextLine {
                                    text: "進化時".to_string(),
                                    scope: TextScope::Evolved,
                                    option: None,
                                },
                                TextLine {
                                    text: "超進化時".to_string(),
                                    scope: TextScope::SuperEvolved,
                                    option: Some(0),
                                },
                            ],
                        },
                    ],
                },
                evo_text: Some(CardText::plain_lines("進化後")),
                flavour_text: "物語".to_string(),
                evo_flavour_text: Some(String::new()),
                image_hash: "abc".to_string(),
                evo_image_hash: Some("def".to_string()),
                styles: vec![ImportedStyle {
                    name: "別の見た目".to_string(),
                    image_hash: "s1".to_string(),
                    evo_image_hash: None,
                    flavour_text: "別の物語".to_string(),
                }],
                faith_text: Some(CardText::plain_lines("信仰")),
                faith_link: Some(10_001_110),
                alt_forms: vec![10_001_112, 10_001_113],
                text_fingerprint: 0xfedc_ba98_7654_3210,
            },
            ImportedCard {
                id: 10_001_112,
                base_card_id: 10_001_112,
                name: "クレスト：試験".to_string(),
                kind: CardKind::Crest,
                rarity: None,
                ..Default::default()
            },
        ],
    }
}

fn written(source: u64, catalog: &ImportedCatalog) -> Vec<u8> {
    encode_catalog(source, catalog).expect("encode to memory")
}

#[test]
fn a_written_catalog_reads_back_unchanged() {
    let catalog = sample();
    let stored = read_catalog(&written(42, &catalog)).expect("read what was written");
    assert_eq!(stored.source_fingerprint, 42);
    assert_eq!(stored.catalog, catalog);

    let empty = ImportedCatalog::default();
    let stored = read_catalog(&written(0, &empty)).expect("an empty catalog");
    assert_eq!(stored.catalog, empty);
}

#[test]
fn another_format_version_is_an_error() {
    let mut bytes = written(42, &sample());
    // 版は印の後の4バイト。
    bytes[8..12].copy_from_slice(&(CATALOG_FORMAT_VERSION + 1).to_le_bytes());
    assert_eq!(
        read_catalog(&bytes),
        Err(CatalogFileError::Version {
            found: CATALOG_FORMAT_VERSION + 1,
            want: CATALOG_FORMAT_VERSION,
        })
    );
}

#[test]
fn a_cut_file_is_truncated_at_every_length() {
    let bytes = written(42, &sample());
    for len in 0..bytes.len() {
        match read_catalog(&bytes[..len]) {
            Err(CatalogFileError::Truncated { len: found, want }) => {
                assert_eq!(found, len);
                assert!(want > len, "cut at {len}: want {want}");
            }
            other => panic!("cut at {len} of {}: {other:?}", bytes.len()),
        }
    }
}

#[test]
fn a_changed_byte_in_the_body_is_corrupt() {
    let bytes = written(42, &sample());
    // 本体はヘッダの36バイトの後。どのバイトを変えてもチェックサムが合わない。
    for at in 36..bytes.len() {
        let mut broken = bytes.clone();
        broken[at] ^= 0x01;
        assert!(
            matches!(read_catalog(&broken), Err(CatalogFileError::Corrupt(_))),
            "byte {at} changed but the file still reads"
        );
    }
}

#[test]
fn bytes_after_the_body_and_a_foreign_file_are_errors() {
    let mut bytes = written(42, &sample());
    bytes.push(0);
    assert!(matches!(
        read_catalog(&bytes),
        Err(CatalogFileError::Corrupt(_))
    ));
    assert_eq!(
        read_catalog(b"{\"card_details\": {}}"),
        Err(CatalogFileError::NotACatalog)
    );
}
