//! ダメージ・回復・破壊を処理し、死んだユニットを集める。

use super::{
    CardDb, Ctx, Evolution, Game, InstanceId, Keywords, Queued, Seat, SigilKind, Unit, ViewEvent,
    WatchEvent,
};
use crate::effect::{Actor, Event, Zone};

/// 受け手が持つダメージの書き換え [rule:damage.rewrite-order]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DamageGuards {
    /// ダメージの加算値（リーダーの `leader_damage_taken_bonus`。個体は0）。
    plus: i32,
    /// 【バリア】。ダメージを0にして失う。もとの量が0でも働く [rule:stats.zero-attack]。
    barrier: bool,
    /// ダメージを0にする（超進化した個体の免疫やリーダーの無効化）。
    nullify: bool,
    /// 量が `at_least` 以上なら `to` にする（個体の上限は `(4, 3)`）。
    cap: Option<(i32, i32)>,
}

/// 書き換えを適用したダメージと【バリア】を失うかどうかを返す [rule:damage.rewrite-order]。
/// 負のダメージを0にして `plus` を足す。その後に【バリア】、無効化、上限を順に適用する。
/// 【バリア】は超進化の免疫より先に働く [rule:evolve.super-barrier]。
fn receive_damage(amount: i32, guards: DamageGuards) -> (i32, bool) {
    let mut amount = amount.max(0).saturating_add(guards.plus);
    let lost_barrier = guards.barrier;
    if lost_barrier {
        amount = 0;
    }
    if guards.nullify {
        amount = 0;
    }
    if let Some((at_least, to)) = guards.cap
        && amount >= at_least
    {
        amount = to;
    }
    (amount, lost_barrier)
}

impl Game {
    /// 死んだユニットを取り除き（ターンプレイヤーの側から、古い順） [rule:lastword.destroyed-order]、ラストワードを処理待ちに積む。
    /// この順はこの関数だけが決める。
    pub(crate) fn collect_deaths(&mut self, db: &CardDb) {
        let first = self.active().unwrap_or(Seat::First);
        for seat in [first, first.other()] {
            let mut i = 0;
            while i < self.player(seat).board.len() {
                if !self.player(seat).board[i].is_dead() {
                    i += 1;
                    continue;
                }
                // 場を離れる代わりに消滅する（墓場もラストワードも無く、何も破壊として数えない [rule:leave.ghost]）。
                // 場を離れたことにはなるので「場を離れたとき」は働く [rule:leave.definition]。
                if self.player(seat).board[i]
                    .keywords
                    .contains(Keywords::BANISH_ON_LEAVE)
                {
                    self.banish_unit(db, seat, i);
                    continue;
                }
                let dead = self.player_mut(seat).board.remove(i);
                self.player_mut(seat).send_to_cemetery();
                self.record(|| ViewEvent::Destroyed {
                    seat,
                    unit: dead.id,
                    card: dead.card,
                });
                if dead.is_follower() {
                    self.player_mut(seat).destroyed_followers.push(dead.card);
                    // このターンに破壊された自分の（タイプ）フォロワーの元の攻撃力と体力の合計（(card:90034120)）。
                    // ターンの切り替わりで消える（`start_turn`）。
                    self.player_mut(seat)
                        .destroyed_followers_this_turn
                        .push(dead.card);
                } else {
                    self.player_mut(seat).destroyed_amulets.push(dead.card);
                }
                // 死んだときのユニットの姿。
                // ラストワードのために残す（「これが進化後なら」、与えられたテキストの `Effect::SummonDeadCard` [rule:grant.lastword-evolved-state]）。
                let gone = crate::state::GoneUnit {
                    form: crate::state::GoneForm {
                        card: dead.card,
                        evolution: dead.evolution,
                        seat,
                    },
                    unit: None,
                };
                // 破壊されたカードごとに、そのカードの【ラストワード】→ 破壊で誘発する能力 → 場を離れたことで誘発する能力の順に積む [rule:lastword.destroyed-order]。
                // 印刷されたラストワードが先、次に与えられたテキストを与えた順に [rule:grant.lastword-after-own] [rule:grant.lastword-order]。
                // 「【ラストワード】を失う」の後に与えたテキストは働き、印刷されたものはユニットがまだ持っている間だけ処理待ちに積む（`Unit::last_words`）。
                for (card, ai) in dead.last_words(db) {
                    self.enqueue(
                        db,
                        Queued {
                            controller: seat,
                            source: dead.id,
                            card,
                            ability: usize::from(ai),
                            super_evolving: false,
                            subject: None,
                            cost: None,
                            gone: Some(gone.clone()),
                        },
                    );
                }
                if dead.is_follower() {
                    // 両方の盤面のカードの「カードXが破壊されたとき」。
                    let mut event = WatchEvent::with_actor(Event::Destroyed, seat, dead.id);
                    event.card = Some(dead.card);
                    event.kind = Some(dead.kind);
                    event.tribes = dead.tribes(db);
                    event.keywords = dead.keywords;
                    for s in [seat, seat.other()] {
                        for (source, card) in self.watchers(s) {
                            if !self.player(s).board.iter().any(|u| u.id == source) {
                                continue;
                            }
                            for (given, ai, own) in self.own_abilities(db, source, card) {
                                let Some(watch) = own.watch() else {
                                    continue;
                                };
                                if watch.actor != Actor::Either {
                                    continue;
                                }
                                let ability = &db.get(given).abilities[usize::from(ai)];
                                if own
                                    .fires(db, source, s, ability.home, Zone::FIELD, &event)
                                    .is_none()
                                {
                                    continue;
                                }
                                self.enqueue(
                                    db,
                                    Queued {
                                        controller: s,
                                        source,
                                        card: given,
                                        ability: usize::from(ai),
                                        super_evolving: false,
                                        subject: None,
                                        cost: None,
                                        gone: None,
                                    },
                                );
                            }
                        }
                    }
                    // 自分の【…】持ちのフォロワーが破壊された場合（(card:10162110)）。
                    // 破壊された時点のキーワードで判定する。
                    self.queue_follower_destroyed_with_keyword(db, seat, &dead);
                } else {
                    // 信仰の段は、もう待っている能力の後、破壊を見張るカードの前 [rule:faith.amulet-gain-queued] [rule:faith.amulet-gain-before-watchers]。
                    self.queue_amulet_destroyed(db, seat, dead.id);
                }
                // フォロワーが場を離れた場合（(card:10113130)）。ラストワードの後 [rule:lastword.destroyed-order]。
                if dead.is_follower() {
                    self.queue_follower_left(db, seat);
                }
            }
        }
    }

