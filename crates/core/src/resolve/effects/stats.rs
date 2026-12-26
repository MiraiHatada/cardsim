//! ステータス・キーワード・進化・リーダーを変える効果。

use super::super::{CardDb, Ctx, Effect, Game, ReserveMutation};
use crate::card::{CardKind, Keywords};
use crate::effect::{Gift, GrantReceiver, GrantShape, Until};
use crate::moments::{KeywordChange, LeaderMarkChange, StatsChange, ViewEvent};
use crate::occurrence::Occurrence;
use crate::state::Gained;
use crate::state::LeaderMarks;
use crate::state::Unseen;

impl Game {
    /// `Game::exec_step` がこの関数へ送る `Effect` のケース。
    pub(in crate::resolve) fn effect_stats(
        &mut self,
        db: &CardDb,
        effect: &Effect,
        ctx: &mut Ctx,
    ) -> Result<(), Unseen> {
        match effect {
            Effect::Buff(t, atk, life) => {
                let ids = self.change_targets(db, t, ctx)?;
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
                    self.eval_value(db, atk, ctx)?,
                    self.eval_value(db, life, ctx)?,
                );
                let ids = self.change_targets(db, t, ctx)?;
                for &id in &ids {
                    self.buff(db, id, atk, life);
                }
                self.buff_reserve(db, ctx, &ids, atk, life);
                if life < 0 {
                    self.collect_deaths(db);
                }
            }
            Effect::SwapStats(t) => {
                // `mutate_targets` で手札・デッキのカードの攻撃力と体力を入れ替える。場のユニットは対象外。
                let ids = self.change_targets(db, t, ctx)?;
                self.mutate_targets(db, ctx, &ids, ReserveMutation::SwapStats);
            }
            Effect::SetStats { target, atk, life } => {
                let (atk, life) = (
                    atk.as_ref()
                        .map(|v| self.eval_value(db, v, ctx))
                        .transpose()?,
                    life.as_ref()
                        .map(|v| self.eval_value(db, v, ctx))
                        .transpose()?,
                );
                for id in self.target_units(db, target, ctx)? {
                    self.set_stats(db, id, atk, life);
                }
                // 体力を0以下にしたら、状態の変化としてその場で死亡させる（体力0の破壊と同じ段階） [rule:resolve.die-at-once]。
                if life.is_some_and(|life| life <= 0) {
                    self.collect_deaths(db);
                }
            }
            Effect::GrantTribes(to, tribes) => {
                // タイプを与えるのは場に出た後なので、出たときの誘発条件には影響しない [rule:grant.tribe]。
                for id in self.target_units(db, to, ctx)? {
                    if let Some(u) = self.unit_mut(id) {
                        u.tribes = u.tribes.union(*tribes);
                    }
                }
            }
            Effect::Grant(
                to,
                Gift {
                    rewrites, until, ..
                },
            ) => {
                let expiry = until.expiry_seat(self.active(), ctx.controller);
                let receiver = to.grant_receiver();
                let shape = effect.grant_shape(receiver);
                debug_assert!(shape.is_some(), "unsupported grant: {effect:?}");
                let Some(shape) = shape else { return Ok(()) };
                match receiver {
                    GrantReceiver::Mixed => {
                        unreachable!("grant_shape(Mixed) is always None: {effect:?}")
                    }
                    GrantReceiver::Faith => {
                        debug_assert_eq!(shape, GrantShape::FaithRewrites);
                        // 元のカードに紐づく信仰だけに付与する [rule:faith.linked]。
                        // 今のカードは信仰値を払った後にだけここへ来るので、信仰は必ずある。無ければ別の信仰を使わない [rule:faith.linked-absent]。
                        let Some(i) = self.faith_of(db, ctx) else {
                            return Ok(());
                        };
                        let faith = &mut self.player_mut(ctx.controller).leader_area.faiths[i];
                        for rewrite in rewrites {
                            faith.granted.push(Gained::Rewrite(*rewrite));
                        }
                    }
                    GrantReceiver::Leader => {
                        let leaders = self.target_leaders(to, ctx);
                        match shape {
                            GrantShape::LeaderBarrier | GrantShape::LeaderShield => {
                                let marks = if shape == GrantShape::LeaderBarrier {
                                    LeaderMarks::BARRIER
                                } else {
                                    LeaderMarks::DAMAGE_CAP_0
                                };
                                for seat in leaders {
                                    let p = self.player_mut(seat);
                                    let mut gained = marks;
                                    match expiry {
                                        Some(expiry_seat) => {
                                            // すでに持っている印は期限つきで重ねて付与しないので、獲得も記録しない [rule:grant.until-opponent-turn-end-own]。
                                            let held = p.leader_marks.current(LeaderMarks::NONE);
                                            gained = marks.without(held);
                                            if gained == LeaderMarks::NONE {
                                                continue;
                                            }
                                            p.leader_marks.grant(
                                                expiry_seat,
                                                marks,
                                                LeaderMarks::NONE,
                                            );
                                        }
                                        None => p.leader_marks.add(marks),
                                    }
                                    let change = LeaderMarkChange::Gained {
                                        marks: gained,
                                        until: expiry,
                                    };
                                    self.record(|| ViewEvent::LeaderMarksChanged { seat, change });
                                }
                            }
                            GrantShape::LeaderDamageTakenPlus(n) => {
                                for seat in leaders {
                                    let p = self.player_mut(seat);
                                    let before = p.leader_damage_taken_bonus;
                                    p.leader_damage_taken_bonus = before.saturating_add(n);
                                    // 上限に達したら実際に増えた分だけを記録する。
                                    let amount = p.leader_damage_taken_bonus - before;
                                    if amount > 0 {
                                        let change = LeaderMarkChange::DamageTakenPlus { amount };
                                        self.record(|| ViewEvent::LeaderMarksChanged {
                                            seat,
                                            change,
                                        });
                                    }
                                }
                            }
                            GrantShape::FieldKeywords(_)
                            | GrantShape::ReserveKeywords(_)
                            | GrantShape::FaithRewrites => {
                                unreachable!(
                                    "grant_shape(Leader) returned a unit shape: {effect:?}"
                                )
                            }
                        }
                    }
                    GrantReceiver::Field | GrantReceiver::FieldAmulets | GrantReceiver::Reserve => {
                        let ids = self.change_targets(db, to, ctx)?;
                        let field_marks = match shape {
                            GrantShape::FieldKeywords(marks) => Some(marks),
                            GrantShape::ReserveKeywords(_) => None,
                            _ => unreachable!("grant_shape returned a leader shape: {effect:?}"),
                        };
                        if let Some(marks) = field_marks {
                            for &id in &ids {
                                // 対象には手札のカードや選択後に場を離れたユニットも含まれうる。
                                let Some((seat, i)) = self.find_unit(id) else {
                                    continue;
                                };
                                let follower_rewrites_ok = rewrites.is_empty()
                                    || self.player(seat).board[i].kind == CardKind::Follower;
                                debug_assert!(
                                    follower_rewrites_ok,
                                    "rewrites apply only to followers: {effect:?}"
                                );
                                if !follower_rewrites_ok {
                                    continue;
                                }
                                let gained;
                                {
                                    let Some(u) = self.unit_mut(id) else { continue };
                                    match (*until, expiry) {
                                        (Until::Permanent, _) => {
                                            gained = marks;
                                            u.add_keywords(marks);
                                        }
                                        (_, Some(seat)) => {
                                            // 期限つきでは、持っている印は付与されず、記録にも出ない [rule:grant.until-opponent-turn-end-own]。
                                            gained = marks.without(u.keywords);
                                            if gained == Keywords::NONE {
                                                continue;
                                            }
                                            u.grant_keywords_until(seat, marks);
                                        }
                                        (_, None) => {
                                            debug_assert!(
                                                false,
                                                "a timed keyword grant has no expiry seat"
                                            );
                                            continue;
                                        }
                                    }
                                }
                                // 期限の席が決まらない一時付与は記録しない。ここで `expiry` が `None` なのは永続付与だけ。
                                let change = KeywordChange::Gained {
                                    keywords: gained,
                                    until: expiry,
                                };
                                self.commit(Occurrence::KeywordsChanged { unit: id, change });
                            }
                        }
                        // 手札・デッキのカードはプレイされるまでキーワードを保つ [rule:grant.hand-keyword]。
                        // `Chosen` などは場の区分でも手札・デッキのカードを指しうる。永続ならそちらにも付与して記録する。
                        if let Some(GrantShape::ReserveKeywords(marks)) =
                            effect.grant_shape(GrantReceiver::Reserve)
                        {
                            self.mutate_targets(
                                db,
                                ctx,
                                &ids,
                                ReserveMutation::GrantKeywords(marks),
                            );
                        }
                    }
                }
            }
            Effect::SetOwnLeaderMaxLife(n) => {
                // 体力が新しい最大値より上なら最大値まで下がる [rule:stats.leader-max-life]。
                let p = self.player_mut(ctx.controller);
                p.max_life = *n;
                p.life = p.life.min(*n);
                let life = p.life;
                self.commit(Occurrence::LeaderLifeSet {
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
                self.commit(Occurrence::LeaderLifeSet {
                    seat: ctx.controller.other(),
                    life,
                });
            }
            Effect::GrantText(t, ability) => {
                let Some(card) = ctx.source_card else {
                    return Ok(());
                };
                let ids = self.change_targets(db, t, ctx)?;
                for &id in &ids {
                    if let Some(u) = self.unit_mut(id) {
                        // 与えた順に積み、この順に働く [rule:text.granted-after-printed]。
                        u.granted.push((card, *ability));
                        self.commit(Occurrence::TextGranted {
                            unit: id,
                            card,
                            ability: *ability,
                        });
                    }
                }
                // 「自分の手札の…1枚を選ぶ。それは…「【ラストワード】…」を持つ」（(card:10272310)）。
                // 手札・デッキのカードは与えられた【ラストワード】を持ったまま場に出る [rule:grant.hand-lastword]。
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
                let ids = self.change_targets(db, t, ctx)?;
                for &id in &ids {
                    if let Some(u) = self.unit_mut(id) {
                        u.lose_last_words(db);
                        self.commit(Occurrence::LastWordsLost { unit: id });
                    }
                }
                // 「【ラストワード】を失う」は与えられたものも外す [rule:grant.lose-lastword]。
                // 場に出たときにそのビットが0のまま出る。
                self.mutate_targets(db, ctx, &ids, ReserveMutation::LoseLastWords);
            }
            Effect::LoseAbilities(t) => {
                for id in self.target_units(db, t, ctx)? {
                    if let Some(u) = self.unit_mut(id) {
                        // ステータスの変化は残る [rule:silence.keeps-buffs]。
                        let held = u.keywords;
                        u.strip_keywords(held);
                        u.lose_all_abilities();
                        self.commit(Occurrence::KeywordsChanged {
                            unit: id,
                            change: KeywordChange::AllAbilitiesLost,
                        });
                    }
                }
            }
            Effect::Lose(t, kw) => {
                for id in self.target_units(db, t, ctx)? {
                    if let Some(u) = self.unit_mut(id) {
                        let held = u.keywords;
                        u.strip_keywords(*kw);
                        let change = KeywordChange::Lost {
                            keywords: held.without(u.keywords),
                        };
                        self.commit(Occurrence::KeywordsChanged { unit: id, change });
                    }
                }
            }
            Effect::BuffUntilEndOfTurn(t, atk) => {
                let Some(seat) = Until::EndOfTurn.expiry_seat(self.active(), ctx.controller) else {
                    debug_assert!(false, "an until-turn-end buff has no expiry seat");
                    return Ok(());
                };
                for id in self.target_units(db, t, ctx)? {
                    let on_board = if let Some(u) = self.unit_mut(id) {
                        u.grant_atk_until(seat, *atk);
                        true
                    } else {
                        false
                    };
                    let common = if on_board {
                        let change = StatsChange::Added {
                            atk: *atk,
                            life: 0,
                            until: Some(seat),
                        };
                        self.commit_stats_changed(db, id, change)
                    } else {
                        None
                    };
                    if *atk > 0
                        && let Some(common) = common
                    {
                        self.queue_stat_raised(db, common);
                    }
                    // 攻撃力だけの-Xなので「体力が場で-されたとき」（(card:10314110)）は働かない。
                }
            }
            Effect::EvolveTargets(t, kind) => {
                for id in self.target_units(db, t, ctx)? {
                    self.evolve_by_effect(db, id, *kind)?;
                }
            }
            Effect::LowerEnemyLeaderMaxLife(n) => {
                // 最大値は0で止まり、現在体力が上なら最大値まで下がる [rule:stats.leader-max-life-zero]。
                // 0になったら `check_leaders` が決着させる（`exec` の後）。
                let p = self.player_mut(ctx.controller.other());
                p.max_life = (p.max_life - i32::from(*n)).max(0);
                p.life = p.life.min(p.max_life);
                let life = p.life;
                self.commit(Occurrence::LeaderLifeSet {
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
                self.commit(Occurrence::LeaderLifeSet {
                    seat: ctx.controller.other(),
                    life,
                });
            }
            Effect::DoubleStats(t) => {
                // その時点の攻撃力・体力と同じだけ+する（体力の分は最大値も上がる） [rule:stats.double]。
                for id in self.target_units(db, t, ctx)? {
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
        Ok(())
    }
}
