//! 取得したデータとビルドのカードIDテーブルの食い違い。
//!
//! 不変条件の正は `README.md`（ユーザーが手で持つ）。以下は守り方と判断に要る事情。
//!
//! - カードごとに、カードIDテーブルの欄と印刷、ビルドが埋め込んだ文面のフィンガープリントを取得した目録と比べ、食い違った向き（データが古いか新しいか）と根拠を返す。
//! - 向きは、食い違った欄のデータの値が `PATCHES` のそのカードの「変更前」と一致すれば「データが古い」、どの「変更前」とも一致しなければ「データが新しい」。
//!   文面は、そのカードに「能力を変えた」変更があればデータが古く、無ければデータが新しい。
//! - カードIDテーブルにだけあるカード・印刷はデータが古く、データにだけあるカード・印刷はデータが新しい。
//! - 1枚で向きが割れたら「データが新しい」を採る（知らない変更は取り直しでは直らない）。
//! - 調整で値が前の値へ戻ったときや、能力を変えた後に文面がまた変わったときは、新しいデータを「古い」と読み違える。
//!   向きは印と案内にだけ使い、ゲームの値は変えないので許す。
//! - 比べた結果は置かない。カードIDテーブルと `PATCHES` を読み、ファイルと時刻は読まず、標準出力にも書かない。
//!
//! 外部の crate には依存しない（`#![no_std]`）。`Vec` は `alloc` から使う。
//! 目録とカードIDテーブルを持つ `cardsim-app` の `Cards::data_drift` が、この crate の [`data_drift`] を呼ぶ。

#![no_std]

extern crate alloc;

mod fields;
mod printings;
mod text;
mod types;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use cardsim_cards::{CardIdTable, PATCHES, Patch, TableCard, TextFingerprints};
use cardsim_core::CardId;
use cardsim_data::CardCatalog;

pub use types::{
    CardDrift, CardField, DataDrift, DriftAnswer, DriftDirection, FieldDrift, FieldValue,
    PrintingDifference, PrintingDrift, TextDrift,
};

use fields::{compare_definition, patches_by_card};
use printings::printing_drifts;
use text::text_drift;

/// 取得した目録 `catalog` とカードIDテーブル `table` をカードごとに比べる。
///
/// 比べるのはカード定義の欄（[`CardField`]）と、印刷の有無と収録した弾、カードの有無、文面のフィンガープリント（`texts` の表と比べる）。
/// 向きは、食い違った欄のデータの値がカードIDテーブルの知るパッチの「変更前」と一致すれば「データが古い」、どの「変更前」とも一致しなければ「データが新しい」。
/// 文面は、そのカードに「能力を変えた」変更があればデータが古く、無ければデータが新しい。
/// カードIDテーブルにだけあるカード・印刷はデータが古く、データにだけあるカード・印刷はデータが新しい。
/// 1枚で向きが割れたら「データが新しい」を採る（知らない変更は取り直しでは直らない）。
/// 公式の形でないID（自作のカード）は比べない。
///
/// 調整が発表されてデータがまだ「変更前」の間は、パッチが印（`Patch::data`）と「変更前」の文面を持つ。
/// この間、データの文面が「変更前」のハッシュと一致すれば、文面のフィンガープリントの表も「変更前」のままで一致していても、データが古いと答える。
pub fn data_drift(
    catalog: &CardCatalog,
    table: &CardIdTable,
    texts: &TextFingerprints,
) -> DataDrift {
    data_drift_with_patches(catalog, table, texts, PATCHES)
}

/// パッチの表 `patches` で食い違いを求める。手で作ったパッチの表で判定を確かめるために分ける。
fn data_drift_with_patches(
    catalog: &CardCatalog,
    table: &CardIdTable,
    texts: &TextFingerprints,
    patches: &[Patch],
) -> DataDrift {
    let table_cards: BTreeMap<CardId, &TableCard> = table
        .iter()
        .filter(|card| card.def.id.code().is_some())
        .map(|card| (card.def.id, card))
        .collect();
    let mut ids: BTreeSet<CardId> = table_cards.keys().copied().collect();
    ids.extend(
        catalog
            .iter()
            .map(|meta| meta.def.id)
            .filter(|id| id.code().is_some()),
    );

    let changes = patches_by_card(patches);
    let mut printing_drifts = printing_drifts(catalog, table);
    let mut cards = Vec::new();
    for id in ids {
        let table_card = table_cards.get(&id).copied();
        let data_card = catalog.get(id);
        let fields = match (table_card, data_card) {
            (Some(table_card), Some(data_card)) => {
                compare_definition(id, table_card, data_card, &changes)
            }
            _ => Vec::new(),
        };
        let text = match (table_card, data_card) {
            (Some(_), Some(data_card)) => {
                text_drift(id, data_card.text_fingerprint, texts, patches)
            }
            _ => None,
        };
        let printings = printing_drifts.remove(&id).unwrap_or_default();
        let stale = data_card.is_none()
            || fields
                .iter()
                .any(|field| field.direction() == DriftDirection::Stale)
            || text.is_some_and(|text| text.direction == DriftDirection::Stale)
            || printings
                .iter()
                .any(|printing| printing.direction() == DriftDirection::Stale);
        let newer = table_card.is_none()
            || fields
                .iter()
                .any(|field| field.direction() == DriftDirection::Newer)
            || text.is_some_and(|text| text.direction == DriftDirection::Newer)
            || printings
                .iter()
                .any(|printing| printing.direction() == DriftDirection::Newer);
        if !stale && !newer {
            continue;
        }
        cards.push(CardDrift {
            id,
            direction: if newer {
                DriftDirection::Newer
            } else {
                DriftDirection::Stale
            },
            in_table: table_card.is_some(),
            in_data: data_card.is_some(),
            fields,
            text,
            printings,
        });
    }
    DataDrift { cards }
}

