//! トリガーの処理待ち：反応する能力を集め、処理待ちに入れ、順に流す。

use crate::random::Halt;
use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::vec;
use alloc::vec::Vec;

use super::{
    AbilityHome, Actor, CardDb, CardDef, CardFilter, CardId, CardKind, Cond, Ctx, DirectSummonKind,
    Effect, FAITH_SOURCE, FaithGain, Game, HandGroup, HandOrigin, HandPublic, Held, InstanceId,
    MAX_BOARD, PlayFacts, QueueEntry, QueueItem, Queued, ReserveCard, ReserveMutation, ReserveZone,
    Seat, Selector, Trigger, Unit, Unseen, WatchCommon, WatchEvent,
};
use crate::card::Keywords;
use crate::effect::{
    Ability, AttackTargetKind, Event, EvolutionKind, EvolutionMethod, Rewrite, TurnSide, Zone,
};
use crate::moments::{KeywordChange, LeaderMarkChange, StatsChange, ViewEvent};
use crate::occurrence::{BoardLeave, Occurrence};
use crate::reserve::try_any;
use crate::state::{Evolution, Faith, LeaderMarks};
use crate::trace::{DrawFilterRef, Narrow};

/// 同じ契機の段の片側。手札 → 信仰 → クレスト → 場のカードの順に積む [rule:resolve.same-trigger-order]。
struct Side<'a> {
    /// 手札・信仰・見張りの持ち主。ターンプレイヤーとの比較にも使う。
    seat: Seat,
    hand: Option<HandGroup>,
    faith: FaithStage,
    watchers: WatchStage<'a>,
}

/// 同じ契機で働く両方の側の能力をまとめる段。積む順は [`Game::queue_stage`] が決める。
struct Stage<'a> {
    sides: [Side<'a>; 2],
}

impl<'a> Stage<'a> {
    /// `seat` と相手プレイヤーの側を持つ空の段を作る。積む順は [`Game::queue_stage`] が決める。
    fn of(seat: Seat) -> Self {
        let side = |seat| Side {
            seat,
            hand: None,
            faith: FaithStage::default(),
            watchers: WatchStage::None,
        };
        Self {
            sides: [side(seat), side(seat.other())],
        }
    }

    fn side(&mut self, seat: Seat) -> &mut Side<'a> {
        if self.sides[0].seat == seat {
            &mut self.sides[0]
        } else {
            debug_assert_eq!(self.sides[1].seat, seat);
            &mut self.sides[1]
        }
    }
}

/// 信仰値を上げる契機と、信仰が得た能力を働かせる契機。
#[derive(Default)]
struct FaithStage {
    active: bool,
    gains: [Option<FaithGain>; 2],
    trigger: Option<WatchEvent>,
}

impl FaithStage {
    fn at() -> Self {
        Self {
            active: true,
            ..Self::default()
        }
    }

    fn gain(&mut self, gain: FaithGain) {
        if let Some(slot) = self.gains.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(gain);
        }
    }

    fn trigger(&mut self, event: WatchEvent) {
        self.trigger = Some(event);
    }
}

/// 誘発の契機と、その契機を見張るカードの範囲。
#[derive(Default)]
enum WatchStage<'a> {
    #[default]
    None,
    /// この側のクレストと場に残っているカード。
    Seat {
        event: WatchEvent,
        skip: Option<InstanceId>,
    },
    /// ターン終了時の能力の項目。条件はターン終了を押した時点で判定済み [rule:turn-end.settled]。
    TurnEnd(Vec<QueueEntry>),
    /// 場で消滅したカード `gone` を見張る能力。消える直前の姿を渡す [rule:leave.banished-watchers]。
    Banished {
        owner: Seat,
        gone: &'a Unit,
        event: WatchEvent,
    },
}

/// 処理待ちの能力を解決する間のぶっとび判定に使う攻撃の情報。
struct AttackKnockback {
    attacker: InstanceId,
    target: Option<InstanceId>,
    opponent: Seat,
    dealt: bool,
}

/// 場で消滅したカードの消滅直前の姿。
#[derive(Clone, Copy)]
enum WatchExtra<'a> {
    None,
    Banished {
        form: crate::state::GoneForm,
        unit: Option<&'a Unit>,
    },
}

/// 見張りの段で、各カードの能力を積むのに共通する情報。
#[derive(Clone, Copy)]
struct WatchCall<'a> {
    controller: Seat,
    event: &'a WatchEvent,
    extra: WatchExtra<'a>,
}

/// `QueueEntry::settled` の各判定結果を `ability` の条件の番地と組にする。
pub(super) fn settled_at(
    ability: &Ability,
    values: Vec<Option<bool>>,
) -> Vec<(usize, Option<bool>)> {
    if values.is_empty() {
        return Vec::new();
    }
    ability
        .settled()
        .into_iter()
        .map(|c| core::ptr::from_ref::<Cond>(c) as usize)
        .zip(values)
        .collect()
}

/// 【直接召喚】を行う `Effect::If` から条件を取り出す。
fn direct_summon_cond(effect: &Effect) -> Option<&Cond> {
    match effect {
        Effect::If(cond, inner) if matches!(**inner, Effect::DirectSummon) => Some(cond),
        _ => None,
    }
}

/// カードが【直接召喚】を持つか。
pub(super) fn has_direct_summon(def: &CardDef) -> bool {
    def.card_abilities()
        .any(|(_, ability)| direct_summon_cond(&ability.effect).is_some())
}

/// 【直接召喚】を持つカードすべて。カードIDの昇順。
pub(crate) fn cards_with_direct_summon(db: &CardDb) -> alloc::sync::Arc<[CardId]> {
    db.iter()
        .filter(|def| has_direct_summon(def))
        .map(|def| def.id)
        .collect()
}

/// `watcher` の側のターン終了の照合。`turn` はターンを終える席。
fn turn_end_watch(watcher: Seat, turn: Seat, common: WatchCommon) -> WatchEvent {
    let mut event = common.event(Event::TurnEnd(TurnSide::Own));
    event.seat = watcher;
    event.turn = Some(turn);
    event
}

impl Game {
    /// ターンプレイヤーの側を先に積む [rule:resolve.side-order]。
    /// 各側では手札 → 信仰 → クレスト → 場のカードの順に積む [rule:resolve.same-trigger-order]。
    /// 信仰の段はリーダーエリアの古い信仰から順に積む [rule:faith.order]。
    /// 信仰ごとに、この契機で上がるなら+1を積み、続けてその信仰が得た能力を積む。
    /// 領域間の順は呼び出し側ではなくここで決める。
    fn queue_stage(&mut self, db: &CardDb, stage: Stage<'_>) {
        let Stage { sides } = stage;
        let [first, second] = sides;
        let sides = if self.active() == Some(second.seat) {
            [second, first]
        } else {
            [first, second]
        };
        // 能力を判定する間も `&self` を借りられるように、処理待ちのキューを一時的に取り出す。
        let mut queue = core::mem::take(&mut self.queue);
        for side in sides {
            self.push_stage_side(&mut queue, db, side);
        }
        self.queue = queue;
    }

    /// 段の片側を、手札 → 信仰 → クレスト → 場のカードの順に積む [rule:resolve.same-trigger-order]。
    /// 手札の起点グループの記録も、処理待ちに積むのと同じ側の順で残す。
    fn push_stage_side(&mut self, queue: &mut VecDeque<QueueItem>, db: &CardDb, side: Side<'_>) {
        let Side {
            seat,
            mut hand,
            faith,
            watchers,
        } = side;
        if let Some(group) = hand.as_mut() {
            self.trace_hand_group(group);
        }
        if let Some(group) = hand {
            queue.push_back(QueueItem::HandGroup(group));
        }
        if faith.active {
            for f in &self.player(seat).leader_area.faiths {
                let raises = db
                    .get(f.source)
                    .faith
                    .is_some_and(|d| faith.gains.iter().flatten().any(|&gain| d.gain == gain));
                if raises {
                    queue.push_back(QueueItem::FaithGain(seat, f.source));
                }
                if let Some(event) = &faith.trigger {
                    self.push_faith_abilities(queue, db, seat, f, event);
                }
            }
        }
        self.push_watch_stage(queue, db, seat, watchers);
    }

    fn push_watch_stage(
        &self,
        queue: &mut VecDeque<QueueItem>,
        db: &CardDb,
        watcher: Seat,
        stage: WatchStage<'_>,
    ) {
        match stage {
            WatchStage::None => {}
            WatchStage::Seat { event, skip } => {
                let call = WatchCall {
                    controller: watcher,
                    event: &event,
                    extra: WatchExtra::None,
                };
                self.push_watched_abilities(queue, db, watcher, skip, call);
            }
            WatchStage::TurnEnd(entries) => {
                queue.extend(entries.into_iter().map(QueueItem::Ability));
            }
            WatchStage::Banished { owner, gone, event } => {
                let extra = WatchExtra::Banished {
                    form: crate::state::GoneForm {
                        card: gone.card,
                        evolution: gone.evolution,
                        seat: owner,
                    },
                    // 消滅直前のユニット全体は、持ち主の相手の見張りにだけ渡す [rule:copy.banished]。
                    unit: (watcher != owner).then_some(gone),
                };
                let call = WatchCall {
                    controller: watcher,
                    event: &event,
                    extra,
                };
                self.push_watched_abilities(queue, db, watcher, None, call);
            }
        }
    }

    fn push_queued(&self, queue: &mut VecDeque<QueueItem>, db: &CardDb, q: Queued) {
        if let Some(entry) = self.queue_entry(db, q) {
            queue.push_back(QueueItem::Ability(entry));
        }
    }

    fn push_watched_abilities(
        &self,
        queue: &mut VecDeque<QueueItem>,
        db: &CardDb,
        seat: Seat,
        skip: Option<InstanceId>,
        call: WatchCall<'_>,
    ) {
        let p = self.player(seat);
        for crest in &p.leader_area.crests {
            if skip != Some(crest.id) {
                self.push_watched_source(queue, db, call, crest.id, crest.card);
            }
        }
        for unit in &p.board {
            if !unit.is_dead() && skip != Some(unit.id) {
                self.push_watched_source(queue, db, call, unit.id, unit.card);
            }
        }
    }

