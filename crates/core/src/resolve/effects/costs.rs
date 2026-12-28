//! コストを変える、または資源（PP・EP・信仰・ネクロマンス）を払う効果。

use alloc::vec::Vec;

use super::super::{
    CardDb, CardFilter, Ctx, Effect, Game, HandOrigin, MAX_PP, ReserveMutation, ReserveZone, Seat,
    SigilKind, step_count,
};
use crate::effect::CostChange;
use crate::effect::Until;
use crate::occurrence::Occurrence;
use crate::state::Unseen;

/// 効果の木構造の中で支払いの段を識別する番地。
fn step_address(step: &Effect) -> usize {
    core::ptr::from_ref::<Effect>(step) as usize
}

impl Game {
    /// `Game::exec_step` がこの関数へ送る `Effect` のケース。
    pub(in crate::resolve) fn effect_costs(
        &mut self,
        db: &CardDb,
        effect: &Effect,
        ctx: &mut Ctx,
    ) -> Result<(), Unseen> {
        // 番の始めに払えないと決まった段は、何も減らさず続きも働かない [rule:resolve.payment-at-start]。
        if ctx.unpayable.contains(&step_address(effect)) {
            return Ok(());
        }
        match effect {
            Effect::RaiseMaxPp(n) => {
                let p = self.player_mut(ctx.controller);
                p.max_pp = (p.max_pp + n).min(MAX_PP);
            }
            Effect::RecoverPp(n) => {
                // 回復値 Value については `Draw` と同じ。段の始まりで1度だけ読み、0以下は何もしない（負の値でPPを下げないため）。
                let n = step_count(self.eval_value(db, n, ctx)?);
                let p = self.player_mut(ctx.controller);
                p.pp = p.pp.saturating_add(n).min(p.max_pp);
            }
            Effect::PayFaith { cost, then } => {
                let Some(i) = self.faith_of(db, ctx) else {
                    // 紐づく信仰が無ければ、値は0として読む [rule:faith.linked-absent]。
                    return Ok(());
                };
                let f = &mut self.player_mut(ctx.controller).leader_area.faiths[i];
                // 番の始めに払えると決まっていても、値が足りなくなっていれば払わない [rule:faith.spend]。
                if f.value >= u32::from(*cost) {
                    f.value -= u32::from(*cost);
                    let (seat, faith, value) = (ctx.controller, f.source, f.value);
                    self.commit(Occurrence::FaithChanged { seat, faith, value });
                    self.exec(db, then, ctx)?;
                }
            }
            Effect::SetCost(t, n) => {
                let ids = self.change_targets(db, t, ctx)?;
                self.change_hand_cost(db, ctx, &ids, ReserveMutation::SetCost(*n));
            }
            Effect::ModifyCost(t, n) => {
                let ids = self.change_targets(db, t, ctx)?;
                self.change_hand_cost(db, ctx, &ids, ReserveMutation::AddCost(*n));
            }
            Effect::ModifyCostUntilEndOfTurn(t, n) => {
                let seat = Until::EndOfTurn
                    .expiry_seat(self.active(), ctx.controller)
                    .expect("an until-turn-end change has an expiry seat");
                let ids = self.change_targets(db, t, ctx)?;
                self.change_hand_cost(db, ctx, &ids, ReserveMutation::AddCostUntil { n: *n, seat });
            }
            Effect::ModifyCostUntilOpponentTurnEnd(t, n) => {
                // 「相手のターン終了まで」 [rule:grant.until-opponent-turn-end]。
                let seat = Until::OpponentTurnEnd
                    .expiry_seat(self.active(), ctx.controller)
                    .expect("an opponent-turn-end change has an expiry seat");
                let ids = self.change_targets(db, t, ctx)?;
                self.change_hand_cost(db, ctx, &ids, ReserveMutation::AddCostUntil { n: *n, seat });
            }
            Effect::SetCostUntilEndOfTurn(t, n) => {
                let seat = Until::EndOfTurn
                    .expiry_seat(self.active(), ctx.controller)
                    .expect("an until-turn-end change has an expiry seat");
                let ids = self.change_targets(db, t, ctx)?;
                self.change_hand_cost(db, ctx, &ids, ReserveMutation::SetCostUntil { n: *n, seat });
            }
            Effect::HalveDeckCosts => {
                // この時点でデッキにあるカードに働く。後からデッキに入れたカードは半分にならない [rule:cost.halve-deck]。
                // それぞれのカードがその時点のコストを半分にする（2回働けば、半分にしたコストをもう一度半分にする）。
                // デッキで「コストを±n」をもう受けていれば、2つの変化は `deck_cost_add` を直して順番どおりに保つ（`deck_card_cost` を参照）。
                let seat = ctx.controller;
                self.player_mut(seat).deck_cost_halvings =
                    self.player(seat).deck_cost_halvings.saturating_add(1);
                self.mutate_reserve_zone(
                    db,
                    seat,
                    ReserveZone::Deck,
                    CardFilter::ANY,
                    ReserveMutation::HalveDeckCost,
                );
            }
            Effect::ModifyDeckCosts { filter, change } => {
                // どちらの変更も解決時点でデッキにあるカードだけに働き、引いた後も残る [rule:cost.deck-mod-and-halve] [rule:cost.deck-set]。
                let seat = ctx.controller;
                let op = match *change {
                    CostChange::Add(n) => ReserveMutation::AddDeckCost(n),
                    CostChange::Set(n) => ReserveMutation::SetDeckCost(n),
                };
                self.mutate_reserve_zone(db, seat, ReserveZone::Deck, filter.clone(), op);
            }
            Effect::Necromancy { cost, then } => {
                let seat = ctx.controller;
                let p = self.player_mut(seat);
                if p.cemetery >= u32::from(*cost) {
                    p.cemetery -= u32::from(*cost);
                    self.commit(Occurrence::CemeteryChanged {
                        seat,
                        amount: -i32::from(*cost),
                    });
                    self.exec(db, then, ctx)?;
                }
            }
            Effect::EarthRite { cost, then } => {
                let seat = ctx.controller;
                // 自分の場の土の印が `cost` 以上なら、`cost` を使って中身を実行する [rule:earth-rite.spend]。
                // 足りなければ何もしない。強制で、選ばない [rule:earth-rite.forced]。
                let Some(i) = self.subtract_sigils(db, seat, SigilKind::EarthSigil, *cost) else {
                    return Ok(());
                };
                // 手札で働く「自分が【土の秘術】を使ったとき」の能力。
                // 実際に消費したので1回と数え、処理待ちに積む [rule:in-hand.sigil-spent] [rule:earth-rite.ally-spent]。
                self.queue_hand_triggers(db, seat, None, HandOrigin::EarthRite);
                // 0になったら破壊 [rule:earth-sigil.untargetable]。破壊は中身より先に起きる [rule:earth-rite.zero-destroy-timing]。
                if self.player(seat).board[i].sigils == 0 {
                    self.break_sigil_amulet(db, seat, i);
                }
                self.exec(db, then, ctx)?;
            }
            Effect::ConsumeSigil { kind, count, then } => {
                // 「自分の場の（印）を-nして、…」：`kind` の印がn以上あるときだけ減らし、0で破壊する。
                // 足りなければ続きも働かない [rule:evidence.subtract]（土の印を減らすのは `EarthRite`）。
                if *count == 0 {
                    return Ok(());
                }
                let seat = ctx.controller;
                let Some(i) = self.subtract_sigils(db, seat, *kind, *count) else {
                    return Ok(());
                };
                if self.player(seat).board[i].sigils == 0 {
                    self.break_sigil_amulet(db, seat, i);
                }
                if let Some(then) = then {
                    self.exec(db, then, ctx)?;
                }
            }
            Effect::PayPp { cost, then } => {
                // 使えるPP（有効化したエクストラPPを含む）が足りなければ何もしない [rule:fusion.extra-pp-cost]。
                // 足りなければ消費もしない [rule:fusion.pp-one-not-spent]。
                let seat = ctx.controller;
                if self.player(seat).available_pp() < *cost {
                    return Ok(());
                }
                self.pay(seat, *cost);
                self.exec(db, then, ctx)?;
            }
            Effect::RecoverEp(n) => {
                let p = self.player_mut(ctx.controller);
                p.ep = (p.ep + n).min(crate::state::START_EP.max(p.ep));
            }
            Effect::RecoverSep(n) => {
                let p = self.player_mut(ctx.controller);
                p.sep = (p.sep + n).min(crate::state::START_SEP.max(p.sep));
            }
            // `exec_step` はこの関数が扱う効果だけを送る（この match にワイルドカードは無い）。
            _ => unreachable!("exec_step routes {effect:?} to another group"),
        }
        Ok(())
    }

