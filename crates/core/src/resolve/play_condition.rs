//! 手札のカードを今プレイすれば、プレイ時の能力の条件を満たすか [fact:screen.card-frames]。
//!
//! 能力は1つも働かせない。働かせると、引くカードなどまだ見えない結果が答えに混ざる。

use alloc::vec::Vec;

use super::inspect::AtPlay;
use super::triggers::settled_at;
use super::{
    CardDb, CardKind, Cond, Ctx, Effect, Game, QueueItem, Seat, Trigger, Unseen, Value, activates,
};
use crate::effect::{Ability, CardFilter, Event};
use crate::enact::Enactment;
use crate::state::Phase;

/// 条件の判定結果。複数の条件があれば `Yes`、`Unknown`、`No` の順に優先する。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Met {
    No,
    /// 見えない札があって決められない。
    Unknown,
    Yes,
}

impl Met {
    fn when(held: bool) -> Self {
        if held { Met::Yes } else { Met::No }
    }
}

impl Game {
    /// `seat` の手札の `hand` 番を今プレイすれば、プレイ時の能力の条件を1つでも満たすか [fact:screen.card-frames]。
    /// 調べるのはそのカードの【ファンファーレ】かスペルの能力と「これが場に出たとき」の能力。ほかのカードの反応は数えない。
    /// プレイ成立後の盤面で調べる。フォロワーとアミュレットは場に出すが、能力は働かせない。
    /// 「その後、」に続く条件 [rule:resolve.afterwards]、【モード】の選択肢の中の条件、選んだものや捨てたものを参照する条件は数えない。
    /// 相手の手札とデッキの中身は参照しない。元の盤面は変えない。
    ///
    /// # Errors
    ///
    /// 満たすと分かる条件がなく、見えない札のために判定できない条件があるときは `Unseen`。
    ///
    /// # Panics
    ///
    /// `seat` のメインフェイズでないか、`hand` のプレイが合法手でないとき。
    pub fn meets_play_condition(
        &self,
        db: &CardDb,
        seat: Seat,
        hand: usize,
    ) -> Result<bool, Unseen> {
        assert!(
            matches!(self.phase, Phase::Main(active) if active == seat),
            "the play condition is asked in the main phase of the seat"
        );
        assert!(
            matches!(
                self.can_play(db, seat, &self.player(seat).hand[hand]),
                Ok(true)
            ),
            "the play condition is asked for a legal play"
        );
        let mut board = self.clone();
        // 隠れた領域の記録は答えに要らない。
        board.history.unseal();
        // 枠の色から相手の手札やデッキの中身が分からないようにする。
        let other = board.player_mut(seat.other());
        for card in other.hand.iter_mut().chain(other.deck.iter_mut()) {
            card.blank();
        }
        match board.condition_after_play(db, seat, hand)? {
            Met::Yes => Ok(true),
            Met::No => Ok(false),
            Met::Unknown => Err(Unseen),
        }
    }

    /// 手札の `hand` 番をプレイし、能力が働く直前の盤面で条件を調べる。
    fn condition_after_play(
        &mut self,
        db: &CardDb,
        seat: Seat,
        hand: usize,
    ) -> Result<Met, Unseen> {
        let card = self.player(seat).hand[hand].clone();
        let Enactment::Play { played, .. } = self.enact_play(db, seat, hand)? else {
            unreachable!("enact_play returns a play enactment");
        };
        let AtPlay {
            rally,
            gauge,
            fused_kinds,
            played: form,
        } = self.values_at_play(db, seat, card, played.played_as)?;
        let def = db.get(form.id);
        let (trigger, suppressed) = match def.kind {
            CardKind::Spell => (Trigger::Spell, false),
            CardKind::Follower | CardKind::Amulet => (
                Trigger::Fanfare,
                def.kind == CardKind::Follower && self.follower_fanfare_suppressed(db, seat),
            ),
            CardKind::Crest => unreachable!("crests are never in a hand"),
        };

        // 「これが場に出たとき」の能力は、実際のプレイと同じ手順でキューに積む。
        let mut entered = Vec::new();
        let mut source = None;
        if def.kind != CardKind::Spell {
            let mut card = form.card;
            card.id = self.alloc_id();
            let unit = self.fresh_unit(db, &card)?;
            let arrived = self.arrive_unit(db, seat, unit, None, None);
            self.queue.clear();
            self.queue_enters_trigger(db, arrived.event(Event::Entered));
            entered = core::mem::take(&mut self.queue).into_iter().collect();
            source = Some(card.id);
        }

        let mut met = Met::No;
        if !suppressed {
            let mut ctx = self.eval_ctx(seat, played.enhance, false);
            ctx.source = source;
            ctx.source_card = Some(form.id);
            ctx.gauge = Some(gauge);
            ctx.rally = Some(rally);
            ctx.fused_kinds = fused_kinds;
            ctx.this_cost = Some(form.cost);
            ctx.this_x_raised = form.x_raised;
            for (_, ability) in def.card_abilities() {
                if activates(ability.trigger, trigger, false) {
                    met = met.max(self.ability_met(db, ability, &ctx));
                }
            }
        }
        for item in entered {
            // 印アミュレットの合算はここでは起こさない。
            let QueueItem::Ability(entry) = item else {
                continue;
            };
            let q = entry.q;
            let ability = &db.get(q.card).abilities[q.ability];
            let mut ctx = self.queued_ctx(&q, q.gone.clone());
            // 条件を判定し直さず、場に出た時点で処理待ちの項目に記録した結果を使う [rule:resolve.condition-at-event]。
            ctx.settled = settled_at(ability, entry.settled);
            met = met.max(self.ability_met(db, ability, &ctx));
        }
        Ok(met)
    }