    fn push_watched_source(
        &self,
        queue: &mut VecDeque<QueueItem>,
        db: &CardDb,
        call: WatchCall<'_>,
        source: InstanceId,
        card: CardId,
    ) {
        let WatchCall {
            controller,
            event,
            extra,
        } = call;
        if !self.on_field(source) {
            return;
        }
        self.visit_own_abilities(db, source, card, |given, ai, own| {
            let Some(watch) = own.watch() else {
                return;
            };
            // カード自身の能力は先に積んであるので、見張りから除く [rule:resolve.subject-first]。
            if watch.actor == Actor::This {
                return;
            }
            let ability = &db.get(given).abilities[usize::from(ai)];
            let Some(matched) = own.fires(db, source, controller, ability.home, Zone::FIELD, event)
            else {
                return;
            };
            let gone = match extra {
                WatchExtra::None => None,
                WatchExtra::Banished { form, unit } => Some(crate::state::GoneUnit {
                    form,
                    unit: unit.map(|u| Box::new(u.clone())),
                }),
            };
            let q = Queued {
                controller,
                source,
                card: given,
                ability: usize::from(ai),
                super_evolving: false,
                subject: matched.subject,
                cost: None,
                gone,
            };
            if let Some(entry) = self.queue_entry(db, q) {
                queue.push_back(QueueItem::Ability(entry));
            }
        });
    }

    /// `event` で働く能力だけを、`faith` が得た順に積む [rule:faith.order] [rule:faith.granted-order]。
    fn push_faith_abilities(
        &self,
        queue: &mut VecDeque<QueueItem>,
        db: &CardDb,
        seat: Seat,
        faith: &Faith,
        event: &WatchEvent,
    ) {
        for (card, ability) in faith.texts() {
            let def = &db.get(card).abilities[usize::from(ability)];
            if def.home != AbilityHome::Faith {
                continue;
            }
            let Some(matched) =
                def.trigger
                    .fires(db, FAITH_SOURCE, seat, def.home, Zone::FIELD, event)
            else {
                continue;
            };
            let q = Queued {
                controller: seat,
                source: FAITH_SOURCE,
                card,
                ability: usize::from(ability),
                super_evolving: false,
                subject: matched.subject,
                cost: None,
                gone: None,
            };
            self.push_queued(queue, db, q);
        }
    }

    /// `source` が持つ能力を、一覧を作らず処理順に `visit` に渡す。
    fn visit_own_abilities(
        &self,
        db: &CardDb,
        source: InstanceId,
        card: CardId,
        mut visit: impl FnMut(CardId, u8, Trigger),
    ) {
        if let Some((seat, i)) = self.find_unit(source) {
            let unit = &self.player(seat).board[i];
            if unit.card == card {
                for (given, ai, own) in unit.abilities(db) {
                    visit(given, ai, own);
                }
                return;
            }
            // テストの盤面で別のカードが同じ個体IDを持つことがある。能力を失ったことを表すビットは場のユニットにだけ適用する。
            for (given, ai, own) in Held::ALL.printed(db, card) {
                visit(given, ai, own);
            }
            for (given, ai, own) in unit.granted_abilities(db) {
                visit(given, ai, own);
            }
        } else {
            for (given, ai, own) in Held::ALL.printed(db, card) {
                visit(given, ai, own);
            }
        }
    }

    fn visit_turn_end_entries(
        &self,
        db: &CardDb,
        controller: Seat,
        source: InstanceId,
        card: CardId,
        event: &WatchEvent,
        mut visit: impl FnMut(QueueEntry),
    ) -> Result<(), Unseen> {
        let mut result = Ok(());
        self.visit_own_abilities(db, source, card, |given, ai, own| {
            let ability = &db.get(given).abilities[usize::from(ai)];
            if result.is_err()
                || own
                    .fires(db, source, controller, ability.home, Zone::FIELD, event)
                    .is_none()
            {
                return;
            }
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
            if let Some(entry) = self.queue_entry(db, q) {
                // ターン終了を押した時点で判定できない項目があれば、ターン終了時の処理を始めない [rule:turn-end.settled]。
                if entry.settled.contains(&None) {
                    result = Err(Unseen);
                    return;
                }
                visit(entry);
            }
        });
        result
    }

    /// `seat` のクレストと場のカードが持つ、`turn` のターン終了時の能力の項目（クレスト → 場の順）。
    fn turn_end_entries(
        &self,
        db: &CardDb,
        seat: Seat,
        turn: Seat,
        common: WatchCommon,
    ) -> Result<Vec<QueueEntry>, Unseen> {
        let event = turn_end_watch(seat, turn, common);
        let p = self.player(seat);
        let crests = p.leader_area.crests.iter().map(|c| (c.id, c.card));
        let mut entries = Vec::new();
        for (source, card) in crests.chain(p.board.iter().map(|u| (u.id, u.card))) {
            self.visit_turn_end_entries(db, seat, source, card, &event, |entry| {
                entries.push(entry);
            })?;
        }
        Ok(entries)
    }

    /// `seat` のクレストが、そのプレイヤーのフォロワーの【ファンファーレ】と【エンハンス】を止めるか [rule:play.fanfare-enhance-suppressed]。
    pub(crate) fn follower_fanfare_suppressed(&self, db: &CardDb, seat: Seat) -> bool {
        self.player(seat).leader_area.crests.iter().any(|c| {
            db.get(c.card)
                .rewrites
                .contains(&Rewrite::SuppressFollowerFanfare)
        })
    }

    /// 自分のアミュレットを【アクト】したときに働く能力を積む [rule:in-hand.act] [rule:in-hand.act-crest]。
    /// `amulet` はアクトしたアミュレット（手札の能力はタイプで絞る）。
    /// アクト効果自体でそのアミュレットが壊れる場合でも働く [rule:amulet.act-trigger-self-destroy]。
    pub(super) fn queue_amulet_engaged(&mut self, db: &CardDb, common: WatchCommon) {
        let seat = common.seat;
        let amulet = common.card.expect("an engaged event has a card");
        let group = self.hand_group(
            seat,
            None,
            None,
            HandOrigin::AllyAmuletEngaged {
                card: amulet,
                tribes: common.tribes,
            },
        );
        let event = common.event(Event::Engaged);
        let mut stage = Stage::of(seat);
        stage.side(seat).hand = Some(group);
        stage.side(seat).watchers = WatchStage::Seat { event, skip: None };
        self.queue_stage(db, stage);
    }

    /// 出来事 `event` に反応する `seat` のクレストと場のカードの能力を積む。
    pub(super) fn queue_watchers(&mut self, db: &CardDb, seat: Seat, event: WatchEvent) {
        let mut stage = Stage::of(seat);
        stage.side(seat).watchers = WatchStage::Seat { event, skip: None };
        self.queue_stage(db, stage);
    }

    pub(crate) fn queue_triggers(
        &mut self,
        db: &CardDb,
        controller: Seat,
        source: InstanceId,
        card: CardId,
        event: &WatchEvent,
        super_evolving: bool,
    ) {
        let mut queue = core::mem::take(&mut self.queue);
        self.visit_own_abilities(db, source, card, |given, ai, own| {
            let Some(watch) = own.watch() else {
                return;
            };
            if !matches!(watch.actor, Actor::This | Actor::Nobody) {
                return;
            }
            let ability = &db.get(given).abilities[usize::from(ai)];
            let Some(matched) = own.fires(db, source, controller, ability.home, Zone::FIELD, event)
            else {
                return;
            };
            let q = Queued {
                controller,
                source,
                card: given,
                ability: usize::from(ai),
                super_evolving,
                subject: matched.subject,
                cost: None,
                gone: None,
            };
            if let Some(entry) = self.queue_entry(db, q) {
                queue.push_back(QueueItem::Ability(entry));
            }
        });
        self.queue = queue;
    }

    /// 破壊されたカード（クレストを含む）自身の能力を積む。
    pub(super) fn queue_destroyed_trigger(&mut self, db: &CardDb, event: WatchEvent) {
        let seat = event.seat;
        let id = event.actor().expect("a destroyed event has an actor");
        let card = event.card.expect("a destroyed event has a card");
        self.queue_triggers(db, seat, id, card, &event, false);
    }

    /// `attacker` の【攻撃時】の能力を処理待ちに積む。`engaged` は攻撃されたフォロワー。
    /// リーダーを攻撃したなら `None`。
    pub(crate) fn queue_attack_triggers(
        &mut self,
        db: &CardDb,
        common: WatchCommon,
        engaged: Option<InstanceId>,
    ) {
        let attacker = common.actor().expect("an attack has an attacker");
        if self.find_unit(attacker).is_none() {
            return;
        }
        let seat = common.seat;
        let card = common.card.expect("an attack has a card");
        let target_kind = if engaged.is_some() {
            AttackTargetKind::Follower
        } else {
            AttackTargetKind::Leader
        };
        let mut strike_event = common.event(Event::Attacked {
            target: target_kind,
        });
        strike_event.subject = engaged;
        self.queue_triggers(db, seat, attacker, card, &strike_event, false);
        // 【交戦時】：攻撃した側、守る側の順に積む [rule:combat.clash-order]。リーダーへの攻撃では積まない [rule:combat.clash]。
        if let Some(defender) = engaged {
            self.queue_clash(db, seat, attacker, card, defender);
            if let Some((ds, di)) = self.find_unit(defender) {
                let dcard = self.player(ds).board[di].card;
                self.queue_clash(db, ds, defender, dcard, attacker);
            }
        }
        // 攻撃を見張る能力は、攻撃したフォロワー自身の【攻撃時】より後に積む [rule:crest.attack-order]。
        // リーダーが攻撃された場合は守る側の能力も積む（(card:10474112) など）。
        // 攻撃する側の【攻撃時】と同じく戦闘の前に働く [rule:crest.attacked-by-keyword]。
        if common.kind != Some(CardKind::Follower) {
            return;
        }
        let mut attack_event = common.event(Event::Attacked {
            target: target_kind,
        });
        attack_event.subject = Some(attacker);
        let mut stage = Stage::of(seat);
        stage.side(seat).watchers = WatchStage::Seat {
            event: attack_event,
            skip: None,
        };
        if engaged.is_none() {
            stage.side(seat.other()).watchers = WatchStage::Seat {
                event: attack_event,
                skip: None,
            };
        }
        self.queue_stage(db, stage);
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
        let mut event = WatchEvent::with_actor(Event::Clashed, seat, unit);
        event.subject = Some(other);
        event.set_card(db, card);
        if let Some((s, i)) = self.find_unit(unit) {
            let u = &self.player(s).board[i];
            event.set_unit_state(u.tribes, u.keywords, u.evolution == Evolution::SuperEvolved);
        }
        self.queue_triggers(db, seat, unit, card, &event, false);
    }

