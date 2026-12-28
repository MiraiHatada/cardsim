//! 未知のタイプID・別形態・文面のタグに対する読み込みの検査。
//!
//! 表現できないタイプIDと未対応の別形態はエラーにする。
//! 未知の文面のタグは報告して読み込みを続ける。

#![expect(
    clippy::disallowed_types,
    reason = "the test builds the site JSON as a Value before writing the fixture"
)]

use cardsim_core::{CardId, CardKind, Tribes};
use cardsim_data::{CardCatalog, PrintId, TextScope};
use cardsim_raw::ConvertError;
use serde_json::{Value, json};

mod common;

const CARD_ID: u32 = 10_921_110;

/// サイトのJSONのカード項目（`card_details` の `common`）。
fn card(tribes: &Value, skill_text: &str) -> Value {
    json!({
        "card_id": CARD_ID,
        "name": "試験用のカード",
        "class": 2,
        "type": 1,
        "cost": 1,
        "atk": 1,
        "life": 1,
        "tribes": tribes,
        "is_token": false,
        "is_include_rotation": true,
        "skill_text": skill_text,
        "card_image_hash": "",
        "card_set_id": 10009
    })
}

/// そのカードの周りのカード一覧のデータ。`extra` の欄（`tribe_names`・`specific_effect_card_info` など）を最上位に混ぜる。
fn site(common: &Value, extra: &Value) -> Vec<u8> {
    let mut root = json!({
        "card_details": { CARD_ID.to_string(): { "common": common, "evo": [] } },
        "tribe_names": {},
    });
    for (key, value) in extra.as_object().cloned().unwrap_or_default() {
        root[key] = value;
    }
    serde_json::to_vec(&root).expect("the fixture is JSON")
}

#[test]
fn a_tribe_id_beyond_the_bit_set_stops_the_load() {
    // タイプID32は `Tribes`（core の u32ビット集合）が持てない最初のID。
    let data = site(
        &card(&json!([32]), ""),
        &json!({ "tribe_names": { "32": "幻灯" } }),
    );
    match common::catalog_from(data.as_slice()) {
        Err(ConvertError::Invalid(msg)) => {
            assert!(msg.contains("tribe id 32"), "{msg}");
            assert!(
                msg.contains("10921110"),
                "the message does not name the card: {msg}"
            );
            assert!(
                msg.contains("幻灯"),
                "the message does not name the tribe: {msg}"
            );
        }
        other => panic!("expected ConvertError::Invalid, got {other:?}"),
    }

    // タイプID31は持てる最後のID。読み込みは通る（防ぐ範囲は `Tribes` より広くない）。
    let data = site(
        &card(&json!([31]), ""),
        &json!({ "tribe_names": { "31": "最後のタイプ" } }),
    );
    let catalog = common::catalog_from(data.as_slice()).expect("id 31 must still load");
    let tribes = catalog
        .get(CardId::new(CARD_ID))
        .expect("the card")
        .def
        .tribes;
    assert!(tribes.matches(Tribes::from_id(31)));
}

#[test]
fn an_unknown_specific_effect_type_stops_the_load() {
    // 1はクレスト、5は読み手が見たことのない形。
    let data = site(
        &card(&json!([]), ""),
        &json!({
            "specific_effect_card_info": {
                "10921112": {
                    "specific_effect_type": 5,
                    "cost": 2,
                    "skill_text": "【ファンファーレ】試験用の架空の効果を使う。"
                }
            },
            "specific_effect_type_names": { "1": "クレスト", "5": "新しい形" },
        }),
    );
    match common::catalog_from(data.as_slice()) {
        Err(ConvertError::Invalid(msg)) => {
            assert!(msg.contains("specific_effect_type 5"), "{msg}");
            assert!(
                msg.contains("10921112"),
                "the message does not name the entry: {msg}"
            );
            assert!(
                msg.contains("新しい形"),
                "the message does not name the type: {msg}"
            );
            assert!(
                msg.contains("【ファンファーレ】"),
                "the message does not start with the skill text: {msg}"
            );
        }
        other => panic!("expected ConvertError::Invalid, got {other:?}"),
    }

    // `specific_effect_type_names` が無い入力では種別の番号だけでエラーを説明する。
    let data = site(
        &card(&json!([]), ""),
        &json!({
            "specific_effect_card_info": { "10921112": { "specific_effect_type": 5 } },
        }),
    );
    match common::catalog_from(data.as_slice()) {
        Err(ConvertError::Invalid(msg)) => {
            assert!(msg.contains("specific_effect_type 5"), "{msg}");
            assert!(msg.contains("10921112"), "{msg}");
        }
        other => panic!("expected ConvertError::Invalid, got {other:?}"),
    }
}

