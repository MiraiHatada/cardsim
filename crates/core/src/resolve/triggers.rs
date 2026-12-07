//! トリガーの処理待ち：反応する能力を集め、処理待ちに入れ、順に流す。

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use super::{
    AbilityHome, CardDb, CardFilter, CardId, CardKind, Ctx, Effect, FAITH_SOURCE, Game, HandGroup,
    HandOrigin, HandPublic, Held, InstanceId, Keywords, MAX_BOARD, QueueEntry, QueueItem, Queued,
    ReferentGroups, ReserveMutation, ReserveZone, Seat, Selector, Settled, Trigger, Unit,
    ViewEvent,
};

/// トリガー `own` の能力が出来事 `trigger` で働くか。
/// 他のカードに与えたテキスト（`Trigger::Granted…`、`Effect::GrantText`）は、その文面が名指す出来事で働き、
/// 書いたカードでは働かない。
/// `Granted` は【ラストワード】。
/// `GrantedOwnTurnEnd`・`GrantedOpponentTurnEnd` は受け取ったカードの側から見た2つのターン終了時、`GrantedTurnEnd`（自分・相手の無い「ターン終了時」）はその両方 [rule:text.turn-end-both]。
fn granted_fires(own: Trigger, trigger: Trigger) -> bool {
    match own {
        Trigger::Granted => trigger == Trigger::LastWords,
        Trigger::GrantedOwnTurnEnd => trigger == Trigger::OwnTurnEnd,
        Trigger::GrantedOpponentTurnEnd => trigger == Trigger::OpponentTurnEnd,
        Trigger::GrantedTurnEnd => {
            matches!(trigger, Trigger::OwnTurnEnd | Trigger::OpponentTurnEnd)
        }
        _ => own == trigger,
    }
}

impl Game {
    /// `source` が現時点で持っている能力を `(その能力を持つカード, 能力の番号, 働かせるトリガー)` で返す：場のユニットなら [`Unit::abilities`] を通す。
    /// まだ持っている印刷された能力と、その後に与えられたテキスト `Effect::GrantText` が対象で、この並びが働く順になる [rule:text.granted-after-printed]。
    /// クレストや手札・デッキのカードなら `card` のカード自身の能力すべて（そこでは能力を取り去る効果が無い）。
    /// テキストは自分のトリガーを保つので、出来事のトリガーとではなく [`granted_fires`] で比べる。
    pub(super) fn own_abilities(
        &self,
        db: &CardDb,
        source: InstanceId,
        card: CardId,
    ) -> Vec<(CardId, u8, Trigger)> {
        let Some((seat, i)) = self.find_unit(source) else {
            return Held::ALL.printed(db, card).collect();
        };
        let unit = &self.player(seat).board[i];
        if unit.card == card {
            return unit.abilities(db).collect();
        }
        // たまたま同じ id を持つ別のカード（手で作ったテストの盤面）：ビットはユニット自身のカードのものなので、このカードは何も失っていない。
        Held::ALL
            .printed(db, card)
            .chain(unit.granted_abilities(db))
            .collect()
    }

    /// `source` の能力のうち、この出来事 `trigger` で働くものを `(カード, 能力の番号)` で返す。
    /// 印刷のものと与えられたテキスト（`Game::own_abilities`）が対象。
    pub(super) fn firing(
        &self,
        db: &CardDb,
        source: InstanceId,
        card: CardId,
        trigger: Trigger,
    ) -> Vec<(CardId, u8)> {
        self.own_abilities(db, source, card)
            .into_iter()
            .filter(|&(_, _, own)| granted_fires(own, trigger))
            .map(|(given, ai, _)| (given, ai))
            .collect()
    }

    /// `seat` のクレストのどれかにある、フォロワーに【ファンファーレ】と【エンハンス】を働かせない能力。
    pub(crate) fn follower_fanfare_suppressed(&self, db: &CardDb, seat: Seat) -> bool {
        self.player(seat).leader_area.crests.iter().any(|c| {
            db.get(c.card)
                .abilities(Trigger::NoFollowerFanfare)
                .next()
                .is_some()
        })
    }

    /// 自分がアミュレットに【アクト】を使ったとき：手札のカード、クレスト、場のカードの順に能力を積む [rule:in-hand.act] [rule:in-hand.act-crest]。
    /// `amulet` はアクトしたアミュレット（手札の能力はタイプで絞る）。
    pub(super) fn queue_amulet_engaged(&mut self, db: &CardDb, seat: Seat, amulet: CardId) {
        self.queue_hand_triggers(
            db,
            seat,
            None,
            None,
            HandOrigin::AllyAmuletEngaged { card: amulet },
        );
        for (id, card) in self.watchers(seat) {
            self.queue_triggers(db, seat, id, card, Trigger::AllyAmuletEngaged, false);
        }
    }

    /// `seat` のクレストと生きている場のカード。クレストは付与された順、場のカードは古い順 [rule:crest.stage-order] [rule:crest.grant-order]。
    pub(super) fn watchers(&self, seat: Seat) -> Vec<(InstanceId, CardId)> {
        let p = self.player(seat);
        p.leader_area
            .crests
            .iter()
            .map(|c| (c.id, c.card))
            .chain(
                p.board
                    .iter()
                    .filter(|u| !u.is_dead())
                    .map(|u| (u.id, u.card)),
            )
            .collect()
    }

    /// `seat` のクレストと場のカードの `trigger` を、`subject`（`Target::Entering`）と一緒に処理待ちに積む。
    pub(super) fn queue_watchers(
        &mut self,
        db: &CardDb,
        seat: Seat,
        trigger: Trigger,
        subject: Option<InstanceId>,
    ) {
        for (source, card) in self.watchers(seat) {
            for (given, ai) in self.firing(db, source, card, trigger) {
                self.enqueue(
                    db,
                    Queued {
                        controller: seat,
                        source,
                        card: given,
                        ability: usize::from(ai),
                        super_evolving: false,
                        subject,
                        cost: None,
                        gone: None,
                    },
                );
            }
        }
    }

    /// `queue_watchers` と同じくクレストと場のカードの `trigger` を積むが、ユニット `except` を除く。
    /// 持ち主のほかのフォロワーの超進化の場合、超進化したフォロワー自身は反応しない（(card:10252110)） [rule:evolve.ally-other-super-evolved]。
    pub(super) fn queue_watchers_except(
        &mut self,
        db: &CardDb,
        seat: Seat,
        trigger: Trigger,
        subject: Option<InstanceId>,
        except: InstanceId,
    ) {
        for (source, card) in self.watchers(seat) {
            if source == except {
                continue;
            }
            for (given, ai) in self.firing(db, source, card, trigger) {
                self.enqueue(
                    db,
                    Queued {
                        controller: seat,
                        source,
                        card: given,
                        ability: usize::from(ai),
                        super_evolving: false,
                        subject,
                        cost: None,
                        gone: None,
                    },
                );
            }
        }
    }

