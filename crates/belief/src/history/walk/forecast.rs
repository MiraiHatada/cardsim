//! 残りの需要と、それを満たせる手札と山札の枚数から、引く札と非公開で出る札の重みを求める。
//!
//! 見込みの元に各選択肢の [`Change`] を適用して重みを求める。見込みが0でも選択肢は残す。

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use cardsim_core::{CardId, InstanceId, ReserveZone};

use super::super::assign::{Need, Pool, Pools, Slots, Stock, Workspace};

use super::super::choose::Chooser;
use super::super::select::{Estimate, floored};
use super::{Key, Walk};

/// 手にある札か、公開で手札に来る札。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Held {
    kind: CardId,
    /// この札を引いた枠。引く以外の方法で手札に加わった札は `None`。
    slot: Option<usize>,
    /// 手札に来る出来事。今あるものは0。
    since: usize,
}

/// 残りの需要1つ。
struct Want {
    /// `hand` はこの需要を満たせる手札の番号の集合。
    need: Need<Key>,
    kind: CardId,
    /// この出来事より前に手札に要る。
    limit: usize,
    fit: Option<Slots>,
}

impl Want {
    /// 手にある札 `held` で満たせるか。
    fn met_by(&self, held: &Held) -> bool {
        matches!(self.need.key, Key::Kind(_))
            && held.kind == self.kind
            && held.since < self.limit
            && self
                .fit
                .as_ref()
                .zip(held.slot)
                .is_none_or(|(fit, slot)| fit.contains(slot))
    }
}

/// 山札の札1枚。
struct Stored {
    key: Key,
    card: CardId,
    cost: u8,
    /// マリガンで戻す札。引き直しでは引けない。
    returned: bool,
}

/// 山札に戻す札の扱い。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Back {
    /// 引き直しでも引ける。
    Deck,
    /// マリガンで戻す札。引き直しでは引けない。
    Returned,
}

/// 山札の1区分の変化。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Shift {
    key: Key,
    /// 山札から出る札が無ければ `None`。あれば、引けなかった出来事より前に出る必要があるか。
    taken: Option<bool>,
    /// この区分に戻す札の扱い。
    back: Option<Back>,
}

/// 選択肢ごとの変化。同じ [`Outlook`] に対してこの値が等しければ見込みも等しい。
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Change {
    pool: Option<Shift>,
    /// この選択で満たす需要が指定する個体のキー。
    met: Option<Key>,
    /// 手札に加わる札。
    gained: Option<Held>,
    /// 手札から出る札の番号。
    lost: Option<usize>,
}

impl Change {
    /// 山札の `key` の区分から1枚出す。引けなかった出来事より前に出る必要がある札なら `leaving` は真。
    fn taking(key: Key, leaving: bool) -> Self {
        Self {
            pool: Some(Shift {
                key,
                taken: Some(leaving),
                back: None,
            }),
            ..Self::default()
        }
    }

    /// 札を出した区分に1枚戻す。
    fn with_back(mut self, back: Back) -> Self {
        if let Some(shift) = &mut self.pool {
            shift.back = Some(back);
        }
        self
    }
}

/// 見込みの元。
struct Outlook {
    wants: Vec<Want>,
    /// 手札の番号ごとの個体ID。個体IDを使わない初期手札や公開で手札に加わる札、既に出した札は `None`。
    hand: Vec<Option<InstanceId>>,
    stock: Stock<Key>,
}

/// [`Outlook::shift`] が変えた山札を元に戻すための値。
struct Unshift {
    pool: Option<(Key, Option<Pool>)>,
    size: usize,
}

impl Outlook {
    fn new(mut wants: Vec<Want>, held: &[(Option<InstanceId>, Held)], stock: Stock<Key>) -> Self {
        for want in &mut wants {
            want.need.hand = held
                .iter()
                .enumerate()
                .filter(|(_, (_, held))| want.met_by(held))
                .map(|(i, _)| i)
                .collect();
        }
        Self {
            wants,
            hand: held.iter().map(|&(id, _)| id).collect(),
            stock,
        }
    }

    /// 個体IDが `id` の札の手札での番号。
    fn held(&self, id: InstanceId) -> Option<usize> {
        self.hand.iter().position(|&held| held == Some(id))
    }