/// 親（`CARD_ID`）から作る形のID。
const FORM_ID: u32 = 10_921_112;

/// 親と、種類が `specific_type` の形を含むJSON。`record` があれば形を `card_details` にも加える。
fn site_with_form(specific_type: u32, record: Option<&Value>) -> Vec<u8> {
    let mut details = json!({
        CARD_ID.to_string(): { "common": card(&json!([]), ""), "evo": [] },
    });
    if let Some(record) = record {
        details[FORM_ID.to_string()] =
            json!({ "common": record, "evo": [], "style_card_list": [] });
    }
    let root = json!({
        "card_details": details,
        "tribe_names": {},
        "specific_effect_card_info": {
            FORM_ID.to_string(): {
                "specific_effect_type": specific_type,
                "cost": 2,
                "skill_text": "試験用の形の文面。",
            },
        },
    });
    serde_json::to_vec(&root).expect("the fixture is JSON")
}

/// `specific_effect_card_info` と親から作った形に対応する `card_details` のレコード。`kind` は `common.type` の値。
fn form_record(prefix: &str, kind: u32) -> Value {
    json!({
        "card_id": FORM_ID,
        "base_card_id": FORM_ID,
        "name": format!("{prefix}：試験用のカード"),
        "class": 2,
        "type": kind,
        "cost": 2,
        "atk": 0,
        "life": 0,
        "tribes": [0],
        "is_token": true,
        "is_include_rotation": true,
        "skill_text": "試験用の形の文面。",
        "flavour_text": "形の語り。",
        "card_image_hash": "formhash",
        "card_set_id": 10009,
    })
}

#[test]
fn a_form_with_a_card_details_record_is_read_as_one_record() {
    for (specific_type, prefix, type_number, kind) in [
        (2, "結晶", 2, CardKind::Amulet),
        (3, "アクセラレート", 4, CardKind::Spell),
    ] {
        let data = site_with_form(specific_type, Some(&form_record(prefix, type_number)));
        let (imported, _) = cardsim_raw::convert(data.as_slice()).expect("the sample converts");
        let forms: Vec<_> = imported
            .cards
            .iter()
            .filter(|card| card.id == FORM_ID)
            .collect();
        assert_eq!(forms.len(), 1, "{prefix}");
        assert_eq!(forms[0].image_hash, "formhash", "{prefix}");
        assert_eq!(forms[0].flavour_text, "形の語り。", "{prefix}");
        assert_eq!(forms[0].kind, kind, "{prefix}");

        let catalog = CardCatalog::from_import(imported).expect("one record per id");
        let parent = catalog.get(CardId::new(CARD_ID)).expect("the parent");
        assert_eq!(parent.def.alt_forms, [CardId::new(FORM_ID)], "{prefix}");
    }
}

#[test]
fn a_form_record_named_like_its_parent_is_read_as_one_record() {
    // 英語版の一覧にならい、形の種類を名前の先頭に付けない。
    let mut record = form_record("結晶", 2);
    record["name"] = json!("試験用のカード");
    let catalog =
        common::catalog_from(&site_with_form(2, Some(&record))).expect("the sample loads");
    let form = catalog.get(CardId::new(FORM_ID)).expect("the form");
    assert_eq!(form.def.name, "結晶：試験用のカード");
    assert_eq!(form.image_hash, "formhash");
}

#[test]
fn a_form_without_a_card_details_record_has_no_picture_and_no_flavour() {
    for (specific_type, kind) in [(2, CardKind::Amulet), (3, CardKind::Spell)] {
        let catalog =
            common::catalog_from(&site_with_form(specific_type, None)).expect("the sample loads");
        let form = catalog.get(CardId::new(FORM_ID)).expect("the form");
        assert_eq!(form.def.kind, kind);
        assert_eq!(form.def.cost, 2);
        assert!(form.is_token);
        assert_eq!(form.image_hash, "");
        let flavour = catalog
            .flavour_texts(PrintId(FORM_ID))
            .expect("the printing of the form");
        assert_eq!(flavour.text, "");
    }
}

