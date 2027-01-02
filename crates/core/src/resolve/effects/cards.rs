//! カードを動かす・作る・コピーする・変身させる効果。

use crate::random::Halt;
use alloc::boxed::Box;
use alloc::vec::Vec;

use super::super::targets::UnseenTargets;
use super::super::zones::Appearing;
use super::super::{
    CardDb, CardFilter, CardId, CardKind, Ctx, Effect, Game, InstanceId, Latent, MAX_BOARD,
    RandomValue, ReserveCard, ReserveMutation, ReserveZone, Seat, SigilKind, Tribes, Unit,
    step_count,
};
use crate::reserve::{try_card_ids, try_filter};

use crate::moments::{StageKind, ViewEvent};
use crate::occurrence::{BoardLeave, EnterSpec, Occurrence};
use crate::trace::{
    Decided, DrawFilterRef, DrawMethod, Narrow, Picked, Picker, RandomClass, SeatSet, Selector,
};

/// 枠 `slot` の札をどう決めたか。合法手で選んだ枠には `Pick` がある。
fn slot_decided(ctx: &Ctx, slot: usize) -> Decided {
    ctx.chosen_groups
        .get(slot)
        .copied()
        .flatten()
        .map_or(Decided::Unrecorded, Decided::Picked)
}

impl Game {
    /// 両者に公開の条件（`filter` と `narrow`）に合う手札 `ids` をすべて捨てる。個体は持ち主だけが知る [rule:discard.hidden]。
    /// 手札が減らなければ合う札が無かったと両者に分かるので、0枚でも選択を記録する [rule:visible.counts]。
    fn discard_all_matching(
        &mut self,
        db: &CardDb,
        ctx: &mut Ctx,
        ids: &[InstanceId],
        filter: CardFilter,
        narrow: Narrow,
    ) -> Result<(), Halt> {
        let seat = ctx.controller;
        let record = |game: &mut Self, hidden: &[InstanceId]| {
            Decided::Picked(game.trace_pick(
                Selector::Zone {
                    seat,
                    zone: ReserveZone::Hand,
                    filter: Box::new(filter),
                    narrow,
                },
                Picker::Effect(seat),
                hidden,
                SeatSet::of(seat),
                SeatSet::ALL,
                true,
                None,
                hidden,
                false,
            ))
        };
        self.discard(db, ctx, |h| ids.contains(&h.id), record)
    }

    /// `ids` の順にデッキから消滅させ、退出をまとめて記録する。消滅した個体は両者に非公開で、減った枚数だけを知らせる。
    fn banish_from_deck(
        &mut self,
        seat: Seat,
        ids: &[InstanceId],
        how: Decided,
    ) -> Result<(), Halt> {
        let mut removed = Vec::with_capacity(ids.len());
        for &id in ids {
            let index = self
                .player(seat)
                .deck
                .iter()
                .position(|h| h.id == id)
                .expect("a card that is still in the deck");
            let card = self.player_mut(seat).deck.remove(index);
            let (kind, _) = card.seen()?;
            self.player_mut(seat).banished.push(kind);
            removed.push((card.id, kind));
        }
        if !removed.is_empty() {
            self.commit(Occurrence::LeaveReserve {
                seat,
                to: crate::trace::LeaveTo::Banished,
                from: ReserveZone::Deck,
                cards: &removed,
                known_to: SeatSet::NONE,
                kinds_known_to: SeatSet::NONE,
                how,
            });
        }
        self.record_deck_count(seat, -(removed.len() as i32));
        Ok(())
    }

    /// 選択の枠 `slot` で選んだ手札のカードを、手札の左からの順に並べ直す [rule:order.multi-enter]。
    /// 手札に無いカードは落とす。
    fn chosen_in_hand_order(&self, ctx: &Ctx, slot: usize) -> Vec<InstanceId> {
        let hand = &self.player(ctx.controller).hand;
        let mut ordered: Vec<(usize, InstanceId)> = ctx
            .chosen
            .get(slot)
            .into_iter()
            .flatten()
            .filter_map(|&id| {
                hand.iter()
                    .position(|h| h.id == id)
                    .map(|position| (position, id))
            })
            .collect();
        ordered.sort_by_key(|&(position, _)| position);
        ordered.into_iter().map(|(_, id)| id).collect()
    }