#[cfg(test)]
mod tests {
    use alloc::format;

    use super::*;
    use cardsim_cards::{BeforeText, CardChange, DataStatus, TablePrinting};
    use cardsim_core::{CardDef, CardKind, Class};
    use cardsim_data::CardMeta;
    use cardsim_loadout::Environment;

    const SET: u32 = 10010;
    const CARD: u32 = 10041110;
    /// 取得したデータにある「変更前」の文面。
    const BEFORE: u64 = 0x0123_4567_89ab_cdef;

    fn follower(cost: u8) -> CardDef {
        CardDef {
            id: CardId::new(CARD),
            name: format!("test card {CARD}"),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost,
            atk: 2,
            life: 2,
            ..CardDef::default()
        }
    }

    fn table(def: &CardDef) -> CardIdTable {
        CardIdTable::from_parts(
            [TableCard {
                def: def.clone(),
                is_token: false,
            }],
            [TablePrinting {
                id: CARD,
                card: def.id,
                card_set_id: SET,
            }],
        )
        .expect("the table is valid")
    }

    fn fingerprints(hash: u64) -> TextFingerprints {
        TextFingerprints::parse(&format!("{CARD} {hash:016x}\n")).expect("the table is valid")
    }

    fn patch(data: DataStatus) -> Patch {
        static CHANGES: &[CardChange] = &[CardChange::new(CardId::new(CARD)).script_changed()];
        Patch {
            id: Environment::new(10, 2),
            applied_on: "2000-01-01",
            data,
            changes: CHANGES,
        }
    }

    /// 印の間、データの文面もフィンガープリントの表も「変更前」で一致していても、データは古い。
    #[test]
    fn a_before_text_during_the_gap_is_stale_even_when_the_table_agrees() {
        static BEFORE_TEXTS: &[BeforeText] = &[BeforeText::new(CardId::new(CARD), BEFORE)];
        let def = follower(4);
        let drift = data_drift_with_patches(
            &CardCatalog::from_metas(
                SET,
                [CardMeta {
                    text_fingerprint: BEFORE,
                    ..cardsim_testcards::meta(&def)
                }],
            )
            .expect("one card"),
            &table(&def),
            &fingerprints(BEFORE),
            &[patch(DataStatus::Pending {
                before_texts: BEFORE_TEXTS,
            })],
        );

        assert_eq!(drift.answer(), DriftAnswer::Stale);
        let card = &drift.cards()[0];
        assert_eq!(card.id, CardId::new(CARD));
        assert_eq!(
            card.text,
            Some(TextDrift {
                table: BEFORE,
                data: BEFORE,
                direction: DriftDirection::Stale,
            })
        );
    }

    /// 印が無ければ、表とデータの文面が一致していれば食い違いにしない。
    #[test]
    fn a_closed_patch_with_the_same_text_agrees() {
        let def = follower(4);
        let drift = data_drift_with_patches(
            &CardCatalog::from_metas(
                SET,
                [CardMeta {
                    text_fingerprint: BEFORE,
                    ..cardsim_testcards::meta(&def)
                }],
            )
            .expect("one card"),
            &table(&def),
            &fingerprints(BEFORE),
            &[patch(DataStatus::Current)],
        );
        assert_eq!(drift.answer(), DriftAnswer::Agree);
    }

    /// 印はあるが「変更前」のハッシュを書き忘れたパッチは、普通の比べに戻る（製品は落ちない）。
    #[test]
    fn an_open_patch_without_the_before_text_falls_back_to_the_table() {
        let def = follower(4);
        let drift = data_drift_with_patches(
            &CardCatalog::from_metas(
                SET,
                [CardMeta {
                    text_fingerprint: BEFORE,
                    ..cardsim_testcards::meta(&def)
                }],
            )
            .expect("one card"),
            &table(&def),
            &fingerprints(BEFORE),
            &[patch(DataStatus::Pending { before_texts: &[] })],
        );
        assert_eq!(drift.answer(), DriftAnswer::Agree);
    }
}