#[test]
fn a_form_record_that_disagrees_with_the_derived_values_stops_the_load() {
    for (field, value) in [
        ("name", json!("別のカード")),
        ("cost", json!(3)),
        ("skill_text", json!("別の文面。")),
    ] {
        let mut record = form_record("結晶", 2);
        record[field] = value;
        match common::catalog_from(&site_with_form(2, Some(&record))) {
            Err(ConvertError::Invalid(msg)) => {
                assert!(msg.contains(&FORM_ID.to_string()), "{msg}");
                assert!(msg.contains(&format!("{field} in card_details")), "{msg}");
            }
            other => panic!("{field}: expected ConvertError::Invalid, got {other:?}"),
        }
    }
}

#[test]
fn a_crest_or_faith_with_a_card_details_record_stops_the_load() {
    for (specific_type, form) in [(1, "crest"), (4, "faith")] {
        let record = form_record("クレスト", 2);
        match common::catalog_from(&site_with_form(specific_type, Some(&record))) {
            Err(ConvertError::Invalid(msg)) => {
                assert!(msg.contains(&FORM_ID.to_string()), "{msg}");
                assert!(
                    msg.contains(&format!("the {form} has a card_details record")),
                    "{msg}"
                );
            }
            other => panic!("{form}: expected ConvertError::Invalid, got {other:?}"),
        }
    }
}

#[test]
fn a_derived_card_record_without_a_specific_effect_stops_the_load() {
    let root = json!({
        "card_details": {
            CARD_ID.to_string(): { "common": card(&json!([]), ""), "evo": [] },
            FORM_ID.to_string(): { "common": form_record("結晶", 2), "evo": [] },
        },
        "tribe_names": {},
    });
    let data = serde_json::to_vec(&root).expect("the fixture is JSON");
    match common::catalog_from(&data) {
        Err(ConvertError::Invalid(msg)) => {
            assert!(msg.contains(&FORM_ID.to_string()), "{msg}");
            assert!(msg.contains("form is unknown"), "{msg}");
        }
        other => panic!("expected ConvertError::Invalid, got {other:?}"),
    }
}

#[test]
fn a_specific_effect_without_its_parent_stops_the_load() {
    // 8桁目が2でないキーは、親から作るカードのIDではない。
    let data = site(
        &card(&json!([]), ""),
        &json!({
            "specific_effect_card_info": {
                "10921119": { "specific_effect_type": 1, "cost": 0, "skill_text": "" },
            },
        }),
    );
    match common::catalog_from(data.as_slice()) {
        Err(ConvertError::Invalid(msg)) => assert!(msg.contains("10921119"), "{msg}"),
        other => panic!("expected ConvertError::Invalid, got {other:?}"),
    }

    // 親のIDがデータに無い。
    let data = site(
        &card(&json!([]), ""),
        &json!({
            "specific_effect_card_info": {
                "10921132": { "specific_effect_type": 1, "cost": 0, "skill_text": "" },
            },
        }),
    );
    match common::catalog_from(data.as_slice()) {
        Err(ConvertError::Invalid(msg)) => {
            assert!(msg.contains("10921132"), "{msg}");
            assert!(
                msg.contains("10921130"),
                "the message does not name the parent: {msg}"
            );
        }
        other => panic!("expected ConvertError::Invalid, got {other:?}"),
    }
}

#[test]
fn a_derived_form_whose_parent_is_a_reprint_stops_the_load() {
    // 親の10921120は原書10921110の再録。派生の形をどちらの id に寄せるかは決まっていない。
    let base = card(&json!([]), "");
    let mut reprint = card(&json!([]), "");
    reprint["card_id"] = json!(10_921_120);
    reprint["base_card_id"] = json!(10_921_110);
    let root = json!({
        "card_details": {
            "10921110": { "common": base, "evo": [] },
            "10921120": { "common": reprint, "evo": [] },
        },
        "tribe_names": {},
        "specific_effect_card_info": {
            "10921122": { "specific_effect_type": 1, "cost": 0, "skill_text": "" },
        },
    });
    let data = serde_json::to_vec(&root).expect("the fixture is JSON");
    match common::catalog_from(data.as_slice()) {
        Err(ConvertError::Invalid(msg)) => {
            assert!(msg.contains("10921122"), "{msg}");
            assert!(
                msg.contains("10921120"),
                "the message does not name the reprint: {msg}"
            );
            assert!(
                msg.contains("10921110"),
                "the message does not name the original: {msg}"
            );
        }
        other => panic!("expected ConvertError::Invalid, got {other:?}"),
    }
}