    // ----- 基本の操作 ------------------------------------------

    /// 場の `i` 番目のユニットを消滅させて取り除く。墓場は増えず、ラストワードも働かない [rule:leave.banish]。
    /// 場で消滅したときの能力を処理待ちに積み [rule:leave.banished-trigger]、離れたフォロワーに反応する能力も積む [rule:leave.ally-left-each]。
    pub(super) fn banish_unit(&mut self, db: &CardDb, seat: Seat, i: usize) -> Unit {
        let gone = self.player_mut(seat).board.remove(i);
        self.player_mut(seat).banished.push(gone.card);
        self.record(|| ViewEvent::Banished {
            seat,
            unit: gone.id,
            card: gone.card,
        });
        self.queue_banished_from_field(db, seat, &gone);
        if gone.is_follower() {
            self.queue_follower_left(db, seat);
        }
        gone
    }

    /// 超進化したユニットは持ち主のターンにはダメージも破壊も受けない [rule:evolve.super-no-damage] [rule:evolve.super-indestructible]。
    pub(super) fn shielded(&self, seat: Seat, unit: &Unit) -> bool {
        unit.evolution == Evolution::SuperEvolved && self.active() == Some(seat)
    }

    /// 破壊以外で場を離れる場のカード。場を離れる代わりに消滅させるキーワードを働かせる。
    /// 場のカードを消滅させて取り除いたなら真を返す。
    pub(super) fn banished_on_leave(&mut self, db: &CardDb, id: InstanceId) -> bool {
        let Some((seat, i)) = self.find_unit(id) else {
            return false;
        };
        if !self.player(seat).board[i]
            .keywords
            .contains(Keywords::BANISH_ON_LEAVE)
        {
            return false;
        }
        self.banish_unit(db, seat, i);
        true
    }

    /// 【潜伏】はそのフォロワーが能力でダメージを与えたときに失う [rule:keyword.ambush]。数えるのはダメージを与える時点で持っている潜伏だけ。
    /// 「…ダメージ。これは【潜伏】を持つ」は保つ [rule:keyword.ambush-at-deal]。
    pub(super) fn reveal_stealth(&mut self, ctx: &Ctx) {
        let Some(id) = ctx.source else {
            return;
        };
        let Some(u) = self.unit_mut(id) else {
            return;
        };
        if !u.keywords.contains(Keywords::AMBUSH) {
            return;
        }
        u.keywords = u.keywords.without(Keywords::AMBUSH);
        self.record(|| ViewEvent::KeywordsChanged { unit: id });
    }

