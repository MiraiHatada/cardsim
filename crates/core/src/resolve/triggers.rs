//! トリガーの処理待ち：反応する能力を集め、処理待ちに入れ、順に流す。

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::vec;
use alloc::vec::Vec;

use super::{
    AbilityHome, Actor, CardDb, CardFilter, CardId, CardKind, Ctx, DirectSummonKind, Effect,
    Evolution, FAITH_SOURCE, FaithGain, Game, HandGroup, HandOrigin, HandPublic, Held, InstanceId,
    Keywords, MAX_BOARD, QueueEntry, QueueItem, Queued, ReferentGroups, ReserveMutation,
    ReserveZone, Seat, Selector, Settled, Trigger, Unit, ViewEvent, WatchEvent,
};
use crate::effect::{
    AttackTargetKind, Event, EvolutionKind, EvolutionMethod, Rewrite, TurnSide, Zone,
};
use crate::state::Faith;

/// 同じ契機で働く能力を積むための情報。積む順は [`Game::queue_stage`] が決める [rule:resolve.same-trigger-order]。
#[derive(Default)]
struct Stage<'a> {
    hand: Option<HandGroup>,
    faith: FaithStage,
    watchers: WatchStage<'a>,
    /// 自分の段の後に積む相手の手札の能力（超進化）。
    opponent_hand: Option<HandGroup>,
    /// 自分の手札・信仰・クレスト・場のカードの後に積む相手の能力。
    opponent: WatchStage<'a>,
}

/// 信仰値を上げる契機と、信仰が得た能力を働かせる契機。
#[derive(Default)]
struct FaithStage {
    seat: Option<Seat>,
    gains: [Option<FaithGain>; 2],
    trigger: Option<WatchEvent>,
}

