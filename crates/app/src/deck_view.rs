//! デッキを画面に出す形と、対局に使えるかの判定。
//!
//! 選んだ形式と環境の [`Cards`] から数値を、目録から名前と画像のキーを取る。
//! デッキの判定には [`Cards::game_format`] を使う。

use std::cmp::Reverse;
use std::collections::BTreeMap;

use cardsim_core::{CardId, Class, Rarity};
use cardsim_deckcheck::{DECK_SIZE, DeckProblem, check_deck_in};
use cardsim_loadout::DeckList;
use cardsim_store::{DeckId, LocalTime, StoredDeck, UserStore};

use crate::cards::Cards;

/// コストの段の数。1段目は0と1、最後の段は10以上。
pub const COST_BUCKETS: usize = 10;
/// 目印に使う画像の最大枚数。
pub const DECK_FACES: usize = 4;

/// 画面に出すデッキ1つ分。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckView {
    pub name: String,
    pub class: Class,
    /// デッキの枚数。
    pub cards: usize,
    pub judgment: DeckJudgment,
    /// コスト順の行。
    pub rows: Vec<DeckViewRow>,
    /// コストの段ごとの枚数。
    pub curve: [usize; COST_BUCKETS],
    /// 目印の画像のキー。最大 [`DECK_FACES`] 枚。
    pub faces: Vec<String>,
}

/// デッキ内の同じカードをまとめた行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckViewRow {
    pub name: String,
    pub cost: u8,
    pub image_key: Option<String>,
    pub copies: usize,
    /// 選んだ形式で使えないカードか。
    pub unusable: bool,
}

/// デッキが対局に使えるか [rule:deck.size] [rule:deck.rotation] [rule:deck.unlimited]。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeckJudgment {
    Usable,
    /// 枚数が足りないだけ。`missing` はあと何枚要るか。
    Short {
        missing: usize,
    },
    /// 枚数不足以外の理由で使えない。`missing` は不足枚数。足りていれば0。
    Unusable {
        reasons: Vec<DeckReason>,
        missing: usize,
    },
}

/// 枚数不足以外でデッキを使えない理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeckReason {
    /// 選んだ形式で使えないカードがある。`copies` はその枚数の合計。
    Unavailable { copies: usize },
    /// ほかの理由（41枚以上、同じカードが多すぎる、クラスが違うなど）。
    Other {
        problem: DeckProblem,
        /// 同じカードが多いときのカード名。
        card_name: Option<String>,
    },
}

impl DeckJudgment {
    pub fn is_usable(&self) -> bool {
        matches!(self, Self::Usable)
    }

    /// 使えない理由が「選んだ形式で使えないカード」だけか。環境を変えると使えるようになりうる。
    pub fn only_unavailable(&self) -> bool {
        match self {
            Self::Usable | Self::Short { .. } => false,
            Self::Unusable { reasons, missing } => {
                *missing == 0
                    && reasons
                        .iter()
                        .all(|reason| matches!(reason, DeckReason::Unavailable { .. }))
            }
        }
    }
}

impl Cards {
    /// 選んだ形式と環境に合わせて `deck` の表示内容と判定を返す。
    pub fn deck_view(&self, deck: &StoredDeck) -> DeckView {
        let list = deck.file.deck_list();
        let problems = check_deck_in(
            &list,
            self.db(),
            self.table(),
            self.game_format(),
            cardsim_cards::LIMITS,
        )
        .err()
        .unwrap_or_default();
        let unavailable: Vec<CardId> = problems
            .iter()
            .find_map(|problem| match problem {
                DeckProblem::Unavailable { cards } => Some(cards.clone()),
                _ => None,
            })
            .unwrap_or_default();
        let entries = self.deck_entries(&list, &unavailable);
        let mut curve = [0; COST_BUCKETS];
        for entry in &entries {
            let bucket = usize::from(entry.row.cost).clamp(1, COST_BUCKETS) - 1;
            curve[bucket] += entry.row.copies;
        }
        DeckView {
            name: deck.name().to_string(),
            class: deck.file.class.value,
            cards: list.total() as usize,
            judgment: self.judge(&problems, &entries),
            curve,
            faces: faces(&entries),
            rows: entries.into_iter().map(|entry| entry.row).collect(),
        }
    }

    /// 刷り直しを原書と同じ行にまとめ、コストの昇順で返す。
    fn deck_entries(&self, list: &DeckList, unavailable: &[CardId]) -> Vec<DeckEntry> {
        let mut grouped: BTreeMap<CardId, (usize, bool)> = BTreeMap::new();
        for (written, count) in list.entries() {
            let card = self.table().card_of(written.raw()).unwrap_or(written);
            let (copies, unusable) = grouped.entry(card).or_default();
            *copies += count as usize;
            *unusable |= unavailable.contains(&card) || unavailable.contains(&written);
        }
        let mut entries: Vec<DeckEntry> = grouped
            .into_iter()
            .map(|(card, (copies, unusable))| {
                let meta = self.catalog().get(card);
                let def = self.db().contains(card).then(|| self.db().get(card));
                let def = def.or_else(|| meta.map(|meta| &meta.def));
                DeckEntry {
                    card,
                    class: def.map(|def| def.class),
                    rarity: self.catalog().rarity(card),
                    row: DeckViewRow {
                        name: meta
                            .map_or_else(|| card.raw().to_string(), |meta| meta.def.name.clone()),
                        cost: def.map_or(0, |def| def.cost),
                        image_key: meta.map(|meta| meta.image_hash.clone()),
                        copies,
                        unusable,
                    },
                }
            })
            .collect();
        entries.sort_by_key(|entry| (entry.row.cost, entry.card));
        entries
    }