    /// 場のユニットにダメージを与える。実際に与えたダメージを返す。
    /// 対象が場にいなければ0を返し、出来事は記録しない。
    pub(crate) fn damage_unit(&mut self, id: InstanceId, amount: i32) -> i32 {
        let Some((seat, i)) = self.find_unit(id) else {
            return 0;
        };
        let shielded = self.shielded(seat, &self.player(seat).board[i]);
        let u = &self.player(seat).board[i];
        let guards = DamageGuards {
            plus: 0,
            barrier: u.keywords.contains(Keywords::BARRIER),
            nullify: shielded,
            cap: u
                .keywords
                .contains(Keywords::DAMAGE_CAP_3)
                .then_some((4, 3)),
        };
        let (dealt, lost_barrier) = receive_damage(amount, guards);
        let u = &mut self.player_mut(seat).board[i];
        if lost_barrier {
            u.keywords = u.keywords.without(Keywords::BARRIER);
        }
        u.life -= dealt;
        self.record(|| ViewEvent::UnitDamaged {
            unit: id,
            amount: dealt,
        });
        dealt
    }

    /// リーダーにダメージを与える。実際に与えたダメージを返す。
    /// リーダーは【バリア】でダメージを0にすると【バリア】を失う [rule:damage.leader-barrier]。
    /// 【バリア】は1以上のダメージを無効にする能力より先に働く [rule:damage.leader-barrier-and-shield]。
    /// ダメージの加算は0ダメージにも適用する [rule:damage.taken-plus-one-zero] [rule:damage.plus-one-and-zero]。
    pub(crate) fn damage_leader(&mut self, seat: Seat, amount: i32) -> i32 {
        let p = self.player(seat);
        let (dealt, lost_barrier) = receive_damage(
            amount,
            DamageGuards {
                plus: i32::from(p.leader_damage_taken_bonus),
                barrier: p.leader_barrier,
                nullify: self.turn <= p.leader_shielded_until,
                cap: None,
            },
        );
        if lost_barrier {
            self.player_mut(seat).leader_barrier = false;
        }
        self.player_mut(seat).life -= dealt;
        self.record(|| ViewEvent::LeaderDamaged {
            seat,
            amount: dealt,
        });
        dealt
    }

    /// リーダーを回復し、リーダーのクレストの「リーダーが回復したとき」に働く能力を処理待ちに積む（0回復でも働く） [rule:crest.healed-zero]。
    /// 回復した体力を返す。
    pub(crate) fn heal_leader(&mut self, db: &CardDb, seat: Seat, amount: i32) -> i32 {
        let p = self.player_mut(seat);
        let before = p.life;
        p.life = (p.life + amount.max(0)).min(p.max_life);
        let healed = p.life - before;
        self.record(|| ViewEvent::LeaderHealed {
            seat,
            amount: healed,
        });
        let event = WatchEvent::without_actor(Event::LeaderHealed, seat);
        self.queue_watchers(db, seat, event);
        healed
    }

