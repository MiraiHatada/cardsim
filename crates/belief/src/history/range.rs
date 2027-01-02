//! 需要が名指す札をどの枠で引けば、使った時の値が公開情報と一致するかを求める。
//!
//! 同じ種類の仮の札を引ける枠に1枚ずつ置き、公開の出来事だけを最初から1回たどる。
//! プレイ時に仮の札ごとに [`check_play`] を呼ぶ。値の計算は [`Replay`] と手札の能力に任せる。
//! 見えない選択が札の値や種類を変えうるときは「分からない」で、範囲に入れる。
//! 判定結果は重みにだけ使う。局面の知識だけから決まり、乱数シードには依存しない。

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec;
use alloc::vec::Vec;

use cardsim_core::{
    CardDb, CardId, DrawMethod, EnterSource, Event, GroupRef, HandOrigin, HandPublic, InstanceId,
    Latent, LeaveTo, PublicPlay, ReserveCard, ReserveMutation, ReserveZone, Seat, SeatSet,
    Selector, Zone,
};

use super::demand::{Analysis, selector_zone};
use crate::check::{CheckReport, check_play};
use crate::hand::option_changes;
use crate::knowledge::{KnowledgeEvent, KnowledgeSource, PlayerKnowledge, Reveal};
use crate::{HandStep, Replay};

/// その枠で引いた札をプレイしたときの判定結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    Fit,
    Unfit,
    /// 見えない選択で値や種類が変わりうる。
    Unknown,
}

/// 引きの枠の番号と、プレイ時の判定結果とコスト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Judged {
    pub slot: usize,
    pub verdict: Verdict,
    pub cost: u8,
}

/// 需要が名指す札のうち、自身の能力を持ち、プレイされた札について枠ごとの判定結果を求める。
pub(super) fn judge(
    db: &CardDb,
    knowledge: &PlayerKnowledge,
    analysis: &Analysis,
) -> BTreeMap<InstanceId, Vec<Judged>> {
    let mut targets: BTreeMap<CardId, BTreeSet<InstanceId>> = BTreeMap::new();
    for demand in &analysis.demands {
        if let Some(name) = demand.name
            && !analysis.born.contains(&name)
            && db.get(demand.kind).card_abilities().next().is_some()
        {
            targets.entry(demand.kind).or_default().insert(name);
        }
    }
    let mut judged = BTreeMap::new();
    for (kind, names) in targets {
        Walk::new(db, knowledge, analysis, kind).run(&names, &mut judged);
    }
    judged
}

/// 同じ種類の仮の札を枠ごとに置いて出来事をたどる。手札とデッキは相手の分だけを持つ。
struct Walk<'a> {
    db: &'a CardDb,
    knowledge: &'a PlayerKnowledge,
    analysis: &'a Analysis,
    opp: Seat,
    kind: CardId,
    replay: Replay<'a>,
    /// 仮の札を置いた枠の番号と個体ID。
    probes: Vec<(usize, InstanceId)>,
    next_id: u32,
    next_group: u32,
    /// 次に見える引きの番号（`Analysis::slots` の番号）。
    drawn_next: usize,
    /// 次に手札に入る初期の隠れた札の番号。
    initial_next: usize,
    /// 直前の引きで手札に加わった仮の札。
    drawn: Vec<InstanceId>,
    /// 見えない選択で作ったまとまりと、選んだ領域。
    hidden_picks: BTreeMap<GroupRef, ReserveZone>,
    unknown: BTreeSet<InstanceId>,
    unfit: BTreeSet<InstanceId>,
}

impl<'a> Walk<'a> {
    fn new(
        db: &'a CardDb,
        knowledge: &'a PlayerKnowledge,
        analysis: &'a Analysis,
        kind: CardId,
    ) -> Self {
        let mut walk = Self {
            db,
            knowledge,
            analysis,
            opp: knowledge.seat().other(),
            kind,
            replay: Replay::new(db, &[]),
            probes: Vec::new(),
            next_id: analysis.next_synth,
            next_group: 0,
            drawn_next: 0,
            initial_next: 0,
            drawn: Vec::new(),
            hidden_picks: BTreeMap::new(),
            unknown: BTreeSet::new(),
            unfit: BTreeSet::new(),
        };
        walk.place_deck_probes();
        walk
    }