    /// `seat` の手札（左から、能力は文面の順）のカードの能力を、1つの起点グループとして処理待ちに積む。
    /// `origin` は手札の誘発を照合する出来事。
    /// `hand` は積む時点の手札のカードのコピー（`None` なら現時点の手札）。適合する能力が無くても、`hand` が空でも積む。
    pub(super) fn queue_hand_triggers(
        &mut self,
        db: &CardDb,
        seat: Seat,
        hand: Option<Vec<(InstanceId, CardId)>>,
        origin: HandOrigin,
    ) {
        let group = self.hand_group(seat, hand, None, origin);
        let mut stage = Stage::of(seat);
        stage.side(seat).hand = Some(group);
        self.queue_stage(db, stage);
    }

    /// 出来事が起きた時点の手札から起点グループを作る。記録は処理待ちに積むときに残す。
    fn hand_group(
        &self,
        seat: Seat,
        hand: Option<Vec<(InstanceId, CardId)>>,
        actor: Option<InstanceId>,
        origin: HandOrigin,
    ) -> HandGroup {
        let snapshot = hand.unwrap_or_else(|| {
            self.player(seat)
                .hand
                .iter()
                .filter_map(ReserveCard::as_hidden_source)
                .collect()
        });
        HandGroup {
            controller: seat,
            origin,
            snapshot,
            actor,
            group: None,
        }
    }

    /// 処理待ちに積む直前に手札の起点グループを記録する。適合する能力がないグループも記録する。
    fn trace_hand_group(&mut self, group: &mut HandGroup) {
        if self.is_sealed() {
            let public = self.hand_public(group.controller);
            let subject = match group.origin {
                HandOrigin::AllyEvolved { .. }
                | HandOrigin::EnemySuperEvolved { .. }
                | HandOrigin::CardEnters { .. } => group.actor,
                // 引いた個体のIDは公開の `subject` に書かない。
                _ => None,
            };
            group.group = self.trace_hand_group_queued(
                group.controller,
                &group.origin,
                &group.snapshot,
                subject,
                public,
            );
        }
    }

    /// 手札で働く能力の条件が読む公開の値。
    fn hand_public(&self, seat: Seat) -> HandPublic {
        let p = self.player(seat);
        HandPublic {
            leader_life: p.life,
            combo: p.combo,
            active: self.active(),
        }
    }

    /// `seat` の手札で働く自分のターン終了時の能力の起点グループを作る [rule:in-hand.turn-end]。
    /// 条件はこの時点で判定し、解決では判定し直さない [rule:turn-end.settled]。
    fn hand_turn_end_group(
        &mut self,
        db: &CardDb,
        seat: Seat,
        common: WatchCommon,
    ) -> Result<HandGroup, Halt> {
        let snapshot: Vec<(InstanceId, CardId)> = self
            .player(seat)
            .hand
            .iter()
            .filter_map(ReserveCard::as_hidden_source)
            .collect();
        let mut settled = Vec::new();
        let turn_end = turn_end_watch(seat, seat, common);
        for &(id, card) in &snapshot {
            let mut ctx = self.eval_ctx(seat, 0, false);
            ctx.source = Some(id);
            ctx.source_card = Some(card);
            for (ai, ability) in db.get(card).card_abilities() {
                if ability
                    .trigger
                    .fires(db, id, seat, ability.home, Zone::HAND, &turn_end)
                    .is_none()
                {
                    continue;
                }
                let values = ability
                    .settled()
                    .into_iter()
                    .map(|c| self.eval_cond(db, c, &ctx))
                    .collect::<Result<_, Unseen>>()?;
                settled.push(((id, ai), values));
            }
        }
        Ok(self.hand_group(
            seat,
            Some(snapshot),
            None,
            HandOrigin::OwnTurnEnd { settled },
        ))
    }

    /// 自分のターン終了時の能力を手札 → 自分のクレスト → 場のカードの順に積む [rule:in-hand.turn-end] [rule:resolve.same-trigger-order]。
    pub(crate) fn queue_own_turn_end_stage(
        &mut self,
        db: &CardDb,
        seat: Seat,
        common: WatchCommon,
    ) -> Result<(), Halt> {
        let group = self.hand_turn_end_group(db, seat, common)?;
        let entries = self.turn_end_entries(db, seat, seat, common)?;
        let mut stage = Stage::of(seat);
        stage.side(seat).hand = Some(group);
        stage.side(seat).watchers = WatchStage::TurnEnd(entries);
        self.queue_stage(db, stage);
        Ok(())
    }

    /// ターンを終えるプレイヤーの相手が持つ「相手のターン終了時」の能力を積む [rule:turn-end.order] [rule:turn-end.enemy-crests]。
    pub(crate) fn queue_opponent_turn_end_stage(
        &mut self,
        db: &CardDb,
        opponent: Seat,
        common: WatchCommon,
    ) -> Result<(), Halt> {
        let entries = self.turn_end_entries(db, opponent, opponent.other(), common)?;
        let mut stage = Stage::of(opponent);
        stage.side(opponent).watchers = WatchStage::TurnEnd(entries);
        self.queue_stage(db, stage);
        Ok(())
    }

    // ----- スペルブースト -----------------------------------------------

    /// `ids` の【スペルブースト時】の能力を、1つの起点グループとして積む。
    /// スナップショットは、積む時点で手札かデッキにあったカード（回数を上げられたカード）。
    /// 解決時に手札にもデッキにもないカードの能力は働かない [rule:in-hand.held-at-resolve]。
    pub(super) fn queue_spellboosted(&mut self, db: &CardDb, seat: Seat, ids: &[InstanceId]) {
        let snapshot: Vec<(InstanceId, CardId)> = ids
            .iter()
            .filter_map(|&id| self.card_in_hand_or_deck(seat, id)?.as_hidden_source())
            .collect();
        self.queue_hand_triggers(db, seat, Some(snapshot), HandOrigin::Spellboosted);
    }

    /// スペルのプレイ時、手札すべてが1回スペルブーストする [rule:spellboost.each-spell]。
    /// `ids` はスペルのプレイ時に残っていた手札の個体ID。スペルの効果で引いたカードはこのブーストを受けない [rule:spellboost.new-cards-not-boosted]。
    /// 回数はこの時点で上がり、【スペルブースト時】の能力は処理待ちで待つ [rule:resolve.queue-order]。
    pub(super) fn spellboost_played_hand(&mut self, db: &CardDb, seat: Seat, ids: &[InstanceId]) {
        // 回数はこの時点で上がり、【スペルブースト時】の能力は処理待ちで待つ [rule:resolve.queue-order]。手札を1つの `Mutate` として積む。
        let at = Selector::Zone {
            seat,
            zone: ReserveZone::Hand,
            filter: Box::new(CardFilter::ANY),
            narrow: Narrow::All,
        };
        let boosted = self.mutate_reserve(db, Some(at), ids, ReserveMutation::AddSpellboosts(1));
        self.queue_spellboosted(db, seat, &boosted);
    }

    /// 自分のフォロワーの進化の段を積む [rule:evolve.ally-evolved-order]。
    /// 自分の手札 → 信仰 → クレスト → 場のカードの順に積む [rule:resolve.same-trigger-order]。
    /// 超進化の場合は相手の手札の能力も積む [rule:evolve.ally-evolved-order]。両方の側はターンプレイヤーの側から積む [rule:resolve.side-order]。
    pub(super) fn queue_evolution_stage(
        &mut self,
        db: &CardDb,
        method: EvolutionMethod,
        common: WatchCommon,
    ) {
        let kind = if common.super_evolved {
            EvolutionKind::SuperEvolved
        } else {
            EvolutionKind::Evolved
        };
        debug_assert!(
            method != EvolutionMethod::Either,
            "an evolution event uses the actual method"
        );
        let seat = common.seat;
        let evolved = common.actor().expect("an evolved event has an actor");
        let event_card = common.card.expect("an evolved event has a card");
        let tribes = common.tribes;
        let keywords = common.keywords;
        let own = self.hand_group(
            seat,
            None,
            Some(evolved),
            HandOrigin::AllyEvolved {
                kind,
                method,
                card: event_card,
                tribes,
                keywords,
            },
        );
        let enemy = common.super_evolved.then(|| {
            self.hand_group(
                seat.other(),
                None,
                Some(evolved),
                HandOrigin::EnemySuperEvolved {
                    kind,
                    method,
                    card: event_card,
                    tribes,
                    keywords,
                },
            )
        });
        let mut faith = FaithStage::at();
        faith.gain(FaithGain::AllyEvolved);
        let mut event = common.event(Event::Evolved { kind, method });
        event.subject = Some(evolved);
        faith.trigger(event);
        let mut stage = Stage::of(seat);
        stage.side(seat).hand = Some(own);
        stage.side(seat).faith = faith;
        stage.side(seat).watchers = WatchStage::Seat { event, skip: None };
        if let Some(enemy) = enemy {
            stage.side(seat.other()).hand = Some(enemy);
        }
        self.queue_stage(db, stage);
    }

    /// 「プレイしたとき」の段を積む [rule:play.stage]。
    /// 手札の能力 → 信仰値の+1と信仰が得た能力 → クレストと場のカードの能力の順 [rule:resolve.same-trigger-order]。
    pub(super) fn queue_play_stage(
        &mut self,
        db: &CardDb,
        common: WatchCommon,
        facts: PlayFacts,
        actor: InstanceId,
        hand: Vec<(InstanceId, CardId)>,
        modes_played: bool,
        skip: Option<InstanceId>,
    ) {
        let seat = common.seat;
        let group = self.hand_group(
            seat,
            Some(hand),
            Some(actor),
            HandOrigin::CardPlayed { played: facts },
        );
        let mut event = common.event(Event::Played);
        event.subject = Some(actor);
        event.keywords = facts.keywords;
        event.cost_changed = facts.cost_changed_follower == Some(true);
        event.enhanced = facts.enhanced;
        event.loot = facts.loot;
        event.same_cost_on_board = facts.same_cost_on_board;
        let mut faith = FaithStage::default();
        if facts.enhanced || modes_played {
            faith.active = true;
            if facts.enhanced {
                faith.gain(FaithGain::EnhancedPlay);
            }
            if modes_played {
                faith.gain(FaithGain::ModePlay);
            }
            if facts.enhanced {
                faith.trigger(event);
            }
        }
        let mut stage = Stage::of(seat);
        stage.side(seat).hand = Some(group);
        stage.side(seat).faith = faith;
        stage.side(seat).watchers = WatchStage::Seat { event, skip };
        self.queue_stage(db, stage);
    }