    /// `Game::exec_step` がこの関数へ送る `Effect` のケース。
    pub(in crate::resolve) fn effect_cards(
        &mut self,
        db: &CardDb,
        effect: &Effect,
        ctx: &mut Ctx,
    ) -> Result<(), Halt> {
        match effect {
            Effect::Summon(card, n) => {
                for _ in 0..step_count(self.eval_value(db, n, ctx)?) {
                    if let Some(id) = self.summon(db, ctx.controller, *card)? {
                        ctx.referents.push_summoned(id);
                    }
                }
            }
            Effect::SummonForOpponent(card, n) => {
                let opp = ctx.controller.other();
                for _ in 0..step_count(self.eval_value(db, n, ctx)?) {
                    if let Some(id) = self.summon(db, opp, *card)? {
                        ctx.referents.push_summoned(id);
                    }
                }
            }
            Effect::AddEarthSigils { token, count } => {
                let seat = ctx.controller;
                // n = 0は何もしない（魔片を出さない） [rule:earth-sigil.add-zero]。
                if *count == 0 {
                    return Ok(());
                }
                // 土の印アミュレットが自分の場にあれば、その印にnを足す [rule:earth-sigil.add]。
                if let Some(i) = self.player(seat).board.iter().position(|u| {
                    !u.is_dead()
                        && u.has_sigils()
                        && db.get(u.card).sigil_kind() == Some(SigilKind::EarthSigil)
                }) {
                    let u = &mut self.player_mut(seat).board[i];
                    let unit = u.id;
                    let before = u.sigils;
                    // 数の上限の規則は文面に無いので u8 で飽和する [rule:earth-sigil.add-zero]。
                    u.sigils = u.sigils.saturating_add(*count);
                    if u.sigils != before {
                        self.commit(Occurrence::SigilsChanged { unit });
                    }
                    return Ok(());
                }
                // 無ければ(card:90031210)を1枚出して、その印をnにする [rule:earth-sigil.add]。
                // 場が埋まっていれば `summon` が即消滅させ、印は0のまま [rule:zones.board-overflow-created]。
                if let Some(id) = self.summon(db, seat, *token)? {
                    if let Some((s, i)) = self.find_unit(id) {
                        let u = &mut self.player_mut(s).board[i];
                        let before = u.sigils;
                        u.sigils = *count;
                        if u.sigils != before {
                            self.commit(Occurrence::SigilsChanged { unit: id });
                        }
                    }
                    ctx.referents.push_summoned(id);
                }
            }
            Effect::AddToHand(card, n) => {
                for _ in 0..step_count(self.eval_value(db, n, ctx)?) {
                    self.add_to_hand(db, ctx, *card, SeatSet::ALL);
                }
            }
            Effect::AddToOpponentHand(card, n) => {
                let seat = ctx.controller.other();
                for _ in 0..step_count(self.eval_value(db, n, ctx)?) {
                    self.add_named_to_hand(db, seat, *card);
                }
            }
            Effect::Draw(n) => {
                for _ in 0..step_count(self.eval_value(db, n, ctx)?) {
                    let seat = ctx.controller;
                    // 山札は順の無い集まりなので、中から乱数で1枚選ぶ [fact:deck.draw-random]。
                    let Some(card) = self.take_deck_card_any(seat)? else {
                        self.deck_out(seat)?;
                        break;
                    };
                    self.draw_into(db, ctx, card, DrawMethod::Any)?;
                }
            }
            Effect::DrawFiltered(filter, n) => {
                let unclear = core::mem::take(&mut ctx.unclear_draw);
                let seen = DrawFilterRef {
                    filter,
                    unclear: &unclear,
                };
                for _ in 0..*n {
                    let candidates =
                        self.deck_matches(db, ctx.controller, filter, ctx, |_| true)?;
                    if candidates.is_empty() {
                        self.commit(Occurrence::DeckLacks {
                            seat: ctx.controller,
                            filter: seen,
                            distinct: false,
                        });
                        break;
                    }
                    // 条件に合うカードの中からランダムに1枚引く [fact:deck.draw-random]。
                    let card = self
                        .take_deck_card(ctx.controller, &candidates, true)?
                        .expect("a candidate exists");
                    self.draw_into(db, ctx, card, DrawMethod::Matching(seen))?;
                }
            }
            Effect::DrawHighestCost(filter) => {
                let seen = DrawFilterRef::certain(filter);
                let seat = ctx.controller;
                let candidates = self.deck_matches(db, seat, filter, ctx, |_| true)?;
                let mut costs = Vec::with_capacity(candidates.len());
                for &i in &candidates {
                    let (card, state) = self.player(seat).deck[i].seen()?;
                    costs.push(state.deck_cost(db.get(card)));
                }
                let Some(&highest) = costs.iter().max() else {
                    self.commit(Occurrence::DeckLacks {
                        seat,
                        filter: seen,
                        distinct: false,
                    });
                    return Ok(());
                };
                let top: Vec<usize> = candidates
                    .into_iter()
                    .zip(costs)
                    .filter_map(|(i, cost)| (cost == highest).then_some(i))
                    .collect();
                let card = self
                    .take_deck_card(seat, &top, true)?
                    .expect("a candidate exists");
                self.draw_into(db, ctx, card, DrawMethod::HighestCost(seen))?;
            }
            Effect::TransformThis(new) => {
                let Some(id) = ctx.source else { return Ok(()) };
                // 処理待ちの間にデッキへ戻っても変身する [rule:in-hand.held-at-resolve]。
                // 本人がどちらの領域にもいなければ変身の出来事を積まない。
                if self
                    .reserve_position(id)
                    .is_some_and(|(seat, _, _)| seat == ctx.controller)
                {
                    let at = ctx.source_selector.clone();
                    // 【融合】による変身は両者に見える [rule:fusion.revealed]。
                    let known_to = if ctx.fused_ability {
                        SeatSet::ALL
                    } else {
                        SeatSet::of(ctx.controller)
                    };
                    let into = Latent::new(*new, known_to);
                    self.transform_reserve_cards(db, ctx, at, &[id], into)?;
                    // それ以外の手札での変身は持ち主だけが知るので知らせない [rule:visible.hand-events]。
                    // 封を解いた対局でも判定できるように、記録ではなく解決中の能力で区別する。
                    if ctx.fused_ability {
                        let seat = ctx.controller;
                        self.record(|| ViewEvent::FusedTransformed { seat, card: *new });
                    }
                }
            }
            Effect::AddGaugeToHand(n) => {
                self.mutate_reserve_zone(
                    db,
                    ctx.controller,
                    ReserveZone::Hand,
                    CardFilter::ANY,
                    ReserveMutation::AddEvolutions(*n),
                );
            }
            Effect::AddDestroyedCopies {
                tribe,
                count,
                distinct,
            } => {
                let mut pool: Vec<CardId> = self
                    .player(ctx.controller)
                    .tally
                    .destroyed_followers
                    .iter()
                    .copied()
                    .filter(|&c| db.get(c).tribes.matches(*tribe))
                    .collect();
                for _ in 0..*count {
                    if pool.is_empty() {
                        break;
                    }
                    let candidates: Vec<RandomValue> =
                        pool.iter().map(|&card| RandomValue::Card(card)).collect();
                    let position = self.pick_private(ctx.controller, &candidates)?;
                    let card = pool.remove(position);
                    if *distinct {
                        pool.retain(|&c| c != card);
                    }
                    self.add_to_hand(db, ctx, card, SeatSet::of(ctx.controller));
                }
            }
            Effect::Transform(t, card) => {
                // 場のカード [rule:transform.state-not-kept] と手札・デッキのカードの両方を扱う。
                // 手札を変身させるのは(card:10114120)・(card:10272110)・(card:10334120) など。
                // 手札の変身は手札での変更を引き継がない [rule:transform.in-hand-new]（`TransformThis` と同じく、変身した後のカードを「これ」とする）。
                let ids = self.target_units(db, t, ctx)?;
                let at = ctx.reserve_at.clone();
                let (board, hand): (Vec<InstanceId>, Vec<InstanceId>) = ids
                    .into_iter()
                    .partition(|&id| self.find_unit(id).is_some());
                for id in board {
                    self.transform_unit(db, id, *card)?;
                }
                // 公開の能力なので変身先は公開。
                self.transform_reserve_cards(db, ctx, at, &hand, Latent::public(*card))?;
            }
            Effect::ReplaceDeck(cards) => {
                // 元のデッキの枚数は公開で、中身は誰も知らない。カードの数の勘定は消滅の欄で取る [rule:deck.replaced]。
                let seat = ctx.controller;
                let mut gone: Vec<ReserveCard> = core::mem::take(&mut self.player_mut(seat).deck)
                    .into_iter()
                    .collect();
                // 山札は順の無い集まりなので、消滅させる順は中身で決める。
                gone.sort_by(ReserveCard::deck_order);
                let banished = gone.len() as i32;
                for card in gone {
                    let (kind, _) = card.seen()?;
                    self.player_mut(seat).banished.push(kind);
                    let removed = [(card.id, kind)];
                    self.commit(Occurrence::LeaveReserve {
                        seat,
                        to: crate::trace::LeaveTo::Banished,
                        from: ReserveZone::Deck,
                        cards: &removed,
                        known_to: SeatSet::NONE,
                        kinds_known_to: SeatSet::NONE,
                        how: Decided::Whole,
                    });
                }
                // 減った分と増えた分は別の出来事にする。
                self.record_deck_count(seat, -banished);
                for &card in cards {
                    let id = self.alloc_id();
                    let p = self.player_mut(seat);
                    p.cards_created += 1;
                    p.deck.push(ReserveCard::new(id, card));
                    let at = p.deck.len() - 1;
                    // 新しいデッキの中身は決まっているので、両者が知る。
                    self.commit(Occurrence::EnterReserve {
                        seat,
                        zone: ReserveZone::Deck,
                        at,
                        source: EnterSpec::Generated { card },
                        ids: &[id],
                        known_to: SeatSet::ALL,
                    });
                }
                self.record_deck_count(seat, cards.len() as i32);
                self.settle_deck(db, seat)?;
            }
            Effect::TransformDeckBottomToVictory => {
                self.player_mut(ctx.controller).deck_bottom = crate::state::DeckBottom::Victory;
            }
            Effect::DirectSummon => {
                unreachable!("a direct summon is read by Game::direct_summon, not resolved")
            }
            Effect::BanishDeck(filter) => {
                let seat = ctx.controller;
                let mut gone: Vec<ReserveCard> = self
                    .deck_matches(db, seat, filter, ctx, |_| true)?
                    .into_iter()
                    .map(|i| self.player(seat).deck[i].clone())
                    .collect();
                ctx.deck_banished += gone.len();
                // 山札は順の無い集まりなので、消滅させる順は中身で決める。
                gone.sort_by(ReserveCard::deck_order);
                let ids: Vec<InstanceId> = gone.iter().map(|c| c.id).collect();
                // 条件は文面から、消滅した枚数はデッキの枚数の変化から両者に分かる [rule:visible.counts]。
                // 条件に合う札が無かったことも分かるので、0枚でも選択を記録する。
                let picked = self.trace_pick(
                    Selector::Zone {
                        seat,
                        zone: ReserveZone::Deck,
                        filter: Box::new(filter.clone()),
                        narrow: Narrow::All,
                    },
                    Picker::Effect(seat),
                    &ids,
                    SeatSet::NONE,
                    SeatSet::ALL,
                    true,
                    None,
                    &ids,
                    false,
                );
                self.banish_from_deck(seat, &ids, Decided::Picked(picked))?;
            }
            Effect::SummonDestroyedFollowers { count, distinct } => {
                let mut pool: Vec<CardId> = self
                    .player(ctx.controller)
                    .tally
                    .destroyed_followers
                    .clone();
                for _ in 0..*count {
                    if pool.is_empty() {
                        break;
                    }
                    let candidates: Vec<RandomValue> =
                        pool.iter().map(|&card| RandomValue::Card(card)).collect();
                    let card = pool.remove(self.pick_public(&candidates)?);
                    if *distinct {
                        pool.retain(|&c| c != card);
                    }
                    if let Some(id) = self.summon(db, ctx.controller, card)? {
                        ctx.referents.push_summoned(id);
                    }
                }
            }
            Effect::AddDestroyedHighestCostToDeck => {
                let seat = ctx.controller;
                let destroyed = &self.player(seat).tally.destroyed_followers;
                let top = destroyed.iter().map(|&c| db.get(c).cost).max();
                let pool: Vec<CardId> = destroyed
                    .iter()
                    .copied()
                    .filter(|&c| Some(db.get(c).cost) == top)
                    .collect();
                if !pool.is_empty() {
                    let candidates: Vec<RandomValue> =
                        pool.iter().map(|&card| RandomValue::Card(card)).collect();
                    let card = pool[self.pick_private(seat, &candidates)?];
                    let id = self.alloc_id();
                    let p = self.player_mut(seat);
                    p.cards_created += 1;
                    p.deck.push(ReserveCard::new(id, card));
                    let at = p.deck.len() - 1;
                    self.commit(Occurrence::EnterReserve {
                        seat,
                        zone: ReserveZone::Deck,
                        at,
                        source: EnterSpec::Generated { card },
                        ids: &[id],
                        known_to: SeatSet::of(seat),
                    });
                    self.record_deck_count(seat, 1);
                    self.settle_deck(db, seat)?;
                }
            }
            Effect::TransformHandAndDeck { from, into } => {
                // 変身の枚数が公開のIDの飛びに出ないように、席ごとの範囲からIDを振る。
                let seat = ctx.controller;
                let mut ids = Vec::new();
                let targets: Vec<InstanceId> = {
                    let p = self.player(seat);
                    try_filter(p.hand.iter().chain(p.deck.iter()), |c| {
                        Ok(c.seen()?.0 == *from)
                    })?
                    .into_iter()
                    .map(|c| c.id)
                    .collect()
                };
                for old in targets {
                    let fresh = self.alloc_hidden_id(seat);
                    let p = self.player_mut(seat);
                    if let Some(c) = p
                        .hand
                        .iter_mut()
                        .chain(p.deck.iter_mut())
                        .find(|c| c.id == old)
                    {
                        *c = ReserveCard::new(fresh, *into);
                        ids.push((old, fresh));
                    }
                }
                self.commit(Occurrence::TransformKind {
                    seat,
                    from: *from,
                    into: *into,
                    ids,
                });
                self.settle_deck(db, seat)?;
            }
            Effect::TransformChosenToEnemyDeckCopy(slot) => {
                let ids = ctx.chosen.get(*slot).cloned().unwrap_or_default();
                let group = ctx
                    .chosen_groups
                    .get(*slot)
                    .copied()
                    .flatten()
                    .and_then(Picked::group);
                let enemy = ctx.controller.other();
                for (index, id) in ids.into_iter().enumerate() {
                    // 山札の中から種類だけを選ぶ（個体と状態は要らない）。
                    let deck = try_card_ids(&self.player(enemy).deck)?;
                    if deck.is_empty() {
                        break;
                    }
                    let candidates: Vec<RandomValue> =
                        deck.iter().map(|&card| RandomValue::Card(card)).collect();
                    let card = deck[self.pick_constrained(enemy, &candidates)?];
                    let at = group.map(|group| Selector::Element { group, index });
                    // 変身先は相手のデッキのカードで、持ち主だけが知る。
                    let into = Latent::new(card, SeatSet::of(ctx.controller));
                    self.transform_reserve_cards(db, ctx, at, &[id], into)?;
                }
            }
            Effect::DedupeDeck => {
                // 自分のデッキで同名のカードを1枚ずつ残して消滅させる（(card:10303210)）。
                // 重複は同名で数える [fact:card-id.same-name]（`Cond::DeckHighlander` と同じ）。
                // 消滅なので墓場・ラストワード・破壊時トリガーは無い [rule:deck.dedupe]。
                // 山札は順の無い集まりなので、同じカードIDの組ごとに残す1枚を決める。
                // 同名の組に状態の違いがあるときだけ乱数で選ぶ [rule:deck.dedupe]。
                let seat = ctx.controller;
                let mut cards = try_card_ids(&self.player(seat).deck)?;
                cards.sort_unstable();
                cards.dedup();
                // 同名のカードが2枚以上ある個体すべてと、そのうち消滅させる個体。
                let mut duplicates: Vec<InstanceId> = Vec::new();
                let mut gone: Vec<InstanceId> = Vec::new();
                for card in cards {
                    let deck = &self.player(seat).deck;
                    let mut positions =
                        try_filter(0..deck.len(), |i| Ok(deck[i].seen()?.0 == card))?;
                    if positions.len() <= 1 {
                        continue;
                    }
                    // 山札は順の無い集まりなので、同名の候補も中身（カードIDと状態）の順に並べる。
                    // 中身が同じなら個体IDで決め、残す1枚が `Vec` の並びで変わらないようにする。
                    positions.sort_by(|&a, &b| {
                        let a = &self.player(seat).deck[a];
                        let b = &self.player(seat).deck[b];
                        a.deck_order(b).then_with(|| a.id.cmp(&b.id))
                    });
                    let first = &self.player(seat).deck[positions[0]];
                    let all_same = positions
                        .iter()
                        .all(|&i| self.player(seat).deck[i].deck_order(first).is_eq());
                    let keep = if all_same {
                        // どの個体を残してもカードIDと状態は同じなので、乱数の値は記録しない。
                        positions
                            .iter()
                            .map(|&i| self.player(seat).deck[i].id)
                            .min()
                            .expect("the group is not empty")
                    } else {
                        let position = self.pick_deck(
                            RandomClass::Constrained,
                            seat,
                            Some(&positions),
                            false,
                        )?;
                        self.player(seat).deck[positions[position]].id
                    };
                    for &i in &positions {
                        let id = self.player(seat).deck[i].id;
                        duplicates.push(id);
                        if id != keep {
                            gone.push(id);
                        }
                    }
                }
                // デッキの枚数が変わらなければ重複が無かったと両者に分かるので、0枚でも選択を記録する [rule:visible.counts]。
                let picked = self.trace_pick(
                    Selector::Zone {
                        seat,
                        zone: ReserveZone::Deck,
                        filter: Box::new(CardFilter::ANY),
                        narrow: Narrow::Duplicates,
                    },
                    Picker::Effect(seat),
                    &gone,
                    SeatSet::NONE,
                    SeatSet::ALL,
                    true,
                    None,
                    &duplicates,
                    false,
                );
                self.banish_from_deck(seat, &gone, Decided::Picked(picked))?;
            }
            Effect::Discard(slot) => {
                let ids = ctx.chosen.get(*slot).cloned().unwrap_or_default();
                let how = slot_decided(ctx, *slot);
                self.discard(db, ctx, |h| ids.contains(&h.id), |_, _| how)?;
            }
            Effect::DiscardHandExcept(keep) => {
                let ids =
                    self.hand_ids_where(ctx.controller, UnseenTargets::Fail, |c| c != *keep)?;
                // 残すカードは文面で公開なので、手札に残った札が何かは両者に分かる。
                self.discard_all_matching(db, ctx, &ids, CardFilter::ANY, Narrow::Except(*keep))?;
            }
            Effect::DiscardHand => {
                self.discard(db, ctx, |_| true, |_, _| Decided::Whole)?;
            }
            Effect::DiscardHandMatching(filter) => {
                let ids: Vec<InstanceId> = self
                    .hand_matches(db, ctx.controller, filter, ctx, |_| true)?
                    .into_iter()
                    .map(|(_, id)| id)
                    .collect();
                self.discard_all_matching(db, ctx, &ids, filter.clone(), Narrow::All)?;
            }
            Effect::DiscardRandomHandMatching { filter, then } => {
                // 手札の候補から1枚だけ捨てる：候補と選んだ番号も、捨てたカードも持ち主だけが知る [rule:discard.hidden]。
                // 候補が無ければ捨てず、続きも働かない。
                let seat = ctx.controller;
                let matching = self.hand_matches(db, seat, filter, ctx, |_| true)?;
                let chosen = if matching.is_empty() {
                    None
                } else {
                    let candidates: Vec<RandomValue> = matching
                        .iter()
                        .map(|&(i, _)| self.hand_value(seat, i))
                        .collect();
                    Some(matching[self.pick_private(seat, &candidates)?].1)
                };
                let ids: Vec<InstanceId> = matching.iter().map(|&(_, id)| id).collect();
                // 捨てられたときの能力が働く札なら、どれを選んだかも両者に分かる。
                let shown = self.player(seat).hand.iter().any(|h| {
                    Some(h.id) == chosen
                        && h.seen()
                            .is_ok_and(|(card, _)| db.get(card).works_when_discarded(db, h))
                });
                let known_to = if shown {
                    SeatSet::ALL
                } else {
                    SeatSet::of(seat)
                };
                // 候補の条件は文面で公開、選んだ個体は持ち主だけが知る。
                // 手札が減らなければ合う札が無かったと両者に分かるので、0枚でも選択を記録する [rule:visible.counts]。
                let picked = self.trace_pick(
                    Selector::Zone {
                        seat,
                        zone: ReserveZone::Hand,
                        filter: Box::new(filter.clone()),
                        narrow: Narrow::All,
                    },
                    Picker::Random(seat),
                    chosen.as_slice(),
                    known_to,
                    SeatSet::ALL,
                    true,
                    None,
                    &ids,
                    false,
                );
                if let Some(id) = chosen {
                    let how = Decided::Picked(picked);
                    self.discard(db, ctx, |h| h.id == id, |_, _| how)?;
                    self.exec(db, then, ctx)?;
                }
            }
            Effect::ReturnToHand(t) => {
                let targets = self.target_units(db, t, ctx)?;
                self.in_stage(StageKind::Leave, |game| {
                    for id in targets {
                        game.return_to_hand(db, id);
                    }
                });
            }
            Effect::PutFromHand(slot) => {
                let ids = self.chosen_in_hand_order(ctx, *slot);
                let seat = ctx.controller;
                for id in ids {
                    // 場が埋まっていればデッキのカードがデッキに残るのと同じく、カードは手札に残る [rule:zones.board-overflow-kept]。
                    if self.player(seat).board.len() >= MAX_BOARD {
                        break;
                    }
                    self.put_hand_card_on_board(db, ctx, id)?;
                }
            }
            Effect::PutOnBoard(target, filter) => {
                // 「その中の…すべてを自分の場に出す」：対象の手札のカードのうちフィルターに適合するものを手札の左から場に出す。
                // 場が埋まれば残りは手札に残る [rule:zones.board-overflow-kept]。
                let targets = self.target_units(db, target, ctx)?;
                let seat = ctx.controller;
                // 対象の返す順ではなく手札の並びで決める。
                let ids: Vec<InstanceId> = self
                    .hand_matches(db, seat, filter, ctx, |id| targets.contains(&id))?
                    .into_iter()
                    .map(|(_, id)| id)
                    .collect();
                let at = ctx.reserve_at.clone();
                let mut units = Vec::new();
                for id in ids {
                    if self.player(seat).board.len() >= MAX_BOARD {
                        break;
                    }
                    if self.put_hand_card_on_board(db, ctx, id)? {
                        units.extend(self.player(seat).board.iter().last().map(|unit| unit.id));
                    }
                }
                let all = self.player(seat).board.len() < MAX_BOARD;
                self.trace_put_from_group(at.as_ref(), filter, units, all);
            }
            Effect::HandToDeck(slot) => {
                let ids = ctx.chosen.get(*slot).cloned().unwrap_or_default();
                let seat = ctx.controller;
                // 手札の順は左から。山札は順の無い集まりなので位置は関係ない。カードは手札での変化を保つ [rule:hand-to-deck.keeps]。
                let how = slot_decided(ctx, *slot);
                self.hand_to_deck(db, seat, |h| ids.contains(&h.id), how)?;
            }
            Effect::CopyHandLeft(n) => {
                // コピーはコスト変更を含む手札での変化を引き継ぐ [rule:copy.hand-left]。
                let seat = ctx.controller;
                let originals: Vec<ReserveCard> = self
                    .player(seat)
                    .hand
                    .iter()
                    .take(usize::from(*n))
                    .cloned()
                    .collect();
                let ids: Vec<InstanceId> = originals.iter().map(|card| card.id).collect();
                // 手札がn枚未満だと右に加えたコピーも左からn枚に含まれるので、コピー元は最初に1度だけ選ぶ。
                // コピーする枚数は効果とコピー前の手札の枚数から両者に分かる [rule:visible.counts]。
                let picked = self.trace_pick(
                    Selector::Zone {
                        seat,
                        zone: ReserveZone::Hand,
                        filter: Box::new(CardFilter::ANY),
                        narrow: Narrow::Leftmost(*n),
                    },
                    Picker::Effect(seat),
                    &ids,
                    SeatSet::of(seat),
                    SeatSet::ALL,
                    false,
                    None,
                    &ids,
                    false,
                );
                // 封をしていない対局では `Pick` のまとまりが無い。代わりに渡す手札全体の選択条件は記録に残らない。
                let unrecorded = Selector::Zone {
                    seat,
                    zone: ReserveZone::Hand,
                    filter: Box::new(CardFilter::ANY),
                    narrow: Narrow::All,
                };
                for (index, original) in originals.into_iter().enumerate() {
                    let element = picked
                        .group()
                        .map(|group| Selector::Element { group, index });
                    let from = element.as_ref().unwrap_or(&unrecorded);
                    self.add_copy(db, ctx, from, SeatSet::of(seat), original)?;
                }
            }
            Effect::CopyEnemyHand(n) => {
                // 「相手の手札からランダムn枚のコピー」：重複なしの手札のカード。
                // コピーは元の変化を保つ [rule:copy.inherits] [rule:copy.enemy-hand-random]。
                let enemy = ctx.controller.other();
                let mut pool: Vec<(usize, ReserveCard)> = self
                    .player(enemy)
                    .hand
                    .iter()
                    .cloned()
                    .enumerate()
                    .collect();
                for _ in 0..*n {
                    if pool.is_empty() {
                        break;
                    }
                    // 位置は相手の手札の位置を表す。コピーした側が知るのは、コピーしたカードだけ。
                    let candidates: Vec<RandomValue> = pool
                        .iter()
                        .map(|&(i, _)| self.hand_value(enemy, i))
                        .collect();
                    let position = self.pick_constrained(enemy, &candidates)?;
                    let (_, original) = pool.remove(position);
                    self.add_copy(
                        db,
                        ctx,
                        &Selector::Zone {
                            seat: ctx.controller.other(),
                            zone: ReserveZone::Hand,
                            filter: Box::new(CardFilter::ANY),
                            narrow: Narrow::All,
                        },
                        SeatSet::NONE,
                        original,
                    )?;
                }
            }
            Effect::CopyEnemyDeck(n) => {
                // 相手のデッキのカードをランダムにn枚コピーする。
                // 選んだカードを除いて1枚ずつ選ぶので、同じ実体は2度選ばない（同名の別の実体は選べる）[rule:copy.enemy-deck-random]。
                // 相手のデッキは変わらない [rule:copy.enemy-deck-no-decrease]。
                // コピーはデッキにある姿の変化をすべて引き継ぎ、コピーした時点のデッキでのコストを手札の表現へ移す [rule:copy.enemy-deck-inherits] [rule:copy.inherits]。
                // 同一性IDは `add_copy` が新しいものを割り当てる。
                let enemy = ctx.controller.other();
                let mut pool: Vec<(usize, ReserveCard)> = self
                    .player(enemy)
                    .deck
                    .iter()
                    .cloned()
                    .enumerate()
                    .collect();
                for _ in 0..*n {
                    if pool.is_empty() {
                        break;
                    }
                    // 候補は相手のデッキの残りのカード。コピーした側が知るのは、コピーしたカードだけ。
                    let indices: Vec<usize> = pool.iter().map(|&(i, _)| i).collect();
                    let position =
                        self.pick_deck(RandomClass::Constrained, enemy, Some(&indices), false)?;
                    let (_, mut original) = pool.remove(position);
                    original.try_apply_mutation(
                        db,
                        ReserveZone::Deck,
                        &ReserveMutation::EnterHandFromDeck,
                    )?;
                    self.add_copy(
                        db,
                        ctx,
                        &Selector::Zone {
                            seat: ctx.controller.other(),
                            zone: ReserveZone::Deck,
                            filter: Box::new(CardFilter::ANY),
                            narrow: Narrow::All,
                        },
                        SeatSet::NONE,
                        original,
                    )?;
                }
            }
            Effect::SummonFromDeck {
                filter,
                count,
                distinct,
            } => {
                let seat = ctx.controller;
                let mut cards: Vec<CardId> = Vec::new();
                for _ in 0..*count {
                    // 場が埋まれば残りは出てこずにデッキに残る [rule:zones.board-overflow-kept]。
                    if self.player(seat).board.len() >= MAX_BOARD {
                        break;
                    }
                    let candidates = self.deck_matches(db, seat, filter, ctx, |c| {
                        !(*distinct && cards.contains(&c))
                    })?;
                    if candidates.is_empty() {
                        self.commit(Occurrence::DeckLacks {
                            seat,
                            filter: DrawFilterRef::certain(filter),
                            distinct: *distinct && !cards.is_empty(),
                        });
                        break;
                    }
                    // カードはデッキにある姿で出る。手札で受けたステータスとキーワードの変化も一緒に来る [rule:hand-to-deck.keeps]。
                    let Some(mut card) = self.take_deck_card(seat, &candidates, false)? else {
                        unreachable!("the candidates are not empty")
                    };
                    cards.push(card.seen()?.0);
                    // デッキから直接場に出たカードは、手札で受けていたスペルブーストの回数を失う（場のカードは回数を持たない） [rule:spellboost.deck-to-board-lost]。
                    let id = self.alloc_id();
                    let old = card.id;
                    card.id = id;
                    // デッキから場へ出た個体のIDの対応を積む（出たカードは公開）。
                    self.enter_board_from(
                        db,
                        seat,
                        &card,
                        BoardLeave {
                            from: ReserveZone::Deck,
                            id: old,
                            known_to: SeatSet::ALL,
                            kinds_known_to: SeatSet::ALL,
                        },
                    )?;
                    ctx.referents.push_summoned(id);
                }
            }
            Effect::RandomHandToDeck(n) => {
                let seat = ctx.controller;
                // 手札の位置と個体。選んだ時点の位置を値に持つ。
                let mut pool: Vec<(usize, InstanceId)> = self
                    .player(seat)
                    .hand
                    .iter()
                    .enumerate()
                    .map(|(i, h)| (i, h.id))
                    .collect();
                let candidates: Vec<InstanceId> = pool.iter().map(|&(_, id)| id).collect();
                let mut gone = Vec::new();
                while gone.len() < usize::from(*n) && !pool.is_empty() {
                    let values: Vec<RandomValue> = pool
                        .iter()
                        .map(|&(i, _)| self.hand_value(seat, i))
                        .collect();
                    let position = self.pick_private(seat, &values)?;
                    gone.push(pool.remove(position).1);
                }
                // 戻す手札は乱数で選んだので、選んだ個体を積む（持ち主だけが知る）。
                let picked = self.trace_pick(
                    Selector::Zone {
                        seat,
                        zone: ReserveZone::Hand,
                        filter: Box::new(CardFilter::ANY),
                        narrow: Narrow::All,
                    },
                    Picker::Random(seat),
                    &gone,
                    SeatSet::of(seat),
                    SeatSet::ALL,
                    true,
                    None,
                    &candidates,
                    false,
                );
                let how = Decided::Picked(picked);
                self.hand_to_deck(db, seat, |h| gone.contains(&h.id), how)?;
            }
            Effect::HandAllToDeck => {
                // この段だけを数える（「…を2回行う」は毎回数え直す）。
                ctx.returned = self.player(ctx.controller).hand.len();
                self.hand_to_deck(db, ctx.controller, |_| true, Decided::Whole)?;
            }
            Effect::AddToDeck(card, n) => {
                let seat = ctx.controller;
                self.player_mut(seat).cards_created += u32::from(*n);
                // 新しいカード：作った時点でIDを振る。
                for _ in 0..*n {
                    let id = self.alloc_id();
                    self.player_mut(seat).deck.push(ReserveCard::new(id, *card));
                    let at = self.player(seat).deck.len() - 1;
                    self.commit(Occurrence::EnterReserve {
                        seat,
                        zone: ReserveZone::Deck,
                        at,
                        source: EnterSpec::Generated { card: *card },
                        ids: &[id],
                        known_to: SeatSet::of(seat),
                    });
                }
                self.record_deck_count(seat, i32::from(*n));
                self.settle_deck(db, seat)?;
            }
            Effect::SummonOneOf { cards, enemy } => {
                let seat = if *enemy {
                    ctx.controller.other()
                } else {
                    ctx.controller
                };
                let candidates: Vec<RandomValue> =
                    cards.iter().map(|&card| RandomValue::Card(card)).collect();
                let card = cards[self.pick_public(&candidates)?];
                if let Some(id) = self.summon(db, seat, card)? {
                    ctx.referents.push_summoned(id);
                }
            }
            Effect::SummonDestroyedAmulets {
                max_cost,
                last_words,
                count,
                distinct,
                highest_cost,
            } => {
                let mut pool: Vec<CardId> = self
                    .player(ctx.controller)
                    .tally
                    .destroyed_amulets
                    .iter()
                    .copied()
                    .filter(|&c| {
                        let def = db.get(c);
                        def.cost <= *max_cost
                            && (!*last_words
                                || def
                                    .card_abilities()
                                    .any(|(_, ability)| ability.trigger.is_last_words()))
                    })
                    .collect();
                // 「元のコスト最大の」（(card:10162130)）：ほかの条件が残したもののうち、印刷されたコストが最大のカードだけを候補に残す。
                if *highest_cost && let Some(top) = pool.iter().map(|&c| db.get(c).cost).max() {
                    pool.retain(|&c| db.get(c).cost == top);
                }
                for _ in 0..*count {
                    if pool.is_empty() {
                        break;
                    }
                    let candidates: Vec<RandomValue> =
                        pool.iter().map(|&card| RandomValue::Card(card)).collect();
                    let card = pool.remove(self.pick_public(&candidates)?);
                    if *distinct {
                        pool.retain(|&c| c != card);
                    }
                    if let Some(id) = self.summon(db, ctx.controller, card)? {
                        ctx.referents.push_summoned(id);
                    }
                }
            }
            Effect::DrawForOpponent(n) => {
                let opp = ctx.controller.other();
                for _ in 0..*n {
                    let Some(card) = self.take_deck_card_any(opp)? else {
                        // デッキが0枚で引く [rule:zones.deck-out]。
                        self.deck_out(opp)?;
                        break;
                    };
                    // ふつうのドローと同じく、これを引いたとき・カードを引いたときの能力が働き、手札が上限なら燃える [rule:draw.when-drawn-by-opponent] [rule:zones.hand-limit]。
                    if let Some((_, drawn)) = self.deck_to_hand(db, opp, card, DrawMethod::Any)? {
                        self.queue_drawn_triggers(db, drawn)?;
                    }
                }
            }
            Effect::TransformAllToDeckFollower => {
                let seat = ctx.controller;
                // デッキにある自分のフォロワー（デッキは減らさない） [rule:transform.deck-copy-no-decrease]。
                let mut pool = try_card_ids(&self.player(seat).deck)?;
                pool.retain(|&c| db.get(c).kind == CardKind::Follower);
                // デッキにフォロワーが無ければ変身しない [rule:transform.deck-copy-none]。
                if pool.is_empty() {
                    return Ok(());
                }
                let ids: Vec<InstanceId> = self.living_followers(seat).map(|u| u.id).collect();
                let candidates: Vec<RandomValue> =
                    pool.iter().map(|&card| RandomValue::Card(card)).collect();
                for id in ids {
                    // 1体ずつ別々に引く。変身なので「場に出たとき」は働かない [rule:transform.no-enter]。
                    let card = pool[self.pick_constrained(ctx.controller, &candidates)?];
                    self.transform_unit(db, id, card)?;
                }
            }
            Effect::DrawFilteredDistinct(filter, n) => {
                let seat = ctx.controller;
                let mut cards: Vec<CardId> = Vec::new();
                for _ in 0..*n {
                    let candidates =
                        self.deck_matches(db, seat, filter, ctx, |c| !cards.contains(&c))?;
                    if candidates.is_empty() {
                        self.commit(Occurrence::DeckLacks {
                            seat,
                            filter: DrawFilterRef::certain(filter),
                            distinct: !cards.is_empty(),
                        });
                        break;
                    }
                    let card = self
                        .take_deck_card(seat, &candidates, true)?
                        .expect("a candidate exists");
                    cards.push(card.seen()?.0);
                    self.draw_into(
                        db,
                        ctx,
                        card,
                        DrawMethod::Matching(DrawFilterRef::certain(filter)),
                    )?;
                }
            }
            Effect::CopyChosenToBoard(slot) => {
                // 選んだカードのコピー1枚を場に出す（(card:10572110)）。
                // プレイではないので【ファンファーレ】は働かず、「これが場に出たとき」は働く [rule:hand-to-board.copy]。
                let seat = ctx.controller;
                let ids = self.chosen_in_hand_order(ctx, *slot);
                for id in ids {
                    let Some(i) = self.player(seat).hand.iter().position(|h| h.id == id) else {
                        continue;
                    };
                    // コピーは手札での変更（攻撃力・体力・キーワード・融合）を引き継ぐ [rule:hand-to-board.copy]。
                    self.player_mut(seat).cards_created += 1;
                    let mut copy = self.player(seat).hand[i].clone();
                    if self.player(seat).board.len() >= MAX_BOARD {
                        self.vanish_on_arrival(db, seat, Appearing::Card(&copy))?;
                        continue;
                    }
                    copy.id = self.alloc_id();
                    let id = copy.id;
                    // 登場を知らせる時点でコピーと分かるように、場に置く前に印を付ける。
                    let mut unit = self.fresh_unit(db, &copy)?;
                    unit.copy_source = InstanceId::HAND_COPY;
                    self.place_unit(db, seat, unit);
                    // 相手のターン終了時にこれを破壊する、というテキストを「それ」が持つ（(card:10172320)）。
                    // 「それ」は出したコピー [rule:text.works-as-holder]。
                    ctx.referents.push_summoned(id);
                }
            }
            Effect::AddChosenCardToHand(slot) => {
                // 選んだカードと同名のカード1枚を（非公開で）自分の手札に加える（(card:90074320)）。
                // 前の段が破壊・消滅させたカードは、選んだときの種類で読む（(card:10443310)）。
                let ids = ctx.chosen.get(*slot).cloned().unwrap_or_default();
                for (k, id) in ids.into_iter().enumerate() {
                    let card = self
                        .find_unit(id)
                        .map(|(s, i)| self.player(s).board[i].card)
                        .or_else(|| ctx.chosen_cards.get(*slot)?.get(k).copied());
                    if let Some(card) = card {
                        self.add_to_hand(db, ctx, card, SeatSet::of(ctx.controller));
                    }
                }
            }
            Effect::Reanimate(n) => {
                let seat = ctx.controller;
                let lost = &self.player(seat).tally.destroyed_followers;
                let Some(top) = lost
                    .iter()
                    .map(|&c| db.get(c).cost)
                    .filter(|&c| c <= *n)
                    .max()
                else {
                    return Ok(());
                };
                // 破壊は1回ごとに1つの項目なので、繰り返しの分だけ重くなる [rule:reanimate.pick]。
                let pool: Vec<CardId> = lost
                    .iter()
                    .copied()
                    .filter(|&c| db.get(c).cost == top)
                    .collect();
                let candidates: Vec<RandomValue> =
                    pool.iter().map(|&card| RandomValue::Card(card)).collect();
                let card = pool[self.pick_public(&candidates)?];
                self.player_mut(seat).cards_created += 1;
                // 場が埋まっていれば、選んだフォロワーは一度現れてすぐ消滅する [rule:zones.board-overflow-created]。
                // 場に出ていないので「それ」は積まず、「場で消滅したとき」も働かない [rule:zones.board-overflow-created]。
                if self.player(seat).board.len() >= MAX_BOARD {
                    self.vanish_on_arrival(db, seat, Appearing::New(card))?;
                    return Ok(());
                }
                let id = self.alloc_id();
                self.enter_board_as(db, seat, &ReserveCard::new(id, card), Tribes::DEPARTED)?;
                ctx.referents.push_summoned(id);
            }
            Effect::StealCopy(t) => {
                for id in self.target_units(db, t, ctx)? {
                    let Some((seat, i)) = self.find_unit(id) else {
                        continue;
                    };
                    if self.player(seat).board[i].is_dead() {
                        continue;
                    }
                    // 場から消えてこちらの場にコピーが出る。元のカードは場を離れた [rule:leave.scope]。
                    // 消滅なので「場で消滅したとき」も積む [rule:leave.banished-trigger]。
                    // コピーの作り方は `copy_unit_to_board` に揃える（破壊の印を写さない・手札の分を公開する）[rule:copy.banished]。
                    let gone =
                        self.in_stage(StageKind::Leave, |game| game.banish_unit(db, seat, i));
                    self.copy_unit_to_board(db, ctx.controller, seat, &gone, ctx)?;
                }
            }
            Effect::CopyToBoard(t, count) => {
                // 「これのコピーn枚を自分の場に出す」（(card:10333110)）。
                // ダメージ・かかっている効果（その時点のステータス・付与された能力）を引き継いだ新しいカードが場に出る [rule:copy.inherits]。
                // このターンに攻撃・アクトしたかは引き継がない [rule:copy.no-attack-state]。
                // プレイではないので【ファンファーレ】は働かず、「これが場に出たとき」は働く [rule:copy.self-to-board]。
                // 枚数は段の始まりで1度だけ読む。コピーするたびに対象とその時点の状態を読み直す（`Repeat(n, CopyToBoard(…))` と同じ順序・同じ状態）。
                let count = step_count(self.eval_value(db, count, ctx)?);
                for _ in 0..count {
                    for id in self.target_units(db, t, ctx)? {
                        let Some((seat, i)) = self.find_unit(id) else {
                            continue;
                        };
                        if self.player(seat).board[i].is_dead() {
                            continue;
                        }
                        let original = self.player(seat).board[i].clone();
                        self.copy_unit_to_board(db, ctx.controller, seat, &original, ctx)?;
                    }
                }
            }
            Effect::CopyBanishedToBoard => {
                // 場で消滅したフォロワーの、消滅する直前の状態のコピーを1枚、自分の場に出す（(card:11064120)） [rule:copy.banished]。
                // 消える直前の姿は処理待ちの項目が持ち、ここでは `ctx.gone` から読む。
                let Some(gone) = ctx.gone.clone() else {
                    return Ok(());
                };
                // 全体の姿は、相手のフォロワーの消滅を見張る `Watch` だけが持つ。
                // ほかの見張りにこの効果を書いたら、ここで気づけるようにする。
                debug_assert!(
                    gone.unit.is_some(),
                    "CopyBanishedToBoard needs the whole unit of a watcher on a banished enemy follower"
                );
                let Some(unit) = gone.unit.as_deref() else {
                    return Ok(());
                };
                let seat = ctx.controller;
                self.copy_unit_to_board(db, seat, gone.form.seat, unit, ctx)?;
            }
            Effect::SummonDeadCard => {
                // 死んだユニットのカード。与えられたラストワードは `ctx.gone` から読む（自分のカードはテキストを与えたカード）。
                // 印刷のものは `ctx.source_card` から。
                let Some(card) = ctx.gone.as_ref().map(|g| g.form.card).or(ctx.source_card) else {
                    return Ok(());
                };
                if let Some(id) = self.summon(db, ctx.controller, card)? {
                    ctx.referents.push_summoned(id);
                }
            }
            // `exec_step` はこの関数が扱う効果だけを送る（この match にワイルドカードは無い）。
            _ => unreachable!("exec_step routes {effect:?} to another group"),
        }
        Ok(())
    }