    fn fresh(&mut self) -> InstanceId {
        let id = InstanceId(self.next_id);
        self.next_id += 1;
        id
    }

    fn lat<T>(truth: T) -> Latent<T> {
        Latent::new(truth, SeatSet::ALL)
    }

    /// 出来事を適用できなければ、仮の札の判定を「分からない」にする。
    fn apply(&mut self, event: &Event) {
        if self.replay.apply(event).is_err() {
            self.unknown.extend(self.probes.iter().map(|&(_, id)| id));
        }
    }

    fn enter(&mut self, zone: ReserveZone, source: EnterSource, cards: Vec<InstanceId>) {
        let at = self.zone_len(zone);
        self.next_group += 1;
        let group = GroupRef::private(self.opp, u32::MAX - self.next_group);
        self.apply(&Event::Enter {
            group,
            seat: self.opp,
            zone,
            at,
            source,
            cards: Self::lat(cards),
        });
    }

    fn zone_len(&self, zone: ReserveZone) -> usize {
        let reserve = &self.replay.reserves()[self.opp.index()];
        match zone {
            ReserveZone::Hand => reserve.hand.len(),
            ReserveZone::Deck => reserve.deck.len(),
        }
    }

    fn card(&self, id: InstanceId) -> Option<(ReserveZone, &ReserveCard)> {
        self.replay.reserves()[self.opp.index()].get(id)
    }

    fn probe_ids(&self) -> Vec<InstanceId> {
        self.probes.iter().map(|&(_, id)| id).collect()
    }

    /// `zone` にある仮の札の判定を「分からない」にする。
    fn blur(&mut self, zone: ReserveZone) {
        let ids: Vec<InstanceId> = self
            .probe_ids()
            .into_iter()
            .filter(|&id| self.card(id).is_some_and(|(z, _)| z == zone))
            .collect();
        self.unknown.extend(ids);
    }

    /// 引きの枠ごとに、引ける札をデッキに置く。
    fn place_deck_probes(&mut self) {
        let initial = self.analysis.hidden_initial_hand.len();
        let window =
            self.analysis
                .use_window(self.db, self.db.get(self.kind), 0, initial, usize::MAX);
        for slot in window.iter() {
            let id = self.fresh();
            self.probes.push((slot, id));
            self.enter(
                ReserveZone::Deck,
                EnterSource::Generated { card: self.kind },
                vec![id],
            );
        }
    }

    fn probe_at(&self, slot: usize) -> Option<InstanceId> {
        self.probes
            .iter()
            .find(|&&(s, _)| s == slot)
            .map(|&(_, id)| id)
    }

    fn run(mut self, names: &BTreeSet<InstanceId>, out: &mut BTreeMap<InstanceId, Vec<Judged>>) {
        let knowledge = self.knowledge;
        for (at, event) in knowledge.events().iter().enumerate() {
            if let KnowledgeEvent::Leave {
                seat,
                to: LeaveTo::Played,
                played: Some(played),
                cards: Reveal::Known(cards),
                kinds: Reveal::Known(kinds),
                ..
            } = event
                && *seat == self.opp
            {
                if let Some(name) = cards.first().filter(|&name| names.contains(name)) {
                    out.insert(*name, self.judged(played, at));
                }
                self.play(kinds);
            }
            self.step(event);
        }
    }

    /// 現時点で仮の札をプレイした場合の判定結果。
    fn judged(&self, played: &PublicPlay, at: usize) -> Vec<Judged> {
        self.probes
            .iter()
            .filter_map(|&(slot, id)| {
                let (zone, card) = self.card(id)?;
                (zone == ReserveZone::Hand).then_some((slot, id, card))
            })
            .map(|(slot, id, card)| {
                let verdict = if self.unfit.contains(&id) {
                    Verdict::Unfit
                } else if self.unknown.contains(&id) {
                    Verdict::Unknown
                } else {
                    let mut report = CheckReport::default();
                    check_play(self.db, card, played, at, &mut report);
                    if report.passed() {
                        Verdict::Fit
                    } else {
                        Verdict::Unfit
                    }
                };
                Judged {
                    slot,
                    verdict,
                    cost: card.cost(self.db.get(card.card())),
                }
            })
            .collect()
    }