    /// `key` が個体を指定していて、その個体の需要があれば、その需要の番号。
    fn individual_want(&self, key: Key) -> Option<usize> {
        if matches!(key, Key::Kind(_)) {
            return None;
        }
        self.wants.iter().position(|w| w.need.key == key)
    }

    /// 山札の枚数と区分の内訳を更新し、元に戻すための値を返す。
    fn shift(&mut self, change: &Change) -> Unshift {
        let undo = Unshift {
            pool: change
                .pool
                .map(|shift| (shift.key, self.stock.pools.get(shift.key).cloned())),
            size: self.stock.size,
        };
        let Some(Shift { key, taken, back }) = change.pool else {
            return undo;
        };
        if let Some(leaving) = taken {
            if let Some(pool) = self.stock.pools.get_mut(key) {
                pool.deck = pool.deck.saturating_sub(1);
                if leaving && let Some((_, count)) = &mut pool.leaves {
                    *count = count.saturating_sub(1);
                }
            }
            self.stock.size = self.stock.size.saturating_sub(1);
        }
        match back {
            Some(Back::Deck) => {
                self.stock.pools.or_default(key).deck += 1;
                self.stock.size += 1;
            }
            Some(Back::Returned) => self.stock.pools.or_default(key).returned += 1,
            None => {}
        }
        undo
    }

    fn unshift(&mut self, undo: Unshift) {
        if let Some((key, pool)) = undo.pool {
            self.stock.pools.set(key, pool);
        }
        self.stock.size = undo.size;
    }

    /// `change` を適用した後の見込みを求め、山札を元に戻す。
    fn chance_after(&mut self, change: &Change, work: &mut Workspace<Key>) -> f64 {
        let met = change.met.and_then(|key| self.individual_want(key));
        work.needs.clear();
        for (i, want) in self.wants.iter().enumerate() {
            if met == Some(i) {
                continue;
            }
            let mut need = want.need.clone();
            if change.gained.is_some_and(|held| want.met_by(&held)) {
                need.hand.insert(self.hand.len());
            }
            if let Some(lost) = change.lost {
                need.hand.remove(lost);
            }
            work.needs.push(need);
        }
        let undo = self.shift(change);
        let chance = work.chance(&self.stock);
        self.unshift(undo);
        chance
    }

    /// 既に出すと決めた札を見込みの元から除く。手札に加わる札は扱わない。
    fn apply(&mut self, change: &Change) {
        debug_assert!(change.gained.is_none());
        if let Some(i) = change.met.and_then(|key| self.individual_want(key)) {
            self.wants.remove(i);
        }
        if let Some(lost) = change.lost {
            self.hand[lost] = None;
            for want in &mut self.wants {
                want.need.hand.remove(lost);
            }
        }
        self.shift(change);
    }
}

/// 選択肢ごとの見込み。変わる所が同じ選択肢は、結果を使い回す。
struct Forecast {
    outlook: Outlook,
    work: Workspace<Key>,
    made: Vec<(Change, f64)>,
}

impl Forecast {
    fn new(outlook: Outlook) -> Self {
        Self {
            outlook,
            work: Workspace::default(),
            made: Vec::new(),
        }
    }

    fn chance(&mut self, change: Change) -> f64 {
        if let Some(&(_, chance)) = self.made.iter().find(|(made, _)| *made == change) {
            return chance;
        }
        let chance = self.outlook.chance_after(&change, &mut self.work);
        self.made.push((change, chance));
        chance
    }
}

impl<C: Chooser> Walk<'_, '_, C> {
    /// 名前の付いた個体は、1つずつの区分。
    fn key_of(&self, id: InstanceId, kind: CardId) -> Key {
        if self.bound.contains(&id) {
            Key::One(id)
        } else {
            Key::Kind(kind)
        }
    }

    /// `card` が山札に残っていれば引けたはずの出来事のうち、最初のもの。
    fn missed(&self, at: usize, card: CardId, cost: u8) -> Option<usize> {
        let def = self.db.get(card);
        self.analysis
            .misses
            .iter()
            .find(|(miss, filter)| *miss > at && filter.matches_at(def, cost))
            .map(|&(miss, _)| miss)
    }

