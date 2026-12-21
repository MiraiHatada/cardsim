//! カードを動かす・作る・コピーする・変身させる効果。

use alloc::boxed::Box;
use alloc::vec::Vec;

use super::super::{
    CardDb, CardFilter, CardId, CardKind, Ctx, Effect, Game, InstanceId, Latent, MAX_BOARD,
    RandomValue, ReserveCard, ReserveMutation, ReserveZone, Seat, SigilKind, Tribes, Unit,
    deck_card_cost, step_count,
};

use crate::effect::DeckBanish;
use crate::occurrence::{BoardLeave, EnterSpec, Occurrence};
use crate::trace::{Picker, SeatSet, Selector};

impl Game {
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
    pub(in crate::resolve) fn effect_cards(&mut self, db: &CardDb, effect: &Effect, ctx: &mut Ctx) {
        match effect {
            Effect::Summon(card, n) => {
                for _ in 0..step_count(self.eval_value(db, n, ctx)) {
                    if let Some(id) = self.summon(db, ctx.controller, *card) {
                        ctx.referents.push_summoned(id);
                    }
                }
            }
            Effect::SummonForOpponent(card, n) => {
                let opp = ctx.controller.other();
                for _ in 0..step_count(self.eval_value(db, n, ctx)) {
                    if let Some(id) = self.summon(db, opp, *card) {
                        ctx.referents.push_summoned(id);
                    }
                }
            }
            Effect::AddEarthSigils { token, count } => {
                let seat = ctx.controller;
                // n = 0は何もしない（魔片を出さない） [rule:earth-sigil.add-zero]。
                if *count == 0 {
                    return;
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
                    return;
                }
                // 無ければ(card:90031210)を1枚出して、その印をnにする [rule:earth-sigil.add]。
                // 場が埋まっていれば `summon` が即消滅させ、印は0のまま [rule:zones.board-overflow-created]。
                if let Some(id) = self.summon(db, seat, *token) {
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
                for _ in 0..step_count(self.eval_value(db, n, ctx)) {
                    self.add_to_hand(db, ctx, *card, SeatSet::ALL);
                }
            }
            Effect::Draw(n) => {
                for _ in 0..step_count(self.eval_value(db, n, ctx)) {
                    let seat = ctx.controller;
                    // 山札は順の無い集まりなので、中から乱数で1枚選ぶ [fact:deck.draw-random]。
                    let Some(card) = self.take_deck_card_any(seat) else {
                        self.deck_out(seat);
                        break;
                    };
                    self.draw_into(db, ctx, card, None);
                }
            }
            Effect::DrawFiltered(filter, n) => {
                for _ in 0..*n {
                    let p = self.player(ctx.controller);
                    let candidates: Vec<usize> = p
                        .deck
                        .iter()
                        .enumerate()
                        .filter(|&(_, c)| {
                            let def = db.get(c.card);
                            self.filter_matches(db, filter, def, deck_card_cost(c, def), ctx)
                        })
                        .map(|(i, _)| i)
                        .collect();
                    if candidates.is_empty() {
                        self.commit(Occurrence::DrawMissed {
                            seat: ctx.controller,
                            filter,
                            distinct: false,
                        });
                        break;
                    }
                    // 条件に合うカードの中からランダムに1枚引く [fact:deck.draw-random]。
                    let card = self
                        .take_deck_card(ctx.controller, &candidates, true)
                        .expect("a candidate exists");
                    self.draw_into(db, ctx, card, Some(filter));
                }
            }
            Effect::TransformThis(new) => {
                let Some(id) = ctx.source else { return };
                // 処理待ちの間にデッキへ戻っても変身する [rule:in-hand.held-at-resolve]。
                // 本人がどちらの領域にもいなければ変身の出来事を積まない。
                if self
                    .reserve_position(id)
                    .is_some_and(|(seat, _, _)| seat == ctx.controller)
                {
                    let at = ctx.source_selector.clone();
                    let into = Latent::new(*new, SeatSet::of(ctx.controller));
                    self.transform_reserve_cards(ctx, at, &[id], into);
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
                    let position = self.pick_private(ctx.controller, &candidates);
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
                let ids = self.target_units(db, t, ctx);
                let at = ctx.reserve_at.clone();
                let (board, hand): (Vec<InstanceId>, Vec<InstanceId>) = ids
                    .into_iter()
                    .partition(|&id| self.find_unit(id).is_some());
                for id in board {
                    self.transform_unit(db, id, *card);
                }
                // 公開の能力なので変身先は公開。
                self.transform_reserve_cards(ctx, at, &hand, Latent::public(*card));
            }
            Effect::ReplaceDeck(cards) => {
                // 元のデッキの枚数は公開で、中身は誰も知らない。カードの数の勘定は消滅の欄で取る [rule:deck.replaced]。
                let seat = ctx.controller;
                let mut gone: Vec<ReserveCard> = core::mem::take(&mut self.player_mut(seat).deck)
                    .into_iter()
                    .collect();
                // 山札は順の無い集まりなので、消滅させる順は中身で決める。
                gone.sort_by(ReserveCard::deck_order);
                for card in gone {
                    self.player_mut(seat).banished.push(card.card);
                    let removed = [(card.id, card.card)];
                    self.commit(Occurrence::LeaveReserve {
                        seat,
                        to: crate::trace::LeaveTo::Banished,
                        from: ReserveZone::Deck,
                        cards: &removed,
                        known_to: SeatSet::NONE,
                        kinds_known_to: SeatSet::NONE,
                    });
                }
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
            }
            Effect::TransformDeckBottomToVictory => {
                self.player_mut(ctx.controller).deck_bottom = crate::state::DeckBottom::Victory;
            }
            Effect::DirectSummon => {
                unreachable!("a direct summon is read by Game::direct_summon, not resolved")
            }
            Effect::BanishDeck(banish) => {
                let seat = ctx.controller;
                let mut gone: Vec<ReserveCard> = self
                    .player(seat)
                    .deck
                    .iter()
                    .filter(|c| match *banish {
                        DeckBanish::Costs(costs) => {
                            let cost = deck_card_cost(c, db.get(c.card));
                            cost < 16 && costs & (1 << cost) != 0
                        }
                        // 元のコストで判定する（コスト変更は参照しない [rule:cond.original-cost]）。
                        DeckBanish::OriginalCostAtMost(n) => db.get(c.card).cost <= n,
                        DeckBanish::Card(card) => c.card == card,
                    })
                    .cloned()
                    .collect();
                ctx.deck_banished += gone.len();
                // 山札は順の無い集まりなので、消滅させる順は中身で決める。
                gone.sort_by(ReserveCard::deck_order);
                for card in gone {
                    let index = self
                        .player(seat)
                        .deck
                        .iter()
                        .position(|h| h.id == card.id)
                        .expect("a card that is still in the deck");
                    let card = self.player_mut(seat).deck.remove(index);
                    self.player_mut(seat).banished.push(card.card);
                    // 山札は順の無い集まりで、どの個体が消えたかも誰も知らない。枚数は公開。
                    // `DeckBanish::Card` は文面と枚数から種類を推論できるが、候補はこの推論をしない。
                    // この能力を持つカードが1枚だけなので、記録の区分を分けない。
                    let removed = [(card.id, card.card)];
                    self.commit(Occurrence::LeaveReserve {
                        seat,
                        to: crate::trace::LeaveTo::Banished,
                        from: ReserveZone::Deck,
                        cards: &removed,
                        known_to: SeatSet::NONE,
                        kinds_known_to: SeatSet::NONE,
                    });
                }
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
                    let card = pool.remove(self.pick_public(&candidates));
                    if *distinct {
                        pool.retain(|&c| c != card);
                    }
                    if let Some(id) = self.summon(db, ctx.controller, card) {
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
                    let card = pool[self.pick_private(seat, &candidates)];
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
                }
            }
            Effect::TransformHandAndDeck { from, into } => {
                // 変身の枚数が公開のIDの飛びに出ないように、席ごとの範囲からIDを振る。
                let seat = ctx.controller;
                let mut ids = Vec::new();
                let targets: Vec<InstanceId> = {
                    let p = self.player(seat);
                    p.hand
                        .iter()
                        .chain(p.deck.iter())
                        .filter(|c| c.card == *from)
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
            }
            Effect::TransformChosenToEnemyDeckCopy(slot) => {
                let ids = ctx.chosen.get(*slot).cloned().unwrap_or_default();
                let group = ctx.chosen_groups.get(*slot).copied().flatten();
                let enemy = ctx.controller.other();
                for (index, id) in ids.into_iter().enumerate() {
                    // 山札の中から種類だけを選ぶ（個体と状態は要らない）。
                    let deck: Vec<CardId> =
                        self.player(enemy).deck.iter().map(|h| h.card).collect();
                    if deck.is_empty() {
                        break;
                    }
                    let candidates: Vec<RandomValue> =
                        deck.iter().map(|&card| RandomValue::Card(card)).collect();
                    let card = deck[self.pick_constrained(enemy, &candidates)];
                    let at = group.map(|group| Selector::Element { group, index });
                    // 変身先は相手のデッキのカードで、持ち主だけが知る。
                    let into = Latent::new(card, SeatSet::of(ctx.controller));
                    self.transform_reserve_cards(ctx, at, &[id], into);
                }
            }
            Effect::DedupeDeck => {
                // 自分のデッキで同名のカードを1枚ずつ残して消滅させる（(card:10303210)）。
                // 重複は同名で数える [fact:card-id.same-name]（`Cond::DeckHighlander` と同じ）。
                // 消滅なので墓場・ラストワード・破壊時トリガーは無い [rule:deck.dedupe]。
                // 山札は順の無い集まりなので、同じカードIDの組ごとに残す1枚を決める。
                // 同名の組に状態の違いがあるときだけ乱数で選ぶ [rule:deck.dedupe]。
                let seat = ctx.controller;
                let mut cards: Vec<CardId> =
                    self.player(seat).deck.iter().map(|h| h.card).collect();
                cards.sort_unstable();
                cards.dedup();
                for card in cards {
                    let mut positions: Vec<usize> = self
                        .player(seat)
                        .deck
                        .iter()
                        .enumerate()
                        .filter(|&(_, h)| h.card == card)
                        .map(|(i, _)| i)
                        .collect();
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
                        let candidates = self.deck_values(seat, &positions);
                        let position = self.pick_constrained(seat, &candidates);
                        self.player(seat).deck[positions[position]].id
                    };
                    let gone: Vec<(InstanceId, CardId)> = positions
                        .iter()
                        .filter_map(|&i| {
                            let card = &self.player(seat).deck[i];
                            (card.id != keep).then_some((card.id, card.card))
                        })
                        .collect();
                    for (id, _) in gone {
                        let index = self
                            .player(seat)
                            .deck
                            .iter()
                            .position(|h| h.id == id)
                            .expect("a card of the group");
                        let card = self.player_mut(seat).deck.remove(index);
                        self.player_mut(seat).banished.push(card.card);
                        // 山札は順の無い集まりで、どの個体が消えたかも誰も知らない。
                        let removed = [(card.id, card.card)];
                        self.commit(Occurrence::LeaveReserve {
                            seat,
                            to: crate::trace::LeaveTo::Banished,
                            from: ReserveZone::Deck,
                            cards: &removed,
                            known_to: SeatSet::NONE,
                            kinds_known_to: SeatSet::NONE,
                        });
                    }
                }
            }
            Effect::Discard(slot) => {
                let ids = ctx.chosen.get(*slot).cloned().unwrap_or_default();
                self.discard(db, ctx, |h| ids.contains(&h.id), SeatSet::ALL);
            }
            Effect::DiscardHandExcept(keep) => {
                self.discard(db, ctx, |h| h.card != *keep, SeatSet::ALL);
            }
            Effect::DiscardHand => self.discard(db, ctx, |_| true, SeatSet::ALL),
            Effect::DiscardHandMatching(filter) => {
                let seat = ctx.controller;
                let ids: Vec<InstanceId> = self
                    .player(seat)
                    .hand
                    .iter()
                    .filter(|h| {
                        let def = db.get(h.card);
                        self.filter_matches(db, filter, def, h.cost(def), ctx)
                    })
                    .map(|h| h.id)
                    .collect();
                // 何を捨てたかは持ち主だけが知る [rule:discard.hand-clue]。
                // 捨てる手札の条件は文面で公開なので、条件と選んだ個体を積む（個体は持ち主だけが知る）。
                if !ids.is_empty() {
                    self.trace_pick(
                        Selector::Zone {
                            seat,
                            zone: ReserveZone::Hand,
                            filter: Box::new(filter.clone()),
                        },
                        Picker::Effect(seat),
                        &ids,
                        SeatSet::of(seat),
                        None,
                        &ids,
                        false,
                    );
                }
                self.discard(db, ctx, |h| ids.contains(&h.id), SeatSet::of(seat));
            }
            Effect::DiscardRandomHandMatching { filter, then } => {
                // 手札の候補から1枚だけ捨てる：候補と選んだ番号も、捨てたカードも持ち主だけが知る [rule:discard.hand-clue]。
                // 候補が無ければ捨てず、続きも働かない。
                let seat = ctx.controller;
                let matching: Vec<(usize, InstanceId)> = self
                    .player(seat)
                    .hand
                    .iter()
                    .enumerate()
                    .filter(|&(_, h)| {
                        let def = db.get(h.card);
                        self.filter_matches(db, filter, def, h.cost(def), ctx)
                    })
                    .map(|(i, h)| (i, h.id))
                    .collect();
                if matching.is_empty() {
                    return;
                }
                let candidates: Vec<RandomValue> = matching
                    .iter()
                    .map(|&(i, _)| {
                        let card = self.player(seat).hand[i].card;
                        RandomValue::hand_card(seat, i, card)
                    })
                    .collect();
                let id = matching[self.pick_private(seat, &candidates)].1;
                let ids: Vec<InstanceId> = matching.iter().map(|&(_, id)| id).collect();
                // 候補の条件は文面で公開、選んだ個体は持ち主だけが知る。
                self.trace_pick(
                    Selector::Zone {
                        seat,
                        zone: ReserveZone::Hand,
                        filter: Box::new(filter.clone()),
                    },
                    Picker::Random(seat),
                    &[id],
                    SeatSet::of(seat),
                    None,
                    &ids,
                    false,
                );
                self.discard(db, ctx, |h| h.id == id, SeatSet::of(seat));
                self.exec(db, then, ctx);
            }
            Effect::ReturnToHand(t) => {
                for id in self.target_units(db, t, ctx) {
                    self.return_to_hand(db, id);
                }
            }
            Effect::PutFromHand(slot) => {
                let ids = self.chosen_in_hand_order(ctx, *slot);
                let seat = ctx.controller;
                for id in ids {
                    // 場が埋まっていればデッキのカードがデッキに残るのと同じく、カードは手札に残る [rule:zones.board-overflow-kept]。
                    if self.player(seat).board.len() >= MAX_BOARD {
                        break;
                    }
                    self.put_hand_card_on_board(db, ctx, id);
                }
            }
            Effect::PutOnBoard(target, filter) => {
                // 「その中の…すべてを自分の場に出す」：対象の手札のカードのうちフィルターに適合するものを手札の左から場に出す。
                // 場が埋まれば残りは手札に残る [rule:zones.board-overflow-kept]。
                let targets = self.target_units(db, target, ctx);
                let seat = ctx.controller;
                // 対象の返す順ではなく手札の並びで決める。
                let ids: Vec<InstanceId> = self
                    .player(seat)
                    .hand
                    .iter()
                    .filter(|h| targets.contains(&h.id))
                    .filter(|h| {
                        let def = db.get(h.card);
                        self.filter_matches(db, filter, def, h.cost(def), ctx)
                    })
                    .map(|h| h.id)
                    .collect();
                for id in ids {
                    if self.player(seat).board.len() >= MAX_BOARD {
                        break;
                    }
                    self.put_hand_card_on_board(db, ctx, id);
                }
            }
            Effect::HandToDeck(slot) => {
                let ids = ctx.chosen.get(*slot).cloned().unwrap_or_default();
                // 手札の順は左から。山札は順の無い集まりなので位置は関係ない。カードは手札での変化を保つ [rule:hand-to-deck.keeps]。
                self.hand_to_deck(ctx.controller, |h| ids.contains(&h.id));
            }
            Effect::CopyHandLeft(n) => {
                // コピーはコスト変更を含む手札での変化を引き継ぐ [rule:copy.hand-left]。
                let originals: Vec<ReserveCard> = self
                    .player(ctx.controller)
                    .hand
                    .iter()
                    .take(usize::from(*n))
                    .cloned()
                    .collect();
                let from = Selector::Zone {
                    seat: ctx.controller,
                    zone: ReserveZone::Hand,
                    filter: Box::new(CardFilter::ANY),
                };
                for original in originals {
                    self.add_copy(db, ctx, &from, original);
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
                        .map(|&(i, ref card)| RandomValue::hand_card(enemy, i, card.card))
                        .collect();
                    let position = self.pick_constrained(enemy, &candidates);
                    let (_, original) = pool.remove(position);
                    self.add_copy(
                        db,
                        ctx,
                        &Selector::Zone {
                            seat: ctx.controller.other(),
                            zone: ReserveZone::Hand,
                            filter: Box::new(CardFilter::ANY),
                        },
                        original,
                    );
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
                    let candidates = self.deck_values(enemy, &indices);
                    let position = self.pick_constrained(enemy, &candidates);
                    let (_, mut original) = pool.remove(position);
                    original.apply_mutation(
                        db,
                        ReserveZone::Deck,
                        &ReserveMutation::EnterHandFromDeck,
                    );
                    self.add_copy(
                        db,
                        ctx,
                        &Selector::Zone {
                            seat: ctx.controller.other(),
                            zone: ReserveZone::Deck,
                            filter: Box::new(CardFilter::ANY),
                        },
                        original,
                    );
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
                    let p = self.player(seat);
                    let candidates: Vec<usize> = p
                        .deck
                        .iter()
                        .enumerate()
                        .filter(|&(_, c)| {
                            let def = db.get(c.card);
                            self.filter_matches(db, filter, def, deck_card_cost(c, def), ctx)
                                && !(*distinct && cards.contains(&c.card))
                        })
                        .map(|(i, _)| i)
                        .collect();
                    if candidates.is_empty() {
                        self.commit(Occurrence::DrawMissed {
                            seat,
                            filter,
                            distinct: *distinct && !cards.is_empty(),
                        });
                        break;
                    }
                    // カードはデッキにある姿で出る。手札で受けたステータスとキーワードの変化も一緒に来る [rule:hand-to-deck.keeps]。
                    let Some(mut card) = self.take_deck_card(seat, &candidates, false) else {
                        unreachable!("the candidates are not empty")
                    };
                    cards.push(card.card);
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
                    );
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
                        .map(|&(i, _)| {
                            RandomValue::hand_card(seat, i, self.player(seat).hand[i].card)
                        })
                        .collect();
                    let position = self.pick_private(seat, &values);
                    gone.push(pool.remove(position).1);
                }
                // 戻す手札は乱数で選んだので、選んだ個体を積む（持ち主だけが知る）。
                self.trace_pick(
                    Selector::Zone {
                        seat,
                        zone: ReserveZone::Hand,
                        filter: Box::new(CardFilter::ANY),
                    },
                    Picker::Random(seat),
                    &gone,
                    SeatSet::of(seat),
                    None,
                    &candidates,
                    false,
                );
                self.hand_to_deck(seat, |h| gone.contains(&h.id));
            }
            Effect::HandAllToDeck => {
                // この段だけを数える（「…を2回行う」は毎回数え直す）。
                ctx.returned = self.player(ctx.controller).hand.len();
                self.hand_to_deck(ctx.controller, |_| true);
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
            }
            Effect::SummonOneOf { cards, enemy } => {
                let seat = if *enemy {
                    ctx.controller.other()
                } else {
                    ctx.controller
                };
                let candidates: Vec<RandomValue> =
                    cards.iter().map(|&card| RandomValue::Card(card)).collect();
                let card = cards[self.pick_public(&candidates)];
                if let Some(id) = self.summon(db, seat, card) {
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
                    let card = pool.remove(self.pick_public(&candidates));
                    if *distinct {
                        pool.retain(|&c| c != card);
                    }
                    if let Some(id) = self.summon(db, ctx.controller, card) {
                        ctx.referents.push_summoned(id);
                    }
                }
            }
            Effect::DrawForOpponent(n) => {
                let opp = ctx.controller.other();
                for _ in 0..*n {
                    let Some(card) = self.take_deck_card_any(opp) else {
                        // デッキが0枚で引く [rule:zones.deck-out]。
                        self.deck_out(opp);
                        break;
                    };
                    // ふつうのドローと同じく、これを引いたとき・カードを引いたときの能力が働き、手札が上限なら燃える [rule:draw.when-drawn-by-opponent] [rule:zones.hand-limit]。
                    if let Some((_, drawn)) = self.deck_to_hand(db, opp, card, None) {
                        self.queue_drawn_triggers(db, drawn);
                    }
                }
            }
            Effect::TransformAllToDeckFollower => {
                let seat = ctx.controller;
                // デッキにある自分のフォロワー（デッキは減らさない） [rule:transform.deck-copy-no-decrease]。
                let pool: Vec<CardId> = self
                    .player(seat)
                    .deck
                    .iter()
                    .map(|h| h.card)
                    .filter(|&c| db.get(c).kind == CardKind::Follower)
                    .collect();
                // デッキにフォロワーが無ければ変身しない [rule:transform.deck-copy-none]。
                if pool.is_empty() {
                    return;
                }
                let ids: Vec<InstanceId> = self.living_followers(seat).map(|u| u.id).collect();
                let candidates: Vec<RandomValue> =
                    pool.iter().map(|&card| RandomValue::Card(card)).collect();
                for id in ids {
                    // 1体ずつ別々に引く。変身なので「場に出たとき」は働かない [rule:transform.no-enter]。
                    let card = pool[self.pick_constrained(ctx.controller, &candidates)];
                    self.transform_unit(db, id, card);
                }
            }
            Effect::DrawFilteredDistinct(filter, n) => {
                let seat = ctx.controller;
                let mut cards: Vec<CardId> = Vec::new();
                for _ in 0..*n {
                    let p = self.player(seat);
                    let candidates: Vec<usize> = p
                        .deck
                        .iter()
                        .enumerate()
                        .filter(|&(_, c)| {
                            let def = db.get(c.card);
                            self.filter_matches(db, filter, def, deck_card_cost(c, def), ctx)
                                && !cards.contains(&c.card)
                        })
                        .map(|(i, _)| i)
                        .collect();
                    if candidates.is_empty() {
                        self.commit(Occurrence::DrawMissed {
                            seat,
                            filter,
                            distinct: !cards.is_empty(),
                        });
                        break;
                    }
                    let card = self
                        .take_deck_card(seat, &candidates, true)
                        .expect("a candidate exists");
                    cards.push(card.card);
                    self.draw_into(db, ctx, card, Some(filter));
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
                    if self.player(seat).board.len() >= MAX_BOARD {
                        let card = self.player_mut(seat).hand[i].card;
                        self.player_mut(seat).banished.push(card);
                        continue;
                    }
                    let mut copy = self.player(seat).hand[i].clone();
                    copy.id = self.alloc_id();
                    let id = copy.id;
                    self.enter_board(db, seat, &copy);
                    if let Some(unit) = self.unit_mut(id) {
                        unit.copy_source = InstanceId::HAND_COPY;
                    }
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
                    return;
                };
                // 破壊は1回ごとに1つの項目なので、繰り返しの分だけ重くなる [rule:reanimate.pick]。
                let pool: Vec<CardId> = lost
                    .iter()
                    .copied()
                    .filter(|&c| db.get(c).cost == top)
                    .collect();
                let candidates: Vec<RandomValue> =
                    pool.iter().map(|&card| RandomValue::Card(card)).collect();
                let card = pool[self.pick_public(&candidates)];
                self.player_mut(seat).cards_created += 1;
                // 場が埋まっていれば、選んだフォロワーは一度現れてすぐ消滅する [rule:zones.board-overflow-created]。
                // 場に出ていないので「それ」は積まず、「場で消滅したとき」も働かない [rule:zones.board-overflow-created]。
                if self.player(seat).board.len() >= MAX_BOARD {
                    self.player_mut(seat).banished.push(card);
                    return;
                }
                let id = self.alloc_id();
                self.enter_board_as(db, seat, &ReserveCard::new(id, card), Tribes::DEPARTED);
                ctx.referents.push_summoned(id);
            }
            Effect::StealCopy(t) => {
                for id in self.target_units(db, t, ctx) {
                    let Some((seat, i)) = self.find_unit(id) else {
                        continue;
                    };
                    if self.player(seat).board[i].is_dead() {
                        continue;
                    }
                    // 場から消えてこちらの場にコピーが出る。元のカードは場を離れた [rule:leave.scope]。
                    // 消滅なので「場で消滅したとき」も積む [rule:leave.banished-trigger]。
                    // コピーの作り方は `copy_unit_to_board` に揃える（破壊の印を写さない・手札の分を公開する）[rule:copy.banished]。
                    let gone = self.banish_unit(db, seat, i);
                    self.copy_unit_to_board(db, ctx.controller, seat, &gone, ctx);
                }
            }
            Effect::CopyToBoard(t, count) => {
                // 「これのコピーn枚を自分の場に出す」（(card:10333110)）。
                // ダメージ・かかっている効果（その時点のステータス・付与された能力）を引き継いだ新しいカードが場に出る [rule:copy.inherits]。
                // このターンに攻撃・アクトしたかは引き継がない [rule:copy.no-attack-state]。
                // プレイではないので【ファンファーレ】は働かず、「これが場に出たとき」は働く [rule:copy.self-to-board]。
                // 枚数は段の始まりで1度だけ読む。コピーするたびに対象とその時点の状態を読み直す（`Repeat(n, CopyToBoard(…))` と同じ順序・同じ状態）。
                let count = step_count(self.eval_value(db, count, ctx));
                for _ in 0..count {
                    for id in self.target_units(db, t, ctx) {
                        let Some((seat, i)) = self.find_unit(id) else {
                            continue;
                        };
                        if self.player(seat).board[i].is_dead() {
                            continue;
                        }
                        let original = self.player(seat).board[i].clone();
                        self.copy_unit_to_board(db, ctx.controller, seat, &original, ctx);
                    }
                }
            }
            Effect::CopyBanishedToBoard => {
                // 場で消滅したフォロワーの、消滅する直前の状態のコピーを1枚、自分の場に出す（(card:11064120)） [rule:copy.banished]。
                // 消える直前の姿は処理待ちの項目が持ち、ここでは `ctx.gone` から読む。
                let Some(gone) = ctx.gone.clone() else {
                    return;
                };
                // 全体の姿は、相手のフォロワーの消滅を見張る `Watch` だけが持つ。
                // ほかの見張りにこの効果を書いたら、ここで気づけるようにする。
                debug_assert!(
                    gone.unit.is_some(),
                    "CopyBanishedToBoard needs the whole unit of a watcher on a banished enemy follower"
                );
                let Some(unit) = gone.unit.as_deref() else {
                    return;
                };
                let seat = ctx.controller;
                self.copy_unit_to_board(db, seat, gone.form.seat, unit, ctx);
            }
            Effect::SummonDeadCard => {
                // 死んだユニットのカード。与えられたラストワードは `ctx.gone` から読む（自分のカードはテキストを与えたカード）。
                // 印刷のものは `ctx.source_card` から。
                let Some(card) = ctx.gone.as_ref().map(|g| g.form.card).or(ctx.source_card) else {
                    return;
                };
                if let Some(id) = self.summon(db, ctx.controller, card) {
                    ctx.referents.push_summoned(id);
                }
            }
            // `exec_step` はこの関数が扱う効果だけを送る（この match にワイルドカードは無い）。
            _ => unreachable!("exec_step routes {effect:?} to another group"),
        }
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
    ) {
        self.player_mut(seat).cards_created += 1;
        if self.player(seat).board.len() >= MAX_BOARD {
            self.player_mut(seat).banished.push(original.card);
            return;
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
    }
}