    /// 手札の能力がプレイ時の手札を参照できるように、相手のプレイを再現する。
    fn play(&mut self, kinds: &[CardId]) {
        let Some(&kind) = kinds.first() else {
            return;
        };
        let dummy = self.fresh();
        self.enter(
            ReserveZone::Hand,
            EnterSource::Generated { card: kind },
            vec![dummy],
        );
        self.apply(&Event::Leave {
            seat: self.opp,
            to: LeaveTo::Played,
            from: ReserveZone::Hand,
            played: None,
            cards: Self::lat(vec![dummy]),
            kinds: Self::lat(vec![kind]),
        });
    }

    fn step(&mut self, event: &KnowledgeEvent) {
        match event {
            KnowledgeEvent::Enter {
                group,
                seat,
                zone,
                source,
                cards,
                len,
                ..
            } if *seat == self.opp => self.entering(*group, *zone, source, cards, *len),
            // 燃えた引きも枠を1つ使う。札は手札に来ない。
            KnowledgeEvent::Burned {
                seat,
                card: Reveal::Hidden,
                ..
            } if *seat == self.opp => self.drawn_next += 1,
            KnowledgeEvent::Gathered { group, cards, from } => {
                let ids = match (cards, from) {
                    // どの仮の札も名指された個体でありうる。
                    (Reveal::Known(names), _) => self.probes_of(names),
                    (Reveal::Hidden, Some(from)) => self.replay.added_by(from),
                    (Reveal::Hidden, None) => {
                        self.hidden_picks.insert(*group, ReserveZone::Hand);
                        return;
                    }
                };
                self.replay.groups.insert(*group, ids);
            }
            KnowledgeEvent::Pick {
                from, out, picked, ..
            } if self.touches(from) => match picked {
                Reveal::Known(names) => {
                    let ids = self.probes_of(names);
                    self.replay.groups.entry(*out).or_default().extend(ids);
                }
                Reveal::Hidden => {
                    let zone = selector_zone(from).map_or(ReserveZone::Hand, |(_, zone)| zone);
                    self.hidden_picks.insert(*out, zone);
                }
            },
            KnowledgeEvent::Mutate { at: selector, op } if self.touches(selector) => {
                if let Some(zone) = self.hidden_target(selector) {
                    // 素材の無い融合の記録は、値を変えない。
                    if !matches!(op, ReserveMutation::Fuse { materials, .. } if materials.is_empty())
                    {
                        self.blur(zone);
                    }
                } else {
                    self.apply(&Event::Mutate {
                        at: selector.clone(),
                        op: op.clone(),
                    });
                }
            }
            KnowledgeEvent::TransformKind { seat, from, .. }
                if *seat == self.opp && *from == self.kind =>
            {
                self.unfit.extend(self.probe_ids());
            }
            KnowledgeEvent::Transform {
                at: selector, into, ..
            } if self.touches(selector) => self.transform(selector, into.known().copied()),
            KnowledgeEvent::HandGroupQueued {
                group,
                controller,
                origin,
                snapshot,
                subject,
                public,
            } if *controller == self.opp => {
                self.queued(*group, origin, snapshot, *subject, *public);
            }
            KnowledgeEvent::HandGroupResolved {
                group,
                controller,
                public,
                ..
            } if *controller == self.opp => self.resolved(*group, *public),
            KnowledgeEvent::HiddenOptions {
                owner,
                group,
                options,
                active,
                ..
            } if *owner == self.opp => {
                let changes = option_changes(
                    options,
                    &cardsim_core::effect::Target::Added,
                    self.opp,
                    *active,
                );
                if changes.iter().any(|ops| !ops.is_empty()) {
                    let members = self.replay.groups.get(group).cloned().unwrap_or_default();
                    let probes = self.probe_ids();
                    self.unknown
                        .extend(members.into_iter().filter(|id| probes.contains(id)));
                }
            }
            _ => {}
        }
    }

    /// 名前の一覧にこの種類の個体があれば、仮の札をすべて返す。
    fn probes_of(&self, names: &[InstanceId]) -> Vec<InstanceId> {
        if names
            .iter()
            .any(|name| self.analysis.kinds.get(name) == Some(&self.kind))
        {
            self.probe_ids()
        } else {
            Vec::new()
        }
    }