    /// 両者のリーダー・場のユニット・手札とデッキのカードから、ターンを終えた `seat` を期限とする変更を取り除く [rule:grant.expiry-seat]。
    pub(crate) fn expire_until_end_of_turn(&mut self, db: &CardDb, seat: Seat) {
        for player_seat in [Seat::First, Seat::Second] {
            let marks = &mut self.player_mut(player_seat).leader_marks;
            let held = marks.current(LeaderMarks::NONE);
            marks.end_turn(seat);
            // 期限が来ても永続の印が残る場合は、期限切れを記録しない。
            let marks = held.without(marks.current(LeaderMarks::NONE));
            if marks != LeaderMarks::NONE {
                self.record(|| ViewEvent::LeaderMarksChanged {
                    seat: player_seat,
                    change: LeaderMarkChange::Expired { seat, marks },
                });
            }
        }
        for board_seat in [Seat::First, Seat::Second] {
            for i in 0..self.player(board_seat).board.len() {
                let (id, atk, keywords) = {
                    let u = &mut self.player_mut(board_seat).board[i];
                    let (atk, words) = (u.atk, u.keywords);
                    u.end_atk_turn(seat);
                    u.end_keywords_turn(seat);
                    (u.id, atk - u.atk, words.without(u.keywords))
                };
                if atk != 0 {
                    self.commit_stats_changed(db, id, StatsChange::Expired { seat, atk });
                }
                if keywords != Keywords::NONE {
                    let change = KeywordChange::Expired { seat, keywords };
                    self.commit(Occurrence::KeywordsChanged { unit: id, change });
                }
            }
        }
        // 「ターン終了まで」のコスト変化は、デッキに戻したカードでも保たれ、ターン終了時に戻る [rule:hand-to-deck.keeps] [rule:cost.opponent-hand-until-their-end]。
        // 「相手のターン終了まで」のコスト変化は、そのターンの終わりに戻る（(card:90044310)）。
        // デッキに戻したカードのコスト変化もそのターンの終わりに戻る。
        for card_seat in [Seat::First, Seat::Second] {
            for zone in [ReserveZone::Hand, ReserveZone::Deck] {
                self.mutate_reserve_zone(
                    db,
                    card_seat,
                    zone,
                    CardFilter::ANY,
                    ReserveMutation::Expire { seat },
                );
            }
        }
    }

    /// `seat` が直前に引いた手札のカード `id` の「これを引いたとき」を処理待ちに積む。
    ///
    /// 中身の無い札を引いたとき、その札自身の能力は積まない。
    /// クレストや場のカードの見張りの判定に引いた札の中身が要るなら失敗する。
    pub(crate) fn queue_drawn_triggers(
        &mut self,
        db: &CardDb,
        common: WatchCommon,
    ) -> Result<(), Halt> {
        let seat = common.seat;
        let id = common.actor().expect("a drawn event has an actor");
        // クレストと場のカードが持つ、カードを引いたときに働く能力。「これを引いたとき」の後 [rule:draw.ally-drew]。
        let mut event = common.event(Event::Drawn);
        event.subject = Some(id);
        let hand_group = match common.card {
            Some(card) => Some(self.hand_group(
                seat,
                Some(vec![(id, card)]),
                Some(id),
                HandOrigin::Drawn {
                    card: Some(card),
                    cost: common.cost,
                    keywords: common.keywords,
                },
            )),
            None => {
                if self.watch_asks_about_drawn_card(db, seat, &event) {
                    return Err(Halt::Unseen);
                }
                None
            }
        };
        let mut stage = Stage::of(seat);
        stage.side(seat).hand = hand_group;
        stage.side(seat).watchers = WatchStage::Seat { event, skip: None };
        self.queue_stage(db, stage);
        Ok(())
    }

    /// `seat` のクレストや場のカードに、引いた札の中身を判定に使う見張りがあるか。
    /// `Game::push_watched_abilities` が積む見張りと同じ範囲を調べる。
    fn watch_asks_about_drawn_card(&self, db: &CardDb, seat: Seat, event: &WatchEvent) -> bool {
        let p = self.player(seat);
        let crests = p.leader_area.crests.iter().map(|c| (c.id, c.card));
        let units = p
            .board
            .iter()
            .filter(|u| !u.is_dead())
            .map(|u| (u.id, u.card));
        crests.chain(units).any(|(source, card)| {
            let mut asks = false;
            if self.on_field(source) {
                self.visit_own_abilities(db, source, card, |given, ai, own| {
                    let home = db.get(given).abilities[usize::from(ai)].home;
                    asks |= own.asks_about_card(db, source, seat, home, Zone::FIELD, event);
                });
            }
            asks
        })
    }

    /// `seat` の場に直前に出た `entered` の「…が場に出たとき」の段を積む [rule:play.stage] [rule:resolve.same-trigger-order]。
    /// 出たカードの持ち主の側は、手札（`CardEnters`）→ 信仰の+1（`CardEntered`）→ クレストと場のカード。
    /// 相手の側ではフォロワーの登場を見張る能力だけを積む。両方の側はターンプレイヤーの側から積む [rule:resolve.side-order]。
    /// 手札・クレスト・場のカードの能力は、フォロワーが場に出たときだけ積む。
    /// プレイでも効果でも誘発する。タイプ指定があれば自身を含み、「他の」指定なら自身を除く [rule:play.tribe-enters]。
    pub(super) fn queue_enter_stage(&mut self, db: &CardDb, event: WatchEvent) {
        let follower = event.kind == Some(CardKind::Follower);
        let seat = event.seat;
        let entered = event.actor().expect("an entered event has an actor");
        let entered_card = event.card.expect("an entered event has a card");
        let hand_group = follower.then(|| {
            self.hand_group(
                seat,
                None,
                Some(entered),
                HandOrigin::CardEnters {
                    entered: entered_card,
                    tribes: event.tribes,
                    keywords: event.keywords,
                    super_evolved: event.super_evolved,
                },
            )
        });
        let mut faith = FaithStage::at();
        faith.gain(FaithGain::CardEntered(entered_card));
        let mut stage = Stage::of(seat);
        stage.side(seat).hand = hand_group;
        stage.side(seat).faith = faith;
        if follower {
            let mut event = event;
            event.subject = Some(entered);
            stage.side(seat).watchers = WatchStage::Seat { event, skip: None };
            stage.side(seat.other()).watchers = WatchStage::Seat { event, skip: None };
        }
        self.queue_stage(db, stage);
    }
    /// 処理待ちの項目を順に解決する。解決の途中で積まれたものも含む。
    pub(crate) fn drain_queue(&mut self, db: &CardDb) -> Result<(), Halt> {
        self.drain_queue_until_knockback(db, None)
    }

    /// 攻撃に伴う処理待ちを解決する。
    /// 能力の解決で攻撃対象が死んだら、次の項目を解決する前にぶっとびが働く [rule:evolve.knockout-on-attack] [rule:evolve.knockout-timing]。
    /// ぶっとびは攻撃ごとに一度だけ。記録の有無にかかわらず、攻撃した側と対象の状態から判定する。
    pub(crate) fn drain_attack_queue(
        &mut self,
        db: &CardDb,
        attacker: InstanceId,
        target: Option<InstanceId>,
        opponent: Seat,
    ) -> Result<(), Halt> {
        let mut knockout = AttackKnockback {
            attacker,
            target,
            opponent,
            dealt: false,
        };
        self.drain_queue_until_knockback(db, Some(&mut knockout))
    }

    fn drain_queue_until_knockback(
        &mut self,
        db: &CardDb,
        mut knockout: Option<&mut AttackKnockback>,
    ) -> Result<(), Halt> {
        while let Some(item) = self.queue.pop_front() {
            if self.is_over() {
                self.queue.clear();
                return Ok(());
            }
            let resolved = matches!(&item, QueueItem::Ability(_));
            match item {
                QueueItem::Ability(entry) => self.resolve_queued(db, entry)?,
                QueueItem::HandGroup(group) => self.expand_hand_group(db, group),
                QueueItem::DirectSummon(seat, kind) => self.direct_summon(db, seat, kind)?,
                QueueItem::TurnEndDirectSummon(seat, candidates, due) => {
                    self.direct_summon_settled(db, seat, &candidates, &due)?;
                }
                QueueItem::FaithGain(seat, source) => self.gain_faith(seat, source),
                QueueItem::CrestCountdown(seat, id, card) => {
                    if let Some(event) = self.add_crest_countdown(db, seat, id, card, -1) {
                        self.queue_destroyed_trigger(db, event);
                    }
                }
                QueueItem::UnitCountdown(seat, id) => {
                    let Some((s, i)) = self.find_unit(id) else {
                        continue;
                    };
                    if s != seat || self.player(s).board[i].is_dead() {
                        continue;
                    }
                    self.add_unit_countdown(id, -1);
                    self.collect_deaths(db);
                }
                QueueItem::SigilMerge(seat, id) => self.merge_sigils(db, seat, id),
            }
            if resolved && let Some(knockout) = knockout.as_deref_mut() {
                self.apply_attack_knockback(db, knockout);
            }
            if self.is_over() {
                self.queue.clear();
                return Ok(());
            }
        }
        Ok(())
    }

    /// 攻撃対象が死に、超進化した攻撃側が生きていれば、ぶっとびで相手リーダーにダメージを与える [rule:evolve.knockout-timing]。
    fn apply_attack_knockback(&mut self, db: &CardDb, knockout: &mut AttackKnockback) {
        if knockout.dealt || self.is_over() {
            return;
        }
        let Some(target) = knockout.target else {
            return;
        };
        if self.knockback_happens(knockout.attacker, target) {
            knockout.dealt = true;
            self.damage_leader(db, knockout.opponent, 1);
            self.check_leaders();
        }
    }

