//! 知識の出来事を頭から1回進め、隠れた所をその時点の手札とデッキから選ぶ。
//!
//! 相手の個体の名前が知識に初めて現れたときに、種類と公開の値が一致する個体にその名前を結ぶ。
//! それまでは仮のIDで個体を区別する。最後に、名前が付いた個体の仮IDを名前に置き換える。

mod forecast;

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

use cardsim_core::{
    CardDb, CardDef, CardId, DrawFilter, DrawMethod, EnterSource, Event, GroupRef, HandOrigin,
    HandPublic, InstanceId, Latent, LeaveTo, Narrow, Picker, PublicPlay, ReserveCard,
    ReserveMutation, ReserveZone, Seat, SeatSet, Selector,
};

use super::assign::Slots;
use super::choose::{Chooser, Site};
use super::demand::{Analysis, hand_origin_actor, selector_zone};
use super::origin::Plan;
use super::select::{Dead, Estimate, FLOOR, Memory, Trail, floored};
use crate::assemble::private_of;
use crate::check::{CheckReport, check_play, own_hand};
use crate::hand::option_changes;
use crate::knowledge::{KnowledgeEvent, KnowledgeSource, PlayerKnowledge, Reveal};
use crate::public::UnitPrivate;
use crate::{ApproxKind, Approximation, HandStep, Replay};

/// 最後まで進めた1本の経歴。個体IDは知識の名前に付け替えてある。
pub(super) struct Walked {
    pub completed: Vec<Event>,
    pub hand: Vec<ReserveCard>,
    pub deck: Vec<ReserveCard>,
    pub banished: Vec<CardId>,
    pub unit_private: Vec<(InstanceId, UnitPrivate)>,
    pub next_synth: u32,
    pub approximations: Vec<Approximation>,
}

/// 引きの需要を満たせる個体の区分。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Kind(CardId),
    One(InstanceId),
    /// まだ作っていない1枚。出どころの番号ごと。
    Made(usize),
}

/// 直前の隠れた選択。すぐ次の同じ領域の隠れた移動は、選んだ個体を使う。
struct LastPick {
    at: usize,
    group: GroupRef,
    zone: (Seat, ReserveZone),
}

pub(super) struct Walk<'a, 'r, C> {
    db: &'a CardDb,
    knowledge: &'a PlayerKnowledge,
    analysis: &'a Analysis,
    plan: Plan,
    memory: &'r Memory,
    chooser: &'r mut C,
    trail: &'r mut Trail,
    observer: Seat,
    opp: Seat,
    replay: Replay<'a>,
    completed: Vec<Event>,
    /// 知識の中の名前から進め直しの個体IDへの対応表。
    names: BTreeMap<InstanceId, InstanceId>,
    /// 名前の付いた個体。
    bound: BTreeSet<InstanceId>,
    next_synth: u32,
    /// 個体が手札に来た出来事。
    arrived: BTreeMap<InstanceId, usize>,
    /// 観測者が相手の札をコピーして得た個体と、元の札の種類と手札に来た出来事。
    copied: BTreeMap<InstanceId, (CardId, usize)>,
    /// 初期の手札と初期のデッキに、まだ割り当てていない種類。
    pub(super) initial_hand: Vec<CardId>,
    initial_deck: Vec<CardId>,
    deck_kinds: Vec<CardId>,
    /// 次の隠れた引きの番号。
    slot: usize,
    /// このマリガンで戻した個体。同じマリガンの引き直しでは引かない。
    returned: [BTreeSet<InstanceId>; 2],
    /// 手札にあって、このマリガンで戻す相手の個体。
    doomed: BTreeSet<InstanceId>,
    /// 引きの枠で手札に来た相手の個体と、その枠の番号。
    drawn_slot: BTreeMap<InstanceId, usize>,
    /// 次に手札に入れる、相手の初期の手札の隠れた札の番号。
    initial_next: usize,
    /// 直前のコピーの出来事とコピー元。同じ効果によるコピーが続いた可能性があれば、同じコピー元の重みを下げる。
    last_copy: Option<(usize, Selector, Vec<InstanceId>)>,
    last_pick: Option<LastPick>,
    gathered: BTreeMap<GroupRef, Vec<InstanceId>>,
    banished: Vec<CardId>,
    last_hand_banished: Option<Vec<CardId>>,
    played: BTreeMap<InstanceId, ReserveCard>,
    played_cost_changed: BTreeMap<InstanceId, bool>,
    board_entry: BTreeMap<InstanceId, InstanceId>,
    unit_private: Vec<(InstanceId, UnitPrivate)>,
    filled_origins: BTreeMap<GroupRef, HandOrigin>,
    next_private_group: u32,
    approx: Vec<Approximation>,
    /// 札の種類と山札に加わった時点ごとに、引いて使える枠を記録する。経歴をたどる間は [`Analysis::use_window`] の結果を使い回せる。
    windows: RefCell<BTreeMap<(CardId, usize), Slots>>,
}

