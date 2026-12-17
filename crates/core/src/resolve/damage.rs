//! ダメージ・回復・破壊を処理し、死んだユニットを集める。

use super::{
    CardDb, Ctx, Evolution, Game, InstanceId, Keywords, Queued, Seat, SigilKind, Trigger, Unit,
    ViewEvent,
};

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
                    for s in [seat, seat.other()] {
                        for (source, card) in self.watchers(s) {
                            if !self.player(s).board.iter().any(|u| u.id == source) {
                                continue;
                            }
                            for (given, ai, own) in self.own_abilities(db, source, card) {
                                if let Trigger::CardDestroyed(named) = own
                                    && db.get(named).name == db.get(dead.card).name
                                {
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
                    }
                    // 自分の【…】持ちのフォロワーが破壊された場合（(card:10162110)）。
                    // 破壊された時点のキーワードで判定する。
                    self.queue_follower_destroyed_with_keyword(db, seat, &dead);
                } else {
                    // 信仰の段は、もう待っている能力の後、破壊を見張るカードの前 [rule:faith.amulet-gain-queued] [rule:faith.amulet-gain-before-watchers]。
                    self.queue_amulet_destroyed(db, seat);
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
    pub(crate) fn damage_unit(&mut self, id: InstanceId, amount: i32) -> i32 {
        let Some((seat, i)) = self.find_unit(id) else {
            return 0;
        };
        let shielded = self.shielded(seat, &self.player(seat).board[i]);
        let dealt = {
            let u = &mut self.player_mut(seat).board[i];
            if u.keywords.contains(Keywords::BARRIER) {
                // バリアはどんなダメージの出来事でも、0でもはがれ [rule:stats.zero-attack]、超進化したユニットの免疫より先 [rule:evolve.super-barrier]。
                u.keywords = u.keywords.without(Keywords::BARRIER);
                0
            } else if shielded {
                0
            } else {
                let mut amount = amount.max(0);
                if u.keywords.contains(Keywords::DAMAGE_CAP_3) && amount >= 4 {
                    amount = 3;
                }
                u.life -= amount;
                amount
            }
        };
        self.record(|| ViewEvent::UnitDamaged {
            unit: id,
            amount: dealt,
        });
        dealt
    }

    pub(crate) fn damage_leader(&mut self, seat: Seat, amount: i32) -> i32 {
        // 【バリア】（(card:10362210)）。フォロワーの【バリア】と同じく、1回のダメージを0にしてそのとき失う。
        // 守りとダメージの上乗せを参照するより先 [rule:damage.leader-barrier] [rule:damage.leader-barrier-and-shield]。
        if self.player(seat).leader_barrier {
            self.player_mut(seat).leader_barrier = false;
            self.record(|| ViewEvent::LeaderDamaged { seat, amount: 0 });
            return 0;
        }
        // 1以上のダメージを無効にする（(card:10444120)） [rule:damage.leader-zero-shield]。
        if self.turn <= self.player(seat).leader_shielded_until {
            self.record(|| ViewEvent::LeaderDamaged { seat, amount: 0 });
            return 0;
        }
        // ダメージを+1する効果は0ダメージも上げる。攻撃力0の攻撃は1を与える [rule:damage.taken-plus-one-zero] [rule:damage.plus-one-and-zero]。
        let amount = amount.max(0) + i32::from(self.player(seat).leader_damage_taken_bonus);
        self.player_mut(seat).life -= amount;
        self.record(|| ViewEvent::LeaderDamaged { seat, amount });
        amount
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
        self.queue_watchers(db, seat, Trigger::OwnLeaderHealed, None);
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
