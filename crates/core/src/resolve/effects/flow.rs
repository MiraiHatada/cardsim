//! ほかの効果を働かせる、選択肢を選ぶ、対象を覚える効果。

use alloc::vec::Vec;

use super::super::{CardDb, Ctx, Effect, Game, InstanceId, RandomValue, Seat, Trigger};
use crate::effect::OptionReveal;
use crate::state::Unseen;

impl Game {
    /// `Game::exec_step` がこの関数へ送る `Effect` のケース。
    pub(in crate::resolve) fn effect_flow(
        &mut self,
        db: &CardDb,
        effect: &Effect,
        ctx: &mut Ctx,
    ) -> Result<(), Unseen> {
        match effect {
            Effect::Seq(steps) => {
                for step in steps {
                    self.exec(db, step, ctx)?;
                }
            }
            Effect::If(cond, inner) => {
                if self.eval_cond(db, cond, ctx)? {
                    self.exec(db, inner, ctx)?;
                }
            }
            Effect::IfElse(cond, then, otherwise) => {
                // 条件はどちらの支流より前に1度だけ読む（`Effect::IfElse`）。
                if self.eval_cond(db, cond, ctx)? {
                    self.exec(db, then, ctx)?;
                } else {
                    self.exec(db, otherwise, ctx)?;
                }
            }
            Effect::Afterwards(inner) => self.exec(db, inner, ctx)?,
            Effect::ActivateOwnFanfare => {
                let Some(card) = ctx.source_card else {
                    return Ok(());
                };
                // `follower_fanfare_suppressed` が真なら働かず、働くのは能力の解決の中で20回まで [rule:enter.activate-again]。
                if ctx.fanfare_activated >= MAX_FANFARE_ACTIVATIONS
                    || self.follower_fanfare_suppressed(db, ctx.controller)
                {
                    return Ok(());
                }
                ctx.fanfare_activated += 1;
                for ability in db.get(card).abilities(Trigger::Fanfare) {
                    self.exec(db, &ability.effect, ctx)?;
                }
            }
            Effect::Repeat(n, inner) => {
                for _ in 0..*n {
                    self.exec(db, inner, ctx)?;
                }
            }
            Effect::RepeatX(x, inner) => {
                for _ in 0..self.eval_value(db, x, ctx)?.max(0) {
                    self.exec(db, inner, ctx)?;
                }
            }
            Effect::Modes(options) => {
                for (i, option) in options.iter().enumerate() {
                    if ctx.modes.contains(&(i as u8)) {
                        self.exec(db, option, ctx)?;
                    }
                }
            }
            Effect::OncePerTurn(inner) => {
                // 持ち主のターンの間だけ [rule:crest.once-per-own-turn]。
                if self.active() != Some(ctx.controller) {
                    return Ok(());
                }
                let once_used = ctx.source.and_then(|id| {
                    let p = self.player_mut(ctx.controller);
                    if let Some(c) = p.leader_area.crests.iter_mut().find(|c| c.id == id) {
                        Some(&mut c.once_used)
                    } else {
                        p.board
                            .iter_mut()
                            .find(|u| u.id == id)
                            .map(|u| &mut u.once_used)
                    }
                });
                match once_used {
                    Some(used) if *used => return Ok(()),
                    Some(used) => *used = true,
                    None => {}
                }
                self.exec(db, inner, ctx)?;
            }
            Effect::InTurn(options) => {
                // クレストは働いた選択肢を覚えて次の番号へ進む [rule:crest.sequential]。
                let Some(source) = ctx.source else {
                    return Ok(());
                };
                if options.is_empty() {
                    return Ok(());
                }
                let step = if let Some(u) = self.unit_mut(source) {
                    let step = usize::from(u.seq_step) % options.len();
                    u.seq_step = ((step + 1) % options.len()) as u8;
                    step
                } else {
                    // すべての選択肢が働いた後は、クレストのビットを消して（1）へ戻る [rule:crest.sequential]。
                    let Some(c) = self
                        .player_mut(ctx.controller)
                        .leader_area
                        .crests
                        .iter_mut()
                        .find(|c| c.id == source)
                    else {
                        return Ok(());
                    };
                    let mut step = c.options_used.trailing_ones() as usize;
                    if step >= options.len() {
                        c.options_used = 0;
                        step = 0;
                    }
                    if step < u8::BITS as usize {
                        c.options_used |= 1u8 << step;
                    }
                    step
                };
                if let Some(e) = options.get(step) {
                    self.exec(db, e, ctx)?;
                }
            }
            Effect::NextUnusedOption(options) => {
                // まだ働いていない最初の能力を働かせる [rule:crest.sequential]。
                let Some(source) = ctx.source else {
                    return Ok(());
                };
                let pool = self.unused_options(ctx.controller, source, options.len());
                let Some(&pick) = pool.first() else {
                    return Ok(());
                };
                self.mark_option_used(ctx.controller, source, pick);
                self.exec(db, &options[pick], ctx)?;
            }
            Effect::Remember(t) => {
                ctx.remembered = self.target_units(db, t, ctx)?;
                // 覚えたカードが手札・デッキにあれば、後の段の当て先も引き継ぐ。
                ctx.remembered_at = ctx.reserve_at.clone();
            }
            Effect::RandomOptions(reveal, n, options) => {
                // 重複のないn個を選び、文面の順に働かせる [rule:random.two-options]。
                // 結果を誰が知るかはカードで決まる [rule:visible.random-option] [rule:visible.random-option-hidden]。
                if matches!(reveal, OptionReveal::Owner) {
                    // 当て先（手札に加えた・引いたカード）のまとまりを、選ぶ前に積む。
                    // どの選択肢を選んでも同じまとまりになるので、まとまりの存在から選んだ結果は読めない [rule:visible.random-option-hidden]。
                    if ctx.added_group.is_none() {
                        let group = self.trace_option_added(
                            ctx.referents.added(),
                            ctx.referents.added_known_to(),
                        );
                        ctx.added_group = group;
                    }
                    // 選んだ結果は隠すが、文面の選択肢は公開。候補を作る側が選び直せるように、記録点を通して積む。
                    // 当て先のまとまりの番号も一緒に積み、候補が変化を当てるまとまりを名指せるようにする。
                    self.trace_hidden_options(ctx.controller, ctx.added_group, *n, options);
                }
                let mut pool: Vec<usize> = (0..options.len()).collect();
                let mut picked: Vec<usize> = Vec::new();
                while picked.len() < usize::from(*n) && !pool.is_empty() {
                    let candidates: Vec<RandomValue> =
                        pool.iter().map(|&i| RandomValue::Choice(i as u8)).collect();
                    let position = match reveal {
                        OptionReveal::Both => self.pick_public(&candidates),
                        OptionReveal::Owner => self.pick_private(ctx.controller, &candidates),
                    };
                    picked.push(pool.remove(position));
                }
                picked.sort_unstable();
                for i in picked {
                    self.exec_option(db, &options[i], *reveal, ctx)?;
                }
            }
            Effect::RandomUnusedOption(options) => {
                // まだ働いていない能力を1つランダムに働かせる（(card:10574110)）。
                // クレストも働いた選択肢を覚えて次へ進む [rule:crest.sequential]。
                // すべて働いた後は何も働かない [rule:random.unused-option]。
                // 働いた選択肢は詳細のグレーアウトで両者に見える [rule:visible.random-option] ので、いつも公開で引く。
                let Some(source) = ctx.source else {
                    return Ok(());
                };
                let pool = self.unused_options(ctx.controller, source, options.len());
                if pool.is_empty() {
                    return Ok(());
                }
                let candidates: Vec<RandomValue> =
                    pool.iter().map(|&i| RandomValue::Choice(i as u8)).collect();
                let pick = pool[self.pick_public(&candidates)];
                // 働いた選択肢を覚える（次回以降は選ばれない）。
                self.mark_option_used(ctx.controller, source, pick);
                self.exec(db, &options[pick], ctx)?;
            }
            // `exec_step` はこの関数が扱う効果だけを送る（この match にワイルドカードは無い）。
            _ => unreachable!("exec_step routes {effect:?} to another group"),
        }
        Ok(())
    }