    /// デッキのカードが `kind` の【直接召喚】を持ち、その条件を満たすか。
    fn direct_summon_matches(
        &self,
        db: &CardDb,
        card: CardId,
        kind: DirectSummonKind,
        ctx: &Ctx,
    ) -> Result<bool, Unseen> {
        let mut event = WatchEvent::without_actor(
            match kind {
                DirectSummonKind::TurnStart => Event::TurnStart(TurnSide::Own),
                DirectSummonKind::TurnEnd => Event::TurnEnd(TurnSide::Own),
            },
            ctx.controller,
        );
        event.turn = Some(ctx.controller);
        let def = db.get(card);
        try_any(def.card_abilities(), |(_, ability)| {
            let fires = ability
                .trigger
                .fires(
                    db,
                    InstanceId::NONE,
                    ctx.controller,
                    ability.home,
                    Zone::DECK,
                    &event,
                )
                .is_some();
            match direct_summon_cond(&ability.effect) {
                Some(cond) if fires => self.eval_cond(db, cond, ctx),
                _ => Ok(false),
            }
        })
    }

    /// デッキにあれば `kind` の時点で【直接召喚】されるカード。真のデッキは読まない。
    /// 記録にだけ使うので、封をしていなければ空。
    pub(crate) fn due_direct_summons(
        &self,
        db: &CardDb,
        seat: Seat,
        kind: DirectSummonKind,
    ) -> Result<Vec<CardId>, Unseen> {
        let Some(trace) = self.history.get() else {
            return Ok(Vec::new());
        };
        let ctx = self.eval_ctx(seat, 0, false);
        let mut due = Vec::new();
        for &card in trace.direct_summons().iter() {
            if self.direct_summon_matches(db, card, kind, &ctx)? {
                due.push(card);
            }
        }
        Ok(due)
    }

    /// ターン終了ボタンを押した時点で【直接召喚】の条件を満たすデッキのカードを集める [rule:turn-end.settled]。
    pub(crate) fn turn_end_direct_summon_candidates(
        &self,
        db: &CardDb,
        seat: Seat,
    ) -> Result<Vec<(InstanceId, CardId)>, Unseen> {
        let ctx = self.eval_ctx(seat, 0, false);
        let mut found = Vec::new();
        let deck = self.player(seat).deck.iter();
        for (id, card) in deck.filter_map(ReserveCard::as_hidden_source) {
            if self.direct_summon_matches(db, card, DirectSummonKind::TurnEnd, &ctx)? {
                found.push((id, card));
            }
        }
        Ok(found)
    }

    /// 【直接召喚】：デッキから `kind` の条件を満たすカードを1種類につき1枚ずつ出す。場が埋まれば止める [rule:zones.board-overflow-direct-summon]。
    /// 順はランダムで、同名のカードが多いほど選ばれやすい 《用語集:直接召喚》。プレイではないので【ファンファーレ】は働かない。
    pub(crate) fn direct_summon(
        &mut self,
        db: &CardDb,
        seat: Seat,
        kind: DirectSummonKind,
    ) -> Result<(), Halt> {
        let ctx = self.eval_ctx(seat, 0, false);
        let due = self.due_direct_summons(db, seat, kind)?;
        self.direct_summon_with(db, seat, kind, &ctx, None, &due)
    }

    /// ターン終了ボタンを押した時点の候補だけから【直接召喚】する [rule:turn-end.settled]。
    /// 解決時にデッキに残っている候補だけを選ぶ。場の空きは出す時点で確かめる [rule:zones.board-overflow-direct-summon]。
    fn direct_summon_settled(
        &mut self,
        db: &CardDb,
        seat: Seat,
        candidates: &[(InstanceId, CardId)],
        due: &[CardId],
    ) -> Result<(), Halt> {
        let ctx = self.eval_ctx(seat, 0, false);
        // 宣言の後にデッキへ入った・デッキで変身したカードは、条件を満たしても候補にならない。そのときは、出なくてもデッキに無いとは言えない。
        let changed = self
            .history
            .get()
            .is_some_and(|trace| trace.deck_changed_since_turn_end(seat));
        let due = if changed { &[] } else { due };
        self.direct_summon_with(
            db,
            seat,
            DirectSummonKind::TurnEnd,
            &ctx,
            Some(candidates),
            due,
        )
    }

    fn direct_summon_with(
        &mut self,
        db: &CardDb,
        seat: Seat,
        kind: DirectSummonKind,
        ctx: &Ctx,
        settled: Option<&[(InstanceId, CardId)]>,
        due: &[CardId],
    ) -> Result<(), Halt> {
        let mut cards: Vec<CardId> = Vec::new();
        loop {
            if self.player(seat).board.len() >= MAX_BOARD {
                return Ok(());
            }
            let mut pool: Vec<usize> = Vec::new();
            for (i, c) in self.player(seat).deck.iter().enumerate() {
                let Some((id, card)) = c.as_hidden_source() else {
                    continue;
                };
                if cards.contains(&card) {
                    continue;
                }
                let matched = match settled {
                    Some(candidates) => candidates.contains(&(id, card)),
                    None => self.direct_summon_matches(db, card, kind, ctx)?,
                };
                if matched {
                    pool.push(i);
                }
            }
            if pool.is_empty() {
                // 場に空きがあるのに出なかったカードは、デッキに無いと両者に分かる。
                // 1枚出たカードは、同名がデッキに残っていても続けて出ないので、何も分からない。
                for &card in due.iter().filter(|card| !cards.contains(card)) {
                    let filter = CardFilter {
                        card: Some(card),
                        ..CardFilter::ANY
                    };
                    self.commit(Occurrence::DeckLacks {
                        seat,
                        filter: DrawFilterRef::certain(&filter),
                        distinct: false,
                    });
                }
                return Ok(());
            }
            // 【直接召喚】の候補は山札の集まり。中から乱数で1枚選ぶ [fact:deck.draw-random]。
            let Some(mut card) = self.take_deck_card(seat, &pool, false)? else {
                return Ok(());
            };
            let (entered_card, _) = card.seen()?;
            cards.push(entered_card);
            let id = self.alloc_id();
            let old = card.id;
            card.id = id;
            let entered = self.enter_board_from(
                db,
                seat,
                &card,
                BoardLeave {
                    from: ReserveZone::Deck,
                    id: old,
                    known_to: crate::SeatSet::ALL,
                    kinds_known_to: crate::SeatSet::ALL,
                },
            )?;
            let event = entered.event(Event::DirectSummoned);
            self.queue_triggers(db, seat, id, entered_card, &event, false);
        }
    }

    /// 自分の信仰が受けた書き換えによって増える【モード】の選択数。付与された分をすべて足す 《カードQ&A:10354110#1》。
    pub(crate) fn mode_count_bonus(&self, seat: Seat) -> usize {
        self.player(seat)
            .leader_area
            .faiths
            .iter()
            .flat_map(Faith::rewrites)
            .map(|rewrite| match rewrite {
                Rewrite::ModeCountPlus(n) => usize::from(n),
                _ => 0,
            })
            .sum()
    }

    /// 処理待ちの能力の項目を1つ解決する。
    fn resolve_queued(&mut self, db: &CardDb, entry: QueueEntry) -> Result<(), Halt> {
        let QueueEntry {
            mut q,
            on_field,
            settled,
            hand,
            in_hand,
        } = entry;
        let ability = &db.get(q.card).abilities[q.ability];
        // 場を離れたカード（クレストならリーダーエリア）はもう何もしない [rule:resolve.left-field]。
        // たとえば、処理待ちの前の方で破壊されたユニットの【交戦時】。
        if on_field && !self.on_field(q.source) {
            return Ok(());
        }
        // 手札で働く能力と【スペルブースト時】は、処理待ちの間にカードが手札からデッキへ戻っても働く。
        // プレイ・破棄・変身などで本人が手札にもデッキにもなければ働かない [rule:in-hand.held-at-resolve]。
        let mut x_raised = 0;
        if in_hand {
            match self.card_in_hand_or_deck(q.controller, q.source) {
                Some(h) if ability.trigger.is_spellboosted() => {
                    x_raised = h.seen()?.1.x_raised;
                }
                Some(_) => {}
                None => return Ok(()),
            }
        }
        // 働いた能力は対象を聞かない。選択の枠は空のまま。
        // 手札・デッキで働く能力の解決中は、`publish` で両者に知らせる出来事を除き、持ち主だけに知らせる [rule:visible.hand-events]。
        // 捨てられたときの能力も、コストの条件が合わず何も起きなければ持ち主だけに知らせる [rule:discard.idle-hidden]。
        let discarded = matches!(&ability.trigger, Trigger::On(watch) if watch.event == crate::effect::Event::Discarded);
        let idle = discarded && q.cost.is_some_and(|cost| ability.effect.idle_at_cost(cost));
        let previous = self
            .listeners
            .set_private_to((in_hand || idle).then_some(q.controller));
        let public_source = self.on_field(q.source) || q.gone.is_some();
        self.commit(Occurrence::AbilityFired {
            seat: q.controller,
            source: public_source.then_some(q.source),
            card: q.card,
        });
        let gone = q.gone.take();
        let mut ctx = self.queued_ctx(&q, gone);
        ctx.chosen = vec![Vec::new(); ability.choices.len()];
        ctx.chosen_leader = vec![false; ability.choices.len()];
        ctx.this_x_raised = x_raised;
        ctx.settled = settled_at(ability, settled);
        ctx.source_selector = hand.map(|(group, index)| Selector::Element { group, index });
        // 手札で働く能力の結果は持ち主だけが知る [rule:visible.hand-events]。
        let private = ctx.source_selector.is_some().then_some(q.controller);
        let before = self.history.set_private_to(private);
        self.exec_turn(db, &ability.effect, &mut ctx)?;
        self.history.set_private_to(before);
        self.collect_deaths(db);
        // 段の終わりを記録してから公開範囲を戻す。手札の能力では始まりも終わりも持ち主だけが知る。
        self.commit(Occurrence::AbilityEnded {
            seat: q.controller,
            card: q.card,
        });
        self.listeners.set_private_to(previous);
        Ok(())
    }