    /// `seat` の【信仰】の能力（`Effect::GrantFaith`）のうち `trigger` のものを、手札で働く能力の後、場のカードの前に処理待ちに積む [rule:evolve.ally-evolved-order]。
    /// `source` は `FAITH_SOURCE`。
    /// 入るのは `AbilityHome::Faith` の印を持つ能力だけ：カードに書いた同じ内容の能力は雛形で、カードからは働かない（(card:10614120) は信仰から働く [rule:faith.sasanid]）。
    pub(super) fn queue_faith_triggers(
        &mut self,
        db: &CardDb,
        seat: Seat,
        trigger: Trigger,
        subject: Option<InstanceId>,
    ) {
        let granted: Vec<(CardId, u8)> = self
            .player(seat)
            .leader_area
            .faiths
            .iter()
            .flat_map(|f| f.granted.iter().copied())
            .filter(|&(c, a)| {
                let ability = &db.get(c).abilities[usize::from(a)];
                ability.home == AbilityHome::Faith && ability.trigger == trigger
            })
            .collect();
        for (card, ability) in granted {
            self.enqueue(
                db,
                Queued {
                    controller: seat,
                    source: FAITH_SOURCE,
                    card,
                    ability: usize::from(ability),
                    super_evolving: false,
                    subject,
                    cost: None,
                    gone: None,
                },
            );
        }
    }

    pub(crate) fn queue_triggers(
        &mut self,
        db: &CardDb,
        controller: Seat,
        source: InstanceId,
        card: CardId,
        trigger: Trigger,
        super_evolving: bool,
    ) {
        for (given, ai) in self.firing(db, source, card, trigger) {
            self.enqueue(
                db,
                Queued {
                    controller,
                    source,
                    card: given,
                    ability: usize::from(ai),
                    super_evolving,
                    subject: None,
                    cost: None,
                    gone: None,
                },
            );
        }
    }

    /// クレストの「自分のターン開始時」を積む。
    /// この段のカウントダウンで0になってクレストを失うターンにも、積んだ能力は働く [rule:crest.countdown-last-turn]。
    /// 失うクレストは、場を離れたことを理由に解決を止めない（`on_field` を偽にする）。働いていない選択肢は積んだ時点の `Crest::options_used` を渡す。
    pub(crate) fn queue_crest_turn_start(
        &mut self,
        db: &CardDb,
        seat: Seat,
        source: InstanceId,
        card: CardId,
    ) {
        let (options_used, lost) = self
            .player(seat)
            .leader_area
            .crests
            .iter()
            .find(|c| c.id == source)
            .map_or((None, false), |c| {
                (Some(c.options_used), c.countdown.is_some_and(|n| n <= 1))
            });
        for (given, ai) in self.firing(db, source, card, Trigger::OwnTurnStart) {
            let q = Queued {
                controller: seat,
                source,
                card: given,
                ability: usize::from(ai),
                super_evolving: false,
                subject: None,
                cost: None,
                gone: None,
            };
            if let Some(mut entry) = self.queue_entry(db, q, Vec::new()) {
                if lost {
                    entry.on_field = false;
                }
                entry.options_used = options_used;
                self.queue.push_back(QueueItem::Ability(entry));
            }
        }
    }

