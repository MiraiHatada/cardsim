//! カタログの読み込みが断る形と、欄の読み込み元。

use cardsim_core::{CardId, Rarity};
use cardsim_data::PrintId;
use cardsim_raw::ConvertError;

mod common;

#[test]
fn test_unknown_class_or_type_fails() {
    let bad_class_json = r#"{
        "card_details": {
            "1": {
                "common": {
                    "card_id": 1,
                    "name": "Bad",
                    "class": 99,
                    "type": 1,
                    "cost": 1,
                    "atk": 1,
                    "life": 1,
                    "tribes": [],
                    "is_token": false,
                    "is_include_rotation": false,
                    "skill_text": "",
                    "card_image_hash": "",
                    "card_set_id": 10001,
                    "rarity": 1
                },
                "evo": []
            }
        },
        "tribe_names": {}
    }"#;

    match common::catalog_from(bad_class_json.as_bytes()) {
        Err(ConvertError::Invalid(msg)) => assert!(msg.contains("unknown class")),
        other => panic!("expected ConvertError::Invalid, got {other:?}"),
    }

    let bad_type_json = r#"{
        "card_details": {
            "1": {
                "common": {
                    "card_id": 1,
                    "name": "Bad",
                    "class": 0,
                    "type": 99,
                    "cost": 1,
                    "atk": 1,
                    "life": 1,
                    "tribes": [],
                    "is_token": false,
                    "is_include_rotation": false,
                    "skill_text": "",
                    "card_image_hash": "",
                    "card_set_id": 10001,
                    "rarity": 1
                },
                "evo": []
            }
        },
        "tribe_names": {}
    }"#;

    match common::catalog_from(bad_type_json.as_bytes()) {
        Err(ConvertError::Invalid(msg)) => assert!(msg.contains("unknown card type")),
        other => panic!("expected ConvertError::Invalid, got {other:?}"),
    }

    // 読み手が知らない rarity も読み込みを止める。読めない形は黙って落とさず、名指しする。
    let bad_rarity_json = bad_class_json
        .replace("\"class\": 99", "\"class\": 0")
        .replace("\"rarity\": 1", "\"rarity\": 9");
    match common::catalog_from(bad_rarity_json.as_bytes()) {
        Err(ConvertError::Invalid(msg)) => assert!(msg.contains("unknown rarity 9"), "{msg}"),
        other => panic!("expected ConvertError::Invalid, got {other:?}"),
    }
    // 欄の無いカードも読み込める（小さな見本は rarity を持たない）。rarity は `None` になる。
    let missing_rarity_json = bad_class_json
        .replace("\"class\": 99", "\"class\": 0")
        .replace("\"rarity\": 1", "\"rarity_x\": 1");
    let catalog = common::catalog_from(missing_rarity_json.as_bytes())
        .expect("an entry without `rarity` must still load");
    assert_eq!(catalog.rarity(CardId::new(1)), None);
}

