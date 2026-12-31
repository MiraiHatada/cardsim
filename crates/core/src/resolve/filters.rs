//! `FusionFilter`・`CardFilter` に適合するか。

use super::{CardDb, CardDef, CardFilter, Ctx, FusionFilter, Game};
use crate::state::Unseen;

impl FusionFilter {
    /// `def` をこの【融合】で融合してよいか（名指しのカードはカードIDで照合する） [fact:card-id.same-name]。
    pub fn matches(&self, def: &CardDef) -> bool {
        match *self {
            FusionFilter::Kind { kind, class, tribe } => {
                kind.is_none_or(|k| k == def.kind)
                    && class.is_none_or(|c| c == def.class)
                    && def.tribes.matches(tribe)
            }
            FusionFilter::Names(a, b) => [a, b].contains(&def.id),
        }
    }
}

impl CardFilter {
    pub fn matches(&self, def: &CardDef) -> bool {
        self.matches_at(def, def.cost)
    }

    /// [`CardFilter::matches`] と同じ判定を、カードのコストを `cost` に変えて行う。「コストXの…」の絞り（`CardFilter::cost`）はこの関数では読まない。
    /// `Game::filter_matches` が計算する。
    pub fn matches_at(&self, def: &CardDef, cost: u8) -> bool {
        self.kind.is_none_or(|k| def.kind == k)
            && self.class.is_none_or(|c| def.class == c)
            && def.tribes.matches(self.tribe)
            && self.min_cost.is_none_or(|m| cost >= m)
            && self.card.is_none_or(|c| def.id == c)
            && self.max_cost.is_none_or(|m| cost <= m)
            && def.marks().contains(self.keywords)
            && self.life.is_none_or(|l| def.life == i32::from(l))
            && (!self.fusion || def.has_fusion())
            && self.min_original_cost.is_none_or(|m| def.cost >= m)
            && self.max_original_cost.is_none_or(|m| def.cost <= m)
            && self
                .cost_in
                .is_none_or(|set| cost < 16 && set & (1 << cost) != 0)
    }
}

impl Game {
    /// `Value` を読める段のための `CardFilter` の判定。
    /// カードのコストを `cost` に変え、「コストXの…」（`CardFilter::cost`。(card:10111140) ではX =【コンボ】）をこの判定で計算する。
    pub(super) fn filter_matches(
        &self,
        db: &CardDb,
        filter: &CardFilter,
        def: &CardDef,
        cost: u8,
        ctx: &Ctx,
    ) -> Result<bool, Unseen> {
        let cost_ok = match filter.cost.as_deref() {
            None => true,
            Some(v) => self.eval_value(db, v, ctx)? == i32::from(cost),
        };
        Ok(cost_ok && filter.matches_at(def, cost))
    }
}