    /// 枚数不足以外にも問題があれば「使用不可」を優先する。
    fn judge(&self, problems: &[DeckProblem], entries: &[DeckEntry]) -> DeckJudgment {
        if problems.is_empty() {
            return DeckJudgment::Usable;
        }
        let mut missing = 0;
        let mut reasons = Vec::new();
        for problem in problems {
            match problem {
                DeckProblem::Incomplete { cards } => missing = DECK_SIZE - cards,
                DeckProblem::Unavailable { .. } => reasons.insert(
                    0,
                    DeckReason::Unavailable {
                        copies: entries
                            .iter()
                            .filter(|entry| entry.row.unusable)
                            .map(|entry| entry.row.copies)
                            .sum(),
                    },
                ),
                other => reasons.push(DeckReason::Other {
                    card_name: match other {
                        DeckProblem::TooManyCopies { card, .. } => {
                            self.catalog().get(*card).map(|meta| meta.def.name.clone())
                        }
                        _ => None,
                    },
                    problem: other.clone(),
                }),
            }
        }
        if reasons.is_empty() {
            DeckJudgment::Short { missing }
        } else {
            DeckJudgment::Unusable { reasons, missing }
        }
    }
}

/// デッキを最後に使った日時の表示区分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeckUsed {
    Today {
        hour: u32,
        minute: u32,
    },
    Yesterday {
        hour: u32,
        minute: u32,
    },
    /// それより前。`year` は今の年と違うときだけ。
    Earlier {
        year: Option<i32>,
        month: u32,
        day: u32,
    },
}

/// 現在日時 `now` を基準に最終使用日時 `used` の表示区分を決める。どちらもローカル時刻。
pub fn deck_used(used: &LocalTime, now: &LocalTime) -> DeckUsed {
    let days = day_number(now) - day_number(used);
    let (hour, minute) = (used.hour, used.minute);
    match days {
        0 => DeckUsed::Today { hour, minute },
        1 => DeckUsed::Yesterday { hour, minute },
        _ => DeckUsed::Earlier {
            year: (used.year != now.year).then_some(used.year),
            month: used.month,
            day: used.day,
        },
    }
}

/// デッキの最終使用日時と表示区分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeckLastUse {
    /// UNIX時刻（秒）。並べ替えに使う。
    pub seconds: i64,
    pub used: DeckUsed,
}

/// 記録からデッキごとの最終使用日時を取得する。記録の無いデッキは表に含めない。
pub fn deck_last_uses(store: &UserStore) -> Result<BTreeMap<DeckId, DeckLastUse>, String> {
    let now = store.local_time(crate::session::now_seconds())?;
    store
        .deck_last_played()?
        .into_iter()
        .map(|(deck, seconds)| {
            let used = deck_used(&store.local_time(seconds)?, &now);
            Ok((deck, DeckLastUse { seconds, used }))
        })
        .collect()
}

/// 暦の日付の通し番号（グレゴリオ暦）。日の差を取るのに使う。
fn day_number(time: &LocalTime) -> i64 {
    let month = i64::from(time.month);
    // 3月を年の始めにすると、うるう日が年の終わりに来る。
    let year = i64::from(time.year) - i64::from(month < 3);
    let shifted = (month + 9) % 12;
    365 * year + year.div_euclid(4) - year.div_euclid(100)
        + year.div_euclid(400)
        + (153 * shifted + 2) / 5
        + i64::from(time.day)
}

/// 行と、目印の画像を選ぶのに使う値。
struct DeckEntry {
    card: CardId,
    class: Option<Class>,
    rarity: Option<Rarity>,
    row: DeckViewRow,
}

/// 目印の画像。ニュートラルを除き、レアリティの高い順、枚数の多い順、コストの高い順。
fn faces(entries: &[DeckEntry]) -> Vec<String> {
    let mut picked: Vec<&DeckEntry> = entries
        .iter()
        .filter(|entry| entry.class != Some(Class::Neutral) && entry.row.image_key.is_some())
        .collect();
    picked.sort_by_key(|entry| {
        (
            Reverse(entry.rarity),
            Reverse(entry.row.copies),
            Reverse(entry.row.cost),
        )
    });
    picked
        .into_iter()
        .take(DECK_FACES)
        .filter_map(|entry| entry.row.image_key.clone())
        .collect()
}