    /// 山札の枚数と、後の出来事で必要な枚数を数える。`next` 番以降の引きの枠を使う。
    fn stock(&self, at: usize, next: usize, cards: &[Stored]) -> Stock<Key> {
        let mut pools: Pools<Key> = Pools::default();
        let mut earliest: BTreeMap<Key, (usize, CardId, usize)> = BTreeMap::new();
        for card in cards {
            let pool = pools.or_default(card.key);
            if card.returned {
                pool.returned += 1;
            } else {
                pool.deck += 1;
            }
            if let Some(miss) = self.missed(at, card.card, card.cost) {
                let entry = earliest.entry(card.key).or_insert((miss, card.card, 0));
                if miss < entry.0 {
                    (entry.0, entry.1) = (miss, card.card);
                }
                entry.2 += 1;
            }
        }
        for (key, (miss, card, count)) in earliest {
            let window = self
                .analysis
                .miss_window(self.db, self.db.get(card), next, miss);
            if let Some(pool) = pools.get_mut(key) {
                pool.leaves = Some((window, count));
            }
        }
        self.hold(at, &mut pools);
        // 引き直しが終わるまでは、戻す位置にこれから配る札も戻す枚数に含める。
        let returned = if next < self.analysis.returned_at {
            self.analysis.doomed.len()
        } else {
            cards.iter().filter(|c| c.returned).count()
        };
        Stock {
            size: cards.iter().filter(|c| !c.returned).count(),
            returned,
            early: (next..self.analysis.returned_at).collect(),
            pools,
        }
    }

    /// 後の出来事まで山札に残す必要がある札を、現時点の山札にある枚数まで数える。
    fn hold(&self, at: usize, pools: &mut Pools<Key>) {
        let analysis = self.analysis;
        let mut counted: BTreeSet<InstanceId> = BTreeSet::new();
        // 山札に必要な時点が複数あれば、最後の時点まで引き切れない。
        let keep = |pool: &mut Pool, until: usize| {
            let window: Slots = (0..analysis.slot_count())
                .filter(|&slot| analysis.slot_at(slot) < until)
                .collect();
            if pool
                .kept
                .as_ref()
                .is_none_or(|old| old.len() < window.len())
            {
                pool.kept = Some(window);
            }
        };
        for hold in analysis.deck_holds.iter().filter(|h| h.at > at) {
            if let Some(&id) = hold.name.and_then(|name| self.names.get(&name)) {
                if let Some(pool) = pools.get_mut(Key::One(id)) {
                    keep(pool, hold.at);
                }
                continue;
            }
            let unborn = hold.name.is_some_and(|name| {
                self.analysis
                    .births
                    .get(&name)
                    .is_some_and(|&(born, _)| born >= at)
            });
            let Some(pool) = pools.get_mut(Key::Kind(hold.kind)) else {
                continue;
            };
            if unborn {
                continue;
            }
            if !hold.consumes {
                keep(pool, hold.at);
            } else if hold.name.is_none_or(|name| counted.insert(name)) {
                pool.held += 1;
            }
        }
        for pool in pools.values_mut() {
            let copies = pool.deck + pool.returned;
            pool.held = pool.held.min(copies);
            if copies <= pool.held {
                pool.kept = None;
            }
        }
    }

    /// 出来事 `at` の時点の残りの需要。引きの枠は `next` 番から後を使う。
    fn wants(&self, at: usize, next: usize) -> Vec<Want> {
        let analysis = self.analysis;
        let deck = &self.replay.reserves()[self.opp.index()].deck;
        let mut wants = Vec::new();
        for (i, target) in self.plan.targets.iter().enumerate() {
            if target.deadline <= at {
                continue;
            }
            let limit = if at < target.present_by {
                target.present_by
            } else {
                target.deadline
            };
            let mut after = None;
            let key = match target.name {
                Some(name) => match self.names.get(&name) {
                    // 名前を結んだ個体は、山札にある場合だけ引く必要がある。
                    Some(&id) if deck.iter().any(|c| c.id == id) => Key::One(id),
                    Some(_) => continue,
                    None => match analysis.births.get(&name) {
                        // 公開で手札に生まれる個体は、生まれた時に満たされる。
                        Some(&(_, ReserveZone::Hand)) => continue,
                        Some(&(born, ReserveZone::Deck)) => {
                            after = Some(born);
                            Key::Made(i)
                        }
                        None => Key::Kind(target.kind),
                    },
                },
                None => match target.after {
                    Some(made) if at < made => {
                        after = Some(made);
                        Key::Made(i)
                    }
                    _ => Key::Kind(target.kind),
                },
            };
            let def = self.db.get(target.kind);
            let mut draws = analysis.use_window(self.db, def, after.unwrap_or(0), next, limit);
            if let Some(fit) = &target.fit {
                draws = draws.intersection(fit);
            }
            if let Some(after) = after {
                draws = draws
                    .iter()
                    .filter(|&slot| analysis.slot_at(slot) > after)
                    .collect();
            }
            wants.push(Want {
                need: Need {
                    key,
                    hand: Slots::default(),
                    draws,
                },
                kind: target.kind,
                limit,
                fit: target.fit.clone(),
            });
        }
        wants
    }