    /// `source` のスペルをプレイしたとき／マナリア・スペルのプレイ時の能力：プレイしたスペル `spell` について、`card` の能力を処理待ちに積む。
    /// タイプの絞り（`Trigger::SpellPlayedOfTribe`）は `Trigger::AllyFollowerEnters` と同じく、能力を積むときに判定する。
    pub(super) fn queue_spell_played(
        &mut self,
        db: &CardDb,
        controller: Seat,
        source: InstanceId,
        card: CardId,
        spell: CardId,
    ) {
        let tribes = db.get(spell).tribes;
        for (given, ai, own) in self.own_abilities(db, source, card) {
            let fires = match own {
                Trigger::SpellPlayed => true,
                Trigger::SpellPlayedOfTribe(filter) => tribes.matches(filter),
                // ほかのトリガーはここでは扱わない。新しい「スペルのプレイ時」のトリガーを足したらここでコンパイルが止まる。
                Trigger::Fanfare
                | Trigger::Spell
                | Trigger::LastWords
                | Trigger::Evolve
                | Trigger::SuperEvolve
                | Trigger::AnyEvolution
                | Trigger::OwnTurnEnd
                | Trigger::AllyFollowerEnters(_)
                | Trigger::Discarded
                | Trigger::Strike
                | Trigger::InHandAllySuperEvolved
                | Trigger::InHandAllyEvolved
                | Trigger::InHandOwnTurnEnd
                | Trigger::InHandCardPlayed
                | Trigger::Engage(_)
                | Trigger::Drawn
                | Trigger::Granted
                | Trigger::GrantedOwnTurnEnd
                | Trigger::GrantedOpponentTurnEnd
                | Trigger::GrantedTurnEnd
                | Trigger::OwnTurnStart
                | Trigger::OwnLeaderHealed
                | Trigger::AllyFollowerAttacks(_)
                | Trigger::EnhancedPlay
                | Trigger::EnemyFollowerEnters
                | Trigger::StatRaised
                | Trigger::ThisEnters
                | Trigger::OpponentTurnEnd
                | Trigger::Fused
                | Trigger::AllyFused
                | Trigger::AllyFusedAmulet
                | Trigger::Clash
                | Trigger::AllyFollowerPlayed
                | Trigger::AllyAmuletEngaged
                | Trigger::InHandAllyAmuletEngaged(_)
                | Trigger::AllyDrew
                | Trigger::AllyAmuletDestroyed
                | Trigger::CardDestroyed(_)
                | Trigger::AllyFollowerAttacksFollower(_)
                | Trigger::NoFollowerFanfare
                | Trigger::Spellboosted
                | Trigger::InHandEarthRite
                | Trigger::InHandAllyCardEnters(_)
                | Trigger::AllyFollowerEvolved
                | Trigger::AllyFollowerEntersOriginalCostAtLeast(_)
                | Trigger::InHandAllyFollowerEntersOriginalCostAtLeast(_)
                | Trigger::EnemyFollowerAttacksLeaderWith(_)
                | Trigger::AllyFollowerLeft
                | Trigger::InHandEnemySuperEvolved
                | Trigger::EnemyFollowerLifeLowered
                | Trigger::SurvivedDamage
                | Trigger::AllyFollowerSurvivedDamage
                | Trigger::AllyFollowerDestroyedWithKeyword(_)
                | Trigger::LootPlayedOrFused
                | Trigger::AllyFollowerPlayedCostChanged
                | Trigger::OtherAllyFollowerSuperEvolved
                | Trigger::DeckOwnTurnStart
                | Trigger::DeckOwnTurnEnd
                | Trigger::DirectSummoned
                | Trigger::ModeCountPlusOne
                | Trigger::AllyCardPlayedSameCostOnBoard
                | Trigger::CrestGained
                | Trigger::BanishedFromField
                | Trigger::AllyCardBanishedFromField
                | Trigger::EnemyFollowerBanishedFromField => false,
            };
            if fires {
                self.enqueue(
                    db,
                    Queued {
                        controller,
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

    /// `attacker` の【攻撃時】の能力を処理待ちに積む。`engaged` は攻撃されたフォロワー。
    /// リーダーを攻撃したなら `None`。
    pub(crate) fn queue_attack_triggers(
        &mut self,
        db: &CardDb,
        seat: Seat,
        attacker: InstanceId,
        engaged: Option<InstanceId>,
    ) {
        let Some((_, i)) = self.find_unit(attacker) else {
            return;
        };
        let card = self.player(seat).board[i].card;
        for (given, ai) in self.firing(db, attacker, card, Trigger::Strike) {
            self.enqueue(
                db,
                Queued {
                    controller: seat,
                    source: attacker,
                    card: given,
                    ability: usize::from(ai),
                    super_evolving: false,
                    subject: engaged,
                    cost: None,
                    gone: None,
                },
            );
        }
        // 【交戦時】：攻撃した側、守る側の順に積む [rule:combat.clash-order]。リーダーへの攻撃では積まない [rule:combat.clash]。
        if let Some(defender) = engaged {
            self.queue_clash(db, seat, attacker, card, defender);
            if let Some((ds, di)) = self.find_unit(defender) {
                let dcard = self.player(ds).board[di].card;
                self.queue_clash(db, ds, defender, dcard, attacker);
            }
        }
        // クレストにある自分のフォロワーの攻撃時の能力。攻撃したフォロワー自身の【攻撃時】の後 [rule:crest.attack-order]。
        let def = db.get(card);
        if def.kind != CardKind::Follower {
            return;
        }
        let tribes = self.player(seat).board[i].tribes(db);
        let keywords = self.player(seat).board[i].keywords;
        // リーダーを攻撃した、相手の【…】持ちのフォロワー（(card:10474112)）：攻撃される側のクレストが働く。
        // 攻撃する側の【攻撃時】と同じく、戦闘の前に働く [rule:crest.attacked-by-keyword]。
        if engaged.is_none() {
            let defender = seat.other();
            let crests: Vec<_> = self
                .player(defender)
                .leader_area
                .crests
                .iter()
                .map(|c| (c.id, c.card))
                .collect();
            for (source, crest) in crests {
                for (ai, ability) in db.get(crest).card_abilities() {
                    if let Trigger::EnemyFollowerAttacksLeaderWith(kw) = ability.trigger
                        && keywords.contains(kw)
                    {
                        self.enqueue(
                            db,
                            Queued {
                                controller: defender,
                                source,
                                card: crest,
                                ability: ai,
                                super_evolving: false,
                                subject: Some(attacker),
                                cost: None,
                                gone: None,
                            },
                        );
                    }
                }
            }
        }
        let crests: Vec<_> = self
            .player(seat)
            .leader_area
            .crests
            .iter()
            .map(|c| (c.id, c.card))
            .collect();
        for (source, crest) in crests {
            for (ai, ability) in db.get(crest).card_abilities() {
                let fires = match ability.trigger {
                    Trigger::AllyFollowerAttacks(filter) => tribes.matches(filter),
                    Trigger::AllyFollowerAttacksFollower(filter) => {
                        engaged.is_some() && tribes.matches(filter)
                    }
                    // ほかのトリガーはここでは扱わない。クレストの新しい攻撃時のトリガーを足したらここでコンパイルが止まる。
                    Trigger::Fanfare
                    | Trigger::Spell
                    | Trigger::LastWords
                    | Trigger::Evolve
                    | Trigger::SuperEvolve
                    | Trigger::AnyEvolution
                    | Trigger::OwnTurnEnd
                    | Trigger::AllyFollowerEnters(_)
                    | Trigger::Discarded
                    | Trigger::Strike
                    | Trigger::InHandAllySuperEvolved
                    | Trigger::InHandAllyEvolved
                    | Trigger::InHandOwnTurnEnd
                    | Trigger::InHandCardPlayed
                    | Trigger::Engage(_)
                    | Trigger::Drawn
                    | Trigger::Granted
                    | Trigger::GrantedOwnTurnEnd
                    | Trigger::GrantedOpponentTurnEnd
                    | Trigger::GrantedTurnEnd
                    | Trigger::OwnTurnStart
                    | Trigger::OwnLeaderHealed
                    | Trigger::EnhancedPlay
                    | Trigger::SpellPlayed
                    | Trigger::EnemyFollowerEnters
                    | Trigger::StatRaised
                    | Trigger::ThisEnters
                    | Trigger::OpponentTurnEnd
                    | Trigger::Fused
                    | Trigger::AllyFused
                    | Trigger::AllyFusedAmulet
                    | Trigger::Clash
                    | Trigger::AllyFollowerPlayed
                    | Trigger::AllyAmuletEngaged
                    | Trigger::InHandAllyAmuletEngaged(_)
                    | Trigger::AllyDrew
                    | Trigger::AllyAmuletDestroyed
                    | Trigger::CardDestroyed(_)
                    | Trigger::NoFollowerFanfare
                    | Trigger::Spellboosted
                    | Trigger::InHandEarthRite
                    | Trigger::InHandAllyCardEnters(_)
                    | Trigger::SpellPlayedOfTribe(_)
                    | Trigger::AllyFollowerEvolved
                    | Trigger::AllyFollowerEntersOriginalCostAtLeast(_)
                    | Trigger::InHandAllyFollowerEntersOriginalCostAtLeast(_)
                    | Trigger::EnemyFollowerAttacksLeaderWith(_)
                    | Trigger::AllyFollowerLeft
                    | Trigger::InHandEnemySuperEvolved
                    | Trigger::EnemyFollowerLifeLowered
                    | Trigger::SurvivedDamage
                    | Trigger::AllyFollowerSurvivedDamage
                    | Trigger::AllyFollowerDestroyedWithKeyword(_)
                    | Trigger::LootPlayedOrFused
                    | Trigger::AllyFollowerPlayedCostChanged
                    | Trigger::OtherAllyFollowerSuperEvolved
                    | Trigger::DeckOwnTurnStart
                    | Trigger::DeckOwnTurnEnd
                    | Trigger::DirectSummoned
                    | Trigger::ModeCountPlusOne
                    | Trigger::AllyCardPlayedSameCostOnBoard
                    | Trigger::CrestGained
                    | Trigger::BanishedFromField
                    | Trigger::AllyCardBanishedFromField
                    | Trigger::EnemyFollowerBanishedFromField => false,
                };
                if fires {
                    self.enqueue(
                        db,
                        Queued {
                            controller: seat,
                            source,
                            card: crest,
                            ability: ai,
                            super_evolving: false,
                            subject: Some(attacker),
                            cost: None,
                            gone: None,
                        },
                    );
                }
            }
        }
    }

    /// `unit`（`seat` のもの）の【交戦時】の能力を、`other` に対して処理待ちに積む。
    pub(super) fn queue_clash(
        &mut self,
        db: &CardDb,
        seat: Seat,
        unit: InstanceId,
        card: CardId,
        other: InstanceId,
    ) {
        for (given, ai) in self.firing(db, unit, card, Trigger::Clash) {
            self.enqueue(
                db,
                Queued {
                    controller: seat,
                    source: unit,
                    card: given,
                    ability: usize::from(ai),
                    super_evolving: false,
                    subject: Some(other),
                    cost: None,
                    gone: None,
                },
            );
        }
    }

    /// `seat` の手札（左から、能力は文面の順）のカードの能力を、1つの起点グループとして処理待ちに積む [arch:ability.hand-group]。
    /// どのトリガーを働かせるかは `origin` が持つ。`subject` はそのトリガーを起こしたフォロワー（`Cond::SubjectOriginalCostIs`）。
    /// `hand` は積む時点の手札のカードのコピー（`None` なら現時点の手札）。適合する能力が無くても、`hand` が空でも積む。
    pub(super) fn queue_hand_triggers(
        &mut self,
        db: &CardDb,
        seat: Seat,
        hand: Option<Vec<(InstanceId, CardId)>>,
        subject: Option<InstanceId>,
        origin: HandOrigin,
    ) {
        let snapshot = hand.unwrap_or_else(|| {
            self.player(seat)
                .hand
                .iter()
                .map(|h| (h.id, h.card))
                .collect()
        });
        // 積んだ点を記録に積む（適合する能力が無いグループも） [arch:ability.hand-group]。
        let group = if self.is_sealed() {
            let public = self.hand_public(db, seat, subject);
            self.trace_hand_group_queued(seat, &origin, &snapshot, subject, public)
        } else {
            None
        };
        self.queue.push_back(QueueItem::HandGroup(HandGroup {
            controller: seat,
            origin,
            snapshot,
            subject,
            group,
        }));
    }

    /// 手札で働く能力の条件が読む公開の値。
    fn hand_public(&self, db: &CardDb, seat: Seat, subject: Option<InstanceId>) -> HandPublic {
        let p = self.player(seat);
        HandPublic {
            leader_life: p.life,
            combo: p.combo,
            subject_cost: subject
                .and_then(|id| self.find_unit(id))
                .map(|(s, i)| db.get(self.player(s).board[i].card).cost),
        }
    }

    /// `seat` の手札で働く自分のターン終了時の能力を、1つの起点グループとして積む [rule:in-hand.turn-end] [arch:ability.hand-group]。
    /// 条件と「信仰値を-nして」を払えるかはこの時点で判定し、解決では判定し直さない [rule:turn-end.settled] [rule:turn-end.faith-pay-settled]。
    pub(crate) fn queue_hand_turn_end(&mut self, db: &CardDb, seat: Seat) {
        let snapshot: Vec<(InstanceId, CardId)> = self
            .player(seat)
            .hand
            .iter()
            .map(|h| (h.id, h.card))
            .collect();
        let mut settled = Vec::new();
        for &(id, card) in &snapshot {
            let mut ctx = self.eval_ctx(seat, 0, false);
            ctx.source = Some(id);
            ctx.source_card = Some(card);
            for (ai, ability) in db.get(card).card_abilities() {
                if ability.trigger != Trigger::InHandOwnTurnEnd {
                    continue;
                }
                let values = ability
                    .effect
                    .settled()
                    .into_iter()
                    .map(|settled| self.eval_settled(db, settled, &ctx))
                    .collect();
                settled.push(((id, ai), values));
            }
        }
        self.queue_hand_triggers(
            db,
            seat,
            Some(snapshot),
            None,
            HandOrigin::OwnTurnEnd { settled },
        );
    }

    // ----- スペルブースト -----------------------------------------------

    /// `ids` の【スペルブースト時】の能力を、1つの起点グループとして積む [arch:ability.hand-group]。
    /// スナップショットは、積む時点で手札かデッキにあったカード（回数を上げられたカード）。
    /// 領域を離れたカードは解決のときに何もしない [rule:spellboost.gone]（デッキでも働く [rule:spellboost.queued]）。
    pub(super) fn queue_spellboosted(&mut self, db: &CardDb, seat: Seat, ids: &[InstanceId]) {
        let snapshot: Vec<(InstanceId, CardId)> = ids
            .iter()
            .filter_map(|&id| self.card_in_hand_or_deck(seat, id).map(|h| (id, h.card)))
            .collect();
        self.queue_hand_triggers(db, seat, Some(snapshot), None, HandOrigin::Spellboosted);
    }

    /// スペルのプレイ時、手札すべてが1回スペルブーストする [rule:spellboost.definition]。
    /// `hand` はスペルをプレイしたときに取った手札のコピーなので、スペルが後で引いたカードはこのブーストを受けない [rule:spellboost.new-cards-not-boosted]。
    /// 回数はこの時点で上がり、【スペルブースト時】の能力は処理待ちで待つ [rule:spellboost.queued]。
    pub(super) fn spellboost_played_hand(
        &mut self,
        db: &CardDb,
        seat: Seat,
        hand: &[(InstanceId, CardId)],
    ) {
        // 回数はこの時点で上がり、【スペルブースト時】の能力は処理待ちで待つ [rule:spellboost.queued]。手札を1つの `Mutate` として積む。
        let ids: Vec<InstanceId> = hand.iter().map(|&(id, _)| id).collect();
        let at = Selector::Zone {
            seat,
            zone: ReserveZone::Hand,
            filter: Box::new(CardFilter::ANY),
        };
        let boosted = self.mutate_reserve(db, Some(at), &ids, ReserveMutation::AddSpellboosts(1));
        self.queue_spellboosted(db, seat, &boosted);
    }

    /// 手札で働く自分のフォロワーの（超）進化の能力を、`evolved` の進化について積む。超進化も進化として数える。
    /// 進化そのものの能力の後に積む [rule:in-hand.evolve] [rule:in-hand.super-evolve]。
    /// 自分のフォロワーの超進化は、相手の手札の `InHandEnemySuperEvolved` にも同じ呼び出しで積む。
    /// (card:10302110)・(card:10303110) が持つ。
    pub(crate) fn queue_hand_evolve_triggers(
        &mut self,
        db: &CardDb,
        seat: Seat,
        evolved: InstanceId,
        super_evolve: bool,
    ) {
        self.queue_hand_triggers(
            db,
            seat,
            None,
            Some(evolved),
            HandOrigin::AllyEvolved { super_evolve },
        );
        if super_evolve {
            self.queue_hand_triggers(
                db,
                seat.other(),
                None,
                Some(evolved),
                HandOrigin::EnemySuperEvolved,
            );
        }
    }

    /// すべての場のユニットと手札・デッキのカードの「ターン終了まで」の効果を終わらせる。
    pub(crate) fn expire_until_end_of_turn(&mut self, db: &CardDb) {
        let turn = self.turn;
        for seat in [Seat::First, Seat::Second] {
            for i in 0..self.player(seat).board.len() {
                let (id, stats, keywords) = {
                    let u = &mut self.player_mut(seat).board[i];
                    let (atk, words) = (u.atk, u.keywords);
                    u.atk -= u.temp_atk;
                    u.keywords = u.keywords.without(u.temp_keywords);
                    u.temp_atk = 0;
                    u.temp_keywords = Keywords::NONE;
                    if u.opp_turn_until == turn {
                        u.keywords = u.keywords.without(u.opp_turn_keywords);
                        u.opp_turn_keywords = Keywords::NONE;
                        u.opp_turn_until = 0;
                    }
                    (u.id, u.atk != atk, u.keywords != words)
                };
                if stats {
                    self.record(|| ViewEvent::StatsChanged { unit: id });
                }
                if keywords {
                    self.record(|| ViewEvent::KeywordsChanged { unit: id });
                }
            }
        }
        // 「ターン終了まで」のコスト変化は、デッキに戻したカードでも保たれ、ターン終了時に戻る [rule:hand-to-deck.keeps] [rule:cost.opponent-hand-until-their-end]。
        // 「相手のターン終了まで」のコスト変化は、そのターンの終わりに戻る（(card:90044310)）。
        // デッキに戻したカードのコスト変化もそのターンの終わりに戻る。
        for seat in [Seat::First, Seat::Second] {
            for zone in [ReserveZone::Hand, ReserveZone::Deck] {
                self.mutate_reserve_zone(
                    db,
                    seat,
                    zone,
                    CardFilter::ANY,
                    ReserveMutation::Expire { turn },
                );
            }
        }
    }

    /// `seat` が直前に引いた手札のカード `id` の「これを引いたとき」を処理待ちに積む。
    pub(crate) fn queue_drawn_triggers(&mut self, db: &CardDb, seat: Seat, id: InstanceId) {
        if let Some(h) = self.player(seat).hand.iter().find(|h| h.id == id) {
            let card = h.card;
            self.queue_hand_triggers(db, seat, Some(vec![(id, card)]), None, HandOrigin::Drawn);
            // クレストと場のカードが持つ、カードを引いたときに働く能力。「これを引いたとき」の後 [rule:draw.ally-drew]。
            self.queue_watchers(db, seat, Trigger::AllyDrew, Some(id));
        }
    }

    /// `seat` の場に直前に出たフォロワー `entered` について、`seat` の場のほかのカードの、フォロワーが場に出た場合の能力を古い順に処理待ちに積む。
    pub(super) fn queue_enter_triggers(&mut self, db: &CardDb, seat: Seat, entered: InstanceId) {
        let Some((_, i)) = self.find_unit(entered) else {
            return;
        };
        let unit = &self.player(seat).board[i];
        if unit.kind != CardKind::Follower {
            return;
        }
        let tribes = unit.tribes(db);
        let entered_card = unit.card;
        let entered_cost = db.get(entered_card).cost;
        // クレストを先（付与された順）に、次に場のカードを並べる [rule:crest.stage-order] [rule:crest.grant-order]。
        let p = self.player(seat);
        let watchers: Vec<(InstanceId, CardId)> = p
            .leader_area
            .crests
            .iter()
            .map(|c| (c.id, c.card))
            .chain(
                p.board
                    .iter()
                    .filter(|u| u.id != entered && !u.is_dead())
                    .map(|u| (u.id, u.card)),
            )
            .collect();
        for (source, card) in watchers {
            for (given, ai, own) in self.own_abilities(db, source, card) {
                let fires = match own {
                    Trigger::AllyFollowerEnters(filter) => tribes.matches(filter),
                    // 元のコストがn以上であるフォロワーが場に出た場合（(card:10674110)）：コスト変更を無視した元のコストで判定する [rule:cond.original-cost-enters]。
                    Trigger::AllyFollowerEntersOriginalCostAtLeast(n) => entered_cost >= n,
                    // ほかのトリガーはここでは扱わない。新しい「場に出たとき」のトリガーを足したらここでコンパイルが止まる。
                    Trigger::Fanfare
                    | Trigger::Spell
                    | Trigger::LastWords
                    | Trigger::Evolve
                    | Trigger::SuperEvolve
                    | Trigger::AnyEvolution
                    | Trigger::OwnTurnEnd
                    | Trigger::Discarded
                    | Trigger::Strike
                    | Trigger::InHandAllySuperEvolved
                    | Trigger::InHandAllyEvolved
                    | Trigger::InHandOwnTurnEnd
                    | Trigger::InHandCardPlayed
                    | Trigger::Engage(_)
                    | Trigger::Drawn
                    | Trigger::Granted
                    | Trigger::GrantedOwnTurnEnd
                    | Trigger::GrantedOpponentTurnEnd
                    | Trigger::GrantedTurnEnd
                    | Trigger::OwnTurnStart
                    | Trigger::OwnLeaderHealed
                    | Trigger::AllyFollowerAttacks(_)
                    | Trigger::EnhancedPlay
                    | Trigger::SpellPlayed
                    | Trigger::EnemyFollowerEnters
                    | Trigger::StatRaised
                    | Trigger::ThisEnters
                    | Trigger::OpponentTurnEnd
                    | Trigger::Fused
                    | Trigger::AllyFused
                    | Trigger::AllyFusedAmulet
                    | Trigger::Clash
                    | Trigger::AllyFollowerPlayed
                    | Trigger::AllyAmuletEngaged
                    | Trigger::InHandAllyAmuletEngaged(_)
                    | Trigger::AllyDrew
                    | Trigger::AllyAmuletDestroyed
                    | Trigger::CardDestroyed(_)
                    | Trigger::AllyFollowerAttacksFollower(_)
                    | Trigger::NoFollowerFanfare
                    | Trigger::Spellboosted
                    | Trigger::InHandEarthRite
                    | Trigger::InHandAllyCardEnters(_)
                    | Trigger::SpellPlayedOfTribe(_)
                    | Trigger::AllyFollowerEvolved
                    | Trigger::InHandAllyFollowerEntersOriginalCostAtLeast(_)
                    | Trigger::EnemyFollowerAttacksLeaderWith(_)
                    | Trigger::AllyFollowerLeft
                    | Trigger::InHandEnemySuperEvolved
                    | Trigger::EnemyFollowerLifeLowered
                    | Trigger::SurvivedDamage
                    | Trigger::AllyFollowerSurvivedDamage
                    | Trigger::AllyFollowerDestroyedWithKeyword(_)
                    | Trigger::LootPlayedOrFused
                    | Trigger::AllyFollowerPlayedCostChanged
                    | Trigger::OtherAllyFollowerSuperEvolved
                    | Trigger::DeckOwnTurnStart
                    | Trigger::DeckOwnTurnEnd
                    | Trigger::DirectSummoned
                    | Trigger::ModeCountPlusOne
                    | Trigger::AllyCardPlayedSameCostOnBoard
                    | Trigger::CrestGained
                    | Trigger::BanishedFromField
                    | Trigger::AllyCardBanishedFromField
                    | Trigger::EnemyFollowerBanishedFromField => false,
                };
                if fires {
                    self.enqueue(
                        db,
                        Queued {
                            controller: seat,
                            source,
                            card: given,
                            ability: usize::from(ai),
                            super_evolving: false,
                            subject: Some(entered),
                            cost: None,
                            gone: None,
                        },
                    );
                }
            }
        }
        let opp = seat.other();
        let enemy_watchers: Vec<(InstanceId, CardId)> = self
            .player(opp)
            .board
            .iter()
            .filter(|u| !u.is_dead())
            .map(|u| (u.id, u.card))
            .collect();
        for (source, card) in enemy_watchers {
            for (given, ai) in self.firing(db, source, card, Trigger::EnemyFollowerEnters) {
                self.enqueue(
                    db,
                    Queued {
                        controller: opp,
                        source,
                        card: given,
                        ability: usize::from(ai),
                        super_evolving: false,
                        subject: Some(entered),
                        cost: None,
                        gone: None,
                    },
                );
            }
        }
        // 手札で働く、自分のカードXが場に出た場合の能力（(card:10634120)）。
        // クレストと場のカードの「…が場に出たとき」の後に、手札の左から積む [rule:in-hand.named-enters]。
        // 手札で働く、元のコストがn以上であるフォロワーが場に出た場合の能力（(card:10673310)）も手札の左から積む。
        self.queue_hand_triggers(
            db,
            seat,
            None,
            Some(entered),
            HandOrigin::CardEnters {
                entered: entered_card,
            },
        );
    }

    /// 処理待ちの項目を順に解決する。解決の途中で積まれたものも含む。
    pub(crate) fn drain_queue(&mut self, db: &CardDb) {
        while let Some(item) = self.queue.pop_front() {
            if self.is_over() {
                self.queue.clear();
                return;
            }
            match item {
                QueueItem::Ability(entry) => self.resolve_queued(db, entry),
                QueueItem::HandGroup(group) => self.expand_hand_group(db, group),
                QueueItem::DirectSummon(seat, trigger) => self.direct_summon(db, seat, trigger),
                QueueItem::FaithGain(seat, gain) => self.gain_faith(db, seat, gain),
            }
        }
    }

    /// 【直接召喚】：`trigger` の能力の条件を満たすデッキのカードを、1種類につき1枚、場に空きがある間だけ場に出す [rule:zones.board-overflow-direct-summon]。
    /// 順はランダムで、同名のカードが多いほど選ばれやすい 《用語集:直接召喚》。プレイではないので【ファンファーレ】は働かない。
    pub(crate) fn direct_summon(&mut self, db: &CardDb, seat: Seat, trigger: Trigger) {
        let ctx = self.eval_ctx(seat, 0, false);
        let mut names: Vec<&str> = Vec::new();
        loop {
            if self.player(seat).board.len() >= MAX_BOARD {
                return;
            }
            let pool: Vec<usize> = self
                .player(seat)
                .deck
                .iter()
                .enumerate()
                .filter(|&(_, c)| {
                    let def = db.get(c.card);
                    !names.contains(&def.name.as_str())
                        && def.abilities(trigger).any(|ability| match &ability.effect {
                            Effect::If(cond, inner) => {
                                matches!(**inner, Effect::DirectSummon)
                                    && self.eval_cond(db, cond, &ctx)
                            }
                            _ => false,
                        })
                })
                .map(|(i, _)| i)
                .collect();
            if pool.is_empty() {
                return;
            }
            // 【直接召喚】の候補は山札の集まり。中から乱数で1枚選ぶ [arch:random.deck] [fact:deck.draw-random]。
            let Some(mut card) = self.take_deck_card(seat, &pool, false) else {
                return;
            };
            names.push(db.get(card.card).name.as_str());
            let id = self.alloc_id();
            let old = card.id;
            card.id = id;
            let kind = card.card;
            self.trace_leave(
                seat,
                crate::LeaveTo::Board(id),
                ReserveZone::Deck,
                &[(old, kind)],
                crate::SeatSet::ALL,
                crate::SeatSet::ALL,
            );
            self.enter_board(db, seat, &card);
            self.queue_triggers(db, seat, id, kind, Trigger::DirectSummoned, false);
        }
    }

    /// 自分の【信仰】が持つ、選ぶ【モード】の数を増やす能力の数。与えるたびに重なる（《カードQ&A:10354110》）。
    pub(crate) fn mode_count_bonus(&self, db: &CardDb, seat: Seat) -> usize {
        self.player(seat)
            .leader_area
            .faiths
            .iter()
            .flat_map(|f| f.granted.iter())
            .filter(|&&(c, a)| {
                db.get(c).abilities[usize::from(a)].trigger == Trigger::ModeCountPlusOne
            })
            .count()
    }

    /// 処理待ちの能力の項目を1つ解決する。
    fn resolve_queued(&mut self, db: &CardDb, entry: QueueEntry) {
        let QueueEntry {
            q,
            on_field,
            options_used,
            settled,
            hand,
            in_hand,
        } = entry;
        let ability = &db.get(q.card).abilities[q.ability];
        // 場を離れたカード（クレストならリーダーエリア）はもう何もしない [rule:resolve.left-field]。
        // たとえば、処理待ちの前の方で破壊されたユニットの【交戦時】。
        if on_field && !self.on_field(q.source) {
            return;
        }
        // 「それ」が場を離れた、フォロワーのプレイで働く能力は何もしない [rule:play.follower-played-gone]。
        if ability.trigger == Trigger::AllyFollowerPlayed
            && !q
                .subject
                .and_then(|id| self.find_unit(id))
                .is_some_and(|(s, i)| !self.player(s).board[i].is_dead())
        {
            return;
        }
        // 「手札で働く」能力は、カードが手札を離れたら何もしない。
        // 処理待ちの前のトリガーでプレイされたか捨てられた場合がこれにあたる [rule:in-hand.must-be-in-hand]。
        if ability.trigger.works_in_hand()
            && !self
                .player(q.controller)
                .hand
                .iter()
                .any(|h| h.id == q.source)
        {
            return;
        }
        // 【スペルブースト時】は手札でもデッキでも働く（スペルがデッキに戻したカードでも働く） [rule:spellboost.queued]。
        // 「手札で働く」の例外で、どちらの領域にも無ければ（プレイした、捨てた、ユニットになった）何もしない [rule:spellboost.gone]。
        let mut spellboosts = 0;
        if ability.trigger == Trigger::Spellboosted {
            match self
                .card_in_hand_or_deck(q.controller, q.source)
                .map(|h| h.state.spellboosts)
            {
                Some(n) => spellboosts = n,
                None => return,
            }
        }
        // 働いた能力は対象を聞かない。選択の枠は空のまま。
        // 手札・デッキで働く能力の解決中に積む経過は、種類を問わず持ち主だけが知る [rule:visible.hand-events] [arch:moments.private]。
        let previous = self.moments.set_private_to(in_hand.then_some(q.controller));
        let public_source = self.on_field(q.source) || q.gone.is_some();
        self.record(|| ViewEvent::AbilityFired {
            seat: q.controller,
            source: public_source.then_some(q.source),
            card: q.card,
        });
        let mut ctx = Ctx {
            controller: q.controller,
            source: Some(q.source),
            enhance: 0,
            gauge: None,
            super_evolving: q.super_evolving,
            chosen: vec![Vec::new(); ability.choices.len()],
            chosen_ally_kinds: Vec::new(),
            chosen_cards: Vec::new(),
            chosen_leader: vec![false; ability.choices.len()],
            modes: Vec::new(),
            referents: ReferentGroups::default(),
            subject: q.subject,
            discarded: Vec::new(),
            overflow_cost: 0,
            last_healed: 0,
            this_cost: q.cost,
            rally: None,
            source_card: Some(q.card),
            source_options_used: options_used,
            fused_cost: 0,
            fused_kinds: 0,
            remembered: Vec::new(),
            returned: 0,
            gone: q.gone,
            this_spellboosts: spellboosts,
            settled: ability
                .effect
                .settled()
                .into_iter()
                .map(Settled::address)
                .zip(settled)
                .collect(),
            faith_split: [0; 3],
            destroyed: 0,
            deck_banished: 0,
            fanfare_activated: 0,
            activation_chosen: Vec::new(),
            activation_added: Vec::new(),
            activation_added_at: None,
            source_selector: hand.map(|(group, index)| Selector::Element { group, index }),
            reserve_at: None,
            chosen_groups: Vec::new(),
            added_group: None,
            remembered_at: None,
            last_pick: None,
        };
        // 手札で働く能力の結果は持ち主だけが知る [rule:visible.hand-events] [arch:trace.private]。
        let private = ctx.source_selector.is_some().then_some(q.controller);
        let before = self.history.set_private_to(private);
        self.exec(db, &ability.effect, &mut ctx);
        self.history.set_private_to(before);
        self.collect_deaths(db);
        self.moments.set_private_to(previous);
    }

    /// 起点グループを、積んだ時点の定義の能力の項目に展開して処理待ちの先頭へ戻す [arch:ability.hand-group]。
    /// 展開した項目は [`Game::resolve_queued`] の判定をそのまま通る。
    /// 手札で働く能力は解決の時点で領域を判定するので、前の能力がカードを変身させれば後の能力は働かない [rule:transform.in-hand-new]。
    /// 展開した項目は先頭にあり、グループの能力が積んだ項目は末尾に回るので、それらより先に解決する。
    fn expand_hand_group(&mut self, db: &CardDb, group: HandGroup) {
        let HandGroup {
            controller,
            origin,
            snapshot,
            subject,
            group: queued,
        } = group;
        // 展開した点を記録に積む。
        if let Some(queued) = queued {
            let public = self.hand_public(db, controller, subject);
            self.trace_hand_group_resolved(queued, controller, &origin, public);
        }
        let mut entries = Vec::new();
        for (index, (id, card)) in snapshot.into_iter().enumerate() {
            for (ai, ability) in db.get(card).card_abilities() {
                if !origin.fires(db, ability.trigger) {
                    continue;
                }
                entries.push(QueueItem::Ability(QueueEntry {
                    q: Queued {
                        controller,
                        source: id,
                        card,
                        ability: ai,
                        super_evolving: false,
                        subject,
                        cost: None,
                        gone: None,
                    },
                    on_field: false,
                    options_used: None,
                    settled: origin.settled_for(id, ai),
                    hand: queued.map(|group| (group, index)),
                    in_hand: true,
                }));
            }
        }
        for entry in entries.into_iter().rev() {
            self.queue.push_front(entry);
        }
    }

    /// 働いた能力を処理待ちに入れる。
    /// ただし場のユニットがその能力を失っていれば入れない：`held` のビットがユニットのまだ持つ能力を表し、与えられたテキストは `granted` と一緒に落ちる。
    /// すでに待っている能力は積んだ後にユニットが能力を失っても順番を保つ [rule:resolve.queued-after-silence]。
    pub(crate) fn enqueue(&mut self, db: &CardDb, q: Queued) {
        if let Some(entry) = self.queue_entry(db, q, Vec::new()) {
            self.queue.push_back(QueueItem::Ability(entry));
        }
    }

    /// `q` の処理待ちの項目（ユニットが能力を失っていれば `None`）。
    /// `settled` はそのまま `QueueEntry` の `settled` 欄に書き込まれる。
    pub(crate) fn queue_entry(
        &self,
        db: &CardDb,
        q: Queued,
        settled: Vec<bool>,
    ) -> Option<QueueEntry> {
        if self.abilities_lost(db, q.source, q.card) {
            return None;
        }
        let on_field = self.on_field(q.source);
        Some(QueueEntry {
            q,
            on_field,
            options_used: None,
            settled,
            hand: None,
            in_hand: false,
        })
    }

    /// `id` が場の生きているユニットか、誰かが持っているクレスト。
    pub(super) fn on_field(&self, id: InstanceId) -> bool {
        self.find_unit(id)
            .is_some_and(|(s, i)| !self.player(s).board[i].is_dead())
            || self
                .players
                .iter()
                .any(|p| p.leader_area.crests.iter().any(|c| c.id == id))
    }

    /// `source` の「自分のターン終了時」／「相手のターン終了時」の能力（`trigger`）。印刷のものと、与えられたターン終了時のテキストを返す。
    /// ターン終了を押した時点で、`Effect::settled` の条件と「信仰値を-nして」を払えるかを判定する（「その後、」の後ろのものは除く）。
    /// 判定したら見直さない [rule:turn-end.settled] [rule:turn-end.faith-pay-settled]。
    pub(crate) fn turn_end_entries(
        &self,
        db: &CardDb,
        controller: Seat,
        source: InstanceId,
        card: CardId,
        trigger: Trigger,
    ) -> Vec<QueueEntry> {
        self.own_abilities(db, source, card)
            .into_iter()
            .filter(|&(_, _, own)| granted_fires(own, trigger))
            .filter_map(|(given, ai, _)| {
                let ability = &db.get(given).abilities[usize::from(ai)];
                let mut ctx = self.eval_ctx(controller, 0, false);
                ctx.source = Some(source);
                ctx.source_card = Some(given);
                let settled = ability
                    .effect
                    .settled()
                    .into_iter()
                    .map(|settled| self.eval_settled(db, settled, &ctx))
                    .collect();
                let q = Queued {
                    controller,
                    source,
                    card: given,
                    ability: usize::from(ai),
                    super_evolving: false,
                    subject: None,
                    cost: None,
                    gone: None,
                };
                self.queue_entry(db, q, settled)
            })
            .collect()
    }

    /// 場のユニット `id` で `card` の印刷の能力が切れているか（「能力すべてを失う」）：もうどれも持っていない（[`Unit::held`]）。
    pub(crate) fn abilities_lost(&self, db: &CardDb, id: InstanceId, card: CardId) -> bool {
        self.find_unit(id).is_some_and(|(s, i)| {
            let u = &self.player(s).board[i];
            u.card == card && u.lost_all_abilities(db)
        })
    }

    /// 場のユニット `id` が持つ能力のうち、場で攻撃力か体力が+されたときのもの。
    /// プラスの部分を持つバフ、「ターン終了まで」の攻撃力の上乗せ、進化が該当する [rule:stat-up.evolve] [rule:stat-up.after-effect]。
    pub(super) fn queue_stat_raised(&mut self, db: &CardDb, id: InstanceId) {
        if let Some((seat, i)) = self.find_unit(id) {
            let card = self.player(seat).board[i].card;
            self.queue_triggers(db, seat, id, card, Trigger::StatRaised, false);
        }
    }

    // ----- フォロワーが場を離れた・破壊された・融合した・下げられた・生き残った --

    /// フォロワーが場を離れた場合（(card:10113130)）。
    /// 持ち主のクレスト、場のカード（古い順）、次に手札のカードを積む [rule:leave.ally-left-each]。
    /// 離れたフォロワーはもう場にいないので、自分が離れたことには反応しない。
    pub(super) fn queue_follower_left(&mut self, db: &CardDb, seat: Seat) {
        for (id, card) in self.watchers(seat) {
            self.queue_triggers(db, seat, id, card, Trigger::AllyFollowerLeft, false);
        }
        self.queue_hand_triggers(db, seat, None, None, HandOrigin::AllyFollowerLeft);
    }

    /// 場から消滅したユニットの、消滅したときの誘発を積む [rule:leave.banished-trigger]。
    /// 消えた個体は場にいないので `on_field` は偽になり、能力は解決する。
    /// 印刷された能力と与えられたテキストの両方を読む（[`Unit::abilities`]。[rule:grant.lose-lastword] と同じ扱い）。
    /// 消える直前の姿を能力に持たせる [rule:leave.banished-trigger-timing] [rule:copy.banished]。
    /// 続けて、持ち主の「場の自分のカードが消滅したとき」と、相手の「相手のフォロワーが場から消滅したとき」の見張りを積む [rule:leave.banished-watchers]。
    /// 見張るカード自身はもう場にいないので、同時に消えたときには働かない。
    pub(super) fn queue_banished_from_field(&mut self, db: &CardDb, seat: Seat, gone: &Unit) {
        let form = crate::state::GoneForm {
            card: gone.card,
            evolution: gone.evolution,
            seat,
        };
        for (card, ai, own) in gone.abilities(db) {
            if own == Trigger::BanishedFromField {
                self.enqueue(
                    db,
                    Queued {
                        controller: seat,
                        source: gone.id,
                        card,
                        ability: usize::from(ai),
                        super_evolving: false,
                        subject: None,
                        cost: None,
                        gone: Some(crate::state::GoneUnit { form, unit: None }),
                    },
                );
            }
        }
        self.queue_banished_watchers(db, seat, seat, gone, Trigger::AllyCardBanishedFromField);
        if gone.is_follower() {
            self.queue_banished_watchers(
                db,
                seat.other(),
                seat,
                gone,
                Trigger::EnemyFollowerBanishedFromField,
            );
        }
    }

    /// 場で消滅したカード `gone`（持ち主は `owner`）を見張る `watcher` のクレストと場のカードの `trigger` を、消える直前の姿と一緒に積む [rule:leave.banished-watchers]。
    /// ユニット全体の複製は、コピーを出す能力（(card:11064120) の `Effect::CopyBanishedToBoard`）を持つ `Trigger::EnemyFollowerBanishedFromField` の見張りにだけ持たせる。
    /// ほかの見張りは小さな姿だけ。
    fn queue_banished_watchers(
        &mut self,
        db: &CardDb,
        watcher: Seat,
        owner: Seat,
        gone: &Unit,
        trigger: Trigger,
    ) {
        let whole = trigger == Trigger::EnemyFollowerBanishedFromField;
        for (source, card) in self.watchers(watcher) {
            for (given, ai) in self.firing(db, source, card, trigger) {
                self.enqueue(
                    db,
                    Queued {
                        controller: watcher,
                        source,
                        card: given,
                        ability: usize::from(ai),
                        super_evolving: false,
                        subject: None,
                        cost: None,
                        gone: Some(crate::state::GoneUnit {
                            form: crate::state::GoneForm {
                                card: gone.card,
                                evolution: gone.evolution,
                                seat: owner,
                            },
                            unit: whole.then(|| Box::new(gone.clone())),
                        }),
                    },
                );
            }
        }
    }

    /// 自分の【…】持ちのフォロワーが破壊された場合（(card:10162110)）：破壊されたフォロワーが持っていたキーワードで、持ち主のクレストと場のカードについて判定する。
    pub(super) fn queue_follower_destroyed_with_keyword(
        &mut self,
        db: &CardDb,
        seat: Seat,
        dead: &Unit,
    ) {
        let keywords = dead.keywords;
        for (source, card) in self.watchers(seat) {
            for (given, ai, own) in self.own_abilities(db, source, card) {
                if let Trigger::AllyFollowerDestroyedWithKeyword(kw) = own
                    && keywords.contains(kw)
                {
                    self.enqueue(
                        db,
                        Queued {
                            controller: seat,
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

    /// 「自分が【融合】したとき」（(card:10173210)）：融合した時点にあった持ち主のクレスト（付与された順）と場のカード（古い順）。
    /// 融合したカード自身の「これに【融合】したとき」の後 [rule:fusion.ally-fused]。
    /// 1回の融合の行動は何枚の素材を入れても1回働かせる。
    /// 素材にアミュレットがあればアミュレットを素材にした融合の見張りも積む [rule:fusion.ally-fused-amulet]。
    pub(super) fn queue_ally_fused(&mut self, db: &CardDb, seat: Seat, amulet: bool) {
        for (source, card) in self.watchers(seat) {
            self.queue_triggers(db, seat, source, card, Trigger::AllyFused, false);
            if amulet {
                self.queue_triggers(db, seat, source, card, Trigger::AllyFusedAmulet, false);
            }
        }
    }

    /// 相手のフォロワーの体力に-Xを加えたとき（(card:10314110)）：下げられたユニットの持ち主の相手プレイヤーのクレストと場のカードが働く。
    /// `Target::Entering` は下げられたフォロワーを指す。
    pub(super) fn queue_enemy_life_lowered(&mut self, db: &CardDb, id: InstanceId) {
        let Some((owner, _)) = self.find_unit(id) else {
            return;
        };
        self.queue_watchers(
            db,
            owner.other(),
            Trigger::EnemyFollowerLifeLowered,
            Some(id),
        );
    }

    /// これがダメージを受けたうえで破壊されなかったとき／ダメージを受けた自分のフォロワーが破壊されなかったとき：フォロワーへのダメージと死亡の処理の後に、生き残った `damaged` について積む。
    /// ダメージを受けたカード自身の能力と、持ち主のクレスト・場のカードが働く（(card:10344122)）。
    pub(crate) fn queue_survived_damage(&mut self, db: &CardDb, damaged: &[InstanceId]) {
        for &id in damaged {
            let Some((seat, i)) = self.find_unit(id) else {
                continue;
            };
            if self.player(seat).board[i].is_dead() {
                continue;
            }
            let card = self.player(seat).board[i].card;
            self.queue_triggers(db, seat, id, card, Trigger::SurvivedDamage, false);
            self.queue_watchers(db, seat, Trigger::AllyFollowerSurvivedDamage, Some(id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::CardDef;
    use alloc::string::ToString;

    /// 手札の能力を1つも持たないカードだけのゲーム。
    fn game() -> (CardDb, Game) {
        let mut db = CardDb::new();
        db.insert(CardDef {
            id: CardId::new(1),
            name: "filler".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            ..Default::default()
        });
        let deck = vec![CardId::new(1); 10];
        let game = Game::new(&db, [deck.clone(), deck], 1).expect("a valid deck");
        (db, game)
    }

    /// 適合する能力が無い手札でも起点グループは積まれ、解決で何もせずに消える [arch:ability.hand-group]。
    #[test]
    fn a_group_is_queued_even_when_no_hand_ability_matches() {
        let (db, mut game) = game();
        let before = game.clone();
        game.queue_hand_triggers(&db, Seat::First, None, None, HandOrigin::CardPlayed);
        assert!(
            matches!(game.queue.front(), Some(QueueItem::HandGroup(_))),
            "the group is queued"
        );
        game.drain_queue(&db);
        assert!(
            game.queue.is_empty(),
            "the group disappears without working"
        );
        assert_eq!(game, before);
    }

    /// 手札が空でも起点グループは積まれる [arch:ability.hand-group]。
    #[test]
    fn an_empty_hand_still_queues_a_group() {
        let (db, mut game) = game();
        game.players[Seat::First.index()].hand.clear();
        let before = game.clone();
        game.queue_hand_triggers(&db, Seat::First, None, None, HandOrigin::CardPlayed);
        assert!(
            matches!(game.queue.front(), Some(QueueItem::HandGroup(_))),
            "the group is queued"
        );
        game.drain_queue(&db);
        assert!(game.queue.is_empty());
        assert_eq!(game, before);
    }
}