    fn touches(&self, selector: &Selector) -> bool {
        match selector {
            Selector::Zone { seat, .. }
            | Selector::Choice { seat, .. }
            | Selector::FuseTarget { seat, .. } => *seat == self.opp,
            // ここでは観測者のまとまりを再現しない。
            Selector::Group(group) | Selector::Element { group, .. } => {
                self.replay.groups.contains_key(group) || self.hidden_picks.contains_key(group)
            }
        }
    }

    /// 当て先が見えない選択で作ったまとまりなら、選んだ領域。
    fn hidden_target(&self, selector: &Selector) -> Option<ReserveZone> {
        match selector {
            Selector::Group(group) | Selector::Element { group, .. } => {
                self.hidden_picks.get(group).copied()
            }
            Selector::Zone { .. } | Selector::Choice { .. } | Selector::FuseTarget { .. } => None,
        }
    }

    fn entering(
        &mut self,
        group: GroupRef,
        zone: ReserveZone,
        source: &KnowledgeSource,
        cards: &Reveal<Vec<InstanceId>>,
        len: usize,
    ) {
        // デッキに入る札は追わない。見えずに手札から戻った札があっても、使った時に手札に残る札の値は変わらない。
        if zone == ReserveZone::Deck {
            return;
        }
        let mut ids: Vec<InstanceId> = (0..len).map(|_| self.fresh()).collect();
        match source {
            KnowledgeSource::Initial {
                card: Reveal::Hidden,
            } => {
                for id in &mut ids {
                    let slot = self.initial_next;
                    self.initial_next += 1;
                    self.probes.push((slot, *id));
                    self.enter(
                        zone,
                        EnterSource::Initial {
                            card: Self::lat(self.kind),
                        },
                        vec![*id],
                    );
                }
            }
            KnowledgeSource::Drawn { method } => {
                self.drawn.clear();
                if cards.known().is_none() {
                    for id in &mut ids {
                        let slot = self.analysis.hidden_initial_hand.len() + self.drawn_next;
                        self.drawn_next += 1;
                        if let Some(probe) = self.probe_at(slot) {
                            *id = probe;
                            self.draw(method, probe);
                        }
                    }
                }
            }
            _ => {}
        }
        self.replay.groups.insert(group, ids);
    }

    fn draw(&mut self, method: &DrawMethod, probe: InstanceId) {
        self.enter(
            ReserveZone::Hand,
            EnterSource::Drawn {
                method: method.clone(),
            },
            vec![probe],
        );
        self.drawn.push(probe);
    }

    fn transform(&mut self, selector: &Selector, into: Option<CardId>) {
        // 見えない選択で変身した札は種類が変わる。同じ種類のまま使われた札は選ばれていないので、値も変わらない。
        if self.hidden_target(selector).is_some() {
            return;
        }
        let Ok(positions) = self.replay.resolve(selector) else {
            self.unknown.extend(self.probe_ids());
            return;
        };
        let ids: Vec<InstanceId> = positions
            .into_iter()
            .filter(|&(seat, _, _)| seat == self.opp)
            .map(|(_, zone, i)| {
                let reserve = &self.replay.reserves()[self.opp.index()];
                match zone {
                    ReserveZone::Hand => reserve.hand[i].id,
                    ReserveZone::Deck => reserve.deck[i].id,
                }
            })
            .collect();
        let probes = self.probe_ids();
        let changed = ids.into_iter().filter(|id| probes.contains(id));
        match into {
            Some(into) if into == self.kind => {}
            Some(_) => self.unfit.extend(changed),
            None => self.unknown.extend(changed),
        }
    }