    /// 能力の番が来た時点で支払えない段の番地を `effect` から集める [rule:resolve.payment-at-start]。
    pub(in crate::resolve) fn unpayable_steps(
        &self,
        db: &CardDb,
        effect: &Effect,
        ctx: &Ctx,
    ) -> Vec<usize> {
        effect
            .payment_steps()
            .into_iter()
            .filter(|step| !self.can_pay(db, step, ctx))
            .map(step_address)
            .collect()
    }

    /// 現在の盤面で `step` の支払いができるか。
    fn can_pay(&self, db: &CardDb, step: &Effect, ctx: &Ctx) -> bool {
        let seat = ctx.controller;
        match step {
            Effect::Necromancy { cost, .. } => self.player(seat).cemetery >= u32::from(*cost),
            Effect::EarthRite { cost, .. } => self
                .sigil_payer(db, seat, SigilKind::EarthSigil, *cost)
                .is_some(),
            Effect::ConsumeSigil { kind, count, .. } => {
                self.sigil_payer(db, seat, *kind, *count).is_some()
            }
            Effect::PayFaith { cost, .. } => self
                .faith_of(db, ctx)
                .is_some_and(|i| self.player(seat).leader_area.faiths[i].value >= u32::from(*cost)),
            // `Effect::payment_steps` は支払いの段だけを返す。
            _ => unreachable!("{step:?} is not a payment step"),
        }
    }