    /// 公開で手札に加わる個体のうち、需要が名指していないもの。個体を指定しない需要を満たせる。
    fn coming(&self, at: usize) -> impl Iterator<Item = (Option<InstanceId>, Held)> + '_ {
        let analysis = self.analysis;
        analysis
            .births
            .iter()
            .filter(move |&(name, &(born, zone))| {
                zone == ReserveZone::Hand
                    && born >= at
                    && !self.names.contains_key(name)
                    && !analysis.demands.iter().any(|d| d.name == Some(*name))
            })
            .filter_map(move |(name, &(born, _))| {
                let held = Held {
                    kind: *analysis.kinds.get(name)?,
                    slot: None,
                    since: born,
                };
                Some((None, held))
            })
    }

    /// 今の手札と山札からの見込みの元。作る前の札は、1枚ずつの区分に置く。
    fn outlook(&self, at: usize, next: usize) -> Outlook {
        let reserve = &self.replay.reserves()[self.opp.index()];
        let returned = &self.returned[self.opp.index()];
        let stored = |card: &cardsim_core::ReserveCard, returned: bool| Stored {
            key: self.key_of(card.id, card.card()),
            card: card.card(),
            cost: cardsim_core::state::deck_card_cost(card, self.db.get(card.card())),
            returned,
        };
        let mut cards: Vec<Stored> = reserve
            .deck
            .iter()
            .map(|c| stored(c, returned.contains(&c.id)))
            .collect();
        cards.extend(
            reserve
                .hand
                .iter()
                .filter(|c| self.doomed.contains(&c.id))
                .map(|c| stored(c, true)),
        );
        let mut stock = self.stock(at, next, &cards);
        let wants = self.wants(at, next);
        for want in &wants {
            if let Key::Made(_) = want.need.key {
                let pool = Pool {
                    deck: 1,
                    ..Default::default()
                };
                stock.pools.set(want.need.key, Some(pool));
            }
        }
        let mut held: Vec<(Option<InstanceId>, Held)> = reserve
            .hand
            .iter()
            .filter(|c| !self.doomed.contains(&c.id) && !self.named_later(at, c.id))
            .map(|c| {
                let held = Held {
                    kind: c.card(),
                    slot: self.drawn_slot.get(&c.id).copied(),
                    since: 0,
                };
                (Some(c.id), held)
            })
            .collect();
        held.extend(self.coming(at));
        Outlook::new(wants, &held, stock)
    }

    /// 相手が隠れて引く候補ごとの重み。`burned` の引きは手札に入らない。
    pub(super) fn draw_weights(
        &self,
        at: usize,
        candidates: &[InstanceId],
        burned: bool,
    ) -> Estimate {
        let slot = self.analysis.hidden_initial_hand.len() + self.slot;
        let mut forecast = Forecast::new(self.outlook(at, slot + 1));
        let mut kinds = Vec::with_capacity(candidates.len());
        let weights = candidates
            .iter()
            .map(|&id| {
                let card = self.reserve_card(id).expect("a candidate is in the deck");
                let kind = card.card();
                kinds.push(kind);
                let change = self.draw_change(&forecast.outlook, at, card, slot, burned);
                forecast.chance(change)
            })
            .collect();
        let mut odds = floored(weights);
        for (w, kind) in odds.weights.iter_mut().zip(kinds) {
            *w *= self.memory.draw_weight(kind, at);
        }
        odds
    }

    /// `slot` 番の枠で `card` を引いたときの変化。
    fn draw_change(
        &self,
        outlook: &Outlook,
        at: usize,
        card: &cardsim_core::ReserveCard,
        slot: usize,
        burned: bool,
    ) -> Change {
        let kind = card.card();
        let key = self.key_of(card.id, kind);
        let cost = cardsim_core::state::deck_card_cost(card, self.db.get(kind));
        let mut change = Change::taking(key, self.missed(at, kind, cost).is_some());
        if self.analysis.doomed.contains(&slot) {
            return change.with_back(Back::Returned);
        }
        if outlook.individual_want(key).is_some() {
            change.met = Some(key);
        } else if !burned && !self.named_later(at, card.id) {
            change.gained = Some(Held {
                kind,
                slot: Some(slot),
                since: 0,
            });
        }
        change
    }

    /// 相手の手札か山札から見えずに出る候補ごとの重み。`chosen` はこの選択で既に出すと決めた札。
    ///
    /// `to_deck` は、手札からデッキへ戻す移動。
    pub(super) fn leave_weights(
        &self,
        at: usize,
        chosen: &[InstanceId],
        candidates: &[InstanceId],
        to_deck: bool,
    ) -> Estimate {
        let next = self.analysis.hidden_initial_hand.len() + self.slot;
        let mut base = self.outlook(at, next);
        for &id in chosen {
            let change = self.removal(&base, at, id, to_deck);
            base.apply(&change);
        }
        let mut forecast = Forecast::new(base);
        let mut kinds = Vec::with_capacity(candidates.len());
        let weights = candidates
            .iter()
            .map(|&id| {
                kinds.push(self.kind_of(id));
                // 後で名指される個体は、出るともう名指せない。
                if !to_deck && self.named_later(at, id) {
                    return 0.0;
                }
                let change = self.removal(&forecast.outlook, at, id, to_deck);
                forecast.chance(change)
            })
            .collect();
        let mut odds = floored(weights);
        for (w, kind) in odds.weights.iter_mut().zip(kinds) {
            *w *= kind.map_or(1.0, |kind| self.memory.pick_weight(kind, at));
        }
        odds
    }

    /// `id` が手札か山札から出るときの変化。
    fn removal(&self, outlook: &Outlook, at: usize, id: InstanceId, to_deck: bool) -> Change {
        let Some(card) = self.reserve_card(id) else {
            return Change::default();
        };
        let kind = card.card();
        let in_hand = self
            .zone_cards(self.opp, ReserveZone::Hand)
            .iter()
            .any(|c| c.id == id);
        if in_hand {
            return Change {
                pool: to_deck.then_some(Shift {
                    key: Key::Kind(kind),
                    taken: None,
                    back: Some(Back::Deck),
                }),
                lost: outlook.held(id),
                ..Change::default()
            };
        }
        let key = self.key_of(id, kind);
        let cost = cardsim_core::state::deck_card_cost(card, self.db.get(kind));
        let mut change = Change::taking(key, self.missed(at, kind, cost).is_some());
        change.met = outlook.individual_want(key).map(|_| key);
        change
    }

    /// 初期の手札の `index` 番の枠に配る、残りの種類ごとの重み。`dealt` は先に配った札。
    pub(super) fn deal_weights(&self, index: usize, rest: &[CardId], dealt: &[CardId]) -> Estimate {
        let analysis = self.analysis;
        let at = analysis.hidden_initial_hand[index];
        let stored = |&card: &CardId, returned: bool| Stored {
            key: Key::Kind(card),
            card,
            cost: self.db.get(card).cost,
            returned,
        };
        let mut cards: Vec<Stored> = rest.iter().map(|c| stored(c, false)).collect();
        cards.extend(
            dealt
                .iter()
                .enumerate()
                .filter(|(i, _)| analysis.doomed.contains(i))
                .map(|(_, c)| stored(c, true)),
        );
        let stock = self.stock(at, index + 1, &cards);
        let mut held: Vec<(Option<InstanceId>, Held)> = dealt
            .iter()
            .enumerate()
            .filter(|(i, _)| !analysis.doomed.contains(i))
            .map(|(i, &kind)| {
                let held = Held {
                    kind,
                    slot: Some(i),
                    since: 0,
                };
                (None, held)
            })
            .collect();
        held.extend(self.coming(at));
        let outlook = Outlook::new(self.wants(at, index + 1), &held, stock);
        let returns = analysis.doomed.contains(&index);
        let mut forecast = Forecast::new(outlook);
        let weights = rest
            .iter()
            .map(|&kind| {
                let key = Key::Kind(kind);
                let leaving = self.missed(at, kind, self.db.get(kind).cost).is_some();
                let mut change = Change::taking(key, leaving && !returns);
                if returns {
                    change = change.with_back(Back::Returned);
                } else {
                    change.gained = Some(Held {
                        kind,
                        slot: Some(index),
                        since: 0,
                    });
                }
                forecast.chance(change)
            })
            .collect();
        let mut odds = floored(weights);
        for (w, &kind) in odds.weights.iter_mut().zip(rest) {
            *w *= self.memory.draw_weight(kind, at);
        }
        odds
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::*;

    const A: CardId = CardId::new(1);
    const B: CardId = CardId::new(2);

    /// `A` の需要。`fit` があれば、手札のうち引いた枠が `fit` に含まれる札だけを使う。
    fn want(fit: Option<&[usize]>, draws: &[usize]) -> Want {
        Want {
            need: Need {
                key: Key::Kind(A),
                hand: Slots::default(),
                draws: draws.iter().copied().collect(),
            },
            kind: A,
            limit: 100,
            fit: fit.map(|fit| fit.iter().copied().collect()),
        }
    }

    /// `slot` 番の枠で引いた `A`。
    fn held(slot: usize) -> Held {
        Held {
            kind: A,
            slot: Some(slot),
            since: 0,
        }
    }

    /// 手札が `hand` で、山札3枚のうち `A` が1枚。
    fn forecast(wants: Vec<Want>, hand: &[Held]) -> Forecast {
        let mut stock: Stock<Key> = Stock {
            size: 3,
            ..Default::default()
        };
        stock.pools.or_default(Key::Kind(A)).deck = 1;
        let hand: Vec<_> = (0..)
            .zip(hand)
            .map(|(n, &held)| (Some(InstanceId(n)), held))
            .collect();
        Forecast::new(Outlook::new(wants, &hand, stock))
    }

    fn losing(lost: usize) -> Change {
        Change {
            lost: Some(lost),
            ..Change::default()
        }
    }

    fn gaining(slot: usize) -> Change {
        Change {
            gained: Some(held(slot)),
            ..Change::default()
        }
    }

    #[test]
    fn cards_of_one_kind_drawn_in_different_slots_are_not_reused_for_each_other() {
        // 1件目を満たせるのは枠0で引いた `A` だけ。2件目は手札のどちらの `A` でも、枠5で引く `A` でもよい。
        let wants = vec![want(Some(&[0]), &[]), want(None, &[5])];
        let mut after_loss = forecast(wants, &[held(0), held(1)]);
        // 枠0の札を失うと1件目を満たせない。枠1の札を失うと2件目を満たすには枠5で `A` を引く必要がある（確率1/3）。
        assert_eq!(after_loss.chance(losing(0)), 0.0);
        assert!((after_loss.chance(losing(1)) - 1.0 / 3.0).abs() < 1e-12);

        let mut after_draw = forecast(vec![want(Some(&[0]), &[])], &[]);
        assert_eq!(after_draw.chance(gaining(0)), 1.0);
        assert_eq!(after_draw.chance(gaining(1)), 0.0);
    }

    #[test]
    fn a_choice_leaves_the_base_outlook_as_it_was() {
        let mut forecast = forecast(vec![want(None, &[0, 1])], &[]);
        let base = forecast.chance(Change::default());
        let changes = [
            Change::taking(Key::Kind(A), false),
            Change::taking(Key::Kind(A), true).with_back(Back::Returned),
            Change::taking(Key::Kind(B), false).with_back(Back::Deck),
        ];
        let outlook = &mut forecast.outlook;
        for change in changes {
            outlook.chance_after(&change, &mut forecast.work);
            let after = outlook.chance_after(&Change::default(), &mut forecast.work);
            assert_eq!(after.to_bits(), base.to_bits());
        }
        assert_eq!(outlook.stock.size, 3);
        assert!(outlook.stock.pools.get(Key::Kind(B)).is_none());
    }
}