    fn queued(
        &mut self,
        group: GroupRef,
        origin: &HandOrigin,
        snapshot: &Reveal<Vec<(InstanceId, CardId)>>,
        subject: Option<InstanceId>,
        public: HandPublic,
    ) {
        // プレイした個体を復元できなければ、この起点では能力が働かない。
        if matches!(origin, HandOrigin::CardPlayed { .. })
            && self.replay.last_played[self.opp.index()].is_none()
        {
            return;
        }
        let list: Vec<(InstanceId, CardId)> = match snapshot {
            Reveal::Known(list) => self
                .probes_of(&list.iter().map(|&(id, _)| id).collect::<Vec<_>>())
                .into_iter()
                .map(|id| (id, self.kind))
                .collect(),
            Reveal::Hidden if matches!(origin, HandOrigin::Drawn { .. }) => {
                self.drawn.iter().map(|&id| (id, self.kind)).collect()
            }
            Reveal::Hidden => self.replay.expected_snapshot(self.opp, origin),
        };
        let origin = self.filled(origin);
        self.apply(&Event::HandGroupQueued {
            group,
            controller: self.opp,
            origin,
            snapshot: Self::lat(list),
            subject,
            public,
        });
    }

    /// 観測者に見えない起点の欄を埋める。コスト変更の有無で能力の働き方が変わるなら、仮の札の判定は「分からない」。
    fn filled(&mut self, origin: &HandOrigin) -> HandOrigin {
        match origin {
            HandOrigin::Drawn { .. } => {
                let Some((_, card)) = self.drawn.first().and_then(|&id| self.card(id)) else {
                    return origin.clone();
                };
                let def = self.db.get(card.card());
                HandOrigin::Drawn {
                    card: Some(card.card()),
                    cost: Some(card.cost(def)),
                    keywords: def.marks() | card.state().keywords,
                }
            }
            HandOrigin::CardPlayed { played } if played.cost_changed_follower.is_none() => {
                let mut without = *played;
                without.cost_changed_follower = Some(false);
                let mut with = *played;
                with.cost_changed_follower = Some(true);
                let actor = self.replay.last_played[self.opp.index()];
                let def = self.db.get(self.kind);
                let differs = def.card_abilities().any(|(_, ability)| {
                    let fires = |played| {
                        HandOrigin::CardPlayed { played }.fires(
                            self.db,
                            InstanceId::NONE,
                            self.opp,
                            actor,
                            Zone::HAND,
                            ability.trigger,
                        )
                    };
                    fires(with) != fires(without)
                });
                if differs {
                    self.blur(ReserveZone::Hand);
                }
                HandOrigin::CardPlayed { played: without }
            }
            other => other.clone(),
        }
    }