    /// `kind` の印を `count` 以上持つユニットのうち、場の先頭に最も近いものの位置。
    /// 複数のアミュレットの印は合算しない。
    pub(in crate::resolve) fn sigil_payer(
        &self,
        db: &CardDb,
        seat: Seat,
        kind: SigilKind,
        count: u8,
    ) -> Option<usize> {
        self.player(seat).board.iter().position(|u| {
            !u.is_dead()
                && u.has_sigils()
                && db.get(u.card).sigil_kind() == Some(kind)
                && u.sigils >= count
        })
    }

    /// 自分の場の `kind` の印を `count` 減らし、そのユニットの場の位置を返す。印の数が `count` に足りなければ何もせず `None`。
    /// 【土の秘術】も「証拠を-n」も足りないときは働かない [rule:earth-rite.spend] [rule:evidence.subtract]。
    /// 0になった印の破壊は呼び出し側で行う（【土の秘術】は破壊より先に「使ったとき」を積む [rule:earth-rite.zero-destroy-timing]）。
    fn subtract_sigils(
        &mut self,
        db: &CardDb,
        seat: Seat,
        kind: SigilKind,
        count: u8,
    ) -> Option<usize> {
        let i = self.sigil_payer(db, seat, kind, count)?;
        if count > 0 {
            let u = &mut self.player_mut(seat).board[i];
            u.sigils -= count;
            let unit = u.id;
            self.commit(Occurrence::SigilsChanged { unit });
        }
        Some(i)
    }
}