impl FaithStage {
    fn at(seat: Seat) -> Self {
        Self {
            seat: Some(seat),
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

/// 見張るカードの範囲。
#[derive(Clone, Copy, Debug)]
enum WatchSources {
    /// クレストと場。
    Seat(Seat),
    /// 場だけ。
    Board(Seat),
}

/// この段で拾う誘発条件を `Watch::actor` で絞る。
#[derive(Clone, Copy, Debug, Default)]
enum WatchPick {
    /// 見張るカード自身（`Actor::This`）以外の組。
    #[default]
    Others,
    /// 指定の `Actor` だけを拾う。破壊を見張る能力の段を分けるため。
    Only(Actor),
}

impl WatchPick {
    fn accepts(self, actor: Actor) -> bool {
        match self {
            WatchPick::Others => actor != Actor::This,
            WatchPick::Only(wanted) => actor == wanted,
        }
    }
}

/// 誘発の契機と、その契機を見張るカードの範囲。
#[derive(Default, Clone, Copy)]
enum WatchStage<'a> {
    #[default]
    None,
    /// 指定したプレイヤーのクレストと場に残っているカード。
    Seat {
        seat: Seat,
        event: WatchEvent,
        skip: Option<InstanceId>,
        pick: WatchPick,
    },
    /// 指定したプレイヤーの場に残っているカード。クレストは含まない。
    Board { seat: Seat, event: WatchEvent },
    /// ターン終了時の能力。条件はターン終了を押した時点で判定する [rule:turn-end.settled]。
    TurnEnd { seat: Seat, turn: Seat },
    /// 場で消滅したカード `gone` を見張る能力。消える直前の姿を渡す [rule:leave.banished-watchers]。
    Banished {
        watcher: Seat,
        owner: Seat,
        gone: &'a Unit,
        full: bool,
    },
}

/// クレストと場のカードの「プレイしたとき」の能力が働くかを判定するための情報 [rule:play.stage]。
#[derive(Clone, Copy, Debug)]
pub(crate) struct PlayFacts {
    /// プレイした形のカードID。
    pub card: CardId,
    pub kind: CardKind,
    /// 【エンハンス】でプレイした。
    pub enhanced: bool,
    /// 財宝カードをプレイした。
    pub loot: bool,
    /// コストの変わったフォロワーをプレイした。
    pub cost_changed_follower: bool,
    /// 場に同じ元のコストの別のカードがあった。
    pub same_cost_on_board: bool,
    /// プレイしたカードの個体ID（場に出るカードは場でのID、スペルは手札にあったときのID）。
    /// 出来事の本人であり、能力に渡す対象でもある。
    pub actor: InstanceId,
}

impl PlayFacts {
    /// このプレイの出来事。
    fn event(&self, db: &CardDb, seat: Seat) -> WatchEvent {
        let mut event = WatchEvent::with_actor(Event::Played, seat, self.actor);
        event.subject = Some(self.actor);
        event.card = Some(self.card);
        event.kind = Some(self.kind);
        event.tribes = db.get(self.card).tribes;
        event.cost_changed = self.cost_changed_follower;
        event.enhanced = self.enhanced;
        event.loot = self.loot;
        event.same_cost_on_board = self.same_cost_on_board;
        event
    }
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
    pick: WatchPick,
}

impl Game {
    /// 同じ契機で働く能力を手札 → 信仰 → クレスト → 場のカードの順に処理待ちに積む [rule:resolve.same-trigger-order]。
    /// 領域間の順は呼び出し側ではなくここで決める。
    fn queue_stage(&mut self, db: &CardDb, stage: Stage<'_>) {
        let Stage {
            hand,
            faith,
            watchers,
            opponent_hand,
            opponent,
        } = stage;
        // 能力を判定する間も `&self` を借りられるように、処理待ちのキューを一時的に取り出す。
        let mut queue = core::mem::take(&mut self.queue);
        if let Some(group) = hand {
            queue.push_back(QueueItem::HandGroup(group));
        }
        if let Some(seat) = faith.seat {
            for gain in faith.gains.into_iter().flatten() {
                if self.has_faith_gain(db, seat, gain) {
                    queue.push_back(QueueItem::FaithGain(seat, gain));
                }
            }
            if let Some(event) = faith.trigger {
                self.push_faith_abilities(&mut queue, db, seat, &event);
            }
        }
        self.push_watch_stage(&mut queue, db, watchers);
        if let Some(group) = opponent_hand {
            queue.push_back(QueueItem::HandGroup(group));
        }
        self.push_watch_stage(&mut queue, db, opponent);
        self.queue = queue;
    }

    fn has_faith_gain(&self, db: &CardDb, seat: Seat, gain: FaithGain) -> bool {
        self.player(seat)
            .leader_area
            .faiths
            .iter()
            .any(|f| db.get(f.source).faith.is_some_and(|d| d.gain == gain))
    }

    fn push_watch_stage(
        &self,
        queue: &mut VecDeque<QueueItem>,
        db: &CardDb,
        stage: WatchStage<'_>,
    ) {
        match stage {
            WatchStage::None => {}
            WatchStage::Seat {
                seat,
                event,
                skip,
                pick,
            } => {
                let call = WatchCall {
                    controller: seat,
                    event: &event,
                    extra: WatchExtra::None,
                    pick,
                };
                self.push_watched_abilities(queue, db, WatchSources::Seat(seat), skip, call);
            }
            WatchStage::Board { seat, event } => {
                let call = WatchCall {
                    controller: seat,
                    event: &event,
                    extra: WatchExtra::None,
                    pick: WatchPick::Others,
                };
                self.push_watched_abilities(queue, db, WatchSources::Board(seat), None, call);
            }
            WatchStage::TurnEnd { seat, turn } => {
                self.push_turn_end_abilities(queue, db, seat, turn);
            }
            WatchStage::Banished {
                watcher,
                owner,
                gone,
                full,
            } => {
                let mut event = WatchEvent::with_actor(Event::Banished, owner, gone.id);
                event.card = Some(gone.card);
                event.kind = Some(gone.kind);
                event.tribes = gone.tribes(db);
                event.keywords = gone.keywords;
                let extra = WatchExtra::Banished {
                    form: crate::state::GoneForm {
                        card: gone.card,
                        evolution: gone.evolution,
                        seat: owner,
                    },
                    unit: full.then_some(gone),
                };
                let call = WatchCall {
                    controller: watcher,
                    event: &event,
                    extra,
                    pick: WatchPick::Others,
                };
                self.push_watched_abilities(queue, db, WatchSources::Seat(watcher), None, call);
            }
        }
    }

    fn push_queued(&self, queue: &mut VecDeque<QueueItem>, db: &CardDb, q: Queued) {
        if let Some(entry) = self.queue_entry(db, q, Vec::new()) {
            queue.push_back(QueueItem::Ability(entry));
        }
    }

    fn push_watched_abilities(
        &self,
        queue: &mut VecDeque<QueueItem>,
        db: &CardDb,
        sources: WatchSources,
        skip: Option<InstanceId>,
        call: WatchCall<'_>,
    ) {
        match sources {
            WatchSources::Seat(seat) => {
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
            WatchSources::Board(seat) => {
                for unit in &self.player(seat).board {
                    if !unit.is_dead() && skip != Some(unit.id) {
                        self.push_watched_source(queue, db, call, unit.id, unit.card);
                    }
                }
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
            pick,
        } = call;
        if !self.on_field(source) {
            return;
        }
        self.visit_own_abilities(db, source, card, |given, ai, own| {
            let Some(watch) = own.watch() else {
                return;
            };
            if !pick.accepts(watch.actor) {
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
            if let Some(entry) = self.queue_entry(db, q, Vec::new()) {
                queue.push_back(QueueItem::Ability(entry));
            }
        });
    }

    /// リーダーエリアの並びの信仰ごとに、得た順に積む [rule:faith.order] [rule:faith.granted-order]。
    fn push_faith_abilities(
        &self,
        queue: &mut VecDeque<QueueItem>,
        db: &CardDb,
        seat: Seat,
        event: &WatchEvent,
    ) {
        for faith in &self.player(seat).leader_area.faiths {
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
    ) {
        self.visit_own_abilities(db, source, card, |given, ai, own| {
            let ability = &db.get(given).abilities[usize::from(ai)];
            if own
                .fires(db, source, controller, ability.home, Zone::FIELD, event)
                .is_none()
            {
                return;
            }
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
            if let Some(entry) = self.queue_entry(db, q, settled) {
                visit(entry);
            }
        });
    }

    fn push_turn_end_abilities(
        &self,
        queue: &mut VecDeque<QueueItem>,
        db: &CardDb,
        seat: Seat,
        turn: Seat,
    ) {
        let mut event = WatchEvent::without_actor(Event::TurnEnd(TurnSide::Own), seat);
        event.turn = Some(turn);
        let p = self.player(seat);
        for crest in &p.leader_area.crests {
            self.push_turn_end_source(queue, db, seat, crest.id, crest.card, &event);
        }
        for unit in &p.board {
            self.push_turn_end_source(queue, db, seat, unit.id, unit.card, &event);
        }
    }

    fn push_turn_end_source(
        &self,
        queue: &mut VecDeque<QueueItem>,
        db: &CardDb,
        controller: Seat,
        source: InstanceId,
        card: CardId,
        event: &WatchEvent,
    ) {
        self.visit_turn_end_entries(db, controller, source, card, event, |entry| {
            queue.push_back(QueueItem::Ability(entry));
        });
    }

    /// `source` が現時点で持っている能力を `(その能力を持つカード, 能力の番号, 働かせるトリガー)` で返す：場のユニットなら [`Unit::abilities`] を通す。
    /// まだ持っている印刷された能力と、その後に与えられたテキスト `Effect::GrantText` が対象で、この並びが働く順になる [rule:text.granted-after-printed]。
    /// クレストや手札・デッキのカードなら `card` のカード自身の能力すべて（そこでは能力を取り去る効果が無い）。
    pub(super) fn own_abilities(
        &self,
        db: &CardDb,
        source: InstanceId,
        card: CardId,
    ) -> Vec<(CardId, u8, Trigger)> {
        let mut out = Vec::new();
        self.visit_own_abilities(db, source, card, |given, ai, own| {
            out.push((given, ai, own));
        });
        out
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
    pub(super) fn queue_amulet_engaged(&mut self, db: &CardDb, seat: Seat, amulet: CardId) {
        let group = self.hand_group(
            db,
            seat,
            None,
            None,
            None,
            HandOrigin::AllyAmuletEngaged { card: amulet },
        );
        let mut event = WatchEvent::without_actor(Event::Engaged, seat);
        event.card = Some(amulet);
        event.kind = Some(db.get(amulet).kind);
        event.tribes = db.get(amulet).tribes;
        self.queue_stage(
            db,
            Stage {
                hand: Some(group),
                watchers: WatchStage::Seat {
                    seat,
                    event,
                    skip: None,
                    pick: WatchPick::default(),
                },
                ..Stage::default()
            },
        );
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

    /// 出来事 `event` に反応する `seat` のクレストと場のカードの能力を積む。
    pub(super) fn queue_watchers(&mut self, db: &CardDb, seat: Seat, event: WatchEvent) {
        self.queue_stage(
            db,
            Stage {
                watchers: WatchStage::Seat {
                    seat,
                    event,
                    skip: None,
                    pick: WatchPick::default(),
                },
                ..Stage::default()
            },
        );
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
            if let Some(entry) = self.queue_entry(db, q, Vec::new()) {
                queue.push_back(QueueItem::Ability(entry));
            }
        });
        self.queue = queue;
    }

    /// 破壊されたカード（クレストを含む）自身の能力を積む。
    pub(super) fn queue_destroyed_trigger(
        &mut self,
        db: &CardDb,
        seat: Seat,
        id: InstanceId,
        card: CardId,
    ) {
        let mut event = WatchEvent::with_actor(Event::Destroyed, seat, id);
        event.card = Some(card);
        event.kind = Some(db.get(card).kind);
        event.tribes = db.get(card).tribes;
        self.queue_triggers(db, seat, id, card, &event, false);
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
        let mut strike_event = WatchEvent::with_actor(
            Event::Attacked {
                target: if engaged.is_some() {
                    AttackTargetKind::Follower
                } else {
                    AttackTargetKind::Leader
                },
            },
            seat,
            attacker,
        );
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
        let def = db.get(card);
        if def.kind != CardKind::Follower {
            return;
        }
        let tribes = self.player(seat).board[i].tribes(db);
        let keywords = self.player(seat).board[i].keywords;
        let mut attack_event = WatchEvent::with_actor(
            Event::Attacked {
                target: if engaged.is_some() {
                    AttackTargetKind::Follower
                } else {
                    AttackTargetKind::Leader
                },
            },
            seat,
            attacker,
        );
        attack_event.subject = Some(attacker);
        attack_event.card = Some(card);
        attack_event.kind = Some(def.kind);
        attack_event.tribes = tribes;
        attack_event.keywords = keywords;
        let opponent = if engaged.is_none() {
            WatchStage::Seat {
                seat: seat.other(),
                event: attack_event,
                skip: None,
                pick: WatchPick::default(),
            }
        } else {
            WatchStage::None
        };
        self.queue_stage(
            db,
            Stage {
                watchers: WatchStage::Seat {
                    seat,
                    event: attack_event,
                    skip: None,
                    pick: WatchPick::default(),
                },
                opponent,
                ..Stage::default()
            },
        );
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
        event.card = Some(card);
        event.kind = Some(db.get(card).kind);
        self.queue_triggers(db, seat, unit, card, &event, false);
    }

    /// `seat` の手札（左から、能力は文面の順）のカードの能力を、1つの起点グループとして処理待ちに積む。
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
        let group = self.hand_group(db, seat, hand, subject, None, origin);
        self.queue_stage(
            db,
            Stage {
                hand: Some(group),
                ..Stage::default()
            },
        );
    }

    /// 手札の起点グループを作る。
    fn hand_group(
        &mut self,
        db: &CardDb,
        seat: Seat,
        hand: Option<Vec<(InstanceId, CardId)>>,
        subject: Option<InstanceId>,
        actor: Option<InstanceId>,
        origin: HandOrigin,
    ) -> HandGroup {
        let snapshot = hand.unwrap_or_else(|| {
            self.player(seat)
                .hand
                .iter()
                .map(|h| (h.id, h.card))
                .collect()
        });
        // 積んだ点を記録に積む（適合する能力が無いグループも）。
        let group = if self.is_sealed() {
            let public = self.hand_public(db, seat, subject);
            self.trace_hand_group_queued(seat, &origin, &snapshot, subject, public)
        } else {
            None
        };
        HandGroup {
            controller: seat,
            origin,
            snapshot,
            subject,
            actor,
            group,
        }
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

    /// `seat` の手札で働く自分のターン終了時の能力の起点グループを作る [rule:in-hand.turn-end]。
    /// 条件と「信仰値を-nして」を払えるかはこの時点で判定し、解決では判定し直さない [rule:turn-end.settled] [rule:turn-end.faith-pay-settled]。
    fn hand_turn_end_group(&mut self, db: &CardDb, seat: Seat) -> HandGroup {
        let snapshot: Vec<(InstanceId, CardId)> = self
            .player(seat)
            .hand
            .iter()
            .map(|h| (h.id, h.card))
            .collect();
        let mut settled = Vec::new();
        let mut turn_end = WatchEvent::without_actor(Event::TurnEnd(TurnSide::Own), seat);
        turn_end.turn = Some(seat);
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
                    .effect
                    .settled()
                    .into_iter()
                    .map(|settled| self.eval_settled(db, settled, &ctx))
                    .collect();
                settled.push(((id, ai), values));
            }
        }
        self.hand_group(
            db,
            seat,
            Some(snapshot),
            None,
            None,
            HandOrigin::OwnTurnEnd { settled },
        )
    }

    /// 自分のターン終了時の能力を手札 → 自分のクレスト → 場のカードの順に積む [rule:in-hand.turn-end] [rule:resolve.same-trigger-order]。
    pub(crate) fn queue_own_turn_end_stage(&mut self, db: &CardDb, seat: Seat) {
        let group = self.hand_turn_end_group(db, seat);
        self.queue_stage(
            db,
            Stage {
                hand: Some(group),
                watchers: WatchStage::TurnEnd { seat, turn: seat },
                ..Stage::default()
            },
        );
    }

    /// ターンを終えるプレイヤーの相手が持つ「相手のターン終了時」の能力を積む [rule:turn-end.order] [rule:turn-end.enemy-crests]。
    pub(crate) fn queue_opponent_turn_end_stage(&mut self, db: &CardDb, opponent: Seat) {
        self.queue_stage(
            db,
            Stage {
                watchers: WatchStage::TurnEnd {
                    seat: opponent,
                    turn: opponent.other(),
                },
                ..Stage::default()
            },
        );
    }

    // ----- スペルブースト -----------------------------------------------

    /// `ids` の【スペルブースト時】の能力を、1つの起点グループとして積む。
    /// スナップショットは、積む時点で手札かデッキにあったカード（回数を上げられたカード）。
    /// 領域を離れたカードは解決のときに何もしない [rule:spellboost.gone]（デッキでも働く [rule:resolve.queue-order]）。
    pub(super) fn queue_spellboosted(&mut self, db: &CardDb, seat: Seat, ids: &[InstanceId]) {
        let snapshot: Vec<(InstanceId, CardId)> = ids
            .iter()
            .filter_map(|&id| self.card_in_hand_or_deck(seat, id).map(|h| (id, h.card)))
            .collect();
        self.queue_hand_triggers(db, seat, Some(snapshot), None, HandOrigin::Spellboosted);
    }

    /// スペルのプレイ時、手札すべてが1回スペルブーストする [rule:spellboost.definition]。
    /// `hand` はスペルをプレイしたときに取った手札のコピーなので、スペルが後で引いたカードはこのブーストを受けない [rule:spellboost.new-cards-not-boosted]。
    /// 回数はこの時点で上がり、【スペルブースト時】の能力は処理待ちで待つ [rule:resolve.queue-order]。
    pub(super) fn spellboost_played_hand(
        &mut self,
        db: &CardDb,
        seat: Seat,
        hand: &[(InstanceId, CardId)],
    ) {
        // 回数はこの時点で上がり、【スペルブースト時】の能力は処理待ちで待つ [rule:resolve.queue-order]。手札を1つの `Mutate` として積む。
        let ids: Vec<InstanceId> = hand.iter().map(|&(id, _)| id).collect();
        let at = Selector::Zone {
            seat,
            zone: ReserveZone::Hand,
            filter: Box::new(CardFilter::ANY),
        };
        let boosted = self.mutate_reserve(db, Some(at), &ids, ReserveMutation::AddSpellboosts(1));
        self.queue_spellboosted(db, seat, &boosted);
    }

    /// 自分のフォロワーの進化の段を積む [rule:evolve.ally-evolved-order]。
    /// 自分の手札 → 信仰 → クレスト → 場のカードの順に積む [rule:resolve.same-trigger-order]。
    /// 超進化なら、最後に相手の手札の段を積む [rule:evolve.ally-evolved-order]。
    pub(super) fn queue_evolution_stage(
        &mut self,
        db: &CardDb,
        seat: Seat,
        evolved: InstanceId,
        super_evolve: bool,
        method: EvolutionMethod,
    ) {
        let kind = if super_evolve {
            EvolutionKind::SuperEvolved
        } else {
            EvolutionKind::Evolved
        };
        debug_assert!(
            method != EvolutionMethod::Either,
            "an evolution event uses the actual method"
        );
        let own = self.hand_group(
            db,
            seat,
            None,
            Some(evolved),
            Some(evolved),
            HandOrigin::AllyEvolved { kind, method },
        );
        let enemy = super_evolve.then(|| {
            self.hand_group(
                db,
                seat.other(),
                None,
                Some(evolved),
                Some(evolved),
                HandOrigin::EnemySuperEvolved { kind, method },
            )
        });
        let mut faith = FaithStage::at(seat);
        faith.gain(FaithGain::AllyEvolved);
        let unit = self.find_unit(evolved).map(|(s, i)| {
            let u = &self.player(s).board[i];
            (u.card, u.tribes(db))
        });
        let mut event = WatchEvent::with_actor(Event::Evolved { kind, method }, seat, evolved);
        event.subject = Some(evolved);
        event.kind = Some(CardKind::Follower);
        if let Some((card, tribes)) = unit {
            event.card = Some(card);
            event.tribes = tribes;
        }
        faith.trigger(event);
        self.queue_stage(
            db,
            Stage {
                hand: Some(own),
                faith,
                watchers: WatchStage::Seat {
                    seat,
                    event,
                    skip: None,
                    pick: WatchPick::default(),
                },
                opponent_hand: enemy,
                ..Stage::default()
            },
        );
    }

    /// 「プレイしたとき」の段を積む [rule:play.stage]。
    /// 手札の能力 → 信仰値の+1と信仰が得た能力 → クレストと場のカードの能力の順 [rule:resolve.same-trigger-order]。
    pub(super) fn queue_play_stage(
        &mut self,
        db: &CardDb,
        seat: Seat,
        facts: PlayFacts,
        hand: Vec<(InstanceId, CardId)>,
        modes_played: bool,
        skip: Option<InstanceId>,
    ) {
        let group = self.hand_group(
            db,
            seat,
            Some(hand),
            None,
            Some(facts.actor),
            HandOrigin::CardPlayed,
        );
        let mut faith = FaithStage::default();
        if facts.enhanced || modes_played {
            faith.seat = Some(seat);
            if facts.enhanced {
                faith.gain(FaithGain::EnhancedPlay);
            }
            if modes_played {
                faith.gain(FaithGain::ModePlay);
            }
            if facts.enhanced {
                faith.trigger(facts.event(db, seat));
            }
        }
        let event = facts.event(db, seat);
        self.queue_stage(
            db,
            Stage {
                hand: Some(group),
                faith,
                watchers: WatchStage::Seat {
                    seat,
                    event,
                    skip,
                    pick: WatchPick::default(),
                },
                ..Stage::default()
            },
        );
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
        let card = self
            .player(seat)
            .hand
            .iter()
            .find(|h| h.id == id)
            .map(|h| h.card);
        if let Some(card) = card {
            let hand_group = self.hand_group(
                db,
                seat,
                Some(vec![(id, card)]),
                None,
                None,
                HandOrigin::Drawn,
            );
            // クレストと場のカードが持つ、カードを引いたときに働く能力。「これを引いたとき」の後 [rule:draw.ally-drew]。
            let mut event = WatchEvent::with_actor(Event::Drawn, seat, id);
            event.subject = Some(id);
            self.queue_stage(
                db,
                Stage {
                    hand: Some(hand_group),
                    watchers: WatchStage::Seat {
                        seat,
                        event,
                        skip: None,
                        pick: WatchPick::default(),
                    },
                    ..Stage::default()
                },
            );
        }
    }

    /// `seat` の場に直前に出た `entered` の「…が場に出たとき」の段を積む [rule:play.stage] [rule:resolve.same-trigger-order]。
    /// 手札（`CardEnters`）→ 信仰の+1（`CardEntered`）→ クレストと場のカード → 相手の「相手のフォロワーが場に出たとき」。
    /// 手札・クレスト・場のカードの能力は、フォロワーが場に出たときだけ積む。
    /// プレイでも効果でも誘発する。タイプ指定があれば自身を含み、「他の」指定なら自身を除く [rule:play.tribe-enters]。
    pub(super) fn queue_enter_stage(
        &mut self,
        db: &CardDb,
        seat: Seat,
        entered: InstanceId,
        entered_card: CardId,
    ) {
        let entered_tribes = self.find_unit(entered).map(|(s, i)| {
            let u = &self.player(s).board[i];
            (u.kind, u.tribes(db))
        });
        let follower = entered_tribes.is_some_and(|(kind, _)| kind == CardKind::Follower);
        let hand_group = follower.then(|| {
            self.hand_group(
                db,
                seat,
                None,
                Some(entered),
                Some(entered),
                HandOrigin::CardEnters {
                    entered: entered_card,
                },
            )
        });
        let mut faith = FaithStage::at(seat);
        faith.gain(FaithGain::CardEntered(entered_card));
        let (watchers, opponent) = if follower {
            let (kind, tribes) = entered_tribes.expect("a follower entry has a unit");
            let mut event = WatchEvent::with_actor(Event::Entered, seat, entered);
            event.subject = Some(entered);
            event.card = Some(entered_card);
            event.kind = Some(kind);
            event.tribes = tribes;
            let opp = seat.other();
            (
                WatchStage::Seat {
                    seat,
                    event,
                    skip: None,
                    pick: WatchPick::default(),
                },
                WatchStage::Board { seat: opp, event },
            )
        } else {
            (WatchStage::None, WatchStage::None)
        };
        self.queue_stage(
            db,
            Stage {
                hand: hand_group,
                faith,
                watchers,
                opponent,
                ..Stage::default()
            },
        );
    }
    /// 処理待ちの項目を順に解決する。解決の途中で積まれたものも含む。
    pub(crate) fn drain_queue(&mut self, db: &CardDb) {
        self.drain_queue_until_knockback(db, None);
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
    ) {
        let mut knockout = AttackKnockback {
            attacker,
            target,
            opponent,
            dealt: false,
        };
        self.drain_queue_until_knockback(db, Some(&mut knockout));
    }

    fn drain_queue_until_knockback(
        &mut self,
        db: &CardDb,
        mut knockout: Option<&mut AttackKnockback>,
    ) {
        while let Some(item) = self.queue.pop_front() {
            if self.is_over() {
                self.queue.clear();
                return;
            }
            let resolved = matches!(&item, QueueItem::Ability(_));
            match item {
                QueueItem::Ability(entry) => self.resolve_queued(db, entry),
                QueueItem::HandGroup(group) => self.expand_hand_group(db, group),
                QueueItem::DirectSummon(seat, kind) => self.direct_summon(db, seat, kind),
                QueueItem::TurnEndDirectSummon(seat, candidates) => {
                    self.direct_summon_settled(db, seat, &candidates);
                }
                QueueItem::FaithGain(seat, gain) => self.gain_faith(db, seat, gain),
                QueueItem::CrestCountdown(seat, id, card) => {
                    if self.add_crest_countdown(seat, id, card, -1) {
                        self.queue_destroyed_trigger(db, seat, id, card);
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
                self.apply_attack_knockback(knockout);
            }
            if self.is_over() {
                self.queue.clear();
                return;
            }
        }
    }

    /// 攻撃対象が死に、超進化した攻撃側が生きていれば、ぶっとびで相手リーダーにダメージを与える [rule:evolve.knockout-timing]。
    fn apply_attack_knockback(&mut self, knockout: &mut AttackKnockback) {
        if knockout.dealt || self.is_over() {
            return;
        }
        let Some(target) = knockout.target else {
            return;
        };
        let attacker_alive_and_super = self.find_unit(knockout.attacker).is_some_and(|(s, i)| {
            let u = &self.player(s).board[i];
            !u.is_dead() && u.evolution == Evolution::SuperEvolved
        });
        let target_dead = !self
            .find_unit(target)
            .is_some_and(|(s, i)| !self.player(s).board[i].is_dead());
        if attacker_alive_and_super && target_dead {
            knockout.dealt = true;
            self.damage_leader(knockout.opponent, 1);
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
    ) -> bool {
        let mut event = WatchEvent::without_actor(
            match kind {
                DirectSummonKind::TurnStart => Event::TurnStart(TurnSide::Own),
                DirectSummonKind::TurnEnd => Event::TurnEnd(TurnSide::Own),
            },
            ctx.controller,
        );
        event.turn = Some(ctx.controller);
        let def = db.get(card);
        def.card_abilities().any(|(_, ability)| {
            ability
                .trigger
                .fires(
                    db,
                    InstanceId::NONE,
                    ctx.controller,
                    ability.home,
                    Zone::DECK,
                    &event,
                )
                .is_some()
                && match &ability.effect {
                    Effect::If(cond, inner) => {
                        matches!(**inner, Effect::DirectSummon) && self.eval_cond(db, cond, ctx)
                    }
                    _ => false,
                }
        })
    }

    /// ターン終了ボタンを押した時点で【直接召喚】の条件を満たすデッキのカードを集める [rule:turn-end.settled]。
    pub(crate) fn turn_end_direct_summon_candidates(
        &self,
        db: &CardDb,
        seat: Seat,
    ) -> Vec<(InstanceId, CardId)> {
        let ctx = self.eval_ctx(seat, 0, false);
        self.player(seat)
            .deck
            .iter()
            .filter(|c| self.direct_summon_matches(db, c.card, DirectSummonKind::TurnEnd, &ctx))
            .map(|c| (c.id, c.card))
            .collect()
    }

    /// 【直接召喚】：デッキから `kind` の条件を満たすカードを1種類につき1枚ずつ出す。場が埋まれば止める [rule:zones.board-overflow-direct-summon]。
    /// 順はランダムで、同名のカードが多いほど選ばれやすい 《用語集:直接召喚》。プレイではないので【ファンファーレ】は働かない。
    pub(crate) fn direct_summon(&mut self, db: &CardDb, seat: Seat, kind: DirectSummonKind) {
        let ctx = self.eval_ctx(seat, 0, false);
        self.direct_summon_with(db, seat, kind, &ctx, None);
    }

    /// ターン終了ボタンを押した時点の候補だけから【直接召喚】する [rule:turn-end.settled]。
    /// 解決時にデッキに残っている候補だけを選ぶ。場の空きは出す時点で確かめる [rule:zones.board-overflow-direct-summon]。
    fn direct_summon_settled(
        &mut self,
        db: &CardDb,
        seat: Seat,
        candidates: &[(InstanceId, CardId)],
    ) {
        let ctx = self.eval_ctx(seat, 0, false);
        self.direct_summon_with(db, seat, DirectSummonKind::TurnEnd, &ctx, Some(candidates));
    }

    fn direct_summon_with(
        &mut self,
        db: &CardDb,
        seat: Seat,
        kind: DirectSummonKind,
        ctx: &Ctx,
        settled: Option<&[(InstanceId, CardId)]>,
    ) {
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
                        && match settled {
                            Some(candidates) => candidates
                                .iter()
                                .any(|&(id, card)| id == c.id && card == c.card),
                            None => self.direct_summon_matches(db, c.card, kind, ctx),
                        }
                })
                .map(|(i, _)| i)
                .collect();
            if pool.is_empty() {
                return;
            }
            // 【直接召喚】の候補は山札の集まり。中から乱数で1枚選ぶ [fact:deck.draw-random]。
            let Some(mut card) = self.take_deck_card(seat, &pool, false) else {
                return;
            };
            names.push(db.get(card.card).name.as_str());
            let id = self.alloc_id();
            let old = card.id;
            card.id = id;
            let entered_card = card.card;
            self.trace_leave(
                seat,
                crate::LeaveTo::Board(id),
                ReserveZone::Deck,
                &[(old, entered_card)],
                crate::SeatSet::ALL,
                crate::SeatSet::ALL,
            );
            self.enter_board(db, seat, &card);
            let mut event = WatchEvent::with_actor(Event::DirectSummoned, seat, id);
            event.card = Some(entered_card);
            event.kind = Some(db.get(entered_card).kind);
            event.tribes = db.get(entered_card).tribes;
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
    fn resolve_queued(&mut self, db: &CardDb, entry: QueueEntry) {
        let QueueEntry {
            q,
            on_field,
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
        // 手札で働く能力と【スペルブースト時】は、処理待ちの間にカードが手札からデッキへ戻っても働く。
        // 手札にもデッキにも無ければ（プレイした、捨てた、変身した）何もしない [rule:in-hand.must-be-in-hand] [rule:spellboost.gone]。
        let mut spellboosts = 0;
        if in_hand {
            match self.card_in_hand_or_deck(q.controller, q.source) {
                Some(h) if ability.trigger.is_spellboosted() => {
                    spellboosts = h.state.spellboosts;
                }
                Some(_) => {}
                None => return,
            }
        }
        // 働いた能力は対象を聞かない。選択の枠は空のまま。
        // 手札・デッキで働く能力の解決中に積む経過は、種類を問わず持ち主だけが知る [rule:visible.hand-events]。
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
        // 手札で働く能力の結果は持ち主だけが知る [rule:visible.hand-events]。
        let private = ctx.source_selector.is_some().then_some(q.controller);
        let before = self.history.set_private_to(private);
        self.exec(db, &ability.effect, &mut ctx);
        self.history.set_private_to(before);
        self.collect_deaths(db);
        self.moments.set_private_to(previous);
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
            subject,
            actor,
            group: queued,
        } = group;
        // 展開した点を記録に積む。
        if let Some(queued) = queued {
            let public = self.hand_public(db, controller, subject);
            self.trace_hand_group_resolved(queued, controller, &origin, public);
        }
        let ability_subject = match origin {
            HandOrigin::CardPlayed => actor.or(subject),
            _ => subject,
        };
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
                    settled: origin.settled_for(id, ai),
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

    /// 場のユニット `id` で `card` の印刷の能力が切れているか（「能力すべてを失う」）：もうどれも持っていない（[`Unit::held`]）。
    pub(crate) fn abilities_lost(&self, db: &CardDb, id: InstanceId, card: CardId) -> bool {
        self.find_unit(id).is_some_and(|(s, i)| {
            let u = &self.player(s).board[i];
            u.card == card && u.lost_all_abilities(db)
        })
    }

    /// 場のユニット `id` が持つ能力のうち、場で攻撃力か体力が+されたときのもの。
    /// プラスの部分を持つバフ、「ターン終了まで」の攻撃力の上乗せ、進化が該当する [rule:stat-up.evolve] [rule:resolve.queue-order]。
    pub(super) fn queue_stat_raised(&mut self, db: &CardDb, id: InstanceId) {
        if let Some((seat, i)) = self.find_unit(id) {
            let (card, kind, tribes, keywords) = {
                let u = &self.player(seat).board[i];
                (u.card, u.kind, u.tribes(db), u.keywords)
            };
            let mut event = WatchEvent::with_actor(Event::StatRaised, seat, id);
            event.card = Some(card);
            event.kind = Some(kind);
            event.tribes = tribes;
            event.keywords = keywords;
            self.queue_triggers(db, seat, id, card, &event, false);
        }
    }

    // ----- フォロワーが場を離れた・破壊された・融合した・下げられた・生き残った --

    /// 自分のアミュレットの破壊で働く信仰値の+1を、クレストと場のカードの能力より先に積む [rule:faith.amulet-gain-queued] [rule:faith.amulet-gain-before-watchers]。
    pub(super) fn queue_amulet_destroyed(&mut self, db: &CardDb, seat: Seat, id: InstanceId) {
        let mut faith = FaithStage::at(seat);
        faith.gain(FaithGain::AmuletDestroyed);
        let mut event = WatchEvent::with_actor(Event::Destroyed, seat, id);
        event.kind = Some(CardKind::Amulet);
        self.queue_stage(
            db,
            Stage {
                faith,
                watchers: WatchStage::Seat {
                    seat,
                    event,
                    skip: None,
                    pick: WatchPick::Only(Actor::Ally),
                },
                ..Stage::default()
            },
        );
    }

    /// フォロワーが場を離れた場合（(card:10113130)）。
    /// 同じ契機の段を積む [rule:leave.ally-left-each] [rule:resolve.same-trigger-order]。
    /// ラストワードの後 [rule:lastword.destroyed-order]。
    /// 離れたフォロワーはもう場にいないので、自分が離れたことには反応しない。
    pub(super) fn queue_follower_left(&mut self, db: &CardDb, seat: Seat) {
        let group = self.hand_group(db, seat, None, None, None, HandOrigin::AllyFollowerLeft);
        let mut event = WatchEvent::without_actor(Event::Left, seat);
        event.kind = Some(CardKind::Follower);
        self.queue_stage(
            db,
            Stage {
                hand: Some(group),
                watchers: WatchStage::Seat {
                    seat,
                    event,
                    skip: None,
                    pick: WatchPick::default(),
                },
                ..Stage::default()
            },
        );
    }

    /// 場から消滅したユニットの、消滅したときの誘発を積む [rule:leave.banished-trigger]。
    /// 消えた個体は場にいないので `on_field` は偽になり、能力は解決する。
    /// 印刷された能力と与えられたテキストの両方を読む（[`Unit::abilities`]。[rule:grant.lose-lastword] と同じ扱い）。
    /// 消える直前の姿を能力に持たせる [rule:resolve.queue-order] [rule:copy.banished]。
    /// 続けて、持ち主の「場の自分のカードが消滅したとき」と、相手の「相手のフォロワーが場から消滅したとき」の見張りを積む [rule:leave.banished-watchers]。
    /// 見張るカード自身はもう場にいないので、同時に消えたときには働かない。
    pub(super) fn queue_banished_from_field(&mut self, db: &CardDb, seat: Seat, gone: &Unit) {
        let form = crate::state::GoneForm {
            card: gone.card,
            evolution: gone.evolution,
            seat,
        };
        let mut event = WatchEvent::with_actor(Event::Banished, seat, gone.id);
        event.card = Some(gone.card);
        event.kind = Some(gone.kind);
        event.tribes = gone.tribes(db);
        event.keywords = gone.keywords;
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
        self.queue_banished_watchers(db, seat, seat, gone, false);
        if gone.is_follower() {
            self.queue_banished_watchers(db, seat.other(), seat, gone, true);
        }
    }

    /// `owner` のカード `gone` の消滅を見張る `watcher` の能力を積む [rule:leave.banished-watchers]。
    /// 消滅直前の姿を渡す。相手側の見張りには `Effect::CopyBanishedToBoard` のためにユニット全体を渡す。
    fn queue_banished_watchers(
        &mut self,
        db: &CardDb,
        watcher: Seat,
        owner: Seat,
        gone: &Unit,
        full: bool,
    ) {
        self.queue_stage(
            db,
            Stage {
                watchers: WatchStage::Banished {
                    watcher,
                    owner,
                    gone,
                    full,
                },
                ..Stage::default()
            },
        );
    }

    /// 自分の【…】持ちのフォロワーが破壊された場合（(card:10162110)）：破壊されたフォロワーが持っていたキーワードで、持ち主のクレストと場のカードについて判定する。
    pub(super) fn queue_follower_destroyed_with_keyword(
        &mut self,
        db: &CardDb,
        seat: Seat,
        dead: &Unit,
    ) {
        let mut event = WatchEvent::with_actor(Event::Destroyed, seat, dead.id);
        event.card = Some(dead.card);
        event.kind = Some(CardKind::Follower);
        event.tribes = dead.tribes(db);
        event.keywords = dead.keywords;
        self.queue_stage(
            db,
            Stage {
                watchers: WatchStage::Seat {
                    seat,
                    event,
                    skip: None,
                    pick: WatchPick::Only(Actor::Ally),
                },
                ..Stage::default()
            },
        );
    }

    /// 「自分が【融合】したとき」（(card:10173210)）：融合した時点にあった持ち主のクレスト（付与された順）と場のカード（古い順）。
    /// 融合したカードの能力を実行する前に積む [rule:fusion.ally-fused]。
    /// 1回の融合の行動は何枚の素材を入れても1回働かせる。
    /// 素材にアミュレットがあればアミュレットを素材にした融合の見張りも積む [rule:fusion.ally-fused-amulet]。
    /// 財宝の融合で働く能力も同じ段に積む [rule:play.loot-or-fused]。
    pub(super) fn queue_ally_fused(&mut self, db: &CardDb, seat: Seat, amulet: bool, loot: bool) {
        let mut event = WatchEvent::without_actor(Event::Fused, seat);
        event.amulet_material = amulet;
        event.loot = loot;
        self.queue_stage(
            db,
            Stage {
                watchers: WatchStage::Seat {
                    seat,
                    event,
                    skip: None,
                    pick: WatchPick::default(),
                },
                ..Stage::default()
            },
        );
    }

    /// 相手のフォロワーの体力に-Xを加えたとき（(card:10314110)）：下げられたユニットの持ち主の相手プレイヤーのクレストと場のカードが働く。
    /// `Target::Entering` は下げられたフォロワーを指す。
    pub(super) fn queue_enemy_life_lowered(&mut self, db: &CardDb, id: InstanceId) {
        let Some((owner, i)) = self.find_unit(id) else {
            return;
        };
        let (card, kind, tribes, keywords) = {
            let u = &self.player(owner).board[i];
            (u.card, u.kind, u.tribes(db), u.keywords)
        };
        let mut event = WatchEvent::with_actor(Event::LifeLowered, owner, id);
        event.subject = Some(id);
        event.card = Some(card);
        event.kind = Some(kind);
        event.tribes = tribes;
        event.keywords = keywords;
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
            let (card, kind, tribes, keywords) = {
                let u = &self.player(seat).board[i];
                (u.card, u.kind, u.tribes(db), u.keywords)
            };
            let mut event = WatchEvent::with_actor(Event::SurvivedDamage, seat, id);
            event.card = Some(card);
            event.kind = Some(kind);
            event.tribes = tribes;
            event.keywords = keywords;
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

    /// 適合する能力が無い手札でも起点グループは積まれ、解決で何もせずに消える。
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

    /// 手札が空でも起点グループは積まれる。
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

    /// 観測した出来事で `actor` の有無が `Event::has_actor` と一致する。
    #[test]
    fn every_created_event_carries_an_actor_iff_has_actor() {
        use crate::action::Action;
        use crate::effect::{Ability, Cond, Effect, Watch};
        use crate::state::ReserveCard;
        use crate::trace::SeatSet;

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
        };

        // 手札で働く誘発の起点（`HandOrigin::fires`）。
        let hand_id = InstanceId(900);
        let origins = [
            (
                HandOrigin::AllyAmuletEngaged {
                    card: CardId::new(2),
                },
                None,
            ),
            (
                HandOrigin::AllyEvolved {
                    kind: EvolutionKind::Evolved,
                    method: EvolutionMethod::Points,
                },
                Some(InstanceId(910)),
            ),
            (
                HandOrigin::EnemySuperEvolved {
                    kind: EvolutionKind::SuperEvolved,
                    method: EvolutionMethod::Points,
                },
                Some(InstanceId(911)),
            ),
            (
                HandOrigin::CardEnters {
                    entered: CardId::new(1),
                },
                Some(InstanceId(912)),
            ),
            (HandOrigin::AllyFollowerLeft, None),
            (HandOrigin::CardPlayed, Some(InstanceId(913))),
            (HandOrigin::EarthRite, None),
            (
                HandOrigin::OwnTurnEnd {
                    settled: Vec::new(),
                },
                None,
            ),
            (HandOrigin::Drawn, None),
            (HandOrigin::Spellboosted, None),
        ];
        for (origin, actor) in origins {
            let _ = origin.fires(&db, hand_id, seat, actor, Zone::HAND, Trigger::Fanfare);
        }

        // ドロー、捨てる処理、アクト、融合、回復、クレストの付与、破壊。
        game.player_mut(seat)
            .hand
            .push(ReserveCard::new(hand_id, CardId::new(1)));
        game.queue_drawn_triggers(&db, seat, hand_id);
        let mut ctx = game.eval_ctx(seat, 0, false);
        game.discard(&db, &mut ctx, |_| true, SeatSet::ALL);
        game.queue_amulet_engaged(&db, seat, CardId::new(2));
        game.queue_ally_fused(&db, seat, false, false);
        game.heal_leader(&db, seat, 0);
        game.gain_crest(&db, seat, CardId::new(3));
        game.queue_destroyed_trigger(&db, seat, InstanceId(920), CardId::new(3));
        game.queue_amulet_destroyed(&db, seat, InstanceId(921));

        // 場のユニットの出来事。
        let holder = unit(&game, 930, CardId::new(1));
        game.player_mut(seat).board.push(holder);
        game.queue_stat_raised(&db, InstanceId(930));
        game.queue_survived_damage(&db, &[InstanceId(930)]);
        game.queue_enemy_life_lowered(&db, InstanceId(930));
        game.arrive(&db, seat, unit(&game, 931, CardId::new(1)));
        game.after_evolution(
            &db,
            seat,
            InstanceId(930),
            CardId::new(1),
            false,
            EvolutionMethod::Points,
        );
        let facts = PlayFacts {
            card: CardId::new(1),
            kind: CardKind::Follower,
            enhanced: false,
            loot: false,
            cost_changed_follower: false,
            same_cost_on_board: false,
            actor: InstanceId(931),
        };
        game.queue_play_stage(&db, seat, facts, Vec::new(), false, None);
        game.queue_play_stage(
            &db,
            seat,
            PlayFacts {
                enhanced: true,
                ..facts
            },
            Vec::new(),
            false,
            None,
        );
        let attacker = unit(&game, 932, CardId::new(1));
        game.player_mut(seat).board.push(attacker);
        let defender = unit(&game, 933, CardId::new(1));
        game.player_mut(Seat::Second).board.push(defender);
        game.queue_attack_triggers(&db, seat, InstanceId(932), Some(InstanceId(933)));
        game.queue_banished_from_field(&db, seat, &unit(&game, 950, CardId::new(1)));

        // 【直接召喚】。ターン開始の条件を持つカードをデッキに置く。
        game.player_mut(seat).deck = (0..10)
            .map(|i| ReserveCard::new(InstanceId(1000 + i), CardId::new(4)))
            .collect::<Vec<_>>()
            .into();
        game.direct_summon(&db, seat, DirectSummonKind::TurnStart);
        let _ = game.turn_end_direct_summon_candidates(&db, seat);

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
}