    /// `original` の今の状態（ダメージ・ステータスの変化・付与された能力）を引き継いだコピー1枚を `seat` の場に出す [rule:copy.inherits]。
    /// このターンに攻撃・アクトしたかは引き継がない [rule:copy.no-attack-state]。
    /// プレイではないので【ファンファーレ】は働かず、「これが場に出たとき」は働く [rule:copy.self-to-board]。
    /// 場が埋まっていれば出た直後に消滅する [rule:zones.board-overflow-created]。
    /// `source` が相手の側なら、手札で受けた変化を両者に見せる（(card:10652310) と同じ [rule:copy.steal-reveals]）。
    fn copy_unit_to_board(
        &mut self,
        db: &CardDb,
        seat: Seat,
        source: Seat,
        original: &Unit,
        ctx: &mut Ctx,
    ) -> Result<(), Halt> {
        self.player_mut(seat).cards_created += 1;
        if self.player(seat).board.len() >= MAX_BOARD {
            self.vanish_on_arrival(db, seat, Appearing::Copy(original))?;
            return Ok(());
        }
        let nid = self.alloc_id();
        let mut copy = Unit {
            id: nid,
            entered_turn: self.turn,
            attacks: 0,
            engage_used: false,
            once_used: false,
            // 破壊が決まっている印は解決のためのもので、新しいカードは引き継がない。
            // 破壊されて、場を離れるときに消滅する能力で場から消えたカードのコピーも、場に出た直後に消えないようにする [rule:copy.banished]。
            destroyed: false,
            copy_source: original.hand_state_source(),
            ..original.clone()
        };
        if source != seat {
            copy.reveal_hand_state(db);
        }
        self.place_unit(db, seat, copy);
        ctx.referents.push_summoned(nid);
        Ok(())
    }
}
