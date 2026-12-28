//! カウントダウン・クレスト・信仰・墓場・コンボを変える効果。

use alloc::vec::Vec;

use super::super::{CardDb, CardId, Ctx, Effect, Game, InstanceId, RandomValue, ReserveMutation};
use crate::effect::{Event, Target, WatchEvent};
use crate::occurrence::Occurrence;
use crate::state::Gained;
use crate::state::Unseen;

impl Game {
    /// `Game::exec_step` がこの関数へ送る `Effect` のケース。
    pub(in crate::resolve) fn effect_counters(
        &mut self,
        db: &CardDb,
        effect: &Effect,
        ctx: &mut Ctx,
    ) -> Result<(), Unseen> {
        match effect {
            Effect::GrantFaith(ability) => {
                // 紐づく信仰が無ければ、どの信仰にも与えない [rule:faith.linked-absent]。
                // 今のカードは信仰値を払った後にだけここへ来るので、信仰は必ずある。
                let (Some(i), Some(card)) = (self.faith_of(db, ctx), ctx.source_card) else {
                    return Ok(());
                };
                self.player_mut(ctx.controller).leader_area.faiths[i]
                    .granted
                    .push(Gained::Text(card, *ability));
            }
            Effect::AddCombo(n) => {
                let p = self.player_mut(ctx.controller);
                p.combo = p.combo.saturating_add(*n);
            }
            Effect::AddCountdown(v) => {
                // 「これのカウントを±Xする」のXは解決する時点の値（(card:10362210) の【アクト】）。
                let n = self.eval_value(db, v, ctx)?;
                let Some(id) = ctx.source else {
                    return Ok(());
                };
                if self.find_unit(id).is_none() {
                    return Ok(());
                }
                self.add_unit_countdown(id, n);
                self.collect_deaths(db);
            }
            Effect::AddAllCrestCountdown(v) => {
                // 自分のクレスト全体のカウントを±nする（(card:90064310)）。カウントを持たない（永続の）クレストは変わらない。
                // 0になったクレストは消え、ラストワードが働く。
                let n = self.eval_value(db, v, ctx)?;
                let seat = ctx.controller;
                let crests: Vec<(InstanceId, CardId)> = self
                    .player(seat)
                    .leader_area
                    .crests
                    .iter()
                    .map(|c| (c.id, c.card))
                    .collect();
                for (id, card) in crests {
                    if let Some(event) = self.add_crest_countdown(db, seat, id, card, n) {
                        self.queue_destroyed_trigger(db, event);
                    }
                }
            }
            Effect::AddCountdownTo(t, n) => {
                for id in self.target_units(db, t, ctx)? {
                    self.add_unit_countdown(id, i32::from(*n));
                }
                self.collect_deaths(db);
            }
            Effect::GainCrest { crest, enemy } => {
                let seat = if *enemy {
                    ctx.controller.other()
                } else {
                    ctx.controller
                };
                self.gain_crest(db, seat, *crest);
            }
            Effect::AddCrestCountdown(card, n) => {
                let seat = ctx.controller;
                let found = self
                    .player(seat)
                    .leader_area
                    .crests
                    .iter()
                    .find(|c| c.card == *card)
                    .map(|c| c.id);
                if let Some(id) = found
                    && let Some(event) =
                        self.add_crest_countdown(db, seat, id, *card, i32::from(*n))
                {
                    self.queue_destroyed_trigger(db, event);
                }
            }
            Effect::SplitFaith => {
                // 信仰値1点ずつを3つのどれかに別々に割り当てる [rule:faith.random-split]。
                let value = self.faith_value(db, ctx);
                ctx.faith_split = [0; 3];
                for _ in 0..value {
                    let candidates = [
                        RandomValue::Faith(0),
                        RandomValue::Faith(1),
                        RandomValue::Faith(2),
                    ];
                    let part = self.pick_public(&candidates);
                    ctx.faith_split[part] += 1;
                }
            }
            Effect::AddCemetery(n) => {
                let seat = ctx.controller;
                self.player_mut(seat).cemetery += u32::from(*n);
                self.commit(Occurrence::CemeteryChanged {
                    seat,
                    amount: i32::from(*n),
                });
            }
            Effect::DestroyOwnCrest(card) => {
                let seat = ctx.controller;
                let p = self.player_mut(seat);
                if let Some(i) = p.leader_area.crests.iter().position(|c| c.card == *card) {
                    let crest = p.leader_area.crests.remove(i);
                    let def = db.get(crest.card);
                    let occurrence = Occurrence::CrestLost {
                        seat,
                        id: crest.id,
                        card: crest.card,
                        kind: def.kind,
                        class: def.class,
                        tribes: def.tribes,
                        keywords: def.marks(),
                    };
                    let event = WatchEvent::from_occurrence(Event::Destroyed, &occurrence);
                    self.commit(occurrence);
                    self.queue_destroyed_trigger(db, event);
                }
            }
            Effect::Spellboost(t, v) => {
                let n = self.eval_value(db, v, ctx)?.clamp(0, i32::from(u8::MAX)) as u8;
                let ids = self.change_targets(db, t, ctx)?;
                if n == 0 {
                    return Ok(());
                }
                // 回数はその場で増やし、【スペルブースト時】は「手札の左から1周」をn回積む [rule:spellboost.n-times-order]。
                // 選んだカードが手札から離れていれば何もしない（選択の仕組みでは起きない）。
                let applied =
                    self.mutate_targets(db, ctx, &ids, ReserveMutation::AddSpellboosts(n));
                for _ in 0..n {
                    self.queue_spellboosted(db, ctx.controller, &applied);
                }
            }
            Effect::RaiseX(n) => {
                // 手札・デッキにあるこのカードのXを増やす。記録の公開範囲は `ModifyCost(This, …)` と同じ [rule:visible.hand-events]。
                let ids = self.change_targets(db, &Target::This, ctx)?;
                let applied = self.mutate_targets(db, ctx, &ids, ReserveMutation::RaiseX(*n));
                // 同じ能力の後の段は増えた後のXを読む [rule:spellboost.x-raised]。
                if let Some(&id) = applied.first()
                    && let Some(card) = self.card_in_hand_or_deck(ctx.controller, id)
                {
                    ctx.this_x_raised = card.seen()?.1.x_raised;
                }
            }
            // `exec_step` はこの関数が扱う効果だけを送る（この match にワイルドカードは無い）。
            _ => unreachable!("exec_step routes {effect:?} to another group"),
        }
        Ok(())
    }
}