impl<'a, 'r, C: Chooser> Walk<'a, 'r, C> {
    /// `deck` は仮説の相手の初期のデッキ。
    #[expect(
        clippy::too_many_arguments,
        reason = "the parts of one attempt are independent values"
    )]
    pub(super) fn new(
        db: &'a CardDb,
        knowledge: &'a PlayerKnowledge,
        analysis: &'a Analysis,
        deck: &[CardId],
        plan: Plan,
        memory: &'r Memory,
        chooser: &'r mut C,
        trail: &'r mut Trail,
    ) -> Result<Self, Dead> {
        let observer = knowledge.seat();
        let mut rest = deck.to_vec();
        for &kind in &analysis.known_initial {
            if let Some(i) = rest.iter().position(|&c| c == kind) {
                rest.swap_remove(i);
            }
        }
        let mut walk = Self {
            db,
            knowledge,
            analysis,
            plan,
            memory,
            chooser,
            trail,
            observer,
            opp: observer.other(),
            replay: Replay::new(db, &[]),
            completed: Vec::new(),
            names: BTreeMap::new(),
            bound: BTreeSet::new(),
            next_synth: analysis.next_synth,
            arrived: BTreeMap::new(),
            copied: BTreeMap::new(),
            initial_hand: Vec::new(),
            initial_deck: Vec::new(),
            deck_kinds: deck.to_vec(),
            slot: 0,
            returned: [BTreeSet::new(), BTreeSet::new()],
            doomed: BTreeSet::new(),
            drawn_slot: BTreeMap::new(),
            initial_next: 0,
            last_copy: None,
            last_pick: None,
            gathered: BTreeMap::new(),
            banished: Vec::new(),
            last_hand_banished: None,
            played: BTreeMap::new(),
            played_cost_changed: BTreeMap::new(),
            board_entry: BTreeMap::new(),
            unit_private: Vec::new(),
            filled_origins: BTreeMap::new(),
            next_private_group: 0,
            approx: Vec::new(),
            windows: RefCell::default(),
        };
        walk.deal_initial_hand(rest)?;
        Ok(walk)
    }

    pub(super) fn run(mut self) -> Result<Walked, Dead> {
        let knowledge = self.knowledge;
        for (at, known) in knowledge.events().iter().enumerate() {
            self.chooser.begin(at);
            let event = self.complete(at, known)?;
            self.apply(event.clone())?;
            match event {
                Event::HandGroupResolved {
                    group,
                    controller,
                    public,
                    ..
                } if controller == self.opp => self.fire_hand_group(group, public)?,
                Event::HiddenOptions {
                    owner,
                    group,
                    n,
                    options,
                    active,
                } if owner == self.opp => {
                    self.fire_hidden_options(group, n, &options, active)?;
                }
                _ => {}
            }
        }
        self.finish()
    }

    fn apply(&mut self, event: Event) -> Result<(), Dead> {
        self.chooser.observe(&event, &self.replay)?;
        self.replay.apply(&event).map_err(|_| Dead::Other)?;
        self.completed.push(event);
        Ok(())
    }

    // ----- 個体 -------------------------------------------------------------

    fn fresh(&mut self) -> InstanceId {
        let id = InstanceId(self.next_synth);
        self.next_synth += 1;
        id
    }

    fn fresh_ids(&mut self, len: usize) -> Vec<InstanceId> {
        (0..len).map(|_| self.fresh()).collect()
    }

    fn bind(&mut self, name: InstanceId, id: InstanceId) {
        self.names.insert(name, id);
        self.bound.insert(id);
    }

    /// 公開で生まれた個体は、名前をそのままIDにする。
    fn born(&mut self, ids: &[InstanceId]) -> Vec<InstanceId> {
        for &id in ids {
            self.bind(id, id);
        }
        ids.to_vec()
    }

    /// 名前に対応する個体ID。対応が無ければ名前をそのまま返す。
    fn mapped(&self, name: InstanceId) -> InstanceId {
        self.names.get(&name).copied().unwrap_or(name)
    }

    fn reserve_card(&self, id: InstanceId) -> Option<&ReserveCard> {
        self.replay
            .reserves()
            .iter()
            .find_map(|r| r.get(id))
            .map(|(_, c)| c)
    }

    fn kind_of(&self, id: InstanceId) -> Option<CardId> {
        self.reserve_card(id).map(ReserveCard::card)
    }

    fn zone_cards(&self, seat: Seat, zone: ReserveZone) -> &[ReserveCard] {
        let reserve = &self.replay.reserves()[seat.index()];
        match zone {
            ReserveZone::Hand => &reserve.hand,
            ReserveZone::Deck => &reserve.deck,
        }
    }

    fn selector_ids(&self, selector: &Selector) -> Result<Vec<InstanceId>, Dead> {
        let positions = self.replay.resolve(selector).map_err(|_| Dead::Other)?;
        Ok(positions
            .into_iter()
            .map(|(seat, zone, i)| self.zone_cards(seat, zone)[i].id)
            .collect())
    }

    /// 不足した種類が分からなければ、引きや出どころの重みは変えない。
    fn missing(kind: Option<CardId>) -> Dead {
        kind.map_or(Dead::Other, |kind| Dead::Missing { kinds: vec![kind] })
    }

    fn mismatch(&self, ids: &[InstanceId]) -> Dead {
        Dead::Mismatch {
            cards: ids
                .iter()
                .filter_map(|&id| {
                    Some((
                        self.kind_of(id)?,
                        self.arrived.get(&id).copied().unwrap_or(0),
                    ))
                })
                .collect(),
        }
    }

    /// `ids` の個体ごとの重み。
    fn weigh(&self, ids: &[InstanceId], weight: impl Fn(&Self, InstanceId) -> f64) -> Estimate {
        Estimate::plain(ids.iter().map(|&id| weight(self, id)).collect())
    }

    /// 覚えた食い違いだけで重みを付ける。
    fn remembered(&self, at: usize, ids: &[InstanceId]) -> Estimate {
        self.weigh(ids, |this, id| {
            this.kind_of(id)
                .map_or(1.0, |kind| this.memory.pick_weight(kind, at))
        })
    }

    /// `name` が初めて現れたら、`candidates` のうち名前が無く、種類が一致し、`fits` を満たす個体に結ぶ。
    fn named(
        &mut self,
        name: InstanceId,
        candidates: &[InstanceId],
        fits: impl Fn(&Self, InstanceId) -> bool,
    ) -> Result<InstanceId, Dead> {
        if name.hidden_owner() != Some(self.opp) {
            return Ok(name);
        }
        let kind = self.analysis.kinds.get(&name).copied();
        if let Some(&id) = self.names.get(&name) {
            if !candidates.contains(&id) {
                return Err(Self::missing(kind));
            }
            return if fits(self, id) {
                Ok(id)
            } else {
                Err(self.mismatch(&[id]))
            };
        }
        let of_kind: Vec<InstanceId> = candidates
            .iter()
            .copied()
            .filter(|&id| !self.bound.contains(&id))
            .filter(|&id| kind.is_none_or(|kind| self.kind_of(id) == Some(kind)))
            .collect();
        if of_kind.is_empty() {
            return Err(Self::missing(kind));
        }
        let fitting: Vec<InstanceId> = of_kind
            .iter()
            .copied()
            .filter(|&id| fits(self, id))
            .collect();
        if fitting.is_empty() {
            return Err(self.mismatch(&of_kind));
        }
        let pick = self.chooser.individual(Site::Name(name), &fitting, None)?;
        let id = fitting[pick];
        self.bind(name, id);
        Ok(id)
    }

    fn zone_ids(&self, seat: Seat, zone: ReserveZone) -> Vec<InstanceId> {
        self.zone_cards(seat, zone).iter().map(|c| c.id).collect()
    }

    /// 手札かデッキの全部の個体。
    fn all_ids(&self, seat: Seat) -> Vec<InstanceId> {
        let mut ids = self.zone_ids(seat, ReserveZone::Hand);
        ids.extend(self.zone_ids(seat, ReserveZone::Deck));
        ids
    }

    /// 観測者に見える値は全員が、見えない値は相手だけが知る。射影が知識と一致する。
    fn lat<T>(&self, truth: T, known: bool) -> Latent<T> {
        Latent::new(
            truth,
            if known {
                SeatSet::ALL
            } else {
                SeatSet::of(self.opp)
            },
        )
    }

    fn note(&mut self, kind: ApproxKind, at: usize) {
        self.approx.push(Approximation { kind, at });
    }

    fn planned(&mut self, at: usize) -> Option<CardId> {
        self.plan.created.get_mut(&at).and_then(Vec::pop)
    }

    /// `at` で作るコピーの種類。
    ///
    /// まとまりの札を1枚ずつコピーするときは、どの番目がどの種類かを出どころでは決められない。
    /// 続くコピーに割り当てた種類も合わせ、元の札と同じ種類のものを充てる。
    fn planned_copy(&mut self, at: usize, from: &Selector) -> Result<Option<CardId>, Dead> {
        let Selector::Element { group, .. } = from else {
            return Ok(self.planned(at));
        };
        let siblings: Vec<usize> = self.knowledge.events()[at..]
            .iter()
            .enumerate()
            .filter_map(|(i, event)| match event {
                KnowledgeEvent::Enter {
                    source:
                        KnowledgeSource::CopyOf {
                            from: Selector::Element { group: of, .. },
                            ..
                        },
                    ..
                } if of == group => Some(at + i),
                _ => None,
            })
            .collect();
        let actual = self
            .selector_ids(from)?
            .first()
            .and_then(|&id| self.kind_of(id));
        let own = self.planned(at);
        if own.is_none() || own == actual {
            // この番目に割り当てが無くても、後の番目に割り当てた種類ならここで使う。
            if own.is_none() {
                self.take_planned(&siblings[1..], actual);
            }
            return Ok(own);
        }
        if let Some(later) = self.take_planned(&siblings[1..], actual) {
            self.plan.created.entry(later).or_default().extend(own);
            return Ok(actual);
        }
        // 割り当ての無い番目が後にあれば、そこへ回す。
        let free = siblings[1..]
            .iter()
            .copied()
            .find(|at| self.plan.created.get(at).is_none_or(Vec::is_empty));
        match free {
            Some(later) => {
                self.plan.created.entry(later).or_default().extend(own);
                Ok(None)
            }
            None => Ok(own),
        }
    }

    /// 出来事 `ats` のどれかに割り当てた `kind` を1つ外し、外した出来事の番号を返す。
    fn take_planned(&mut self, ats: &[usize], kind: Option<CardId>) -> Option<usize> {
        let kind = kind?;
        ats.iter().copied().find(|at| {
            self.plan.created.get_mut(at).is_some_and(|kinds| {
                let found = kinds.iter().position(|&planned| planned == kind);
                found.map(|i| kinds.remove(i)).is_some()
            })
        })
    }

    /// 見えない所で作る札の種類。出どころが決めていなければ選ぶ。
    fn created_kind(&mut self, at: usize, approx: ApproxKind) -> Result<CardId, Dead> {
        match self.planned(at) {
            Some(kind) => Ok(kind),
            None => self.chooser.unplanned_kind(approx, &self.deck_kinds),
        }
    }

    // ----- 引き -------------------------------------------------------------

    /// 初期手札も通常の引きと同じく、残りの需要を満たせる見込みで重みを付けて配る。残りは初期の山札。
    fn deal_initial_hand(&mut self, mut rest: Vec<CardId>) -> Result<(), Dead> {
        for index in 0..self.analysis.hidden_initial_hand.len() {
            if rest.is_empty() {
                break;
            }
            let odds = self.deal_weights(index, &rest);
            let j = self.chooser.initial_card(index, &rest, &odds)?;
            self.initial_hand.push(rest.swap_remove(j));
        }
        self.initial_hand.reverse();
        self.chooser.initial_deck(&mut rest);
        self.initial_deck = rest;
        Ok(())
    }

    /// 引き方に適合し、`exclude` に無いデッキの個体。合うものが無いときは空。
    ///
    /// 条件に含まれるコストの式は記録だけでは評価できないので、式を無視して引き、近似に数える。
    fn drawable(
        &mut self,
        at: usize,
        seat: Seat,
        method: &DrawMethod,
        exclude: &[InstanceId],
    ) -> Vec<InstanceId> {
        let filter = method.filter();
        let deck = self.zone_cards(seat, ReserveZone::Deck);
        let matching = self.matching(
            deck.iter().filter(|c| {
                !exclude.contains(&c.id)
                    && !self.returned[seat.index()].contains(&c.id)
                    && self.analysis.may_arrive(at, self.db.get(c.card()))
            }),
            method,
        );
        if !matching.is_empty() && filter.is_some_and(DrawFilter::reads_cost) {
            self.note(ApproxKind::DrawRelaxed, at);
        }
        matching.into_iter().map(|(id, _)| id).collect()
    }

    /// `cards` のうち引き方の条件を満たす個体と山札でのコスト。最大コストの指定があれば、そのコストの個体だけを返す。
    fn matching<'c>(
        &self,
        cards: impl Iterator<Item = &'c ReserveCard>,
        method: &DrawMethod,
    ) -> Vec<(InstanceId, u8)> {
        let filter = method.filter();
        let mut matching: Vec<(InstanceId, u8)> = cards
            .filter_map(|card| {
                let def = self.db.get(card.card());
                let cost = cardsim_core::state::deck_card_cost(card, def);
                filter
                    .is_none_or(|f| f.matches_at(def, cost))
                    .then_some((card.id, cost))
            })
            .collect();
        if let DrawMethod::HighestCost(filter) = method
            && !filter.reads_cost()
            && let Some(highest) = matching.iter().map(|&(_, cost)| cost).max()
        {
            matching.retain(|&(_, cost)| cost == highest);
        }
        matching
    }

    /// 引き方に合う個体が無いときの食い違い。デッキのリストのうち、条件に合いうる種類が足りない。
    fn unmatched_draw(&self, method: &DrawMethod) -> Dead {
        let kinds = match method.filter() {
            Some(filter) => self.listed(|def, cost| filter.matches_at(def, cost)),
            None => {
                let mut kinds = self.deck_kinds.clone();
                kinds.dedup();
                kinds
            }
        };
        Dead::Missing { kinds }
    }

    /// デッキのリストのうち、条件に合いうる種類。
    fn listed(&self, fits: impl Fn(&CardDef, u8) -> bool) -> Vec<CardId> {
        let mut kinds: Vec<CardId> = self
            .deck_kinds
            .iter()
            .copied()
            .filter(|&kind| {
                let def = self.db.get(kind);
                fits(def, def.cost)
            })
            .collect();
        kinds.dedup();
        kinds
    }

    /// 相手が非公開で引く個体を選ぶ。燃える札は手札に入らない。
    fn draw_hidden(
        &mut self,
        at: usize,
        site: Site,
        candidates: &[InstanceId],
    ) -> Result<InstanceId, Dead> {
        let burned = matches!(site, Site::Burned) || self.analysis.put_at_once(at);
        let odds = self.draw_weights(at, candidates, burned);
        let pick = self.chooser.individual(site, candidates, Some(&odds))?;
        Ok(candidates[pick])
    }

    /// 相手の個体が `at` より後で名指されるか。燃えた個体は二度と現れない。
    fn named_later(&self, at: usize, id: InstanceId) -> bool {
        self.named_until(at, id).is_some()
    }

    /// `at` より後で名指される個体なら、最後に名指される出来事。
    fn named_until(&self, at: usize, id: InstanceId) -> Option<usize> {
        if !self.bound.contains(&id) {
            return None;
        }
        self.names
            .iter()
            .filter(|&(_, &bound)| bound == id)
            .filter_map(|(name, _)| self.analysis.last_named.get(name).copied())
            .filter(|&last| last > at)
            .max()
    }

    // ----- 出来事 -----------------------------------------------------------

    fn complete(&mut self, at: usize, known: &'a KnowledgeEvent) -> Result<Event, Dead> {
        Ok(match known {
            KnowledgeEvent::Enter {
                group,
                seat,
                zone,
                at: position,
                source,
                cards,
                len,
            } => self.enter(at, *group, *seat, *zone, *position, source, cards, *len)?,
            KnowledgeEvent::Leave {
                seat,
                to,
                from,
                played,
                cards,
                kinds,
                len,
            } => self.leave(at, *seat, *to, *from, played.as_ref(), cards, kinds, *len)?,
            KnowledgeEvent::Burned {
                seat,
                method,
                card,
                kind,
            } => self.burned(at, *seat, method, card, kind)?,
            KnowledgeEvent::DeckLacks {
                seat,
                filter,
                distinct,
            } => Event::DeckLacks {
                seat: *seat,
                filter: filter.clone(),
                distinct: *distinct,
            },
            KnowledgeEvent::PutFromGroup {
                group,
                filter,
                units,
                all,
            } => Event::PutFromGroup {
                group: *group,
                filter: filter.clone(),
                units: units.clone(),
                all: *all,
            },
            KnowledgeEvent::Gathered { group, cards, from } => {
                let (ids, known) = match (cards, from) {
                    (Reveal::Known(ids), _) => {
                        (ids.iter().map(|&id| self.mapped(id)).collect(), true)
                    }
                    (Reveal::Hidden, Some(from)) => (self.replay.added_by(from), false),
                    (Reveal::Hidden, None) => {
                        self.note(ApproxKind::UnnamedGroup, at);
                        (Vec::new(), false)
                    }
                };
                self.gathered.insert(*group, ids.clone());
                Event::Gathered {
                    group: *group,
                    cards: self.lat(ids, known),
                    from: from.clone(),
                }
            }
            KnowledgeEvent::Pick {
                from,
                by,
                out,
                picked,
                count,
                leaves,
                required,
            } => self.pick(at, from, *by, *out, picked, count, *leaves, *required)?,
            KnowledgeEvent::Mutate { at: selector, op } => {
                let op = match op {
                    ReserveMutation::Fuse { turn, .. } => {
                        // 素材は、融合の記録の直前に手札から消滅したカード。
                        ReserveMutation::Fuse {
                            materials: self.last_hand_banished.take().unwrap_or_default(),
                            turn: *turn,
                        }
                    }
                    other => other.clone(),
                };
                Event::Mutate {
                    at: selector.clone(),
                    op,
                }
            }
            KnowledgeEvent::Rekey { from, to } => {
                let (id, known) = match from {
                    Reveal::Known(id) => (self.mapped(*id), true),
                    // 場に出た個体は、直前の移動で選んだ個体。
                    Reveal::Hidden => match self.board_entry.get(to) {
                        Some(&id) => (id, false),
                        None => (self.fresh(), false),
                    },
                };
                if let Some(card) = self.played.remove(&id) {
                    self.unit_private.push((*to, private_of(self.db, &card)));
                }
                Event::Rekey {
                    from: self.lat(id, known),
                    to: *to,
                }
            }
            KnowledgeEvent::TransformKind {
                seat,
                from,
                into,
                ids,
            } => self.transform_kind(*seat, *from, *into, ids)?,
            KnowledgeEvent::Transform {
                at: selector,
                from,
                into,
                out,
                ids,
            } => self.transform(at, selector, from, into, *out, ids)?,
            KnowledgeEvent::HandGroupQueued {
                group,
                controller,
                origin,
                snapshot,
                subject,
                public,
            } => {
                let (list, known) = match snapshot {
                    Reveal::Known(list) => (
                        list.iter()
                            .map(|&(id, card)| (self.mapped(id), card))
                            .collect(),
                        true,
                    ),
                    Reveal::Hidden => (self.replay.expected_snapshot(*controller, origin), false),
                };
                let subject = subject.map(|id| self.mapped(id));
                let filled = self.fill_hand_origin(origin, *controller, at);
                self.filled_origins.insert(*group, filled.clone());
                Event::HandGroupQueued {
                    group: *group,
                    controller: *controller,
                    origin: filled,
                    snapshot: self.lat(list, known),
                    subject,
                    public: *public,
                }
            }
            KnowledgeEvent::HandGroupResolved {
                group,
                controller,
                origin,
                public,
            } => {
                let filled = self
                    .filled_origins
                    .get(group)
                    .cloned()
                    .unwrap_or_else(|| self.fill_hand_origin(origin, *controller, at));
                Event::HandGroupResolved {
                    group: *group,
                    controller: *controller,
                    origin: filled,
                    public: *public,
                }
            }
            KnowledgeEvent::Random {
                class,
                seat,
                n,
                value,
                drew,
            } => Event::Random {
                class: *class,
                seat: *seat,
                n: Latent::new(n.known().copied().unwrap_or(0), SeatSet::ALL),
                value: Latent::new(value.known().cloned().ok_or(Dead::Other)?, SeatSet::ALL),
                drew: *drew,
            },
            KnowledgeEvent::HiddenOptions {
                owner,
                group,
                n,
                options,
                active,
            } => Event::HiddenOptions {
                owner: *owner,
                group: *group,
                n: *n,
                options: options.clone(),
                active: *active,
            },
        })
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the fields of the projected enter event are passed one by one"
    )]
    fn enter(
        &mut self,
        at: usize,
        group: GroupRef,
        seat: Seat,
        zone: ReserveZone,
        position: Option<usize>,
        source: &KnowledgeSource,
        cards: &Reveal<Vec<InstanceId>>,
        len: usize,
    ) -> Result<Event, Dead> {
        let position = position.unwrap_or(0);
        let known_ids = cards.known();
        // 手札の埋まっている位置に引くのは、マリガンの引き直し。
        let redraw = zone == ReserveZone::Hand
            && matches!(source, KnowledgeSource::Drawn { .. })
            && position < self.zone_cards(seat, ReserveZone::Hand).len();
        let old = redraw.then(|| self.zone_cards(seat, ReserveZone::Hand)[position].id);
        if let Some(old) = old {
            // 戻す前に選ぶので、この1枚で戻る個体は候補に無い。
            self.returned[seat.index()].insert(old);
        } else {
            self.returned[seat.index()].clear();
        }
        let (source, ids) = match source {
            KnowledgeSource::Initial { card } => {
                let (kind, known) = match card {
                    Reveal::Known(kind) => (*kind, true),
                    Reveal::Hidden => {
                        let pile = match zone {
                            ReserveZone::Hand => &mut self.initial_hand,
                            ReserveZone::Deck => &mut self.initial_deck,
                        };
                        (pile.pop().ok_or(Dead::Other)?, false)
                    }
                };
                let ids = match known_ids {
                    Some(ids) => self.born(ids),
                    None => self.fresh_ids(len),
                };
                if seat == self.opp && zone == ReserveZone::Hand && !known {
                    for &id in &ids {
                        if self.analysis.doomed.contains(&self.initial_next) {
                            self.doomed.insert(id);
                        }
                        self.drawn_slot.insert(id, self.initial_next);
                        self.initial_next += 1;
                    }
                }
                let card = self.lat(kind, known);
                (EnterSource::Initial { card }, ids)
            }
            KnowledgeSource::Generated { card } => {
                let kind = match card {
                    Reveal::Known(kind) => *kind,
                    Reveal::Hidden => {
                        self.note(ApproxKind::GeneratedKind, at);
                        self.created_kind(at, ApproxKind::GeneratedKind)?
                    }
                };
                let ids = match known_ids {
                    Some(ids) => self.born(ids),
                    None => self.fresh_ids(len),
                };
                (EnterSource::Generated { card: kind }, ids)
            }
            KnowledgeSource::Returned { card } => {
                let ids = match known_ids {
                    Some(ids) => self.born(ids),
                    None => self.fresh_ids(len),
                };
                (EnterSource::Returned { card: *card }, ids)
            }
            KnowledgeSource::Drawn { method } => {
                let ids = match known_ids {
                    Some(names) if seat == self.observer => names.clone(),
                    Some(names) => {
                        let mut ids = Vec::with_capacity(names.len());
                        for &name in names {
                            let candidates = self.drawable(at, seat, method, &ids);
                            ids.push(self.named(name, &candidates, |_, _| true)?);
                        }
                        ids
                    }
                    None => {
                        let mut ids = Vec::with_capacity(len);
                        for i in 0..len {
                            let candidates = self.drawable(at, seat, method, &ids);
                            if candidates.is_empty() {
                                return Err(self.unmatched_draw(method));
                            }
                            let id = self.draw_hidden(at, Site::Draw(i), &candidates)?;
                            let slot = self.analysis.hidden_initial_hand.len() + self.slot;
                            self.drawn_slot.insert(id, slot);
                            if seat == self.opp && self.analysis.doomed.contains(&slot) {
                                self.doomed.insert(id);
                            }
                            ids.push(id);
                            self.slot += 1;
                        }
                        ids
                    }
                };
                for &id in &ids {
                    self.arrived.insert(id, at);
                }
                (
                    EnterSource::Drawn {
                        method: method.clone(),
                    },
                    ids,
                )
            }
            KnowledgeSource::CopyOf { from, of } => {
                let originals = self.copy_sources(at, seat, from, of, cards, len)?;
                let ids = match known_ids {
                    Some(ids) => self.born(ids),
                    None => self.fresh_ids(originals.len()),
                };
                let of = self.lat(originals, of.known().is_some());
                (
                    EnterSource::CopyOf {
                        from: from.clone(),
                        of,
                    },
                    ids,
                )
            }
            KnowledgeSource::Moved { from } => {
                let ids = match known_ids {
                    Some(names) => {
                        let mut ids = Vec::with_capacity(names.len());
                        for &name in names {
                            let candidates = self.zone_ids(seat, *from);
                            ids.push(self.named(name, &candidates, |_, _| true)?);
                        }
                        ids
                    }
                    None => self.hidden_leave(at, seat, *from, len, None, Some(zone))?,
                };
                (EnterSource::Moved { from: *from }, ids)
            }
        };
        // 引く札を選び終えるまでは、手札でなくデッキへ戻る札として見込む。
        if let Some(old) = old {
            self.doomed.remove(&old);
        }
        if zone == ReserveZone::Hand && !matches!(source, EnterSource::Drawn { .. }) {
            for &id in &ids {
                self.arrived.insert(id, at);
            }
        }
        Ok(Event::Enter {
            group,
            seat,
            zone,
            at: position,
            source,
            cards: self.lat(ids, known_ids.is_some()),
        })
    }

    fn copy_sources(
        &mut self,
        at: usize,
        seat: Seat,
        from: &Selector,
        of: &Reveal<Vec<InstanceId>>,
        copies: &Reveal<Vec<InstanceId>>,
        len: usize,
    ) -> Result<Vec<InstanceId>, Dead> {
        if let Reveal::Known(names) = of {
            let mut ids = Vec::with_capacity(names.len());
            for &name in names {
                let candidates = self.selector_ids(from)?;
                ids.push(self.named(name, &candidates, |_, _| true)?);
            }
            return Ok(ids);
        }
        let mut chosen = match self.last_copy.take() {
            Some((last, selector, chosen)) if last + 1 == at && selector == *from => chosen,
            _ => Vec::new(),
        };
        let mut originals = Vec::with_capacity(len);
        for i in 0..len {
            // コピーは元と同じ種類。見えるコピーはその種類、見えないコピーは出どころで決めた種類。
            let wanted = if seat == self.observer {
                copies
                    .known()
                    .and_then(|ids| ids.get(i))
                    .and_then(|id| self.analysis.kinds.get(id).copied())
            } else {
                self.planned_copy(at, from)?
            };
            let candidates: Vec<InstanceId> = self
                .selector_ids(from)?
                .into_iter()
                .filter(|&id| wanted.is_none_or(|kind| self.kind_of(id) == Some(kind)))
                .collect();
            if candidates.is_empty() {
                return Err(Self::missing(wanted));
            }
            // 同じ効果で複数枚コピーするときは別々の個体を選ぶ [rule:copy.enemy-hand-random] [rule:copy.enemy-deck-random]。
            // 連続するコピーが同じ効果によるものかは分からないので、すでに選んだ個体も候補に残し、重みだけ下げる。
            if candidates.iter().any(|id| chosen.contains(id)) {
                self.note(ApproxKind::CopySource, at);
            }
            let odds = self.weigh(&candidates, |this, id| {
                let again = if chosen.contains(&id) { FLOOR } else { 1.0 };
                again
                    * this
                        .kind_of(id)
                        .map_or(1.0, |kind| this.memory.pick_weight(kind, at))
            });
            let pick = self
                .chooser
                .individual(Site::CopySource(i), &candidates, Some(&odds))?;
            let id = candidates[pick];
            if let Some(kind) = self.kind_of(id) {
                self.trail.consumed.push((kind, at));
                if seat == self.observer
                    && let Some(&copy) = copies.known().and_then(|ids| ids.get(i))
                {
                    let arrived = self.arrived.get(&id).copied().unwrap_or(0);
                    self.copied.insert(copy, (kind, arrived));
                }
            }
            chosen.push(id);
            originals.push(id);
        }
        self.last_copy = Some((at, from.clone(), chosen));
        Ok(originals)
    }

    /// 観測者の個体のうち、`at` より後に手札かデッキに居たと分かるものは、ここでは出ていない。
    fn still_here(&self, at: usize, id: InstanceId) -> bool {
        self.analysis
            .own_present
            .get(&id)
            .is_some_and(|&last| last > at)
    }

    /// `at` が手札から隠れて捨てられた出来事なら、`ids` から、捨てると能力が働いて両者に分かるはずの札を除く [rule:discard.hidden]。
    fn keep_silent(&self, at: usize, ids: &mut Vec<InstanceId>) {
        if !matches!(
            self.knowledge.events().get(at),
            Some(KnowledgeEvent::Leave {
                to: LeaveTo::Cemetery,
                from: ReserveZone::Hand,
                cards: Reveal::Hidden,
                ..
            })
        ) {
            return;
        }
        ids.retain(|&id| {
            self.replay
                .reserves()
                .iter()
                .find_map(|reserve| reserve.get(id))
                .is_none_or(|(_, card)| {
                    !self.db.get(card.card()).works_when_discarded(self.db, card)
                })
        });
    }

    /// 手札かデッキから非公開で出る `len` 枚を選ぶ。`to` は手札・デッキ間の移動先。ほかの領域へ出るなら `None`。
    fn hidden_leave(
        &mut self,
        at: usize,
        seat: Seat,
        from: ReserveZone,
        len: usize,
        kinds: Option<&Vec<CardId>>,
        to: Option<ReserveZone>,
    ) -> Result<Vec<InstanceId>, Dead> {
        // すぐ前の選択が同じ領域から同じ枚数を選んでいれば、その個体が出る。
        if let Some(last) = self.last_pick.take()
            && last.at + 1 == at
            && last.zone == (seat, from)
        {
            let zone = self.zone_ids(seat, from);
            let picked: Vec<InstanceId> = self
                .replay
                .groups()
                .get(&last.group)
                .map(|ids| ids.iter().copied().filter(|id| zone.contains(id)).collect())
                .unwrap_or_default();
            if picked.len() == len {
                return Ok(self.recorded_order(seat, from, picked));
            }
        }
        // 「その中の」札を場に出したなら、出たのはまとまりの札。
        let group = self
            .analysis
            .put_from(at)
            .map(|group| self.gathered.get(&group).cloned().unwrap_or_default());
        let mut ids: Vec<InstanceId> = Vec::with_capacity(len);
        for i in 0..len {
            let wanted = kinds.and_then(|kinds| kinds.get(i)).copied();
            let mut candidates: Vec<InstanceId> = self
                .zone_ids(seat, from)
                .into_iter()
                .filter(|id| !ids.contains(id))
                .filter(|id| group.as_ref().is_none_or(|group| group.contains(id)))
                .filter(|&id| wanted.is_none_or(|kind| self.kind_of(id) == Some(kind)))
                .filter(|&id| seat == self.opp || to.is_some() || !self.still_here(at, id))
                .collect();
            self.keep_silent(at, &mut candidates);
            if candidates.is_empty() {
                return Err(Self::missing(wanted));
            }
            let odds = if seat == self.opp {
                let to_deck = to == Some(ReserveZone::Deck);
                self.leave_weights(at, at, &ids, &candidates, to_deck)
            } else {
                self.remembered(at, &candidates)
            };
            let pick = self
                .chooser
                .individual(Site::Leave(i), &candidates, Some(&odds))?;
            let id = candidates[pick];
            if let Some(kind) = self.kind_of(id) {
                self.trail.consumed.push((kind, at));
            }
            ids.push(id);
        }
        Ok(self.recorded_order(seat, from, ids))
    }

    /// 手札から非公開で複数枚が出るときは、選んだ順ではなく手札の並び順で記録する。
    fn recorded_order(
        &self,
        seat: Seat,
        from: ReserveZone,
        mut ids: Vec<InstanceId>,
    ) -> Vec<InstanceId> {
        if from == ReserveZone::Hand {
            let hand = self.zone_cards(seat, from);
            ids.sort_by_key(|&id| hand.iter().position(|c| c.id == id));
        }
        ids
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the fields of the projected leave event are passed one by one"
    )]
    fn leave(
        &mut self,
        at: usize,
        seat: Seat,
        to: LeaveTo,
        from: ReserveZone,
        played: Option<&PublicPlay>,
        cards: &Reveal<Vec<InstanceId>>,
        kinds: &Reveal<Vec<CardId>>,
        len: usize,
    ) -> Result<Event, Dead> {
        let db = self.db;
        // 公開のプレイの値と合うか。
        let fits = |this: &Self, id: InstanceId| {
            let Some(played) = played.filter(|_| to == LeaveTo::Played) else {
                return true;
            };
            let Some((_, card)) = this.replay.reserves().iter().find_map(|r| r.get(id)) else {
                return false;
            };
            let mut report = CheckReport::default();
            check_play(db, card, played, at, &mut report);
            report.passed()
        };
        let ids = match cards {
            Reveal::Known(names) => {
                let mut ids = Vec::with_capacity(names.len());
                for &name in names {
                    let candidates = self.zone_ids(seat, from);
                    let id = self.named(name, &candidates, fits)?;
                    if !candidates.contains(&id) {
                        return Err(Self::missing(self.analysis.kinds.get(&name).copied()));
                    }
                    ids.push(id);
                }
                ids
            }
            Reveal::Hidden => self.hidden_leave(at, seat, from, len, kinds.known(), None)?,
        };
        let own_kinds: Vec<CardId> = ids.iter().filter_map(|&id| self.kind_of(id)).collect();
        let (kind_values, kinds_known) = match kinds {
            Reveal::Known(kinds) => (kinds.clone(), true),
            Reveal::Hidden => (own_kinds, false),
        };
        // 【融合】の素材は、直前に手札から消滅したカード [rule:fusion.revealed]。
        if from == ReserveZone::Hand && to == LeaveTo::Banished {
            self.last_hand_banished = Some(kind_values.clone());
        }
        if to == LeaveTo::Banished && seat == self.opp {
            self.banished.extend(kind_values.iter().copied());
        }
        if let LeaveTo::Board(unit) = to
            && let Some(&id) = ids.first()
        {
            self.board_entry.insert(unit, id);
        }
        if matches!(to, LeaveTo::Played | LeaveTo::Board(_)) {
            for &id in &ids {
                let Some((_, card)) = self.replay.reserves().iter().find_map(|r| r.get(id)) else {
                    continue;
                };
                if to == LeaveTo::Played {
                    let form = played
                        .and_then(|play| play.played_as)
                        .unwrap_or(card.card());
                    let changed = db.get(form).kind == cardsim_core::CardKind::Follower
                        && card.cost(db.get(card.card())) != db.get(card.card()).cost;
                    self.played_cost_changed.insert(id, changed);
                }
                self.played.insert(id, card.clone());
            }
        }
        Ok(Event::Leave {
            seat,
            to,
            from,
            played: played.cloned(),
            cards: self.lat(ids, cards.known().is_some()),
            kinds: self.lat(kind_values, kinds_known),
        })
    }

    fn burned(
        &mut self,
        at: usize,
        seat: Seat,
        method: &DrawMethod,
        card: &Reveal<InstanceId>,
        kind: &Reveal<CardId>,
    ) -> Result<Event, Dead> {
        self.returned[seat.index()].clear();
        let id = match card {
            Reveal::Known(name) => {
                let candidates = self.zone_ids(seat, ReserveZone::Deck);
                self.named(*name, &candidates, |_, _| true)?
            }
            Reveal::Hidden => {
                let wanted = kind.known().copied();
                let candidates: Vec<InstanceId> = self
                    .drawable(at, seat, method, &[])
                    .into_iter()
                    .filter(|&id| wanted.is_none_or(|kind| self.kind_of(id) == Some(kind)))
                    .filter(|&id| !self.named_later(at, id))
                    .filter(|&id| seat == self.opp || !self.still_here(at, id))
                    .collect();
                if candidates.is_empty() {
                    return Err(match wanted {
                        Some(_) => Self::missing(wanted),
                        None => self.unmatched_draw(method),
                    });
                }
                if seat == self.opp {
                    let id = self.draw_hidden(at, Site::Burned, &candidates)?;
                    self.slot += 1;
                    id
                } else {
                    let pick = self.chooser.individual(Site::Burned, &candidates, None)?;
                    candidates[pick]
                }
            }
        };
        let (kind, kind_known) = match kind {
            Reveal::Known(kind) => (*kind, true),
            Reveal::Hidden => (self.kind_of(id).ok_or(Dead::Other)?, false),
        };
        Ok(Event::Burned {
            seat,
            method: method.clone(),
            card: Latent::secret(id),
            kind: self.lat(kind, kind_known),
        })
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the fields of the projected pick event are passed one by one"
    )]
    fn pick(
        &mut self,
        at: usize,
        from: &Selector,
        by: Picker,
        out: GroupRef,
        picked: &Reveal<Vec<InstanceId>>,
        count: &Reveal<usize>,
        leaves: bool,
        required: bool,
    ) -> Result<Event, Dead> {
        let (ids, known) = match picked {
            Reveal::Known(names) => {
                let candidates = self.selector_ids(from)?;
                let mut ids = Vec::with_capacity(names.len());
                for &name in names {
                    ids.push(self.named(name, &candidates, |_, _| true)?);
                }
                (ids, true)
            }
            Reveal::Hidden => {
                let mut candidates = self.selector_ids(from)?;
                // 選んだ札が直後に非公開で移動するなら、移動後の状態を見込んで選ぶ。
                // プレイヤーの選択は1枚ずつ積むので、同じ枠の選択が続けばその後の移動を見る。
                let last = match by {
                    Picker::Player(_) => self.selection_end(at, out),
                    _ => at,
                };
                // 効果や乱数で選んだ札が領域に残る場合は、直後の移動から選択を推定しない。
                let moves =
                    (leaves && *count != Reveal::Known(0)) || matches!(by, Picker::Player(_));
                let goes = if moves {
                    self.moved_next(last, from)
                } else {
                    None
                };
                let zone = selector_zone(from);
                // 重複を消滅させるときは同名のカードを1枚ずつ残す。
                let mut quota = matches!(
                    from,
                    Selector::Zone { narrow, .. } if narrow.keeps_one_of_each()
                )
                .then(|| self.duplicate_quota(&candidates));
                let public = match (by, count) {
                    (Picker::Effect(_) | Picker::Random(_), Reveal::Known(n)) => Some(*n),
                    _ => None,
                };
                // 公開された枚数と候補数が矛盾する経歴は除く。
                // 効果では選ぶべき枚数が決まる。乱数では候補があれば1枚以上、候補数以下の範囲で選ぶ。
                if let Some(public) = public {
                    let matching = quota
                        .as_ref()
                        .map_or(candidates.len(), |quota| quota.values().sum());
                    let agrees = match by {
                        Picker::Random(_) => matching >= public && (public > 0 || matching == 0),
                        Picker::Effect(_) | Picker::Player(_) => matching == public,
                    };
                    if !agrees {
                        return Err(match from {
                            Selector::Zone {
                                filter,
                                narrow: Narrow::All,
                                ..
                            } if matching < public => Dead::Missing {
                                kinds: self.listed(|def, cost| filter.matches_at(def, cost)),
                            },
                            Selector::Zone { .. }
                            | Selector::Choice { .. }
                            | Selector::Group(_)
                            | Selector::Element { .. }
                            | Selector::FuseTarget { .. } => Dead::Other,
                        });
                    }
                }
                if let Some((_, to)) = goes
                    && to.is_none()
                    && zone.is_some_and(|(seat, _)| seat == self.observer)
                {
                    candidates.retain(|&id| !self.still_here(last + 1, id));
                }
                if goes.is_some() {
                    self.keep_silent(last + 1, &mut candidates);
                }
                // 除いた後も、公開の枚数だけ選べる必要がある。
                if public.is_some_and(|public| self.removable(&candidates, quota.as_ref()) < public)
                {
                    return Err(Dead::Other);
                }
                let n = match (count, by) {
                    (Reveal::Known(n), _) => *n,
                    // プレイヤーの選択は1枚ずつ積む。
                    (Reveal::Hidden, Picker::Player(_)) => 1,
                    (Reveal::Hidden, Picker::Random(_)) => {
                        self.random_pick_count(at, candidates.len())
                    }
                    // 枚数が非公開の効果では候補をすべて選ぶ。
                    (Reveal::Hidden, Picker::Effect(_)) => candidates.len(),
                };
                let deck_effect = matches!(by, Picker::Effect(_))
                    && zone.is_some_and(|(_, zone)| zone == ReserveZone::Deck);
                // 同じ枠で先に選んだ札も一緒に出る。
                let before: Vec<InstanceId> =
                    self.replay.groups().get(&out).cloned().unwrap_or_default();
                let mut ids = Vec::new();
                while ids.len() < n && !candidates.is_empty() {
                    // 選んだ後で変身する札も、手札から出る札と同じ重みで選ぶ。
                    // 選択と変身の間に手札の能力に関する出来事が入ることがあるので、選択のまとまりを手がかりに変身を探す。
                    let chosen = [before.as_slice(), &ids].concat();
                    let turned = self.turned_later(at, out, chosen.len());
                    // 相手の手札か山札から抜ける選択なら、デッキに戻すかどうか。
                    let removes = match (goes, zone) {
                        (Some((_, to)), Some((seat, _))) if seat == self.opp => {
                            Some(to == Some(ReserveZone::Deck))
                        }
                        (None, Some((seat, ReserveZone::Hand))) if seat == self.opp && turned => {
                            Some(false)
                        }
                        _ => None,
                    };
                    let odds = match removes {
                        // デッキから消滅する枚数はカードIDごとに決まるので、後で名指す個体を残すために重みを使う。
                        _ if deck_effect => self.spare(at, &candidates, false),
                        Some(to_deck) if last == at => {
                            self.leave_weights(at + 1, at, &chosen, &candidates, to_deck)
                        }
                        // 選択が続く間は、後で使う札の重みを下限まで下げるだけにする。
                        // 先の引きでは残りの選択が条件を満たす確率を計算していないので、ここで見込みを使うと割合が偏る。
                        Some(to_deck) => self.spare(at, &candidates, to_deck),
                        None => self.remembered(at, &candidates),
                    };
                    let i =
                        self.chooser
                            .individual(Site::Pick(ids.len()), &candidates, Some(&odds))?;
                    let id = candidates.remove(i);
                    if let Some(kind) = self.kind_of(id) {
                        self.trail.consumed.push((kind, at));
                        if let Some(left) = quota.as_mut().and_then(|quota| quota.get_mut(&kind)) {
                            *left -= 1;
                            if *left == 0 {
                                candidates.retain(|&other| self.kind_of(other) != Some(kind));
                            }
                        }
                    }
                    ids.push(id);
                }
                if let Some((seat, ReserveZone::Deck)) = zone
                    && deck_effect
                {
                    // `core` と同じくカードIDと状態の順に消滅を記録する。
                    ids = self.in_deck_order(seat, &ids);
                }
                // `Element` がまとまりの中の位置で個体を指すので、効果で選んだ札を手札の順に並べ直す。
                if let Some((seat, ReserveZone::Hand)) = zone
                    && matches!(by, Picker::Effect(_))
                {
                    ids = self.recorded_order(seat, ReserveZone::Hand, ids);
                }
                if required && ids.is_empty() {
                    let wanted = match from {
                        Selector::FuseTarget { card, .. } => Some(*card),
                        Selector::Zone { .. }
                        | Selector::Choice { .. }
                        | Selector::Group(_)
                        | Selector::Element { .. } => None,
                    };
                    return Err(Self::missing(wanted));
                }
                self.trail.picks.push(at);
                if let Some(zone) = zone
                    && moves
                {
                    self.last_pick = Some(LastPick {
                        at,
                        group: out,
                        zone,
                    });
                }
                (ids, false)
            }
        };
        Ok(Event::Pick {
            from: from.clone(),
            count: self.lat(ids.len(), count.known().is_some()),
            by,
            out,
            picked: self.lat(ids, known),
            leaves,
            required,
        })
    }

    /// カードIDごとに消滅させる枚数。`duplicates` はデッキに同名のカードが2枚以上ある個体すべて。
    fn duplicate_quota(&self, duplicates: &[InstanceId]) -> BTreeMap<CardId, usize> {
        let mut quota = BTreeMap::new();
        for kind in duplicates.iter().filter_map(|&id| self.kind_of(id)) {
            *quota.entry(kind).or_insert(0) += 1;
        }
        // 同名のカードを1枚ずつ残す [rule:deck.dedupe]。
        for left in quota.values_mut() {
            *left -= 1;
        }
        quota
    }

    /// `candidates` から選べる枚数の上限。`quota` があればカードIDごとに上限を適用する。
    fn removable(
        &self,
        candidates: &[InstanceId],
        quota: Option<&BTreeMap<CardId, usize>>,
    ) -> usize {
        let Some(quota) = quota else {
            return candidates.len();
        };
        quota
            .iter()
            .map(|(&kind, &left)| {
                left.min(
                    candidates
                        .iter()
                        .filter(|&&id| self.kind_of(id) == Some(kind))
                        .count(),
                )
            })
            .sum()
    }

    /// `seat` のデッキの個体をカードIDと状態の順（[`ReserveCard::deck_order`]）に並べる。
    fn in_deck_order(&self, seat: Seat, ids: &[InstanceId]) -> Vec<InstanceId> {
        let deck = self.zone_cards(seat, ReserveZone::Deck);
        let mut cards: Vec<&ReserveCard> = ids
            .iter()
            .filter_map(|&id| deck.iter().find(|card| card.id == id))
            .collect();
        cards.sort_by(|a, b| a.deck_order(b));
        cards.into_iter().map(|card| card.id).collect()
    }

    /// 覚えた食い違いに基づく重み。後で名指す相手の札は、再び名指せるようデッキに戻る場合を除いて重みを下限まで下げる。
    fn spare(&self, at: usize, ids: &[InstanceId], to_deck: bool) -> Estimate {
        let weights = ids
            .iter()
            .map(|&id| {
                if !to_deck && self.named_later(at, id) {
                    return 0.0;
                }
                self.kind_of(id)
                    .map_or(1.0, |kind| self.memory.pick_weight(kind, at))
            })
            .collect();
        floored(weights)
    }

    /// `at` で選んだまとまり `group` の `index` 番の札が、後で変身するか。
    fn turned_later(&self, at: usize, group: GroupRef, index: usize) -> bool {
        self.knowledge.events()[at + 1..]
            .iter()
            .any(|event| match event {
                KnowledgeEvent::Transform { at: selector, .. } => match selector {
                    Selector::Group(of) => *of == group,
                    Selector::Element {
                        group: of,
                        index: i,
                    } => *of == group && *i == index,
                    Selector::Zone { .. }
                    | Selector::Choice { .. }
                    | Selector::FuseTarget { .. } => false,
                },
                _ => false,
            })
    }

    /// `at` から同じまとまり `group` に続けて積んだ選択のうち、最後の出来事の番号。
    fn selection_end(&self, at: usize, group: GroupRef) -> usize {
        let next = &self.knowledge.events()[at + 1..];
        at + next
            .iter()
            .take_while(|event| matches!(event, KnowledgeEvent::Pick { out, .. } if *out == group))
            .count()
    }

    /// 手札内で乱数で選んだ枚数は移動から推定できないので、候補があれば1枚とする。
    fn random_pick_count(&mut self, at: usize, candidates: usize) -> usize {
        if candidates > 1 {
            self.note(ApproxKind::PickCount, at);
        }
        self.chooser.count(candidates.min(1)).min(candidates)
    }

    /// 直後に `from` の席と領域から非公開で札が出るなら、その枚数を返す。手札・デッキ間の移動なら移動先も返す。
    fn moved_next(&self, at: usize, from: &Selector) -> Option<(usize, Option<ReserveZone>)> {
        let zone = selector_zone(from)?;
        let (seat, from, to, len) = match self.knowledge.events().get(at + 1)? {
            KnowledgeEvent::Leave {
                seat,
                from,
                cards: Reveal::Hidden,
                len,
                ..
            } => (*seat, *from, None, *len),
            KnowledgeEvent::Enter {
                seat,
                zone: to,
                source: KnowledgeSource::Moved { from },
                cards: Reveal::Hidden,
                len,
                ..
            } => (*seat, *from, Some(*to), *len),
            _ => return None,
        };
        ((seat, from) == zone).then_some((len, to))
    }

    fn transform_kind(
        &mut self,
        seat: Seat,
        from: CardId,
        into: CardId,
        ids: &Reveal<Vec<(InstanceId, InstanceId)>>,
    ) -> Result<Event, Dead> {
        let of_kind: Vec<InstanceId> = self
            .all_ids(seat)
            .into_iter()
            .filter(|&id| self.kind_of(id) == Some(from))
            .collect();
        let (pairs, known) = match ids {
            Reveal::Known(names) => {
                let mut pairs = Vec::with_capacity(names.len());
                for &(old, new) in names {
                    let old = self.named(old, &of_kind, |_, _| true)?;
                    self.bind(new, new);
                    pairs.push((old, new));
                }
                (pairs, true)
            }
            Reveal::Hidden => {
                let pairs: Vec<(InstanceId, InstanceId)> =
                    of_kind.iter().map(|&old| (old, self.fresh())).collect();
                (pairs, false)
            }
        };
        for &(old, new) in &pairs {
            if let Some(&at) = self.arrived.get(&old) {
                self.arrived.insert(new, at);
            }
        }
        Ok(Event::TransformKind {
            seat,
            from,
            into,
            ids: self.lat(pairs, known),
        })
    }

    fn transform(
        &mut self,
        at: usize,
        selector: &Selector,
        from: &Reveal<Vec<InstanceId>>,
        into: &Reveal<CardId>,
        out: GroupRef,
        ids: &Reveal<Vec<InstanceId>>,
    ) -> Result<Event, Dead> {
        let (old, old_known) = match from {
            Reveal::Known(names) => {
                let candidates = self.selector_ids(selector)?;
                let mut old = Vec::with_capacity(names.len());
                for &name in names {
                    old.push(self.named(name, &candidates, |_, _| true)?);
                }
                (old, true)
            }
            Reveal::Hidden => (self.selector_ids(selector)?, false),
        };
        let (kind, into_known) = match into {
            Reveal::Known(kind) => (*kind, true),
            Reveal::Hidden => {
                self.note(ApproxKind::Transform, at);
                (self.created_kind(at, ApproxKind::Transform)?, false)
            }
        };
        let (new, new_known) = match ids {
            Reveal::Known(names) => (self.born(names), true),
            Reveal::Hidden => (self.fresh_ids(old.len()), false),
        };
        for (&old, &new) in old.iter().zip(&new) {
            if let Some(&at) = self.arrived.get(&old) {
                self.arrived.insert(new, at);
            }
        }
        Ok(Event::Transform {
            at: selector.clone(),
            from: self.lat(old, old_known),
            into: self.lat(kind, into_known),
            out,
            ids: self.lat(new, new_known),
        })
    }

    /// 観測者に見えない起点の欄を、その時点の状態で埋める。
    fn fill_hand_origin(&self, origin: &HandOrigin, controller: Seat, at: usize) -> HandOrigin {
        if controller == self.observer {
            return origin.clone();
        }
        match origin {
            HandOrigin::Drawn { .. } => {
                let drawn = self.replay.last_drawn[controller.index()]
                    .and_then(|id| self.replay.reserves()[controller.index()].get(id));
                let Some((_, card)) = drawn else {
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
                let events = self.knowledge.events();
                let changed = hand_origin_actor(origin, None, events, at, controller)
                    .and_then(|name| self.played_cost_changed.get(&self.mapped(name)));
                let Some(&changed) = changed else {
                    return origin.clone();
                };
                let mut filled = *played;
                filled.cost_changed_follower = Some(changed);
                HandOrigin::CardPlayed { played: filled }
            }
            other => other.clone(),
        }
    }

    /// 相手の起点グループの能力を、たどり直した手札で働かせる。
    fn fire_hand_group(&mut self, group: GroupRef, public: HandPublic) -> Result<(), Dead> {
        let steps = self
            .replay
            .hand_steps(group, public)
            .map_err(|_| Dead::Other)?;
        for step in steps {
            let event = match step {
                HandStep::Mutate { index, op } => Event::Mutate {
                    at: Selector::Element { group, index },
                    op,
                },
                HandStep::Transform { index, id, into } => {
                    let to = self.fresh();
                    if let Some(&at) = self.arrived.get(&id) {
                        self.arrived.insert(to, at);
                    }
                    let out = GroupRef::private(self.opp, self.next_private_group);
                    self.next_private_group += 1;
                    Event::Transform {
                        at: Selector::Element { group, index },
                        from: self.lat(vec![id], false),
                        into: self.lat(into, false),
                        out,
                        ids: self.lat(vec![to], false),
                    }
                }
            };
            self.apply(Event::Private {
                owner: self.opp,
                event: Box::new(event),
            })?;
        }
        Ok(())
    }

    /// 結果を隠す選択肢を一様に選び直し、変化を持ち主だけが知る段として積む [rule:visible.random-option-hidden]。
    fn fire_hidden_options(
        &mut self,
        group: GroupRef,
        n: u8,
        options: &[cardsim_core::Effect],
        active: Option<Seat>,
    ) -> Result<(), Dead> {
        // まとまりが空なら、変化は積まれない。
        if self.gathered.get(&group).is_none_or(Vec::is_empty) {
            return Ok(());
        }
        let changes = option_changes(
            options,
            &cardsim_core::effect::Target::Added,
            self.opp,
            active,
        );
        let unaffected = self
            .replay
            .resolve(&Selector::Group(group))
            .map_err(|_| Dead::Other)?
            .is_empty();
        let picked = self
            .chooser
            .hidden_options(&changes, usize::from(n), unaffected)?;
        for index in picked {
            for op in &changes[index] {
                self.apply(Event::Private {
                    owner: self.opp,
                    event: Box::new(Event::Mutate {
                        at: Selector::Group(group),
                        op: op.clone(),
                    }),
                })?;
            }
        }
        Ok(())
    }

    // ----- 仕上げ -----------------------------------------------------------

    /// 観測者が持つコピーの値が、本人の知識と合うか。
    ///
    /// コピーは元の札の値を引き継ぐ [rule:copy.inherits]。合わなければ、元の札が手札に来た時期が違う。
    fn check_copies(&self) -> Result<(), Dead> {
        let replayed = own_hand(self.knowledge, &self.replay);
        let cards: Vec<(CardId, usize)> = self
            .knowledge
            .own()
            .hand
            .iter()
            .filter(|known| replayed.iter().any(|c| c.id == known.id && c != *known))
            .filter_map(|known| self.copied.get(&known.id).copied())
            .collect();
        if cards.is_empty() {
            Ok(())
        } else {
            Err(Dead::Mismatch { cards })
        }
    }

    fn finish(self) -> Result<Walked, Dead> {
        let reserve = &self.replay.reserves()[self.opp.index()];
        let public = &self.knowledge.board().players[self.opp.index()];
        if reserve.hand.len() != public.hand_len || reserve.deck.len() != public.deck_len {
            return Err(Dead::Other);
        }
        self.check_copies()?;
        let renames: BTreeMap<InstanceId, InstanceId> = self
            .names
            .iter()
            .filter(|&(name, id)| name != id)
            .map(|(&name, &id)| (id, name))
            .collect();
        let rename = |id: &mut InstanceId| {
            if let Some(&name) = renames.get(id) {
                *id = name;
            }
        };
        let mut hand = reserve.hand.clone();
        let mut deck = reserve.deck.clone();
        hand.iter_mut()
            .chain(deck.iter_mut())
            .for_each(|c| rename(&mut c.id));
        let mut completed = self.completed;
        for event in &mut completed {
            rename_event(event, &rename);
        }
        Ok(Walked {
            completed,
            hand,
            deck,
            banished: self.banished,
            unit_private: self.unit_private,
            next_synth: self.next_synth,
            approximations: self.approx,
        })
    }
}