    /// 起点グループを、積んだ時点の定義の能力の項目に展開して処理待ちの先頭へ戻す。
    /// 展開した項目は [`Game::resolve_queued`] の判定をそのまま通る。
    /// 手札で働く能力は解決の時点で領域を判定するので、前の能力がカードを変身させれば後の能力は働かない [rule:transform.in-hand-new]。
    /// 展開した項目は先頭にあり、グループの能力が積んだ項目は末尾に回るので、それらより先に解決する。
    fn expand_hand_group(&mut self, db: &CardDb, group: HandGroup) {
        let HandGroup {
            controller,
            origin,
            snapshot,
            actor,
            group: queued,
        } = group;
        // 展開した点を記録に積む。
        if let Some(queued) = queued {
            let public = self.hand_public(controller);
            self.trace_hand_group_resolved(queued, controller, &origin, public);
        }
        let ability_subject = actor;
        for (index, (id, card)) in snapshot.into_iter().enumerate().rev() {
            let abilities = &db.get(card).abilities;
            for ai in (0..abilities.len()).rev() {
                let ability = &abilities[ai];
                let source_zone = match origin {
                    HandOrigin::Spellboosted => self
                        .card_zone_in_hand_or_deck(controller, id)
                        .unwrap_or(Zone::HAND),
                    _ => Zone::HAND,
                };
                if ability.home != AbilityHome::Card
                    || !origin.fires(db, id, controller, actor, source_zone, ability.trigger)
                {
                    continue;
                }
                self.queue.push_front(QueueItem::Ability(QueueEntry {
                    q: Queued {
                        controller,
                        source: id,
                        card,
                        ability: ai,
                        super_evolving: false,
                        subject: ability_subject,
                        cost: None,
                        gone: None,
                    },
                    on_field: false,
                    settled: origin.settled_for(id, ai).into_iter().map(Some).collect(),
                    hand: queued.map(|group| (group, index)),
                    in_hand: true,
                }));
            }
        }
    }

    /// 働いた能力を処理待ちに入れる。
    /// ただし場のユニットがその能力を失っていれば入れない：`held` のビットがユニットのまだ持つ能力を表し、与えられたテキストは `granted` と一緒に落ちる。
    /// すでに待っている能力は積んだ後にユニットが能力を失っても順番を保つ [rule:resolve.queued-after-silence]。
    pub(crate) fn enqueue(&mut self, db: &CardDb, q: Queued) {
        if let Some(entry) = self.queue_entry(db, q) {
            self.queue.push_back(QueueItem::Ability(entry));
        }
    }

    /// `q` の処理待ちの項目（ユニットが能力を失っていれば `None`）。
    /// 条件は処理待ちに積む時点の盤面で判定する [rule:resolve.condition-at-event]。
    pub(crate) fn queue_entry(&self, db: &CardDb, q: Queued) -> Option<QueueEntry> {
        if self.abilities_lost(db, q.source, q.card) {
            return None;
        }
        let on_field = self.on_field(q.source);
        let settled = self.settle_at_event(db, &q);
        Some(QueueEntry {
            q,
            on_field,
            settled,
            hand: None,
            in_hand: false,
        })
    }

    /// `Ability::settled` が返す各項目を契機の時点で判定する。見えないカードがあって判定できない項目は `None`。
    fn settle_at_event(&self, db: &CardDb, q: &Queued) -> Vec<Option<bool>> {
        let settled = db.get(q.card).abilities[q.ability].settled();
        if settled.is_empty() {
            return Vec::new();
        }
        let ctx = self.queued_ctx(q, q.gone.clone());
        settled
            .into_iter()
            .map(|c| self.eval_cond(db, c, &ctx).ok())
            .collect()
    }

