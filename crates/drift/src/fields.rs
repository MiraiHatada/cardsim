//! カード定義の欄の比べと、パッチの「変更前」の照合。

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use cardsim_cards::{CardChange, Patch, TableCard};
use cardsim_core::CardId;
use cardsim_data::CardMeta;
use cardsim_loadout::Environment;

use crate::types::{CardField, FieldDrift, FieldValue};

/// カードIDテーブルとデータの両方にあるカードの食い違った欄。
pub(crate) fn compare_definition(
    id: CardId,
    table: &TableCard,
    data: &CardMeta,
    patches: &BTreeMap<CardId, Vec<(Environment, &'static CardChange)>>,
) -> Vec<FieldDrift> {
    let table_def = &table.def;
    let data_def = &data.def;
    let mut fields = Vec::new();
    let mut compare = |field: CardField, table_value: FieldValue, data_value: FieldValue| {
        if table_value == data_value {
            return;
        }
        let before = before_patches(patches, id, field, &data_value);
        fields.push(FieldDrift {
            field,
            table: table_value,
            data: data_value,
            before,
        });
    };
    compare(
        CardField::Token,
        FieldValue::Token(table.is_token),
        FieldValue::Token(data.is_token),
    );
    compare(
        CardField::Class,
        FieldValue::Class(table_def.class),
        FieldValue::Class(data_def.class),
    );
    compare(
        CardField::Kind,
        FieldValue::Kind(table_def.kind),
        FieldValue::Kind(data_def.kind),
    );
    compare(
        CardField::Cost,
        FieldValue::Cost(table_def.cost),
        FieldValue::Cost(data_def.cost),
    );
    compare(
        CardField::Atk,
        FieldValue::Atk(table_def.atk),
        FieldValue::Atk(data_def.atk),
    );
    compare(
        CardField::Life,
        FieldValue::Life(table_def.life),
        FieldValue::Life(data_def.life),
    );
    compare(
        CardField::Tribes,
        FieldValue::Tribes(table_def.tribes),
        FieldValue::Tribes(data_def.tribes),
    );
    compare(
        CardField::FaithLink,
        FieldValue::FaithLink(table_def.faith_link),
        FieldValue::FaithLink(data_def.faith_link),
    );
    compare(
        CardField::AltForms,
        FieldValue::AltForms(table_def.alt_forms.clone()),
        FieldValue::AltForms(data_def.alt_forms.clone()),
    );
    fields
}

/// パッチの変更をカード定義ごとにまとめる。古い順。
pub(crate) fn patches_by_card(
    patches: &[Patch],
) -> BTreeMap<CardId, Vec<(Environment, &'static CardChange)>> {
    let mut changes: BTreeMap<CardId, Vec<(Environment, &'static CardChange)>> = BTreeMap::new();
    for patch in patches {
        for change in patch.changes {
            changes
                .entry(change.id)
                .or_default()
                .push((patch.id, change));
        }
    }
    changes
}

/// データの値が「変更前」と一致する、このカードのパッチ。古い順。
fn before_patches(
    patches: &BTreeMap<CardId, Vec<(Environment, &'static CardChange)>>,
    id: CardId,
    field: CardField,
    data: &FieldValue,
) -> Vec<Environment> {
    let Some(changes) = patches.get(&id) else {
        return Vec::new();
    };
    changes
        .iter()
        .filter(|(_, change)| changed_from(change, field, data))
        .map(|&(patch, _)| patch)
        .collect()
}

/// `change` の `field` の「変更前」が `data` と一致するか。
fn changed_from(change: &CardChange, field: CardField, data: &FieldValue) -> bool {
    match (field, data) {
        (CardField::Cost, FieldValue::Cost(value)) => {
            change.cost.is_some_and(|(before, _)| before == *value)
        }
        (CardField::Atk, FieldValue::Atk(value)) => {
            change.atk.is_some_and(|(before, _)| before == *value)
        }
        (CardField::Life, FieldValue::Life(value)) => {
            change.life.is_some_and(|(before, _)| before == *value)
        }
        _ => false,
    }
}