    pub(crate) fn destroy_unit(&mut self, db: &CardDb, id: InstanceId) {
        let Some((seat, i)) = self.find_unit(id) else {
            return;
        };
        let u = &self.player(seat).board[i];
        // 能力による破壊を防ぐキーワードは【必殺】も止める [rule:keyword.indestructible-vs-bane]。
        // 土の印を持つカードへの能力による破壊は通さない [rule:earth-sigil.untargetable]。自分の能力からも止める。
        // 証拠は能力による破壊を止めない [rule:evidence.untargetable]。印が0になった破壊はルールなので `break_sigil_amulet` の側で行う。
        let sigil_blocks = u.has_sigils()
            && db
                .get(u.card)
                .sigil_kind()
                .is_some_and(SigilKind::blocks_ability_destruction);
        if self.shielded(seat, u) || u.keywords.contains(Keywords::INDESTRUCTIBLE) || sigil_blocks {
            return;
        }
        self.player_mut(seat).board[i].destroyed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type UnitCase = (i32, bool, bool, bool, (i32, bool));
    type LeaderCase = (i32, i32, bool, bool, (i32, bool));

    /// 個体が受けるダメージを、書き換えの組み合わせごとに確かめる [rule:damage.rewrite-order]。
    #[test]
    fn unit_damage_rewrites_follow_the_fixed_order() {
        // (与える量, 【バリア】, 免疫, 上限, (受ける量, 【バリア】を失うか))
        let cases: [UnitCase; 36] = [
            // 書き換えなし
            (0, false, false, false, (0, false)),
            (1, false, false, false, (1, false)),
            (3, false, false, false, (3, false)),
            (4, false, false, false, (4, false)),
            (6, false, false, false, (6, false)),
            // 【バリア】
            (0, true, false, false, (0, true)),
            (1, true, false, false, (0, true)),
            (3, true, false, false, (0, true)),
            (4, true, false, false, (0, true)),
            (6, true, false, false, (0, true)),
            // 免疫
            (0, false, true, false, (0, false)),
            (1, false, true, false, (0, false)),
            (3, false, true, false, (0, false)),
            (4, false, true, false, (0, false)),
            (6, false, true, false, (0, false)),
            // 上限
            (0, false, false, true, (0, false)),
            (1, false, false, true, (1, false)),
            (3, false, false, true, (3, false)),
            (4, false, false, true, (3, false)),
            (6, false, false, true, (3, false)),
            // 【バリア】＋免疫
            (0, true, true, false, (0, true)),
            (1, true, true, false, (0, true)),
            (3, true, true, false, (0, true)),
            (4, true, true, false, (0, true)),
            (6, true, true, false, (0, true)),
            // 【バリア】＋上限
            (0, true, false, true, (0, true)),
            (1, true, false, true, (0, true)),
            (3, true, false, true, (0, true)),
            (4, true, false, true, (0, true)),
            (6, true, false, true, (0, true)),
            // 免疫＋上限
            (0, false, true, true, (0, false)),
            (1, false, true, true, (0, false)),
            (3, false, true, true, (0, false)),
            (4, false, true, true, (0, false)),
            (6, false, true, true, (0, false)),
            // 負のダメージ
            (-1, false, false, false, (0, false)),
        ];
        for (amount, barrier, nullify, cap, expected) in cases {
            let guards = DamageGuards {
                plus: 0,
                barrier,
                nullify,
                cap: cap.then_some((4, 3)),
            };
            assert_eq!(
                receive_damage(amount, guards),
                expected,
                "amount={amount}, barrier={barrier}, nullify={nullify}, cap={cap}"
            );
        }
    }

    /// リーダーが受けるダメージを、書き換えの組み合わせごとに確かめる [rule:damage.rewrite-order]。
    #[test]
    fn leader_damage_rewrites_follow_the_fixed_order() {
        // (与える量, `plus`, 【バリア】, 1以上を0, (受ける量, 【バリア】を失うか))
        let cases: [LeaderCase; 38] = [
            // 量0
            (0, 0, false, false, (0, false)),
            (0, 1, false, false, (1, false)),
            (0, 2, false, false, (2, false)),
            (0, 0, true, false, (0, true)),
            (0, 1, true, false, (0, true)),
            (0, 2, true, false, (0, true)),
            (0, 0, false, true, (0, false)),
            (0, 1, false, true, (0, false)),
            (0, 2, false, true, (0, false)),
            (0, 0, true, true, (0, true)),
            (0, 1, true, true, (0, true)),
            (0, 2, true, true, (0, true)),
            // 量1
            (1, 0, false, false, (1, false)),
            (1, 1, false, false, (2, false)),
            (1, 2, false, false, (3, false)),
            (1, 0, true, false, (0, true)),
            (1, 1, true, false, (0, true)),
            (1, 2, true, false, (0, true)),
            (1, 0, false, true, (0, false)),
            (1, 1, false, true, (0, false)),
            (1, 2, false, true, (0, false)),
            (1, 0, true, true, (0, true)),
            (1, 1, true, true, (0, true)),
            (1, 2, true, true, (0, true)),
            // 量3
            (3, 0, false, false, (3, false)),
            (3, 1, false, false, (4, false)),
            (3, 2, false, false, (5, false)),
            (3, 0, true, false, (0, true)),
            (3, 1, true, false, (0, true)),
            (3, 2, true, false, (0, true)),
            (3, 0, false, true, (0, false)),
            (3, 1, false, true, (0, false)),
            (3, 2, false, true, (0, false)),
            (3, 0, true, true, (0, true)),
            (3, 1, true, true, (0, true)),
            (3, 2, true, true, (0, true)),
            // 負のダメージ
            (-1, 0, false, false, (0, false)),
            (-1, 1, false, false, (1, false)),
        ];
        for (amount, plus, barrier, nullify, expected) in cases {
            let guards = DamageGuards {
                plus,
                barrier,
                nullify,
                cap: None,
            };
            assert_eq!(
                receive_damage(amount, guards),
                expected,
                "amount={amount}, plus={plus}, barrier={barrier}, nullify={nullify}"
            );
        }
    }
}