    /// 選ぶ枚数を決める条件と、効果の中の条件を調べる。
    fn ability_met(&self, db: &CardDb, ability: &Ability, ctx: &Ctx) -> Met {
        ability
            .choices
            .iter()
            .map(|choice| self.value_met(db, &choice.count, ctx))
            .fold(self.effect_met(db, &ability.effect, ctx), Met::max)
    }

    /// 条件 `cond` で `then` と `otherwise` に分かれる文の判定結果。
    fn branch_met(
        &self,
        db: &CardDb,
        cond: &Cond,
        ctx: &Ctx,
        then: impl FnOnce() -> Met,
        otherwise: impl FnOnce() -> Met,
    ) -> Met {
        // 選んだもの・捨てたものは、プレイの前に決まらない。
        if cond.reads_resolution() {
            return Met::No;
        }
        // 「ではなくすべて」を書くためのスクリプトの形で、文面の条件ではない。
        if matches!(cond, Cond::Not(inner) if matches!(**inner, Cond::Enhanced(_))) {
            return then().max(otherwise());
        }
        match self.eval_cond(db, cond, ctx) {
            Ok(true) => Met::Yes,
            // 条件が成り立たなければ「そうでないなら」の側だけを調べる。
            Ok(false) => otherwise(),
            Err(Unseen) => Met::Unknown.max(otherwise()),
        }
    }

    /// 値の中の「…なら」。
    fn value_met(&self, db: &CardDb, value: &Value, ctx: &Ctx) -> Met {
        match value {
            Value::If(cond, then, otherwise) => self.branch_met(
                db,
                cond,
                ctx,
                || self.value_met(db, then, ctx),
                || self.value_met(db, otherwise, ctx),
            ),
            Value::Neg(inner) => self.value_met(db, inner, ctx),
            Value::HandCount(CardFilter { cost, .. }) => cost
                .as_deref()
                .map_or(Met::No, |cost| self.value_met(db, cost, ctx)),
            // 条件を持たない値。新しい値を足したらここでコンパイルが止まる。
            Value::Const(_)
            | Value::DiscardedCost
            | Value::ThisCost
            | Value::AllyFollowerCount
            | Value::AllFollowerCount
            | Value::AddedCost
            | Value::LastHealed
            | Value::Combo
            | Value::ThisAtk
            | Value::ThisLife
            | Value::OtherAllyFollowerCount
            | Value::ArtifactKinds
            | Value::FusedCost
            | Value::FusedKinds
            | Value::AllyWardFollowerCount
            | Value::HandAmuletCount
            | Value::ReturnedCount
            | Value::XFrom(_)
            | Value::AllySigils(_)
            | Value::EnteredThisBattleNamed(_)
            | Value::FaithSplit(_)
            | Value::EnemyMinusAllyFollowerCount
            | Value::ChosenAttack(_)
            | Value::AllyFollowersOfOriginalCostAtLeast(_)
            | Value::AllyFollowerCountOfTribe(_)
            | Value::OtherAllyCardCount
            | Value::CrestCount
            | Value::DestroyedCount
            | Value::ChosenLife(_)
            | Value::DestroyedTribeAtkThisTurn(_)
            | Value::DestroyedTribeLifeThisTurn(_)
            | Value::DeckBanishedCount
            | Value::DiscardedCount
            | Value::EnemyLeaderMissingLife
            | Value::ThisCountdown => Met::No,
        }
    }