#[test]
fn a_faith_whose_text_cannot_be_attached_stops_the_load() {
    // 数としてパースできない【信仰】のキー。
    let data = site(
        &card(&json!([]), ""),
        &json!({
            "specific_effect_card_info": {
                "abc": { "specific_effect_type": 4, "skill_text": "信仰の文面" },
            },
        }),
    );
    match common::catalog_from(data.as_slice()) {
        Err(ConvertError::Invalid(msg)) => assert!(msg.contains("faith id abc"), "{msg}"),
        other => panic!("expected ConvertError::Invalid, got {other:?}"),
    }

    // 親のカードがデータに無い【信仰】。文面を黙って落とさない。
    let data = site(
        &card(&json!([]), ""),
        &json!({
            "specific_effect_card_info": {
                "10921122": { "specific_effect_type": 4, "skill_text": "信仰の文面" },
            },
        }),
    );
    match common::catalog_from(data.as_slice()) {
        Err(ConvertError::Invalid(msg)) => {
            assert!(msg.contains("10921120"), "{msg}");
            assert!(msg.contains("faith"), "{msg}");
        }
        other => panic!("expected ConvertError::Invalid, got {other:?}"),
    }
}

#[test]
fn a_faith_link_to_a_missing_specific_effect_stops_the_load() {
    // `cards` が指す項目が `specific_effect_card_info` に無い。
    let data = site(
        &card(&json!([]), ""),
        &json!({
            "cards": {
                CARD_ID.to_string(): { "specific_effect_card_ids": [10_921_199u32] },
            },
        }),
    );
    match common::catalog_from(data.as_slice()) {
        Err(ConvertError::Invalid(msg)) => {
            assert!(msg.contains("10921199"), "{msg}");
            assert!(msg.contains("specific_effect_card_info"), "{msg}");
        }
        other => panic!("expected ConvertError::Invalid, got {other:?}"),
    }
}

#[test]
fn a_card_with_two_faith_links_stops_the_load() {
    // 1枚のカードが2つの【信仰】の項目を指す。どちらを読むかは決まらない。
    let data = site(
        &card(&json!([]), ""),
        &json!({
            "specific_effect_card_info": {
                "10921112": { "specific_effect_type": 4, "skill_text": "信仰の文面" },
                "10921132": { "specific_effect_type": 4, "skill_text": "別の信仰の文面" },
            },
            "cards": {
                CARD_ID.to_string(): { "specific_effect_card_ids": [10_921_112u32, 10_921_132u32] },
            },
        }),
    );
    match common::catalog_from(data.as_slice()) {
        Err(ConvertError::Invalid(msg)) => {
            assert!(msg.contains("more than one faith"), "{msg}");
            assert!(msg.contains("10921110"), "{msg}");
        }
        other => panic!("expected ConvertError::Invalid, got {other:?}"),
    }
}

#[test]
fn a_faith_card_that_does_not_link_to_its_own_faith_stops_the_load() {
    // 10921110の信仰（10921112）を、10921110自身が指していない。
    let data = site(
        &card(&json!([]), ""),
        &json!({
            "specific_effect_card_info": {
                "10921112": { "specific_effect_type": 4, "skill_text": "信仰の文面" },
            },
        }),
    );
    match common::catalog_from(data.as_slice()) {
        Err(ConvertError::Invalid(msg)) => {
            assert!(msg.contains("10921112"), "{msg}");
            assert!(msg.contains("10921110"), "{msg}");
            assert!(msg.contains("faith"), "{msg}");
        }
        other => panic!("expected ConvertError::Invalid, got {other:?}"),
    }
}

