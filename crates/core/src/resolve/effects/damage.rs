//! ダメージを与える・回復する・破壊する・消滅させる効果。

use crate::random::Halt;
use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use super::super::{
    CardDb, CardFilter, CardId, Ctx, Effect, Game, InstanceId, RandomValue, ReserveZone, Seat,
    Target,
};
use crate::effect::{Event, RandomDamagePool, WatchEvent};
use crate::moments::{StageKind, StatsChange};
use crate::occurrence::Occurrence;
use crate::trace::{Decided, LeaveTo, Narrow, Picker, SeatSet, Selector};

impl Game {
    /// `Game::exec_step` がこの関数へ送る `Effect` のケース。
    pub(in crate::resolve) fn effect_damage(
        &mut self,
        db: &CardDb,
        effect: &Effect,
        ctx: &mut Ctx,
    ) -> Result<(), Halt> {
        match effect {
            Effect::Damage(t, v) => {
                let amount = self.eval_value(db, v, ctx)?;
                // リーダーへのダメージを先に与え、フォロワーの破壊はその後に集める。
                // リーダーとフォロワーを別の段に分けた形では逆になる [rule:damage.simultaneous-trigger-order]。
                // 選択の枠はリーダーとフォロワーの両方を持てる。
                let leaders = self.target_leaders(t, ctx);
                let units = self.target_units(db, t, ctx)?;
                if !leaders.is_empty() || !units.is_empty() {
                    self.reveal_stealth(ctx);
                }
                // ダメージを受けたうえで破壊されなかったときの判定。
                // 持ち主のターンに超進化していてダメージを受けないフォロワーも、0ダメージを受けたものとして扱う [rule:damage.survived]。
                // ダメージ自体はすべての対象に与える（【バリア】は0にして失う）。
                self.in_stage(StageKind::Damage, |game| {
                    for seat in leaders {
                        game.damage_leader(db, seat, amount);
                    }
                    for &id in &units {
                        game.damage_unit(id, amount);
                    }
                });
                // ダメージの段のすぐ後に破壊する [rule:resolve.die-at-once]。
                self.collect_deaths(db);
                self.queue_survived_damage(db, &units);
            }
            Effect::DamageRandom { pool, amount } => {
                let opp = ctx.controller.other();
                // フォロワーとリーダーを同じ確率で選ぶ（《カードQ&A:10404110》《カードQ&A:10524110》）。
                let (units, leaders): (Vec<InstanceId>, Vec<Seat>) = match pool {
                    RandomDamagePool::EnemyFollowersAndLeader => (
                        self.living_followers(opp).map(|u| u.id).collect(),
                        vec![opp],
                    ),
                    RandomDamagePool::OtherFollowersAndLeaders => {
                        let first = self.active().unwrap_or(ctx.controller);
                        (
                            [first, first.other()]
                                .into_iter()
                                .flat_map(|s| self.living_followers(s).map(|u| u.id))
                                .filter(|&id| Some(id) != ctx.source)
                                .collect(),
                            vec![first, first.other()],
                        )
                    }
                };
                let mut candidates = self.unit_values(&units);
                candidates.extend(leaders.iter().map(|&seat| RandomValue::Leader(seat)));
                let position = self.pick_public(&candidates)?;
                self.reveal_stealth(ctx);
                if position < units.len() {
                    let id = units[position];
                    self.in_stage(StageKind::Damage, |game| game.damage_unit(id, *amount));
                    self.collect_deaths(db);
                    self.queue_survived_damage(db, &[id]);
                } else {
                    let seat = leaders[position - units.len()];
                    self.in_stage(StageKind::Damage, |game| {
                        game.damage_leader(db, seat, *amount)
                    });
                    self.collect_deaths(db);
                }
            }
            Effect::SplitDamage(t, v) => {
                let mut left = self.eval_value(db, v, ctx)?.max(0);
                let leaders = self.target_leaders(t, ctx);
                let targets = self.target_units(db, t, ctx)?;
                // リーダーを含む形（(card:10363210)・(card:90024310) ほか）がある。
                // この形では、最も新しいフォロワーまで割りふった後の余りをリーダーに与える [rule:damage.distribute-with-leader]。
                // 含まない形は最後のフォロワーが余りを受ける [rule:damage.distribute]。
                let last_takes_rest = leaders.is_empty();
                // 取り分はどのダメージを与えるより前に決める（バリアと免疫も取り分は取る [rule:damage.distribute-snapshot] [rule:damage.distribute-barrier]）。
                let shares: Vec<(InstanceId, i32)> = targets
                    .iter()
                    .enumerate()
                    .map(|(k, &id)| {
                        let share = if last_takes_rest && k + 1 == targets.len() {
                            left
                        } else {
                            let life = self
                                .find_unit(id)
                                .map_or(0, |(s, i)| self.player(s).board[i].life);
                            left.min(life.max(0))
                        };
                        left -= share;
                        (id, share)
                    })
                    .collect();
                // リーダーへ回る余り（0ならダメージではないので与えない） [rule:damage.distribute-zero]。
                let to_leader = if last_takes_rest { 0 } else { left.max(0) };
                if shares.iter().any(|&(_, share)| share > 0) || to_leader > 0 {
                    self.reveal_stealth(ctx);
                }
                // 同じ段のダメージはリーダーから与え、フォロワーの破壊はすべてのダメージを与えた後に処理する [rule:resolve.step-check] [rule:damage.simultaneous-trigger-order]。
                let mut damaged = Vec::new();
                self.in_stage(StageKind::SplitDamage, |game| {
                    if to_leader > 0 {
                        for seat in leaders {
                            game.damage_leader(db, seat, to_leader);
                        }
                    }
                    for (id, share) in shares {
                        if share > 0 {
                            game.damage_unit(id, share);
                            damaged.push(id);
                        }
                    }
                });
                self.collect_deaths(db);
                // ダメージを受けたうえで破壊されなかったときの判定。0ダメージも数える [rule:damage.survived]。
                self.queue_survived_damage(db, &damaged);
            }
            Effect::Heal(t, v) => {
                let amount = self.eval_value(db, v, ctx)?;
                ctx.last_healed = self.in_stage(StageKind::Heal, |game| {
                    let mut healed = 0;
                    for seat in game.target_leaders(t, ctx) {
                        healed += game.heal_leader(db, seat, amount);
                    }
                    for id in game.target_units(db, t, ctx)? {
                        if let Some(u) = game.unit_mut(id) {
                            let before = u.life;
                            u.life = (u.life + amount.max(0)).min(u.max_life);
                            let restored = u.life - before;
                            healed += restored;
                            if restored != 0 {
                                let change = StatsChange::Healed { amount: restored };
                                game.commit_stats_changed(db, id, change);
                            }
                        }
                    }
                    Ok::<_, Halt>(healed)
                })?;
            }
            Effect::HealToFull(t) => {
                ctx.last_healed = self.in_stage(StageKind::Heal, |game| {
                    let mut healed = 0;
                    for seat in game.target_leaders(t, ctx) {
                        let need = game.player(seat).max_life - game.player(seat).life;
                        healed += game.heal_leader(db, seat, need);
                    }
                    for id in game.target_units(db, t, ctx)? {
                        if let Some(u) = game.unit_mut(id) {
                            let before = u.life;
                            u.life = u.max_life.max(u.life);
                            let restored = u.life - before;
                            healed += restored;
                            if restored != 0 {
                                let change = StatsChange::Healed { amount: restored };
                                game.commit_stats_changed(db, id, change);
                            }
                        }
                    }
                    Ok::<_, Halt>(healed)
                })?;
            }
            Effect::Destroy(t) => {
                // クレスト自身の「これを破壊」は、場ではなくリーダーエリアから取り除く [rule:crest.destroyed-no-graveyard]。
                // 墓場は増えず、ラストワードは積む [rule:crest.destroy-by-effect]。
                if matches!(t, Target::This)
                    && let Some(source) = ctx.source
                    && let Some(i) = self
                        .player(ctx.controller)
                        .leader_area
                        .crests
                        .iter()
                        .position(|c| c.id == source)
                {
                    let crest = self.player_mut(ctx.controller).leader_area.crests.remove(i);
                    let def = db.get(crest.card);
                    let occurrence = Occurrence::CrestLost {
                        seat: ctx.controller,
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
                    return Ok(());
                }
                // この効果で破壊した枚数（(card:10163110)）は、この段で場から取り除かれた枚数。
                // 能力による破壊を防ぐなどで残ったものは数えない [rule:count.destroyed-by-ability]。
                let alive: Vec<InstanceId> = self
                    .target_units(db, t, ctx)?
                    .into_iter()
                    .filter(|&id| {
                        self.find_unit(id)
                            .is_some_and(|(s, i)| !self.player(s).board[i].is_dead())
                    })
                    .collect();
                for &id in &alive {
                    self.destroy_unit(db, id);
                }
                self.collect_deaths(db);
                ctx.destroyed += alive
                    .iter()
                    .filter(|&&id| self.find_unit(id).is_none())
                    .count();
            }
            Effect::BanishAllCrests => {
                // クレストは1つずつ消え、その1枚の分だけリーダーエリアが変わった直後に写す。
                for seat in [Seat::First, Seat::Second] {
                    while !self.player(seat).leader_area.crests.is_empty() {
                        let crest = self.player_mut(seat).leader_area.crests.remove(0);
                        let def = db.get(crest.card);
                        self.commit(Occurrence::CrestLost {
                            seat,
                            id: crest.id,
                            card: crest.card,
                            kind: def.kind,
                            class: def.class,
                            tribes: def.tribes,
                            keywords: def.marks(),
                        });
                    }
                }
            }
            Effect::Banish(t) => {
                let targets = self.target_units(db, t, ctx)?;
                self.in_stage(StageKind::Leave, |game| {
                    for id in targets {
                        if let Some((seat, i)) = game.find_unit(id) {
                            // 消滅も場を離れること [rule:leave.scope]。
                            // 場で消滅したときの能力はこの時点で処理待ちに積む [rule:leave.banished-trigger]。
                            game.banish_unit(db, seat, i);
                        }
                    }
                });
            }
            Effect::BanishCheapestHandCard => {
                // 手札のコストが最小のカードから1枚を乱数で消滅させる（(card:90061140)）。
                // 候補は今のコストが最小の手札のカードだけ（コストの変更も反映する） [rule:leave.banish-hand]。
                // 候補も結果も持ち主だけが知るので `random_private`。
                let seat = ctx.controller;
                let mut costs: Vec<(CardId, u8)> = Vec::new();
                for h in &self.player(seat).hand {
                    let (card, state) = h.seen()?;
                    costs.push((card, state.cost(db.get(card))));
                }
                let min = costs.iter().map(|&(_, cost)| cost).min();
                let matching: Vec<(usize, InstanceId)> = self
                    .player(seat)
                    .hand
                    .iter()
                    .enumerate()
                    .filter(|&(i, _)| Some(costs[i].1) == min)
                    .map(|(i, h)| (i, h.id))
                    .collect();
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
                let picked = self.trace_pick(
                    Selector::Zone {
                        seat,
                        zone: ReserveZone::Hand,
                        filter: Box::new(CardFilter::ANY),
                        narrow: Narrow::LowestCost,
                    },
                    Picker::Random(seat),
                    chosen.as_slice(),
                    SeatSet::of(seat),
                    SeatSet::ALL,
                    true,
                    None,
                    &ids,
                    false,
                );
                let Some(i) =
                    chosen.and_then(|id| self.player(seat).hand.iter().position(|h| h.id == id))
                else {
                    return Ok(());
                };
                let gone = self.player_mut(seat).hand.remove(i);
                let (card, _) = gone.seen()?;
                self.player_mut(seat).banished.push(card);
                // 消えたカードは持ち主だけが知る。相手には消滅したことだけが見える [rule:leave.banish-hand-hidden]。
                self.commit(Occurrence::LeaveReserve {
                    seat,
                    to: LeaveTo::Banished,
                    from: ReserveZone::Hand,
                    cards: &[(gone.id, card)],
                    known_to: SeatSet::of(seat),
                    kinds_known_to: SeatSet::of(seat),
                    how: Decided::Picked(picked),
                });
            }
            Effect::DestroyRandomEnemyFollowers(v) => {
                // 相手の場からフォロワーをランダムにX枚選んで破壊する（(card:10811110)）。
                // Xは解決時の場で数え、0以下なら何もしない [rule:cond.board-difference-at-resolve]。
                let n = self.eval_value(db, v, ctx)?.clamp(0, i32::from(u8::MAX)) as u8;
                if n == 0 {
                    return Ok(());
                }
                let opp = ctx.controller.other();
                let pool: Vec<InstanceId> = self.living_followers(opp).map(|u| u.id).collect();
                let picked = self.pick_random(pool, n)?;
                for &id in &picked {
                    self.destroy_unit(db, id);
                }
                self.collect_deaths(db);
                // この効果で破壊した枚数（(card:10163110) と同じく、場から取り除かれた枚数を数える）。
                ctx.destroyed += picked
                    .iter()
                    .filter(|&&id| self.find_unit(id).is_none())
                    .count();
            }
            // `exec_step` はこの関数が扱う効果だけを送る（この match にワイルドカードは無い）。
            _ => unreachable!("exec_step routes {effect:?} to another group"),
        }
        Ok(())
    }
}