    /// 効果の中の条件を外側から順にたどる。
    fn effect_met(&self, db: &CardDb, effect: &Effect, ctx: &Ctx) -> Met {
        let me = self.player(ctx.controller);
        match effect {
            Effect::If(cond, inner) => {
                self.branch_met(db, cond, ctx, || self.effect_met(db, inner, ctx), || Met::No)
            }
            // 「AではなくB」で元のAが働くこと自体は、条件を満たしたとは数えない。
            Effect::IfElse(cond, then, otherwise) => self.branch_met(
                db,
                cond,
                ctx,
                || self.effect_met(db, then, ctx),
                || self.effect_met(db, otherwise, ctx),
            ),
            // 支払いができるかだけで判定し、支払い後の効果は調べない。
            Effect::Necromancy { cost, then: _ } => Met::when(me.cemetery >= u32::from(*cost)),
            Effect::EarthRite { cost, then: _ } => Met::when(
                self.sigil_payer(db, ctx.controller, crate::card::SigilKind::EarthSigil, *cost)
                    .is_some(),
            ),
            Effect::PayFaith { cost, then: _ } => Met::when(
                self.faith_of(db, ctx)
                    .is_some_and(|i| me.leader_area.faiths[i].value >= u32::from(*cost)),
            ),
            Effect::PayPp { cost, then: _ } => Met::when(me.available_pp() >= *cost),
            // 「手札に…があるなら」の文。
            Effect::DiscardRandomHandMatching { filter, then: _ } => {
                match self.hand_matches(db, ctx.controller, filter, ctx, |_| true) {
                    Ok(found) => Met::when(!found.is_empty()),
                    Err(Unseen) => Met::Unknown,
                }
            }
            // 印を減らすこと自体は条件に数えず、続く効果の条件を調べる。
            Effect::ConsumeSigil { then, .. } => then
                .as_deref()
                .map_or(Met::No, |then| self.effect_met(db, then, ctx)),
            // 「その後、」に続く条件は数えない [rule:resolve.afterwards]。
            Effect::Afterwards(_) => Met::No,
            // 【モード】の選択肢の中の条件は数えない [fact:screen.card-frames]。選べる数を決める条件は `ability_met` で調べる。
            Effect::Modes(_) => Met::No,
            Effect::Seq(steps)
            | Effect::InTurn(steps)
            | Effect::NextUnusedOption(steps)
            | Effect::RandomUnusedOption(steps)
            | Effect::RandomOptions(_, _, steps) => steps
                .iter()
                .map(|step| self.effect_met(db, step, ctx))
                .fold(Met::No, Met::max),
            Effect::Repeat(_, inner) | Effect::OncePerTurn(inner) => self.effect_met(db, inner, ctx),
            Effect::RepeatX(x, inner) => self
                .value_met(db, x, ctx)
                .max(self.effect_met(db, inner, ctx)),
            // 入れ子を持たない効果は、値の中の条件だけを調べる。新しい効果を足したらここでコンパイルが止まる。
            Effect::Damage(..)
            | Effect::SplitDamage(..)
            | Effect::Buff(..)
            | Effect::BuffX(..)
            | Effect::SwapStats(..)
            | Effect::Grant(..)
            | Effect::Heal(..)
            | Effect::HealToFull(..)
            | Effect::Summon(..)
            | Effect::SummonForOpponent(..)
            | Effect::AddToHand(..)
            | Effect::Draw(..)
            | Effect::DrawFiltered(..)
            | Effect::RaiseMaxPp(..)
            | Effect::RecoverPp(..)
            | Effect::EvolveTargets(..)
            | Effect::Destroy(..)
            | Effect::Banish(..)
            | Effect::BanishCheapestHandCard
            | Effect::Discard(..)
            | Effect::DiscardHand
            | Effect::ReturnToHand(..)
            | Effect::PutFromHand(..)
            | Effect::PutOnBoard(..)
            | Effect::HandToDeck(..)
            | Effect::CopyHandLeft(..)
            | Effect::CopyEnemyHand(..)
            | Effect::CopyEnemyDeck(..)
            | Effect::SummonFromDeck { .. }
            | Effect::BuffUntilEndOfTurn(..)
            | Effect::Lose(..)
            | Effect::LoseAbilities(..)
            | Effect::Transform(..)
            | Effect::AddCountdown(..)
            | Effect::AddCountdownTo(..)
            | Effect::SetCost(..)
            | Effect::ModifyCost(..)
            | Effect::ModifyCostUntilEndOfTurn(..)
            | Effect::SetCostUntilEndOfTurn(..)
            | Effect::HalveDeckCosts
            | Effect::GrantText(..)
            | Effect::LoseLastWords(..)
            | Effect::GainCrest { .. }
            | Effect::AddCrestCountdown(..)
            | Effect::BanishAllCrests
            | Effect::AddCombo(..)
            | Effect::TransformThis(..)
            | Effect::GrantFaith(..)
            | Effect::SetOwnLeaderMaxLife(..)
            | Effect::AddGaugeToHand(..)
            | Effect::AddDestroyedCopies { .. }
            | Effect::Remember(..)
            | Effect::RandomHandToDeck(..)
            | Effect::HandAllToDeck
            | Effect::AddToDeck(..)
            | Effect::SummonOneOf { .. }
            | Effect::SummonDestroyedAmulets { .. }
            | Effect::Reanimate(..)
            | Effect::AddCemetery(..)
            | Effect::RecoverEp(..)
            | Effect::StealCopy(..)
            | Effect::SummonDeadCard
            | Effect::DestroyOwnCrest(..)
            | Effect::Spellboost(..)
            | Effect::RaiseX(..)
            | Effect::AddEarthSigils { .. }
            | Effect::DrawForOpponent(..)
            | Effect::LowerEnemyLeaderMaxLife(..)
            | Effect::DoubleStats(..)
            | Effect::TransformAllToDeckFollower
            | Effect::SplitFaith
            | Effect::DestroyRandomEnemyFollowers(..)
            | Effect::BuffDeckFollowers(..)
            | Effect::DrawFilteredDistinct(..)
            | Effect::CopyChosenToBoard(..)
            | Effect::AddChosenCardToHand(..)
            | Effect::ModifyCostUntilOpponentTurnEnd(..)
            | Effect::AddAllCrestCountdown(..)
            | Effect::SetStats { .. }
            | Effect::CopyToBoard(..)
            | Effect::CopyBanishedToBoard
            | Effect::SetEnemyLeaderMaxLife(..)
            | Effect::ModifyDeckCosts { .. }
            | Effect::DrawHighestCost(..)
            | Effect::AddToOpponentHand(..)
            | Effect::GrantTribes(..)
            | Effect::DedupeDeck
            | Effect::DirectSummon
            | Effect::DamageRandom { .. }
            | Effect::RecoverSep(..)
            | Effect::BanishDeck(..)
            | Effect::SummonDestroyedFollowers { .. }
            | Effect::AddDestroyedHighestCostToDeck
            | Effect::TransformHandAndDeck { .. }
            | Effect::TransformChosenToEnemyDeckCopy(..)
            // 【ファンファーレ】を働かせ直しても、条件は同じ。
            | Effect::ActivateOwnFanfare
            | Effect::ReplaceDeck(..)
            | Effect::TransformDeckBottomToVictory
            | Effect::DiscardHandExcept(..)
            | Effect::DiscardHandMatching(..)
            | Effect::HalveEnemyLeaderMaxLife => effect
                .own_values()
                .into_iter()
                .map(|value| self.value_met(db, value, ctx))
                .fold(Met::No, Met::max),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::{CardDef, CardId};
    use crate::{Action, InstanceId, ReserveCard};

    #[test]
    fn a_condition_about_an_unseen_own_deck_is_unknown() {
        let mut db = CardDb::new();
        db.insert(CardDef {
            id: CardId::new(1),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            ..Default::default()
        });
        let highlander = Effect::If(
            Cond::DeckHighlander,
            alloc::boxed::Box::new(Effect::Draw(1.into())),
        );
        db.insert(CardDef {
            id: CardId::new(2),
            kind: CardKind::Spell,
            cost: 1,
            abilities: alloc::vec![Ability::new(Trigger::Spell, highlander)],
            ..Default::default()
        });
        let decks = [(); 2].map(|()| alloc::vec![CardId::new(1); 40]);
        let mut game = Game::new(&db, decks, 1).expect("valid decks");
        for _ in 0..2 {
            game.step(&db, Action::Mulligan { swap: 0 })
                .expect("a mulligan");
        }
        let player = game.player_mut(Seat::First);
        player.hand = alloc::vec![ReserveCard::new(InstanceId(1 << 31), CardId::new(2))];
        assert_eq!(game.meets_play_condition(&db, Seat::First, 0), Ok(false));

        for card in &mut game.player_mut(Seat::First).deck {
            card.blank();
        }
        assert_eq!(game.meets_play_condition(&db, Seat::First, 0), Err(Unseen));
    }
}