#[test]
fn an_unknown_markup_tag_is_reported_and_kept_out_of_the_catalog() {
    // `<b>` はサイトが使う記法に無い。変換はタグを報告し、目録の文からは外す。
    let data = site(
        &card(
            &json!([]),
            "<color=Keyword>【守護】</color>\n<hr><b>太字</b>",
        ),
        &json!({}),
    );
    let (imported, report) =
        cardsim_raw::convert(data.as_slice()).expect("an unknown tag must not stop the load");
    let catalog = CardCatalog::from_import(imported).expect("the sample is a catalog");
    let shown = &catalog.get(CardId::new(CARD_ID)).expect("the card").text;
    // 知らないタグは目録の文に入らない（報告は下で確かめる）。区切り線は段になる。
    assert_eq!(shown.display(), "【守護】\n\n太字");
    assert_eq!(shown.sections.len(), 2);
    let tags: Vec<&str> = report
        .unknown_markup
        .iter()
        .map(|(_, tag)| tag.as_str())
        .collect();
    assert_eq!(tags, ["<b>", "</b>"]);
    assert!(
        report
            .unknown_markup
            .iter()
            .all(|(id, _)| *id == CardId::new(CARD_ID))
    );

    // 属性値が変わってもタグ名が対応済みなら未知のタグとして報告しない。
    let data = site(
        &card(&json!([]), "<color=Red>太字</color>\n<ridx=9>（1）…</ridx>"),
        &json!({}),
    );
    let (_, report) = cardsim_raw::convert(data.as_slice()).expect("known tags must load");
    assert!(
        report.unknown_markup.is_empty(),
        "known tags reported: {:?}",
        report.unknown_markup
    );
}

#[test]
fn a_text_structure_the_card_text_cannot_hold_stops_the_conversion() {
    // 区切り線が改行の直後に無い・進化の囲みが行の途中で開く・囲みが区切り線をまたぐ・囲みが閉じない・同じ囲みが2つ続く形は、目録の型に入れると記法と違う文になるので、カードを示して止める。
    for skill_text in [
        "【守護】<hr>次",
        "前<ev>【進化時】試験の三。</ev>",
        "<ev>【進化時】試験の三。\n<hr>次</ev>",
        "<ev>【進化時】試験の三。",
        "<ev>【進化時】試験の三。</ev>\n<ev>【進化時】試験の五。</ev>",
    ] {
        let data = site(&card(&json!([]), skill_text), &json!({}));
        match cardsim_raw::convert(data.as_slice()) {
            Err(ConvertError::Invalid(msg)) => {
                assert!(msg.contains(&CARD_ID.to_string()), "{msg}");
                assert!(msg.contains("structure"), "{msg}");
            }
            other => panic!("{skill_text}: expected ConvertError::Invalid, got {other:?}"),
        }
    }
}

#[test]
fn structural_tags_become_sections_scopes_and_options() {
    let data = site(
        &card(
            &json!([]),
            "【<color=Keyword>ファンファーレ</color>】試験の選択。\n<ridx=0>（1）試験の一。</ridx>\n<ridx=1>（2）試験の二。</ridx>\n<hr><ev>【進化時】試験の三。</ev>\n<sev>【超進化時】試験の四。</sev>",
        ),
        &json!({}),
    );
    let (imported, _) = cardsim_raw::convert(data.as_slice()).expect("the sample converts");
    let text = &imported.cards[0].text;
    let lines: Vec<(&str, TextScope, Option<u8>)> = text
        .lines()
        .map(|line| (line.text.as_str(), line.scope, line.option))
        .collect();
    assert_eq!(
        lines,
        [
            ("【ファンファーレ】試験の選択。", TextScope::Always, None),
            ("（1）試験の一。", TextScope::Always, Some(0)),
            ("（2）試験の二。", TextScope::Always, Some(1)),
            ("【進化時】試験の三。", TextScope::Evolved, None),
            ("【超進化時】試験の四。", TextScope::SuperEvolved, None),
        ]
    );
    assert_eq!(text.sections.len(), 2);
    // 【進化時】が選択肢を持たなければ、進化でも同じ組を使う。
    for evolving in [false, true] {
        assert_eq!(text.mode_options(evolving), ["試験の一。", "試験の二。"]);
    }
    assert!(!text.display().contains('<'), "{}", text.display());
}
