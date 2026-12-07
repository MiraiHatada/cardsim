//! デッキのカードIDと、スクリプトの無いカード。

use alloc::vec::Vec;
use core::fmt;

use cardsim_cards::CardIdTable;
use cardsim_core::{CardId, UnordSet};
use cardsim_loadout::DeckList;

/// カード定義のIDに直せなかった理由。
///
/// 英語の1行は [`fmt::Display`] が作る。呼び手は前に `deck "{name}": ` を付ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardDefinitionError {
    /// 印刷IDが書かれている。`printed` は書かれたID、`definition` はその定義のID。
    Printing { printed: CardId, definition: CardId },
    /// カードIDテーブルに無いID。
    Unknown { card: CardId },
}

impl fmt::Display for CardDefinitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Printing {
                printed,
                definition,
            } => write!(
                f,
                "card {printed} is a printing of card {definition}; use the card definition id"
            ),
            Self::Unknown { card } => write!(f, "card {card} is not in the card ID table"),
        }
    }
}

impl core::error::Error for CardDefinitionError {}

/// カード定義のIDに直したデッキ。
/// 印刷IDが書かれていれば、変換せずにエラーにする。
/// 追跡するデッキはカード定義のIDだけを持つ。
pub fn card_definition_ids(
    deck: &DeckList,
    table: &CardIdTable,
) -> Result<Vec<CardId>, CardDefinitionError> {
    for (card, _) in deck.entries() {
        let id = card.raw();
        if !table.contains(CardId::new(id)) {
            return Err(match table.card_of(id) {
                Some(original) => CardDefinitionError::Printing {
                    printed: card,
                    definition: original,
                },
                None => CardDefinitionError::Unknown { card },
            });
        }
    }
    Ok(deck.expand())
}

/// `deck` のカードIDのうち、`cardsim_cards` にスクリプトが無いもの。
///
/// スクリプトが無いカードには印刷された性質と能力が設定されない。
/// コスト・攻撃力・体力などはカードIDテーブルの値を使う。
/// 返す並びはデッキの並び（カードIDの昇順）。
pub fn unscripted_cards(deck: &DeckList) -> Vec<u32> {
    let scripted: UnordSet<u32> = cardsim_cards::scripted()
        .into_iter()
        .map(CardId::raw)
        .collect();
    deck.entries()
        .map(|(card, _)| card.raw())
        .filter(|id| !scripted.contains(id))
        .collect()
}