    /// ユニット・クレストごとに記録した、働いた選択肢のビット。
    fn option_bits(&self, controller: Seat, source: InstanceId) -> Option<u8> {
        if let Some((s, i)) = self.find_unit(source) {
            Some(self.player(s).board[i].options_used)
        } else {
            self.player(controller)
                .leader_area
                .crests
                .iter()
                .find(|c| c.id == source)
                .map(|c| c.options_used)
        }
    }

    /// 先頭の8件までを対象に、まだ働いていない選択肢のインデックスを返す。
    fn unused_options(&self, controller: Seat, source: InstanceId, len: usize) -> Vec<usize> {
        let used = self.option_bits(controller, source).unwrap_or(0);
        (0..len)
            .filter(|i| *i < 8 && used & (1 << i) == 0)
            .collect()
    }

    /// ユニット・クレストの、働いた選択肢に対応するビットを立てる。
    fn mark_option_used(&mut self, controller: Seat, source: InstanceId, option: usize) {
        if option >= 8 {
            return;
        }
        if let Some(u) = self.unit_mut(source) {
            u.options_used |= 1 << option;
        } else if let Some(c) = self
            .player_mut(controller)
            .leader_area
            .crests
            .iter_mut()
            .find(|c| c.id == source)
        {
            c.options_used |= 1 << option;
        }
    }

    /// 選んだ選択肢の効果を、見え方に従って解決する。
    /// `Owner` の間は、手札・デッキの出来事（`Mutate`・`Pick`・`Transform`・`Gathered`）を、効果の持ち主だけが知る `Event::Private` に包む [rule:visible.random-option-hidden]。
    /// 場・リーダー・PPの変化は盤面に見えるので包まない。
    fn exec_option(
        &mut self,
        db: &CardDb,
        effect: &Effect,
        reveal: OptionReveal,
        ctx: &mut Ctx,
    ) -> Result<(), Unseen> {
        if matches!(reveal, OptionReveal::Owner) {
            self.with_private_options(ctx.controller, |game| game.exec(db, effect, ctx))
        } else {
            self.exec(db, effect, ctx)
        }
    }
}

/// `Effect::ActivateOwnFanfare` が能力の解決の中で働く回数の上限 [rule:enter.activate-again]。
const MAX_FANFARE_ACTIVATIONS: u8 = 20;