fn rename_event(event: &mut Event, rename: &impl Fn(&mut InstanceId)) {
    let all = |ids: &mut Vec<InstanceId>| ids.iter_mut().for_each(rename);
    match event {
        Event::Enter { source, cards, .. } => {
            all(&mut cards.truth);
            if let EnterSource::CopyOf { of, .. } = source {
                all(&mut of.truth);
            }
        }
        Event::Leave { cards, .. } | Event::Gathered { cards, .. } => all(&mut cards.truth),
        Event::Burned { card, .. } => rename(&mut card.truth),
        Event::Pick { picked, .. } => all(&mut picked.truth),
        Event::Rekey { from, .. } => rename(&mut from.truth),
        Event::Transform { from, ids, .. } => {
            all(&mut from.truth);
            all(&mut ids.truth);
        }
        Event::TransformKind { ids, .. } => {
            for (old, new) in &mut ids.truth {
                rename(old);
                rename(new);
            }
        }
        Event::HandGroupQueued {
            snapshot, subject, ..
        } => {
            snapshot.truth.iter_mut().for_each(|(id, _)| rename(id));
            if let Some(subject) = subject {
                rename(subject);
            }
        }
        Event::Private { event, .. } => rename_event(event, rename),
        Event::TurnStart { .. }
        | Event::Mutate { .. }
        | Event::HandGroupResolved { .. }
        | Event::HiddenOptions { .. }
        | Event::DeckLacks { .. }
        | Event::PutFromGroup { .. }
        | Event::Random { .. } => {}
    }
}
