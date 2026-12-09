//! デッキとして使えるかの検査。

use alloc::vec;
use alloc::vec::Vec;

use cardsim_cards::{CardIdTable, last_serial, legal_cards, newest_format_at};
use cardsim_core::{CardDb, CardId, CardSet, Class};
use cardsim_loadout::{DeckList, Environment, Format, FormatWord, LimitId};

/// デッキの枚数 [rule:deck.size]。
pub const DECK_SIZE: usize = 40;
/// 同じカード定義（初版のカードID）のカードの上限 [rule:deck.size]。再録の印刷と別のイラストも同じカードとして数える。
pub const MAX_COPIES: usize = 3;

/// デッキとして使えるかをすべて確かめ、問題をすべて返す [rule:deck.size] [rule:deck.rotation] [rule:deck.unlimited] [rule:deck.infinity]。
///
/// `format` はデッキの `format` の行の形式。
/// `None` なら、`fallback` の弾の最新のリビジョンで、ビルドの最新の禁止・制限の一覧を持つアンリミテッドとして検査する [kamo:deck]。
/// 対局する形式が決まっているときは [`check_deck_in`] を使う。
/// 名前で数えるのではなく、初版のカードID（定義のID）で数える。印刷IDの違いと別のイラストは同じカードになる。
/// トークンとクレストはどの弾にも属さないので、環境で使えないカードになる。
/// 枚数0のエントリーはデッキに無いので、どの検査にも入れない（`expand` も展開しない）。
pub fn check_deck(
    deck: &DeckList,
    format: Option<Format>,
    db: &CardDb,
    table: &CardIdTable,
    fallback: CardSet,
) -> Result<(), Vec<DeckProblem>> {
    let format = format.unwrap_or_else(|| latest_unlimited(fallback));
    check_deck_in(deck, db, table, format, cardsim_cards::LIMITS)
}

/// 弾 `card_set` の最新のリビジョンで、ビルドの最新の禁止・制限の一覧を持つアンリミテッド。
fn latest_unlimited(card_set: CardSet) -> Format {
    newest_format_at(
        FormatWord::Unlimited,
        Environment::new(card_set.number(), last_serial(card_set)),
    )
}

/// デッキの中身を、対局する形式で検査する [rule:deck.size] [rule:deck.rotation] [rule:deck.unlimited] [rule:deck.infinity]。
///
/// カードの定義は `db`、印刷から定義への対応は `table`、使えるカードの範囲は `format` から読む。
/// デッキのクラスは `deck` が持ち、ニュートラルでないカードはこのクラスでなければならない。
/// アンリミテッドは `limits` の版の上限も読む（禁止は0）。
/// 上限は同じカード定義の枚数に掛け、一覧の上限と3の小さい方を使う。
/// 一覧に無いカードは3枚まで。
/// 形式の一覧の連番が `limits` の最新より新しければ、丸めずにエラーにする。
pub fn check_deck_in(
    deck: &DeckList,
    db: &CardDb,
    table: &CardIdTable,
    format: Format,
    limits: &[cardsim_cards::Limit],
) -> Result<(), Vec<DeckProblem>> {
    let class = deck.class();
    let legal = legal_cards(format, table);
    let caps = match format.limits() {
        Some(serial) => match cardsim_cards::caps(limits, serial) {
            Some(caps) => Some(caps),
            None => {
                return Err(vec![DeckProblem::UnknownLimits {
                    serial,
                    newest: cardsim_cards::newest_serial(limits),
                }]);
            }
        },
        None => None,
    };
    let mut problems = Vec::new();
    let total = deck.total() as usize;
    if total < DECK_SIZE {
        problems.push(DeckProblem::Incomplete { cards: total });
    } else if total > DECK_SIZE {
        problems.push(DeckProblem::TooManyCards { cards: total });
    }

    let mut by_card: Vec<(CardId, Vec<CardId>, usize, usize)> = Vec::new();
    let mut wrong_class: Vec<CardId> = Vec::new();
    let mut unavailable: Vec<CardId> = Vec::new();
    for (written, count) in deck.entries() {
        let id = written.raw();
        let count = count as usize;
        let Some(card) = table.card_of(id) else {
            if !unavailable.contains(&written) {
                unavailable.push(written);
            }
            continue;
        };
        if !db.contains(card) {
            if !unavailable.contains(&card) {
                unavailable.push(card);
            }
            continue;
        }
        let def = db.get(card);
        let cap = caps
            .and_then(|caps| caps.iter().find(|&&(cap_card, _)| cap_card == card))
            .map_or(MAX_COPIES, |&(_, cap)| (cap as usize).min(MAX_COPIES));
        match by_card
            .iter_mut()
            .find(|(definition, ..)| *definition == card)
        {
            Some((_, ids, total, limit)) => {
                if !ids.contains(&written) {
                    ids.push(written);
                }
                *total += count;
                *limit = (*limit).min(cap);
            }
            None => by_card.push((card, vec![written], count, cap)),
        }
        if def.class != Class::Neutral && def.class != class && !wrong_class.contains(&written) {
            wrong_class.push(written);
        }
        if !legal.contains(&card) && !unavailable.contains(&card) {
            unavailable.push(card);
        }
    }

    for (card, cards, count, limit) in by_card {
        if count > limit {
            problems.push(DeckProblem::TooManyCopies {
                card,
                cards,
                count,
                limit,
            });
        }
    }
    if !wrong_class.is_empty() {
        problems.push(DeckProblem::WrongClass {
            class,
            cards: wrong_class,
        });
    }
    if !unavailable.is_empty() {
        problems.push(DeckProblem::Unavailable { cards: unavailable });
    }

    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

/// デッキが使えない理由。文は呼び出し側が作る。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeckProblem {
    /// 枚数が40枚に足りない（途中のデッキ）。
    Incomplete { cards: usize },
    /// 枚数が40枚を超える。
    TooManyCards { cards: usize },
    /// 同じカード定義のカードが `limit` 枚を超える。`card` は定義のID（初版のカードID）。
    /// `cards` はデッキに書かれたID（印刷IDを含む）。
    TooManyCopies {
        card: CardId,
        cards: Vec<CardId>,
        count: usize,
        /// このカード定義の上限。同名3枚と禁止・制限の一覧の上限の小さい方。
        limit: usize,
    },
    /// デッキのクラスでもニュートラルでもないカード。`cards` はカードIDの昇順。
    WrongClass { class: Class, cards: Vec<CardId> },
    /// この形式で使えないカード。カードIDテーブルに無いIDもここに入る。
    Unavailable { cards: Vec<CardId> },
    /// 禁止・制限の一覧の連番が、このビルドの一覧より新しい。
    UnknownLimits { serial: LimitId, newest: LimitId },
}

/// `problems` が40枚に足りないことだけか。空なら偽（問題の無いデッキは途中ではない）。
pub fn is_only_incomplete(problems: &[DeckProblem]) -> bool {
    !problems.is_empty()
        && problems
            .iter()
            .all(|problem| matches!(problem, DeckProblem::Incomplete { .. }))
}