    fn resolved(&mut self, group: GroupRef, public: HandPublic) {
        let Ok(steps) = self.replay.hand_steps(group, public) else {
            return;
        };
        for step in steps {
            match step {
                HandStep::Mutate { index, op } => {
                    let event = Event::Mutate {
                        at: Selector::Element { group, index },
                        op,
                    };
                    self.apply(&Event::Private {
                        owner: self.opp,
                        event: Box::new(event),
                    });
                }
                HandStep::Transform { id, into, .. } => {
                    if into != self.kind {
                        self.unfit.insert(id);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use cardsim_core::effect::{Actor, Target, Watch};
    use cardsim_core::{
        Ability, Action, CardDef, CardKind, ChoiceFilter, Effect, Game, Phase, Pick, RandomValue,
        Trigger, Value,
    };

    use super::*;

    const FILLER: u32 = 1;
    const DRAW: u32 = 2;
    /// 味方がカードをプレイするたびに、手札で安くなる。
    const PLAYED: u32 = 3;
    /// 引いたときに、手札で安くなる。
    const DRAWN: u32 = 4;
    /// 手札をスペルブーストする。
    const BOOST: u32 = 5;
    /// スペルブーストされると、手札で安くなる。
    const BOOSTED: u32 = 6;
    /// 自分の手札すべてを1安くする。
    const HAND_DOWN: u32 = 7;
    /// 自分の手札を1枚選んで1安くする。
    const PICK: u32 = 8;
    /// 能力を持つ、コスト4のフォロワー。
    const HEAVY: u32 = 9;
    /// 能力を持たない、コスト5のフォロワー。
    const PLAIN: u32 = 10;
    /// 自分の手札を1枚選んで `PLAIN` に変身させる。
    const TURN: u32 = 11;

    fn db() -> CardDb {
        let card = |id: u32, kind: CardKind, cost: u8, abilities: Vec<Ability>| CardDef {
            id: CardId::new(id),
            kind,
            cost,
            atk: 1,
            life: 1,
            abilities,
            ..Default::default()
        };
        let cheaper = || Effect::ModifyCost(Target::This, -1);
        let mut db = CardDb::new();
        db.insert(card(FILLER, CardKind::Follower, 1, vec![]));
        let draw = Ability::new(Trigger::Spell, Effect::Draw(Value::Const(1)));
        db.insert(card(DRAW, CardKind::Spell, 0, vec![draw]));
        let on_play = Watch::on(cardsim_core::effect::Event::Played)
            .by(Actor::Ally)
            .at(cardsim_core::Zone::HAND);
        let ability = Ability::new(on_play, cheaper());
        db.insert(card(PLAYED, CardKind::Follower, 5, vec![ability]));
        let on_draw = Watch::on(cardsim_core::effect::Event::Drawn).at(cardsim_core::Zone::HAND);
        let ability = Ability::new(on_draw, cheaper());
        db.insert(card(DRAWN, CardKind::Follower, 4, vec![ability]));
        let boost = Effect::Spellboost(Target::AllyHandCards, Value::Const(1));
        let ability = Ability::new(Trigger::Spell, boost);
        db.insert(card(BOOST, CardKind::Spell, 0, vec![ability]));
        let ability = Ability::new(Trigger::spellboosted(), cheaper());
        db.insert(CardDef {
            has_spellboost: true,
            ..card(BOOSTED, CardKind::Follower, 3, vec![ability])
        });
        let all = Effect::ModifyCost(Target::AllyHandCards, -1);
        let ability = Ability::new(Trigger::Spell, all);
        db.insert(card(HAND_DOWN, CardKind::Spell, 0, vec![ability]));
        let one = Effect::ModifyCost(Target::Chosen(0), -1);
        let ability = Ability::new(Trigger::Spell, one).choose(ChoiceFilter::AllyHandCard, 1);
        db.insert(card(PICK, CardKind::Spell, 1, vec![ability]));
        let last_words = Ability::new(Trigger::last_words(), Effect::Draw(Value::Const(1)));
        db.insert(card(HEAVY, CardKind::Follower, 4, vec![last_words]));
        db.insert(card(PLAIN, CardKind::Follower, 5, vec![]));
        let turn = Effect::Transform(Target::Chosen(0), CardId::new(PLAIN));
        let ability = Ability::new(Trigger::Spell, turn).choose(ChoiceFilter::AllyHandCard, 1);
        db.insert(card(TURN, CardKind::Spell, 0, vec![ability]));
        db
    }

    /// 手札と山札を指定して作る先攻の手番開始時の盤面。
    fn setup(db: &CardDb, hand: &[u32], deck: &[u32], second_hand: &[u32]) -> Game {
        let list = vec![CardId::new(FILLER); 10];
        let mut game = Game::new(db, [list.clone(), list], 1).expect("setup");
        game.phase = Phase::Main(Seat::First);
        game.turn = 1;
        game.players[0].max_pp = 10;
        game.players[0].pp = 10;
        game.detach_with_seed(1);
        let mut next = 1000;
        let mut make = |cards: &[u32]| -> Vec<ReserveCard> {
            cards
                .iter()
                .map(|&card| {
                    next += 1;
                    ReserveCard::new(InstanceId(next), CardId::new(card))
                })
                .collect()
        };
        game.players[0].hand = make(hand);
        game.players[0].deck = make(deck).into();
        game.players[1].hand = make(second_hand);
        game.players[1].max_pp = 9;
        game.players[1].deck = make(&[FILLER; 6]).into();
        game.seal_setup(db).expect("seal");
        game
    }

    fn position(game: &Game, seat: usize, card: u32) -> usize {
        game.players[seat]
            .hand
            .iter()
            .position(|c| c.card() == CardId::new(card))
            .expect("the card is in the hand")
    }

    /// 手番のプレイヤーが `card` をプレイする指し手と、払うコスト。
    fn playing(game: &Game, db: &CardDb, card: u32) -> (Action, u8) {
        let seat = game.deciding_seat().expect("a seat to move").index();
        let hand = position(game, seat, card);
        let cost = game.players[seat].hand[hand].cost(db.get(CardId::new(card)));
        (Action::Play { hand }, cost)
    }

    /// 手番のプレイヤーが `card` をプレイして払ったコストを返す。
    fn play(game: &mut Game, db: &CardDb, card: u32) -> u8 {
        let (action, cost) = playing(game, db, card);
        game.step(db, action).expect("play");
        cost
    }

    /// `seat` が山札の `card` を引く値を与えて `action` を指す。
    fn drawing(game: &mut Game, db: &CardDb, action: Action, seat: Seat, card: u32) {
        let value = RandomValue::DeckCard {
            seat,
            card: CardId::new(card),
            state: None,
        };
        let (values, result) = game.step_with_values(db, action, vec![value]);
        result.unwrap_or_else(|error| panic!("{action:?}: {error:?} {values:?}"));
    }

    /// 先攻の手札にカードを引く手段とフォロワーを置き、山札の3枚を `order` の順に引かせる。
    /// 間に後攻の手番を挟み、後攻は自分の手札をスペルブーストする。
    /// 後攻の知識と、最後の2手で払った `PLAYED` と `DRAWN` のコストを返す。
    fn line(db: &CardDb, order: [u32; 3]) -> (PlayerKnowledge, [u8; 2]) {
        let mut deck = order.to_vec();
        deck.push(FILLER);
        let hand = [DRAW, FILLER, DRAW, FILLER, DRAW];
        let mut game = setup(db, &hand, &deck, &[BOOST, BOOSTED]);
        for (i, card) in order.into_iter().enumerate() {
            let (action, _) = playing(&game, db, DRAW);
            drawing(&mut game, db, action, Seat::First, card);
            if i < 2 {
                play(&mut game, db, FILLER);
            }
        }
        drawing(&mut game, db, Action::EndTurn, Seat::Second, FILLER);
        play(&mut game, db, BOOST);
        drawing(&mut game, db, Action::EndTurn, Seat::First, FILLER);
        let paid = [play(&mut game, db, PLAYED), play(&mut game, db, DRAWN)];
        let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
        (knowledge, paid)
    }

    /// プレイされた `kind` の個体を名指す需要の番号と、枠の順に並べた判定結果。
    fn judged_of(
        analysis: &Analysis,
        judged: &BTreeMap<InstanceId, Vec<Judged>>,
        kind: u32,
    ) -> (usize, Vec<Judged>) {
        let (i, demand) = analysis
            .demands
            .iter()
            .enumerate()
            .find(|(_, d)| d.kind == CardId::new(kind))
            .expect("the card is played");
        let mut slots = judged[&demand.name.expect("a named card")].clone();
        slots.sort_by_key(|j| j.slot);
        (i, slots)
    }

    #[test]
    fn a_probe_has_the_value_the_game_gives_to_a_card_drawn_in_that_slot() {
        let db = db();
        let orders = [
            [PLAYED, DRAWN, FILLER],
            [PLAYED, FILLER, DRAWN],
            [DRAWN, PLAYED, FILLER],
            [DRAWN, FILLER, PLAYED],
            [FILLER, PLAYED, DRAWN],
            [FILLER, DRAWN, PLAYED],
        ];
        // 枠は、初期手札の5つ、引く手段の3つ、手番の引き。値は手で数える。
        // `PLAYED` は手札に居る間の味方のプレイの数だけ下がる。初期手札なら5回、引く手段の順に4・2・0回、手番の引きは0回。
        // `DRAWN` は引けば1下がり、初期手札のままなら下がらない。
        let expected = [
            (PLAYED, [0, 0, 0, 0, 0, 1, 3, 5, 5]),
            (DRAWN, [4, 4, 4, 4, 4, 3, 3, 3, 3]),
        ];
        for order in orders {
            let (knowledge, paid) = line(&db, order);
            let analysis = Analysis::new(&db, &knowledge);
            assert_eq!(analysis.hidden_initial_hand.len(), 5);
            let judged = judge(&db, &knowledge, &analysis);
            for ((kind, costs), paid) in expected.into_iter().zip(paid) {
                // 手で数えた値は、本当に引いた枠でゲームが払った値と合う。
                let drawn = order.iter().position(|&c| c == kind).expect("in the deck");
                assert_eq!(costs[5 + drawn], paid, "{order:?} kind {kind}");
                let (_, found) = judged_of(&analysis, &judged, kind);
                let found: Vec<(usize, u8, Verdict)> =
                    found.iter().map(|j| (j.slot, j.cost, j.verdict)).collect();
                let want: Vec<(usize, u8, Verdict)> = costs
                    .into_iter()
                    .enumerate()
                    .map(|(slot, cost)| {
                        let verdict = if cost == paid {
                            Verdict::Fit
                        } else {
                            Verdict::Unfit
                        };
                        (slot, cost, verdict)
                    })
                    .collect();
                assert_eq!(found, want, "{order:?} kind {kind}");
            }
        }
    }

    #[test]
    fn a_hidden_choice_of_one_card_leaves_every_arrival_unknown() {
        let db = db();
        // 1枚引いて手札全体のコストを1下げ、残りを引いて手札の1枚のコストを1下げる。その後、`HEAVY` を元のコストより1安く使う。
        let hand = [DRAW, HAND_DOWN, DRAW, PICK];
        let mut game = setup(&db, &hand, &[HEAVY, PLAIN], &[]);
        let (action, _) = playing(&game, &db, DRAW);
        drawing(&mut game, &db, action, Seat::First, HEAVY);
        play(&mut game, &db, HAND_DOWN);
        let (action, _) = playing(&game, &db, DRAW);
        drawing(&mut game, &db, action, Seat::First, PLAIN);
        play(&mut game, &db, PICK);
        let chosen = position(&game, 0, PLAIN);
        game.step(&db, Action::Choose(Pick::Hand(chosen)))
            .expect("choose");
        assert_eq!(play(&mut game, &db, HEAVY), 3);
        let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");

        let analysis = Analysis::new(&db, &knowledge);
        let judged = judge(&db, &knowledge, &analysis);
        let first = analysis.hidden_initial_hand.len();
        let second = first + 1;
        // 選んだ札は見えないので、`HEAVY` はどの枠で来ても分からない。
        let (heavy, slots) = judged_of(&analysis, &judged, HEAVY);
        assert_eq!(slots.len(), second + 1);
        assert!(slots.iter().all(|j| j.verdict == Verdict::Unknown));
        let fit = analysis.demands[heavy].fit.as_ref().expect("a range");
        assert!(fit.contains(first) && fit.contains(second));
        // `PICK` を2枚目に引くと手札全体の値下げを受けず、支払ったコスト0と合わない。
        let (pick, slots) = judged_of(&analysis, &judged, PICK);
        let verdict = |slot: usize| {
            let found = slots.iter().find(|j| j.slot == slot).expect("judged");
            found.verdict
        };
        assert_eq!(
            (verdict(first), verdict(second)),
            (Verdict::Fit, Verdict::Unfit)
        );
        let fit = analysis.demands[pick].fit.as_ref().expect("a range");
        assert!(fit.contains(first) && !fit.contains(second));
    }

    #[test]
    fn a_hidden_transform_of_one_card_leaves_the_arrivals_of_another_judged() {
        let db = db();
        // 1枚引いて手札全体のコストを1下げ、残りを引いて手札の1枚を変身させる。その後、`HEAVY` を元のコストより1安く使う。
        let hand = [DRAW, HAND_DOWN, DRAW, TURN];
        let mut game = setup(&db, &hand, &[HEAVY, FILLER], &[]);
        let (action, _) = playing(&game, &db, DRAW);
        drawing(&mut game, &db, action, Seat::First, HEAVY);
        play(&mut game, &db, HAND_DOWN);
        let (action, _) = playing(&game, &db, DRAW);
        drawing(&mut game, &db, action, Seat::First, FILLER);
        play(&mut game, &db, TURN);
        let chosen = position(&game, 0, FILLER);
        game.step(&db, Action::Choose(Pick::Hand(chosen)))
            .expect("choose");
        assert_eq!(play(&mut game, &db, HEAVY), 3);
        let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");

        let analysis = Analysis::new(&db, &knowledge);
        let judged = judge(&db, &knowledge, &analysis);
        let first = analysis.hidden_initial_hand.len();
        // 変身した札は種類が変わるので、`HEAVY` は選ばれていない。
        let (_, slots) = judged_of(&analysis, &judged, HEAVY);
        let late: Vec<Verdict> = slots[first..].iter().map(|j| j.verdict).collect();
        assert_eq!(late, [Verdict::Fit, Verdict::Unfit]);
    }
}
