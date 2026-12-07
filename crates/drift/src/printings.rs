//! 印刷の食い違い。

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use cardsim_cards::{CardIdTable, TablePrinting};
use cardsim_core::CardId;
use cardsim_data::CardCatalog;

use crate::types::{PrintingDifference, PrintingDrift};

/// カードIDテーブルとデータの印刷の食い違いを、印刷が指すカード定義ごとにまとめる。
pub(crate) fn printing_drifts(
    catalog: &CardCatalog,
    table: &CardIdTable,
) -> BTreeMap<CardId, Vec<PrintingDrift>> {
    let table_printings: BTreeMap<u32, &TablePrinting> = table
        .printings()
        .filter(|printing| printing.card.code().is_some())
        .map(|printing| (printing.id, printing))
        .collect();
    let mut data_printings: BTreeMap<u32, (CardId, u32)> = BTreeMap::new();
    for meta in catalog.iter().filter(|meta| meta.def.id.code().is_some()) {
        for &printing in catalog.printings_of(meta.def.id) {
            let Some(printing) = catalog.printing(printing) else {
                continue;
            };
            if printing.card.code().is_some() {
                data_printings.insert(printing.id.0, (printing.card, printing.card_set_id));
            }
        }
    }

    let ids: BTreeSet<u32> = table_printings
        .keys()
        .chain(data_printings.keys())
        .copied()
        .collect();
    let mut drifts: BTreeMap<CardId, Vec<PrintingDrift>> = BTreeMap::new();
    for printing in ids {
        let table_printing = table_printings.get(&printing);
        let data_printing = data_printings.get(&printing);
        let (card, difference) = match (table_printing, data_printing) {
            (Some(table), Some(&(card, _))) if table.card != card => (
                card,
                PrintingDifference::Card {
                    table: table.card,
                    data: card,
                },
            ),
            (Some(table), Some(&(card, card_set_id))) => {
                if table.card_set_id == card_set_id {
                    continue;
                }
                (
                    card,
                    PrintingDifference::CardSet {
                        table: table.card_set_id,
                        data: card_set_id,
                    },
                )
            }
            (Some(table), None) => (table.card, PrintingDifference::OnlyInTable),
            (None, Some(&(card, _))) => (card, PrintingDifference::OnlyInData),
            (None, None) => continue,
        };
        drifts.entry(card).or_default().push(PrintingDrift {
            printing,
            card,
            difference,
        });
    }
    drifts
}
