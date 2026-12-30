//! 編集のページの「カードを探す」欄の条件と、その結果。
//!
//! すべての条件を満たすカードに絞る。各条件では選んだどれかに該当すればよいが、キーワードだけは選んだものをすべて持つ必要がある。

use cardsim_core::{CardId, CardKind, CardSet, Class, Keywords, Rarity, Tribes};
use cardsim_data::CardQuery;

use crate::cards::Cards;
use crate::deck_view::COST_BUCKETS;

/// コストの段。1〜[`COST_BUCKETS`]。1段目は0と1、最後の段は10以上。
pub type CostStep = u8;

/// デッキ編集画面のカード検索条件。
///
/// 検索結果はコスト順で、並び順は指定できない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckCardFilter {
    /// 名前か文面のどちらかに含まれる語。空白だけなら絞らない。
    pub word: String,
    /// クラス。空なら絞らない。与えたクラスのどれか。
    pub classes: Vec<Class>,
    /// コストの選択範囲の起点と終点。
    cost: Option<(CostStep, CostStep)>,
    pub kinds: Vec<CardKind>,
    pub tribes: Tribes,
    pub keywords: Keywords,
    pub rarities: Vec<Rarity>,
    pub card_sets: Vec<CardSet>,
    /// 「遊ぶ環境で使用可能」。偽のときだけ、使えないカードも出る。
    pub usable_only: bool,
}

impl DeckCardFilter {
    /// 初期状態ではデッキのクラスとニュートラルのうち、遊ぶ環境で使えるカードだけを表示する。
    pub fn new(class: Class) -> Self {
        Self {
            word: String::new(),
            classes: vec![class, Class::Neutral],
            cost: None,
            kinds: Vec::new(),
            tribes: Tribes::NONE,
            keywords: Keywords::NONE,
            rarities: Vec::new(),
            card_sets: Vec::new(),
            usable_only: true,
        }
    }

    /// 段を1つ押す。その段だけが選ばれていれば解除し、そうでなければその段だけを選ぶ。
    pub fn press_cost(&mut self, step: CostStep) {
        require_step(step);
        self.cost = (self.cost != Some((step, step))).then_some((step, step));
    }

    /// 起点から `step` までを選ぶ（Shift＋クリックかドラッグ）。何も選んでいなければ `step` が起点。
    pub fn extend_cost(&mut self, step: CostStep) {
        require_step(step);
        let anchor = self.cost.map_or(step, |(anchor, _)| anchor);
        self.cost = Some((anchor, step));
    }

    /// 選択範囲の下限と上限。
    pub fn cost_range(&self) -> Option<(CostStep, CostStep)> {
        self.cost
            .map(|(anchor, end)| (anchor.min(end), anchor.max(end)))
    }

    /// 「条件を消す」で消えるものがあるか。クラスと「使用可能」は消さない。
    pub fn has_conditions(&self) -> bool {
        !self.word.trim().is_empty()
            || self.cost.is_some()
            || !self.kinds.is_empty()
            || self.tribes != Tribes::NONE
            || self.keywords != Keywords::NONE
            || !self.rarities.is_empty()
            || !self.card_sets.is_empty()
    }

    /// 条件を消す。クラスと「使用可能」は残す。
    pub fn clear(&mut self) {
        *self = Self {
            classes: std::mem::take(&mut self.classes),
            usable_only: self.usable_only,
            word: String::new(),
            cost: None,
            kinds: Vec::new(),
            tribes: Tribes::NONE,
            keywords: Keywords::NONE,
            rarities: Vec::new(),
            card_sets: Vec::new(),
        };
    }

    /// 「遊ぶ環境で使用可能」を除いた目録の検索条件。
    fn query(&self) -> CardQuery {
        let word = self.word.trim();
        let (min_cost, max_cost) = match self.cost_range() {
            None => (None, None),
            Some((low, high)) => (
                // 1段目は0と1、最後の段は10以上。
                (low > 1).then_some(low),
                (usize::from(high) < COST_BUCKETS).then_some(high),
            ),
        };
        CardQuery {
            name_or_text: (!word.is_empty()).then(|| word.to_string()),
            classes: self.classes.clone(),
            min_cost,
            max_cost,
            kinds: self.kinds.clone(),
            tribes: self.tribes,
            keywords: self.keywords,
            rarities: self.rarities.clone(),
            card_sets: self.card_sets.clone(),
            ..CardQuery::default()
        }
    }
}

fn require_step(step: CostStep) {
    assert!(
        (1..=COST_BUCKETS).contains(&usize::from(step)),
        "a cost step is 1 to {COST_BUCKETS}, not {step}"
    );
}

/// 検索に当たったカード。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoundCard {
    pub card: CardId,
    /// このデータの形式で使えるか。使えないカードは足せない。
    pub usable: bool,
}

impl Cards {
    /// 条件に当たるカードを、コストの昇順、同じならカードIDの昇順で返す。
    pub fn search_deck_cards(&self, filter: &DeckCardFilter) -> Vec<FoundCard> {
        let rules = self.card_rules();
        self.catalog()
            .search(self.db(), &filter.query())
            .into_iter()
            .map(|card| FoundCard {
                card,
                usable: rules.standing(card).usable(),
            })
            .filter(|found| found.usable || !filter.usable_only)
            .collect()
    }
}