#[test]
fn names_and_styles_come_from_their_own_fields() {
    // カード名とスタイル名の読み込み元を検査する固定のJSON見本。
    // 取得データを使わず独立した期待値をテストに直接指定する。
    let data = r#"{
        "card_details": {
            "1": {
                "common": {
                    "card_id": 1,
                    "name": "Sample Blade",
                    "class": 2,
                    "type": 1,
                    "cost": 3,
                    "atk": 4,
                    "life": 5,
                    "tribes": [],
                    "is_token": false,
                    "is_include_rotation": true,
                    "skill_text": "",
                    "card_image_hash": "base-one",
                    "card_set_id": 10009
                },
                "style_card_list": [
                    { "name": "Sample Blade (alt)", "hash": "style-one", "evo_hash": "style-one-evo" }
                ]
            },
            "2": {
                "common": {
                    "card_id": 2,
                    "name": "Sample Shield",
                    "class": 2,
                    "type": 1,
                    "cost": 1,
                    "atk": 1,
                    "life": 1,
                    "tribes": [],
                    "is_token": false,
                    "is_include_rotation": true,
                    "skill_text": "",
                    "card_image_hash": "base-two",
                    "card_set_id": 10009
                }
            }
        }
    }"#;
    let catalog = common::catalog_from(data.as_bytes()).expect("the sample loads");

    let blade = catalog.get(CardId::new(1)).expect("card 1");
    assert_eq!(blade.def.name, "Sample Blade");
    assert_eq!(blade.image_hash, "base-one");
    assert_eq!(blade.styles.len(), 1, "one style in the sample");
    assert_eq!(blade.styles[0].name, "Sample Blade (alt)");
    assert_eq!(blade.styles[0].image_hash, "style-one");
    assert_eq!(
        blade.styles[0].evo_image_hash.as_deref(),
        Some("style-one-evo")
    );

    let shield = catalog.get(CardId::new(2)).expect("card 2");
    assert_eq!(shield.def.name, "Sample Shield");
    assert_eq!(shield.image_hash, "base-two");
    assert!(
        shield.styles.is_empty(),
        "a card without styles has none: {:?}",
        shield.styles
    );

    // 名前検索で完全一致するカードだけが返ることを確かめる。
    let found: Vec<u32> = catalog
        .find_by_name("Sample Shield")
        .iter()
        .map(|meta| meta.def.id.raw())
        .collect();
    assert_eq!(found, [2]);
    assert!(
        catalog
            .find_by_name("Sample Blade")
            .iter()
            .all(|meta| meta.def.id != CardId::new(2)),
        "the search by one name returned the other card"
    );
    assert!(
        catalog.find_by_name("Sample Guard").is_empty(),
        "a name that is not in the sample found cards"
    );
}

#[test]
fn a_card_without_the_base_field_is_its_own_print() {
    // 欄の無い小さな見本は、自身を指すとみなす。
    let data = r#"{
        "card_details": {
            "100": {
                "common": {
                    "card_id": 100,
                    "name": "Sample",
                    "class": 3,
                    "type": 4,
                    "cost": 1,
                    "atk": 0,
                    "life": 0,
                    "is_token": false,
                    "is_include_rotation": true,
                    "card_set_id": 10001
                }
            }
        }
    }"#;
    let catalog = common::catalog_from(data.as_bytes()).expect("a card without base_card_id loads");
    assert_eq!(catalog.printings_of(CardId::new(100)), [PrintId(100)]);
    assert_eq!(catalog.card_of(PrintId(100)), Some(CardId::new(100)));
    // 取得の時刻の欄が無ければ `None`。
    assert_eq!(catalog.fetched_at(), None);
}

#[test]
fn the_fetch_time_and_reprint_link_come_from_their_own_fields() {
    let data = r#"{
        "fetched_at": "2026-11-01T00:00:00+00:00",
        "card_details": {
            "100": {
                "common": {
                    "card_id": 100, "base_card_id": 100, "name": "Sample", "class": 3, "type": 4,
                    "cost": 1, "atk": 0, "life": 0, "is_token": false, "is_include_rotation": true,
                    "skill_text": "<color=Keyword>Xは2</color>", "card_image_hash": "a",
                    "card_set_id": 10001, "rarity": 2
                }
            },
            "200": {
                "common": {
                    "card_id": 200, "base_card_id": 100, "name": "Sample", "class": 3, "type": 4,
                    "cost": 1, "atk": 0, "life": 0, "is_token": false, "is_include_rotation": true,
                    "skill_text": "Xは2", "card_image_hash": "b",
                    "card_set_id": 10008, "rarity": 2
                }
            }
        }
    }"#;
    let (imported, _) = cardsim_raw::convert(data.as_bytes()).expect("the sample converts");
    assert_eq!(
        imported.fetched_at.as_deref(),
        Some("2026-11-01T00:00:00+00:00")
    );
    let reprint = imported
        .cards
        .iter()
        .find(|card| card.id == 200)
        .expect("the reprint");
    assert_eq!(reprint.base_card_id, 100);
    assert_eq!(reprint.rarity, Some(Rarity::Silver));
    // 色のタグは境界の型に入らず、フィンガープリントはタグを除いた文面で原書と同じ。
    let original = imported
        .cards
        .iter()
        .find(|card| card.id == 100)
        .expect("the original");
    assert_eq!(original.text.display(), "Xは2");
    assert_eq!(original.text_fingerprint, reprint.text_fingerprint);
    assert_eq!(original.text_fingerprint, cardsim_raw::fingerprint("Xは2"));
}
