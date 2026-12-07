//! ステータス・キーワード・進化・リーダーを変える効果。

use super::super::{CardDb, Ctx, Effect, Game, Keywords, ReserveMutation, ViewEvent};

impl Game {
    /// `Game::exec_step` がこの関数へ送る `Effect` のケース。
    pub(in crate::resolve) fn effect_stats(&mut self, db: &CardDb, effect: &Effect, ctx: &mut Ctx) {
        match effect {
            Effect::Buff(t, atk, life) => {
                let ids = self.target_units(db, t, ctx);
                for &id in &ids {
                    self.buff(db, id, *atk, *life);
                }
                self.buff_reserve(db, ctx, &ids, *atk, *life);
                if *life < 0 {
                    // ダメージと同じく、-x/-yはすぐ殺す [rule:resolve.die-at-once-debuff]。
                    self.collect_deaths(db);
                }
            }
            Effect::BuffX(t, atk, life) => {
                let (atk, life) = (
                    self.eval_value(db, atk, ctx),
                    self.eval_value(db, life, ctx),
                );
                let ids = self.target_units(db, t, ctx);
                for &id in &ids {
                    self.buff(db, id, atk, life);
                }
                self.buff_reserve(db, ctx, &ids, atk, life);
                if life < 0 {
                    self.collect_deaths(db);
                }
            }
            Effect::SwapStats(t) => {
                // 手札のカードの攻撃力と体力を交換する。場のユニットには働かない。`mutate_targets` が当てるのは手札・デッキの個体だけ。
                let ids = self.target_units(db, t, ctx);
                self.mutate_targets(db, ctx, &ids, ReserveMutation::SwapStats);
            }
            Effect::SetStats { target, atk, life } => {
                let (atk, life) = (
                    atk.as_ref().map(|v| self.eval_value(db, v, ctx)),
                    life.as_ref().map(|v| self.eval_value(db, v, ctx)),
                );
                for id in self.target_units(db, target, ctx) {
                    self.set_stats(id, atk, life);
                }
                // 体力を0以下にしたら、状態の変化としてその場で死亡させる（体力0の破壊と同じ段階） [rule:resolve.die-at-once]。
                if life.is_some_and(|life| life <= 0) {
                    self.collect_deaths(db);
                }
            }
            Effect::Grant(t, kw) => {
                let ids = self.target_units(db, t, ctx);
                for &id in &ids {
                    if let Some(u) = self.unit_mut(id) {
                        u.keywords = u.keywords | *kw;
                        // 期限の無い付与は、前の「ターン終了まで」「相手のターン終了まで」のものより長く残る [rule:grant.until-end-keeps-own]。
                        u.temp_keywords = u.temp_keywords.without(*kw);
                        u.opp_turn_keywords = u.opp_turn_keywords.without(*kw);
                        self.record(|| ViewEvent::KeywordsChanged { unit: id });
                    }
                }
                // 手札のカードはプレイされるまでキーワードを保つ [rule:grant.hand-keyword]。
                self.mutate_targets(db, ctx, &ids, ReserveMutation::GrantKeywords(*kw));
            }
            Effect::SetOwnLeaderMaxLife(n) => {
                // 体力が新しい最大値より上なら最大値まで下がる [rule:stats.leader-max-life]。
                let p = self.player_mut(ctx.controller);
                p.max_life = *n;
                p.life = p.life.min(*n);
                let life = p.life;
                self.record(|| ViewEvent::LeaderLifeSet {
                    seat: ctx.controller,
                    life,
                });
            }
            Effect::SetEnemyLeaderMaxLife(n) => {
                // 相手のリーダーの最大体力をnにする（(card:90004310)）。`SetOwnLeaderMaxLife` の相手版。
                // 最大値がnになり、その時点の体力がnより上なら最大値まで下がる。
                let p = self.player_mut(ctx.controller.other());
                p.max_life = *n;
                p.life = p.life.min(*n);
                let life = p.life;
                self.record(|| ViewEvent::LeaderLifeSet {
                    seat: ctx.controller.other(),
                    life,
                });
            }
            Effect::GrantLeaderBarrier => {
                // 自分のリーダーが【バリア】を持つ（(card:10362210)）。1回のダメージで消える [rule:damage.leader-barrier]。
                // `damage_leader` が消費する。
                self.player_mut(ctx.controller).leader_barrier = true;
            }
            Effect::ShieldOwnLeaderUntilOpponentTurnEnd => {
                let until = if self.active() == Some(ctx.controller) {
                    self.turn + 1
                } else {
                    self.turn
                };
                let p = self.player_mut(ctx.controller);
                p.leader_shielded_until = p.leader_shielded_until.max(until);
            }
            Effect::GrantText(t, ability) => {
                let Some(card) = ctx.source_card else { return };
                let ids = self.target_units(db, t, ctx);
                for &id in &ids {
                    if let Some(u) = self.unit_mut(id) {
                        // 与えた順に積み、この順に働く [rule:text.granted-after-printed]。
                        u.granted.push((card, *ability));
                    }
                }
                // 「自分の手札の…1枚を選ぶ。それは…「【ラストワード】…」を持つ」（(card:10272310)）。
                // 手札のカードは与えられた【ラストワード】を持ったまま場に出る [rule:grant.hand-lastword]。
                self.mutate_targets(
                    db,
                    ctx,
                    &ids,
                    ReserveMutation::GrantText {
                        card,
                        ability: *ability,
                    },
                );
            }
            Effect::LoseLastWords(t) => {
                let ids = self.target_units(db, t, ctx);
                for &id in &ids {
                    if let Some(u) = self.unit_mut(id) {
                        u.lose_last_words(db);
                    }
                }
                // 「【ラストワード】を失う」は与えられたものも外す [rule:grant.lose-lastword]。
                // 場に出たときにそのビットが0のまま出る。
                self.mutate_targets(db, ctx, &ids, ReserveMutation::LoseLastWords);
            }
            Effect::LoseAbilities(t) => {
                for id in self.target_units(db, t, ctx) {
                    if let Some(u) = self.unit_mut(id) {
                        // ステータスの変化は残る [rule:silence.keeps-buffs]。
                        u.keywords = Keywords::NONE;
                        u.temp_keywords = Keywords::NONE;
                        u.opp_turn_keywords = Keywords::NONE;
                        u.lose_all_abilities();
                        self.record(|| ViewEvent::KeywordsChanged { unit: id });
                    }
                }
            }
            Effect::RaiseEnemyLeaderDamageTaken(n) => {
                let p = self.player_mut(ctx.controller.other());
                p.leader_damage_taken_bonus = p.leader_damage_taken_bonus.saturating_add(*n);
            }
            Effect::Lose(t, kw) => {
                for id in self.target_units(db, t, ctx) {
                    if let Some(u) = self.unit_mut(id) {
                        u.keywords = u.keywords.without(*kw);
                        self.record(|| ViewEvent::KeywordsChanged { unit: id });
                    }
                }
            }
            Effect::BuffUntilEndOfTurn(t, atk) => {
                for id in self.target_units(db, t, ctx) {
                    let on_board = if let Some(u) = self.unit_mut(id) {
                        u.atk += atk;
                        u.temp_atk += atk;
                        self.record(|| ViewEvent::StatsChanged { unit: id });
                        true
                    } else {
                        false
                    };
                    if on_board && *atk > 0 {
                        self.queue_stat_raised(db, id);
                    }
                    // 攻撃力だけの-Xなので「体力が場で-されたとき」（(card:10314110)）は働かない。
                }
            }
            Effect::GrantUntilEndOfTurn(t, kw) => {
                for id in self.target_units(db, t, ctx) {
                    if let Some(u) = self.unit_mut(id) {
                        // ユニットがその時点で持っていなかったキーワードだけが期限の終わりに切れる。
                        let added = kw.without(u.keywords);
                        u.keywords = u.keywords | added;
                        u.temp_keywords = u.temp_keywords | added;
                        self.record(|| ViewEvent::KeywordsChanged { unit: id });
                    }
                }
            }
            Effect::GrantUntilOpponentTurnEnd(t, kw) => {
                let until = if self.active() == Some(ctx.controller) {
                    self.turn + 1
                } else {
                    self.turn
                };
                for id in self.target_units(db, t, ctx) {
                    if let Some(u) = self.unit_mut(id) {
                        // ユニットがその時点で持っていなかったキーワードだけが期限の終わりに切れる。
                        let added = kw.without(u.keywords);
                        u.keywords = u.keywords | added;
                        u.opp_turn_keywords = u.opp_turn_keywords | added;
                        u.opp_turn_until = u.opp_turn_until.max(until);
                        self.record(|| ViewEvent::KeywordsChanged { unit: id });
                    }
                }
            }
            Effect::EvolveTargets(t, kind) => {
                for id in self.target_units(db, t, ctx) {
                    self.evolve_by_effect(db, id, *kind);
                }
            }
            Effect::LowerEnemyLeaderMaxLife(n) => {
                // 最大値は0で止まり、現在体力が上なら最大値まで下がる [rule:stats.leader-max-life-zero]。
                // 0になったら `check_leaders` が決着させる（`exec` の後）。
                let p = self.player_mut(ctx.controller.other());
                p.max_life = (p.max_life - i32::from(*n)).max(0);
                p.life = p.life.min(p.max_life);
                let life = p.life;
                self.record(|| ViewEvent::LeaderLifeSet {
                    seat: ctx.controller.other(),
                    life,
                });
            }
            Effect::HalveEnemyLeaderMaxLife => {
                // 最大値を切り上げで半分にし、現在体力が上なら最大値まで下がる [rule:stats.leader-max-life] [rule:stats.halve-leader-max-life]。
                let p = self.player_mut(ctx.controller.other());
                p.max_life = (p.max_life + 1) / 2;
                p.life = p.life.min(p.max_life);
                let life = p.life;
                self.record(|| ViewEvent::LeaderLifeSet {
                    seat: ctx.controller.other(),
                    life,
                });
            }
            Effect::DoubleStats(t) => {
                // その時点の攻撃力・体力と同じだけ+する（体力の分は最大値も上がる） [rule:stats.double]。
                for id in self.target_units(db, t, ctx) {
                    let Some((s, i)) = self.find_unit(id) else {
                        continue;
                    };
                    let (atk, life) = {
                        let u = &self.player(s).board[i];
                        (u.atk, u.life)
                    };
                    self.buff(db, id, atk, life);
                }
            }
            Effect::BuffDeckFollowers(atk, life) => {
                // デッキにある自分のフォロワー全体を+1/+1する（(card:10714112)）。
                // デッキのカードは手札と同じく変更を持ち、引いたときに引き継ぐ [rule:deck.buff-followers]。
                // デッキのカードは相手に見えないので、この変更はカードの種類を明かさない（`deck_atk_mod`）。
                self.buff_deck_followers(db, ctx.controller, *atk, *life);
            }
            // `exec_step` はこの関数が扱う効果だけを送る（この match にワイルドカードは無い）。
            _ => unreachable!("exec_step routes {effect:?} to another group"),
        }
    }
}