    /// 処理待ちに積むときと解決するときに、同じ出来事の情報から能力の文脈を作る [rule:resolve.condition-at-event]。
    /// 解決時に `q.gone` を複製せずに済むよう、`gone` は別に渡す。
    pub(super) fn queued_ctx(&self, q: &Queued, gone: Option<crate::state::GoneUnit>) -> Ctx {
        let mut ctx = self.eval_ctx(q.controller, 0, q.super_evolving);
        ctx.source = Some(q.source);
        ctx.source_card = Some(q.card);
        ctx.subject = q.subject;
        ctx.this_cost = q.cost;
        ctx.gone = gone;
        ctx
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

    /// 場のユニット `id` で `card` の印刷の能力が切れているか（「能力すべてを失う」）：もうどれも持っていない（[`Unit::held`]）。
    pub(crate) fn abilities_lost(&self, db: &CardDb, id: InstanceId, card: CardId) -> bool {
        self.find_unit(id).is_some_and(|(s, i)| {
            let u = &self.player(s).board[i];
            u.card == card && u.lost_all_abilities(db)
        })
    }

    /// 場のユニット `id` が持つ能力のうち、場で攻撃力か体力が+されたときのもの。
    /// プラスの部分を持つバフ、「ターン終了まで」の攻撃力の上乗せ、進化が該当する [rule:stat-up.plus] [rule:resolve.queue-order]。
    pub(super) fn queue_stat_raised(&mut self, db: &CardDb, common: WatchCommon) {
        let Some(id) = common.actor() else {
            return;
        };
        if self.find_unit(id).is_none() {
            return;
        }
        let seat = common.seat;
        let card = common.card.expect("a stat-raised event has a card");
        let event = common.event(Event::StatRaised);
        self.queue_triggers(db, seat, id, card, &event, false);
    }

    // ----- フォロワーが場を離れた・破壊された・融合した・下げられた・生き残った --

    /// アミュレットの破壊を見張る段。破壊時点のカードID・種類・タイプ・キーワードで照合する [rule:lastword.destroyed-order]。
    /// 信仰値の+1は持ち主の側でクレストや場の能力より先に積む [rule:faith.amulet-gain-queued] [rule:faith.amulet-gain-before-watchers] [rule:resolve.same-trigger-order]。
    pub(super) fn queue_amulet_destroyed(&mut self, db: &CardDb, event: WatchEvent) {
        let seat = event.seat;
        let mut faith = FaithStage::at();
        faith.gain(FaithGain::AmuletDestroyed);
        let mut stage = Stage::of(seat);
        stage.side(seat).faith = faith;
        stage.side(seat).watchers = WatchStage::Seat { event, skip: None };
        stage.side(seat.other()).watchers = WatchStage::Seat { event, skip: None };
        self.queue_stage(db, stage);
    }

    /// フォロワーが場を離れた場合（(card:10113130)）。
    /// 同じ契機の段を積む [rule:leave.ally-left-each] [rule:resolve.same-trigger-order]。
    /// ラストワードの後 [rule:lastword.destroyed-order]。
    /// 離れたフォロワーはもう場にいないので、自分が離れたことには反応しない。
    pub(super) fn queue_follower_left(&mut self, db: &CardDb, seat: Seat) {
        let group = self.hand_group(seat, None, None, HandOrigin::AllyFollowerLeft);
        let mut event = WatchEvent::without_actor(Event::Left, seat);
        event.kind = Some(CardKind::Follower);
        let mut stage = Stage::of(seat);
        stage.side(seat).hand = Some(group);
        stage.side(seat).watchers = WatchStage::Seat { event, skip: None };
        self.queue_stage(db, stage);
    }

    /// 場から消滅したユニットの、消滅したときの誘発を積む [rule:leave.banished-trigger]。
    /// 消えた個体は場にいないので `on_field` は偽になり、能力は解決する。
    /// 印刷された能力と与えられたテキストの両方を読む（[`Unit::abilities`]。[rule:grant.lose-lastword] と同じ扱い）。
    /// 消える直前の姿を能力に持たせる [rule:resolve.queue-order] [rule:copy.banished]。
    /// カード自身の能力の後に見張りの段を積む [rule:resolve.subject-first]。
    /// 段には持ち主の側の見張りを入れ、フォロワーの消滅なら相手の側の見張りも入れる [rule:leave.banished-watchers] [rule:leave.banished-watchers-enemy]。
    /// 見張るカード自身はもう場にいないので、同時に消えたときには働かない。
    pub(super) fn queue_banished_from_field(
        &mut self,
        db: &CardDb,
        seat: Seat,
        gone: &Unit,
        event: WatchEvent,
    ) {
        let form = crate::state::GoneForm {
            card: gone.card,
            evolution: gone.evolution,
            seat,
        };
        for (card, ai, own) in gone.abilities(db) {
            let ability = &db.get(card).abilities[usize::from(ai)];
            if own
                .fires(db, gone.id, seat, ability.home, Zone::FIELD, &event)
                .is_none()
            {
                continue;
            }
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
        let mut stage = Stage::of(seat);
        stage.side(seat).watchers = WatchStage::Banished {
            owner: seat,
            gone,
            event,
        };
        if gone.is_follower() {
            stage.side(seat.other()).watchers = WatchStage::Banished {
                owner: seat,
                gone,
                event,
            };
        }
        self.queue_stage(db, stage);
    }

    /// 破壊されたフォロワー自身の【ラストワード】に続けて両方の側の見張りを積む [rule:lastword.destroyed-order]。
    /// 照合には破壊時点のカードID・タイプ・キーワードを使う。
    pub(super) fn queue_follower_destroyed(&mut self, db: &CardDb, event: WatchEvent) {
        let seat = event.seat;
        let mut stage = Stage::of(seat);
        stage.side(seat).watchers = WatchStage::Seat { event, skip: None };
        stage.side(seat.other()).watchers = WatchStage::Seat { event, skip: None };
        self.queue_stage(db, stage);
    }

    /// 「自分が【融合】したとき」（(card:10173210)）：融合した時点にあった持ち主のクレスト（付与された順）と場のカード（古い順）。
    /// 融合したカードの能力を実行する前に積む [rule:fusion.ally-fused]。
    /// 1回の融合の行動は何枚の素材を入れても1回働かせる。
    /// 素材にアミュレットがあればアミュレットを素材にした融合の見張りも積む [rule:fusion.ally-fused-amulet]。
    /// 財宝の融合で働く能力も同じ段に積む [rule:play.loot-or-fused]。
    pub(super) fn queue_ally_fused(
        &mut self,
        db: &CardDb,
        common: WatchCommon,
        amulet: bool,
        loot: bool,
    ) {
        let seat = common.seat;
        let mut event = common.event(Event::Fused);
        event.amulet_material = amulet;
        event.loot = loot;
        let mut stage = Stage::of(seat);
        stage.side(seat).watchers = WatchStage::Seat { event, skip: None };
        self.queue_stage(db, stage);
    }

    /// 相手のフォロワーの体力に-Xを加えたとき（(card:10314110)）：下げられたユニットの持ち主の相手プレイヤーのクレストと場のカードが働く。
    /// `Target::Entering` は下げられたフォロワーを指す。
    pub(super) fn queue_enemy_life_lowered(&mut self, db: &CardDb, common: WatchCommon) {
        let Some(id) = common.actor() else {
            return;
        };
        if self.find_unit(id).is_none() {
            return;
        }
        let owner = common.seat;
        let mut event = common.event(Event::LifeLowered);
        event.subject = Some(id);
        self.queue_watchers(db, owner.other(), event);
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
            let (card, kind, tribes, keywords, super_evolved) = {
                let u = &self.player(seat).board[i];
                (
                    u.card,
                    u.kind,
                    u.tribes,
                    u.keywords,
                    u.evolution == Evolution::SuperEvolved,
                )
            };
            let mut event = WatchEvent::with_actor(Event::SurvivedDamage, seat, id);
            event.set_card(db, card);
            event.kind = Some(kind);
            event.set_unit_state(tribes, keywords, super_evolved);
            self.queue_triggers(db, seat, id, card, &event, false);
            let mut watcher_event = event;
            watcher_event.subject = Some(id);
            self.queue_watchers(db, seat, watcher_event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::{CardDef, Keywords};
    use crate::effect::Watch;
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

    fn played_facts() -> PlayFacts {
        PlayFacts {
            card: CardId::new(1),
            enhanced: false,
            loot: false,
            cost_changed_follower: Some(false),
            same_cost_on_board: false,
            keywords: Keywords::NONE,
        }
    }

    /// 適合する能力が無い手札でも起点グループは積まれ、解決で何もせずに消える。
    #[test]
    fn a_group_is_queued_even_when_no_hand_ability_matches() {
        let (db, mut game) = game();
        let before = game.clone();
        game.queue_hand_triggers(
            &db,
            Seat::First,
            None,
            HandOrigin::CardPlayed {
                played: played_facts(),
            },
        );
        assert!(
            matches!(game.queue.front(), Some(QueueItem::HandGroup(_))),
            "the group is queued"
        );
        game.drain_queue(&db).expect("a seen card");
        assert!(
            game.queue.is_empty(),
            "the group disappears without working"
        );
        assert_eq!(game, before);
    }

    /// 手札が空でも起点グループは積まれる。
    #[test]
    fn an_empty_hand_still_queues_a_group() {
        let (db, mut game) = game();
        game.players[Seat::First.index()].hand.clear();
        let before = game.clone();
        game.queue_hand_triggers(
            &db,
            Seat::First,
            None,
            HandOrigin::CardPlayed {
                played: played_facts(),
            },
        );
        assert!(
            matches!(game.queue.front(), Some(QueueItem::HandGroup(_))),
            "the group is queued"
        );
        game.drain_queue(&db).expect("a seen card");
        assert!(game.queue.is_empty());
        assert_eq!(game, before);
    }

    /// ターンプレイヤーの側が先で、各側ではクレストが場のカードより先 [rule:resolve.side-order] [rule:resolve.same-trigger-order]。
    #[test]
    fn a_stage_queues_the_turn_players_side_first_in_field_order() {
        use crate::effect::{Ability, Effect, Watch};
        use crate::state::ReserveCard;
        use alloc::format;
        let mut db = CardDb::new();
        for id in [1, 2] {
            let abilities = if id == 2 {
                vec![Ability::new(
                    Watch::on(Event::Destroyed)
                        .by(Actor::Either)
                        .kind(CardKind::Follower),
                    Effect::Seq(Vec::new()),
                )]
            } else {
                Vec::new()
            };
            db.insert(CardDef {
                id: CardId::new(id),
                name: format!("stage card {id}"),
                kind: CardKind::Follower,
                cost: 1,
                atk: 1,
                life: 1,
                abilities,
                ..Default::default()
            });
        }
        let deck = vec![CardId::new(1); 10];
        let mut game = Game::new(&db, [deck.clone(), deck], 1).expect("a valid deck");
        game.phase = crate::state::Phase::Main(Seat::First);
        let unit = |game: &Game, raw: u32, card: CardId| {
            game.fresh_unit(&db, &ReserveCard::new(InstanceId(raw), card))
                .expect("a seen card")
        };
        let first = unit(&game, 10, CardId::new(2));
        let second = unit(&game, 20, CardId::new(2));
        game.player_mut(Seat::First).board.push(first);
        game.player_mut(Seat::Second).board.push(second);
        game.player_mut(Seat::First)
            .leader_area
            .crests
            .push(crate::state::Crest {
                id: InstanceId(30),
                card: CardId::new(2),
                countdown: None,
                once_used: false,
                options_used: 0,
                seq_step: 0,
            });
        let dead = unit(&game, 40, CardId::new(1));
        let dead_event = WatchEvent::from_stored(
            Event::Destroyed,
            Seat::Second,
            Some(dead.id),
            Some(dead.card),
            Some(dead.kind),
            Some(db.get(dead.card).class),
            dead.tribes,
            dead.keywords,
            None,
            dead.evolution == Evolution::SuperEvolved,
        );
        game.queue_follower_destroyed(&db, dead_event);
        let sources: Vec<InstanceId> = game
            .queue
            .iter()
            .filter_map(|item| match item {
                QueueItem::Ability(entry) => Some(entry.q.source),
                _ => None,
            })
            .collect();
        assert_eq!(
            sources,
            vec![InstanceId(30), InstanceId(10), InstanceId(20)],
            "the turn player's crest and board, then the owner's board"
        );
    }

    /// 手札の起点グループは記録でも処理待ちでもターンプレイヤーの側が先 [rule:resolve.side-order]。
    #[test]
    fn hand_groups_are_traced_and_queued_in_the_same_side_order() {
        let (db, mut game) = game();
        game.phase = crate::state::Phase::Main(Seat::First);
        let start = game.trace().expect("sealed").len();
        let group = |seat, origin| HandGroup {
            controller: seat,
            origin,
            snapshot: Vec::new(),
            actor: None,
            group: None,
        };
        let own = group(
            Seat::Second,
            HandOrigin::AllyEvolved {
                kind: EvolutionKind::Evolved,
                method: EvolutionMethod::Points,
                card: CardId::new(1),
                tribes: crate::card::Tribes::NONE,
                keywords: Keywords::NONE,
            },
        );
        let enemy = group(
            Seat::First,
            HandOrigin::EnemySuperEvolved {
                kind: EvolutionKind::SuperEvolved,
                method: EvolutionMethod::Points,
                card: CardId::new(1),
                tribes: crate::card::Tribes::NONE,
                keywords: Keywords::NONE,
            },
        );
        let mut stage = Stage::of(Seat::Second);
        stage.side(Seat::Second).hand = Some(own);
        stage.side(Seat::First).hand = Some(enemy);
        game.queue_stage(&db, stage);
        let queued: Vec<Seat> = game
            .queue
            .iter()
            .filter_map(|item| match item {
                QueueItem::HandGroup(group) => Some(group.controller),
                _ => None,
            })
            .collect();
        assert_eq!(queued, vec![Seat::First, Seat::Second]);
        let traced: Vec<Seat> = game
            .trace()
            .expect("sealed")
            .events()
            .skip(start)
            .filter_map(|event| match event {
                crate::trace::Event::HandGroupQueued { controller, .. } => Some(*controller),
                _ => None,
            })
            .collect();
        assert_eq!(
            traced, queued,
            "the record follows the same side order as the queue"
        );
    }

    /// 観測した出来事で `actor` の有無が `Event::has_actor` と一致する。
    #[test]
    fn every_created_event_carries_an_actor_iff_has_actor() {
        use crate::action::Action;
        use crate::effect::{Ability, Cond, Effect, Watch};
        use crate::state::ReserveCard;
        use crate::trace::Decided;

        let mut db = CardDb::new();
        db.insert(CardDef {
            id: CardId::new(1),
            name: "follower".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(2),
            name: "amulet".to_string(),
            kind: CardKind::Amulet,
            cost: 1,
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(3),
            name: "crest".to_string(),
            kind: CardKind::Crest,
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(4),
            name: "direct summon".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(
                Watch::on(Event::TurnStart(TurnSide::Own)).at(Zone::DECK),
                Effect::If(Cond::HandCountAtLeast(0), Box::new(Effect::DirectSummon)),
            )],
            ..Default::default()
        });
        let deck: Vec<CardId> = vec![CardId::new(1); 10];

        let _ = crate::effect::test_log::take();
        let seat = Seat::First;
        let mut game = Game::new(&db, [deck.clone(), deck.clone()], 1).expect("a valid deck");
        let unit = |game: &Game, raw: u32, card: CardId| {
            game.fresh_unit(&db, &ReserveCard::new(InstanceId(raw), card))
                .expect("a seen card")
        };

        // 手札で働く誘発の起点（`HandOrigin::fires`）。
        let hand_id = InstanceId(900);
        let origins = [
            (
                HandOrigin::AllyAmuletEngaged {
                    card: CardId::new(2),
                    tribes: crate::card::Tribes::NONE,
                },
                None,
            ),
            (
                HandOrigin::AllyEvolved {
                    kind: EvolutionKind::Evolved,
                    method: EvolutionMethod::Points,
                    card: CardId::new(1),
                    tribes: crate::card::Tribes::NONE,
                    keywords: Keywords::NONE,
                },
                Some(InstanceId(910)),
            ),
            (
                HandOrigin::EnemySuperEvolved {
                    kind: EvolutionKind::SuperEvolved,
                    method: EvolutionMethod::Points,
                    card: CardId::new(1),
                    tribes: crate::card::Tribes::NONE,
                    keywords: Keywords::NONE,
                },
                Some(InstanceId(911)),
            ),
            (
                HandOrigin::CardEnters {
                    entered: CardId::new(1),
                    tribes: crate::card::Tribes::NONE,
                    keywords: Keywords::NONE,
                    super_evolved: false,
                },
                Some(InstanceId(912)),
            ),
            (HandOrigin::AllyFollowerLeft, None),
            (
                HandOrigin::CardPlayed {
                    played: played_facts(),
                },
                Some(InstanceId(913)),
            ),
            (HandOrigin::EarthRite, None),
            (
                HandOrigin::OwnTurnEnd {
                    settled: Vec::new(),
                },
                None,
            ),
            (
                HandOrigin::Drawn {
                    card: None,
                    cost: None,
                    keywords: Keywords::NONE,
                },
                None,
            ),
            (HandOrigin::Spellboosted, None),
        ];
        for (origin, actor) in origins {
            let _ = origin.fires(&db, hand_id, seat, actor, Zone::HAND, Trigger::Fanfare);
        }

        // ドロー、捨てる処理、アクト、融合、回復、クレストの付与、破壊。
        let stored = |seat: Seat, id: Option<InstanceId>, card: CardId| {
            let def = db.get(card);
            WatchCommon::from_stored(
                seat,
                id,
                Some(card),
                Some(def.kind),
                Some(def.class),
                def.tribes,
                Keywords::NONE,
                None,
                false,
            )
        };
        let destroyed = |seat: Seat, u: &Unit| {
            WatchEvent::from_stored(
                Event::Destroyed,
                seat,
                Some(u.id),
                Some(u.card),
                Some(u.kind),
                Some(db.get(u.card).class),
                u.tribes,
                u.keywords,
                None,
                u.evolution == Evolution::SuperEvolved,
            )
        };
        game.player_mut(seat)
            .hand
            .push(ReserveCard::new(hand_id, CardId::new(1)));
        game.queue_drawn_triggers(&db, stored(seat, Some(hand_id), CardId::new(1)))
            .expect("a seen card");
        let mut ctx = game.eval_ctx(seat, 0, false);
        game.discard(&db, &mut ctx, |_| true, |_, _| Decided::Whole)
            .expect("a seen card");
        game.queue_amulet_engaged(&db, stored(seat, None, CardId::new(2)));
        game.queue_ally_fused(
            &db,
            WatchCommon::from_stored(
                seat,
                None,
                None,
                None,
                None,
                crate::card::Tribes::NONE,
                Keywords::NONE,
                None,
                false,
            ),
            false,
            false,
        );
        game.heal_leader(&db, seat, 0);
        game.gain_crest(&db, seat, CardId::new(3));
        game.queue_destroyed_trigger(&db, destroyed(seat, &unit(&game, 920, CardId::new(3))));
        game.queue_amulet_destroyed(&db, destroyed(seat, &unit(&game, 921, CardId::new(2))));

        // 場のユニットの出来事。
        let holder = unit(&game, 930, CardId::new(1));
        game.player_mut(seat).board.push(holder);
        game.queue_stat_raised(&db, stored(seat, Some(InstanceId(930)), CardId::new(1)));
        game.queue_survived_damage(&db, &[InstanceId(930)]);
        game.queue_enemy_life_lowered(&db, stored(seat, Some(InstanceId(930)), CardId::new(1)));
        game.arrive(&db, seat, unit(&game, 931, CardId::new(1)));
        game.after_evolution(
            &db,
            stored(seat, Some(InstanceId(930)), CardId::new(1)),
            EvolutionMethod::Points,
        );
        let facts = played_facts();
        let played = stored(seat, Some(InstanceId(931)), facts.card);
        game.queue_play_stage(&db, played, facts, InstanceId(931), Vec::new(), false, None);
        game.queue_play_stage(
            &db,
            played,
            PlayFacts {
                enhanced: true,
                ..facts
            },
            InstanceId(931),
            Vec::new(),
            false,
            None,
        );
        let attacker = unit(&game, 932, CardId::new(1));
        game.player_mut(seat).board.push(attacker);
        let defender = unit(&game, 933, CardId::new(1));
        game.player_mut(Seat::Second).board.push(defender);
        game.queue_attack_triggers(
            &db,
            stored(seat, Some(InstanceId(932)), CardId::new(1)),
            Some(InstanceId(933)),
        );
        let banished = unit(&game, 950, CardId::new(1));
        let banished_event = WatchEvent::from_stored(
            Event::Banished,
            seat,
            Some(banished.id),
            Some(banished.card),
            Some(banished.kind),
            Some(db.get(banished.card).class),
            banished.tribes,
            banished.keywords,
            None,
            banished.evolution == Evolution::SuperEvolved,
        );
        game.queue_banished_from_field(&db, seat, &banished, banished_event);

        // 【直接召喚】。ターン開始の条件を持つカードをデッキに置く。
        game.player_mut(seat).deck = (0..10)
            .map(|i| ReserveCard::new(InstanceId(1000 + i), CardId::new(4)))
            .collect::<Vec<_>>()
            .into();
        game.direct_summon(&db, seat, DirectSummonKind::TurnStart)
            .expect("a seen card");
        game.turn_end_direct_summon_candidates(&db, seat)
            .expect("a seen card");

        // 破壊されたフォロワーとアミュレット。
        let mut dead_follower = unit(&game, 940, CardId::new(1));
        dead_follower.destroyed = true;
        game.player_mut(seat).board.push(dead_follower);
        let mut dead_amulet = unit(&game, 941, CardId::new(2));
        dead_amulet.destroyed = true;
        game.player_mut(seat).board.push(dead_amulet);
        game.collect_deaths(&db);

        // 場にユニットを置いてからターンを進め、開始と終了を観測する。
        let mut turn_game = Game::new(&db, [deck.clone(), deck], 1).expect("a valid deck");
        turn_game
            .step(&db, Action::Mulligan { swap: 0 })
            .expect("first mulligan");
        turn_game
            .step(&db, Action::Mulligan { swap: 0 })
            .expect("second mulligan");
        let first_unit = unit(&turn_game, 2000, CardId::new(1));
        turn_game.player_mut(Seat::First).board.push(first_unit);
        let second_unit = unit(&turn_game, 2001, CardId::new(1));
        turn_game.player_mut(Seat::Second).board.push(second_unit);
        turn_game.step(&db, Action::EndTurn).expect("end turn");

        let events = crate::effect::test_log::take();
        assert_eq!(
            events.mismatches(),
            0,
            "the creation side sets actor iff Event::has_actor"
        );
        assert!(events.has(Event::Entered));
        assert!(events.has(Event::DirectSummoned));
        assert!(events.has(Event::Played));
        assert!(events.has(Event::Fused));
        assert!(events.has(Event::Evolved {
            kind: EvolutionKind::Either,
            method: EvolutionMethod::Either,
        }));
        assert!(events.has(Event::Attacked {
            target: AttackTargetKind::Either,
        }));
        assert!(events.has(Event::Clashed));
        assert!(events.has(Event::Destroyed));
        assert!(events.has(Event::Left));
        assert!(events.has(Event::Banished));
        assert!(events.has(Event::SurvivedDamage));
        assert!(events.has(Event::LifeLowered));
        assert!(events.has(Event::StatRaised));
        assert!(events.has(Event::LeaderHealed));
        assert!(events.has(Event::Drawn));
        assert!(events.has(Event::Discarded));
        assert!(events.has(Event::Spellboosted));
        assert!(events.has(Event::EarthRite));
        assert!(events.has(Event::Engaged));
        assert!(events.has(Event::CrestGained));
        assert!(events.has(Event::TurnStart(TurnSide::Own)));
        assert!(events.has(Event::TurnEnd(TurnSide::Own)));
    }

    /// 場に出たときに `cond` を判定するフォロワーだけでデッキを組んだゲーム。
    fn game_with_entering_condition(cond: Cond) -> (CardDb, Game) {
        let mut db = CardDb::new();
        db.insert(CardDef {
            id: CardId::new(1),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(
                Watch::on(Event::Entered),
                Effect::If(cond, Box::new(Effect::Seq(Vec::new()))),
            )],
            ..Default::default()
        });
        let deck = vec![CardId::new(1); 10];
        let game = Game::new(&db, [deck.clone(), deck], 1).expect("a valid deck");
        (db, game)
    }

    /// カードIDが1のフォロワーを先手の場に出し、能力を処理待ちに積む。
    fn enter(db: &CardDb, game: &mut Game) {
        let card = ReserveCard::new(InstanceId(1 << 31), CardId::new(1));
        game.enter_board(db, Seat::First, &card)
            .expect("a seen card");
    }

    fn waiting_entry(game: &mut Game) -> &mut QueueEntry {
        game.queue
            .iter_mut()
            .find_map(|item| match item {
                QueueItem::Ability(entry) => Some(entry),
                _ => None,
            })
            .expect("a waiting ability")
    }

    /// 処理待ちの能力の条件の判定結果だけが異なる局面を、等値比較とハッシュで区別する。
    #[test]
    fn a_waiting_entry_condition_distinguishes_positions() {
        let (db, mut game) = game_with_entering_condition(Cond::OwnBoardAtLeast(2));
        enter(&db, &mut game);
        assert_eq!(waiting_entry(&mut game).settled, [Some(false)]);

        let mut other = game.clone();
        waiting_entry(&mut other).settled = vec![Some(true)];
        assert_ne!(game, other);
        assert_ne!(game.state_hash(), other.state_hash());
        assert_ne!(game.state_hash_up_to_ids(), other.state_hash_up_to_ids());
    }

    /// 見えないカードがあって契機の時点で判定できなかった条件は、偽とせずに参照時に `Unseen` を返す。
    #[test]
    fn a_condition_unseen_at_the_event_fails_where_it_is_read() {
        let (db, mut game) = game_with_entering_condition(Cond::DeckHighlander);
        game.players[Seat::First.index()].deck = vec![
            ReserveCard::unseen(InstanceId(900)),
            ReserveCard::unseen(InstanceId(901)),
        ]
        .into();
        enter(&db, &mut game);
        assert_eq!(waiting_entry(&mut game).settled, [None]);
        assert_eq!(game.drain_queue(&db), Err(Halt::Unseen));
    }

    /// 「これを引いたとき」の手札グループの `actor` は引いた個体。
    #[test]
    fn a_drawn_group_keeps_the_drawn_card_as_its_actor() {
        use crate::card::Class;
        use crate::occurrence::{DrawnCard, Occurrence};
        let (db, mut game) = game();
        let drawn = InstanceId(777);
        let occurrence = Occurrence::Drawn {
            seat: Seat::First,
            id: drawn,
            at: 0,
            drawn: DrawnCard::Seen {
                card: CardId::new(1),
                kind: CardKind::Follower,
                class: Class::Neutral,
                tribes: crate::card::Tribes::NONE,
                cost: 1,
                keywords: Keywords::NONE,
            },
            method: crate::trace::DrawMethod::Any,
        };
        let common = WatchCommon::from_occurrence(&occurrence);
        game.queue_drawn_triggers(&db, common).expect("a seen card");
        let Some(QueueItem::HandGroup(group)) = game.queue.front() else {
            panic!("a hand group is queued");
        };
        assert_eq!(group.actor, Some(drawn));
    }
}
