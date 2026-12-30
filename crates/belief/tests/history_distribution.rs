//! 小さな問題の経歴を総当たりで列挙し、進め直しで作る候補の出方と比べる。
//!
//! 総当たりは、隠れた所の選択肢をすべて試して `Replay` で進め、`check` を通るものを残す。
//! 経歴の確率は各抽選（引き・隠れた選択）の確率の積。抽選結果が同じで名前の結び方だけが違う経歴には確率を等分する。
//!
//! 総当たりでは `check` に加えて次の条件を課す。
//! - マリガンで戻した札は、同じ引き直しで引かない [rule:deck.mulligan-redraw]。
//! - 隠れた選択のすぐ次の出来事が、同じ領域からの隠れた移動なら、選んだ個体が出る。選んだ札をすぐ動かす効果だけが、この並びを積む。
//! - 次の移動からも枚数の分からない乱数の選択は、1枚を選ぶ。枚数が知識に載らないので、そう決めた近似。

#![expect(
    clippy::print_stdout,
    reason = "the comparison tables are read from the test output"
)]

use std::collections::BTreeMap;

use cardsim_belief::{
    Generator, HandStep, Hypothesis, KnowledgeEvent, KnowledgeSource, KnownList, PlayerKnowledge,
    Replay, Reveal, check,
};
use cardsim_core::{
    Action, CardDb, CardId, DrawMethod, EnterSource, Event, Game, InstanceId, Latent, LeaveTo,
    Picker, ReserveZone, Seat, SeatSet, Selector, Trace,
};

mod common;
use common::{
    BANISH_HAND_SPELL, BLANK_SPELL, BOOST_SPELL, CHEAP_DRAW_SPELL, COPY_HAND_SPELL, COSTLY,
    DISCOUNT_FOLLOWER, FREE_DRAW_SPELL, GROWING_SPELL, GROWN_TOKEN, HAND_DOWN_SPELL, HEAVY,
    HEAVY_LAST_WORDS, KIND_TRANSFORM_SPELL, PICK_SPELL, RANDOM_DISCARD_SPELL, RANDOM_PICK_SPELL,
    TWO_HAND_TO_DECK_SPELL, choose_hand, db, end_turn, give, give_hand_card, next_draw_is, play,
    walked, world,
};

/// 選択肢の番号の並びを辞書順にすべてたどる。
#[derive(Default)]
struct Chooser {
    /// 選んだ番号、選択肢の数、抽選かどうか。
    path: Vec<(usize, usize, bool)>,
    cursor: usize,
}

impl Chooser {
    fn choose(&mut self, n: usize, lottery: bool) -> usize {
        if self.cursor == self.path.len() {
            self.path.push((0, n, lottery));
        }
        let (i, _, _) = self.path[self.cursor];
        self.cursor += 1;
        i
    }

    /// 次の並びへ。無ければ偽。
    fn advance(&mut self) -> bool {
        self.cursor = 0;
        while let Some(last) = self.path.pop() {
            if last.0 + 1 < last.1 {
                self.path.push((last.0 + 1, last.1, last.2));
                return true;
            }
        }
        false
    }

    /// 抽選で選んだ番号の並びとその確率。
    fn lottery(&self) -> (Vec<usize>, f64) {
        let lots = self.path[..self.cursor].iter().filter(|c| c.2);
        let key = lots.clone().map(|c| c.0).collect();
        (key, lots.map(|c| 1.0 / c.1 as f64).product())
    }
}

/// 1本の経歴を作る途中。
struct Attempt<'a> {
    db: &'a CardDb,
    knowledge: &'a PlayerKnowledge,
    chooser: &'a mut Chooser,
    replay: Replay<'a>,
    completed: Vec<Event>,
    names: BTreeMap<InstanceId, InstanceId>,
    next_id: u32,
    initial_hand: Vec<CardId>,
    deck_rest: Vec<CardId>,
    board_entry: BTreeMap<InstanceId, InstanceId>,
    returned: Vec<InstanceId>,
    last_pick: Option<(usize, (Seat, ReserveZone), Vec<InstanceId>)>,
}

impl Attempt<'_> {
    fn opp(&self) -> Seat {
        self.knowledge.seat().other()
    }

    fn fresh(&mut self) -> InstanceId {
        self.next_id += 1;
        InstanceId(self.next_id)
    }

    fn zone(&self, seat: Seat, zone: ReserveZone) -> Vec<(InstanceId, CardId)> {
        let reserve = &self.replay.reserves()[seat.index()];
        let cards = match zone {
            ReserveZone::Hand => &reserve.hand,
            ReserveZone::Deck => &reserve.deck,
        };
        cards.iter().map(|c| (c.id, c.card())).collect()
    }

    fn ids(&self, selector: &Selector) -> Vec<InstanceId> {
        let reserves = self.replay.reserves();
        self.replay
            .resolve(selector)
            .expect("the selector resolves")
            .into_iter()
            .map(|(seat, zone, i)| match zone {
                ReserveZone::Hand => reserves[seat.index()].hand[i].id,
                ReserveZone::Deck => reserves[seat.index()].deck[i].id,
            })
            .collect()
    }

    fn lot(&mut self, candidates: &[InstanceId]) -> Option<InstanceId> {
        if candidates.is_empty() {
            return None;
        }
        Some(candidates[self.chooser.choose(candidates.len(), true)])
    }

    /// すぐ次の出来事が、`from` の席と領域から隠れて出る移動なら、その枚数。
    fn moved_next(&self, at: usize, from: (Seat, ReserveZone)) -> Option<usize> {
        match self.knowledge.events().get(at + 1)? {
            KnowledgeEvent::Leave {
                seat,
                from: zone,
                cards: Reveal::Hidden,
                len,
                ..
            } => ((*seat, *zone) == from).then_some(*len),
            KnowledgeEvent::Enter {
                seat,
                source: KnowledgeSource::Moved { from: zone },
                cards: Reveal::Hidden,
                len,
                ..
            } => ((*seat, *zone) == from).then_some(*len),
            _ => None,
        }
    }

    /// 知識の中の名前を `candidates` のうち名前の無い個体に結ぶ。
    fn name(
        &mut self,
        name: InstanceId,
        candidates: &[InstanceId],
        kind: Option<CardId>,
    ) -> Option<InstanceId> {
        if name.hidden_owner() != Some(self.opp()) {
            return Some(name);
        }
        if let Some(&id) = self.names.get(&name) {
            return Some(id);
        }
        let reserve = &self.replay.reserves()[self.opp().index()];
        let free: Vec<InstanceId> = candidates
            .iter()
            .copied()
            .filter(|id| !self.names.values().any(|bound| bound == id))
            .filter(|&id| kind.is_none_or(|k| reserve.get(id).is_some_and(|(_, c)| c.card() == k)))
            .collect();
        if free.is_empty() {
            return None;
        }
        let id = free[self.chooser.choose(free.len(), false)];
        self.names.insert(name, id);
        Some(id)
    }

    fn lat<T>(&self, truth: T, known: bool) -> Latent<T> {
        let seats = if known {
            SeatSet::ALL
        } else {
            SeatSet::of(self.opp())
        };
        Latent::new(truth, seats)
    }

    fn apply(&mut self, event: Event) -> Option<()> {
        self.replay.apply(&event).ok()?;
        self.completed.push(event);
        Some(())
    }

    fn draw(
        &mut self,
        seat: Seat,
        method: &DrawMethod,
        taken: &[InstanceId],
    ) -> Option<InstanceId> {
        let reserve = &self.replay.reserves()[seat.index()];
        let matching: Vec<(InstanceId, u8)> = reserve
            .deck
            .iter()
            .filter(|c| !taken.contains(&c.id) && !self.returned.contains(&c.id))
            .filter_map(|c| {
                let def = self.db.get(c.card());
                let cost = cardsim_core::state::deck_card_cost(c, def);
                method
                    .filter()
                    .is_none_or(|f| f.matches_at(def, cost))
                    .then_some((c.id, cost))
            })
            .collect();
        assert!(
            !matches!(method, DrawMethod::HighestCost(_)),
            "not used by these boards"
        );
        let ids: Vec<InstanceId> = matching.iter().map(|m| m.0).collect();
        self.lot(&ids)
    }

    fn event(&mut self, at: usize, known: &KnowledgeEvent) -> Option<()> {
        match known {
            KnowledgeEvent::Enter {
                group,
                seat,
                zone,
                at: position,
                source,
                cards,
                len,
            } => {
                let position = position.unwrap_or(0);
                let hand = self.zone(*seat, ReserveZone::Hand);
                // マリガンで戻るカードは、同じマリガンの引き直しでは引かない。
                let redraw = *zone == ReserveZone::Hand
                    && matches!(source, KnowledgeSource::Drawn { .. })
                    && position < hand.len();
                if redraw {
                    self.returned.push(hand[position].0);
                } else {
                    self.returned.clear();
                }
                let known_ids = cards.known();
                if let Some(ids) = known_ids
                    && !matches!(source, KnowledgeSource::Drawn { .. })
                {
                    for &id in ids {
                        self.names.insert(id, id);
                    }
                }
                let fresh = |this: &mut Self, n: usize| -> Vec<InstanceId> {
                    known_ids
                        .cloned()
                        .unwrap_or_else(|| (0..n).map(|_| this.fresh()).collect())
                };
                let (source, ids) = match source {
                    KnowledgeSource::Initial { card } => {
                        let kind = match card {
                            Reveal::Known(kind) => *kind,
                            Reveal::Hidden if *zone == ReserveZone::Hand => {
                                self.initial_hand.remove(0)
                            }
                            Reveal::Hidden => self.deck_rest.remove(0),
                        };
                        let card = self.lat(kind, card.known().is_some());
                        (EnterSource::Initial { card }, fresh(self, *len))
                    }
                    KnowledgeSource::Generated {
                        card: Reveal::Known(card),
                    } => (EnterSource::Generated { card: *card }, fresh(self, *len)),
                    KnowledgeSource::Drawn { method } => {
                        let ids = match known_ids {
                            Some(ids) if *seat == self.knowledge.seat() => ids.clone(),
                            Some(_) => panic!("not used by these boards"),
                            None => {
                                let mut ids = Vec::new();
                                for _ in 0..*len {
                                    ids.push(self.draw(*seat, method, &ids)?);
                                }
                                ids
                            }
                        };
                        (
                            EnterSource::Drawn {
                                method: method.clone(),
                            },
                            ids,
                        )
                    }
                    KnowledgeSource::CopyOf {
                        from,
                        of: Reveal::Hidden,
                    } => {
                        assert_eq!(*len, 1, "these boards copy one card");
                        let candidates = self.ids(from);
                        let of = self.lot(&candidates)?;
                        let of = self.lat(vec![of], false);
                        (
                            EnterSource::CopyOf {
                                from: from.clone(),
                                of,
                            },
                            fresh(self, 1),
                        )
                    }
                    KnowledgeSource::Moved { from } => {
                        assert!(known_ids.is_none(), "not used by these boards");
                        let ids = match self.last_pick.take() {
                            Some((pick_at, picked_zone, picked))
                                if pick_at + 1 == at && picked_zone == (*seat, *from) =>
                            {
                                picked
                            }
                            _ => panic!("these boards move only picked cards"),
                        };
                        (EnterSource::Moved { from: *from }, ids)
                    }
                    other => panic!("not used by these boards: {other:?}"),
                };
                let cards = self.lat(ids, known_ids.is_some());
                self.apply(Event::Enter {
                    group: *group,
                    seat: *seat,
                    zone: *zone,
                    at: position,
                    source,
                    cards,
                })
            }
            KnowledgeEvent::Leave {
                seat,
                to,
                from,
                played,
                cards,
                kinds,
                len,
            } => {
                let zone: Vec<InstanceId> = self.zone(*seat, *from).iter().map(|c| c.0).collect();
                let ids = match cards {
                    Reveal::Known(names) => {
                        let mut ids = Vec::new();
                        for (i, &name) in names.iter().enumerate() {
                            let kind = kinds.known().map(|k| k[i]);
                            let id = self.name(name, &zone, kind)?;
                            if !zone.contains(&id) {
                                return None;
                            }
                            ids.push(id);
                        }
                        ids
                    }
                    Reveal::Hidden => match self.last_pick.take() {
                        Some((pick_at, picked_zone, picked))
                            if pick_at + 1 == at && picked_zone == (*seat, *from) =>
                        {
                            picked
                        }
                        _ => {
                            assert_eq!(*len, 1, "these boards lose one hidden card");
                            vec![self.lot(&zone)?]
                        }
                    },
                };
                if let (LeaveTo::Board(unit), Some(&id)) = (to, ids.first()) {
                    self.board_entry.insert(*unit, id);
                }
                let reserve = &self.replay.reserves()[seat.index()];
                let actual: Vec<CardId> = ids
                    .iter()
                    .filter_map(|&id| reserve.get(id).map(|(_, c)| c.card()))
                    .collect();
                let kinds = match kinds {
                    Reveal::Known(kinds) => self.lat(kinds.clone(), true),
                    Reveal::Hidden => self.lat(actual, false),
                };
                let cards = self.lat(ids, cards.known().is_some());
                self.apply(Event::Leave {
                    seat: *seat,
                    to: *to,
                    from: *from,
                    played: played.clone(),
                    cards,
                    kinds,
                })
            }
            KnowledgeEvent::Pick {
                from,
                by,
                out,
                picked,
                required,
                ..
            } => {
                let (ids, known) = match picked {
                    Reveal::Known(names) => {
                        let candidates = self.ids(from);
                        let mut ids = Vec::new();
                        for &name in names {
                            ids.push(self.name(name, &candidates, None)?);
                        }
                        (ids, true)
                    }
                    Reveal::Hidden => {
                        let mut candidates = self.ids(from);
                        let zone = match from {
                            Selector::Zone { seat, zone, .. }
                            | Selector::Choice { seat, zone, .. } => Some((*seat, *zone)),
                            _ => None,
                        };
                        let ids = match by {
                            Picker::Effect(_) => candidates,
                            _ => {
                                let n = zone
                                    .and_then(|zone| self.moved_next(at, zone))
                                    .unwrap_or(1)
                                    .min(candidates.len());
                                (0..n)
                                    .map(|_| {
                                        let i = self.chooser.choose(candidates.len(), true);
                                        candidates.remove(i)
                                    })
                                    .collect()
                            }
                        };
                        if let Some(zone) = zone {
                            self.last_pick = Some((at, zone, ids.clone()));
                        }
                        (ids, false)
                    }
                };
                let picked = self.lat(ids.clone(), known);
                self.apply(Event::Pick {
                    from: from.clone(),
                    count: ids.len(),
                    by: *by,
                    out: *out,
                    picked,
                    required: *required,
                })
            }
            KnowledgeEvent::Mutate { at: selector, op } => self.apply(Event::Mutate {
                at: selector.clone(),
                op: op.clone(),
            }),
            KnowledgeEvent::Rekey { from, to } => {
                let (id, known) = match from {
                    Reveal::Known(id) => (self.names.get(id).copied().unwrap_or(*id), true),
                    Reveal::Hidden => match self.board_entry.get(to) {
                        Some(&id) => (id, false),
                        None => (self.fresh(), false),
                    },
                };
                let from = self.lat(id, known);
                self.apply(Event::Rekey { from, to: *to })
            }
            KnowledgeEvent::Gathered { group, cards } => {
                let ids = cards.known().expect("not used by these boards").clone();
                let ids: Vec<InstanceId> = ids
                    .iter()
                    .map(|id| self.names.get(id).copied().unwrap_or(*id))
                    .collect();
                let cards = self.lat(ids, true);
                self.apply(Event::Gathered {
                    group: *group,
                    cards,
                })
            }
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
                            .map(|&(id, card)| (self.names.get(&id).copied().unwrap_or(id), card))
                            .collect(),
                        true,
                    ),
                    Reveal::Hidden => (self.replay.expected_snapshot(*controller, origin), false),
                };
                let snapshot = self.lat(list, known);
                self.apply(Event::HandGroupQueued {
                    group: *group,
                    controller: *controller,
                    origin: origin.clone(),
                    snapshot,
                    subject: *subject,
                    public: *public,
                })
            }
            KnowledgeEvent::HandGroupResolved {
                group,
                controller,
                origin,
                public,
            } => {
                self.apply(Event::HandGroupResolved {
                    group: *group,
                    controller: *controller,
                    origin: origin.clone(),
                    public: *public,
                })?;
                if *controller != self.opp() {
                    return Some(());
                }
                let steps = self.replay.hand_steps(*group, *public).ok()?;
                for step in steps {
                    let event = match step {
                        HandStep::Mutate { index, op } => Event::Mutate {
                            at: Selector::Element {
                                group: *group,
                                index,
                            },
                            op,
                        },
                        HandStep::Transform { index, id, into } => {
                            let to = self.fresh();
                            Event::Transform {
                                at: Selector::Element {
                                    group: *group,
                                    index,
                                },
                                from: self.lat(vec![id], false),
                                into: self.lat(into, false),
                                out: cardsim_core::GroupRef::private(self.opp(), 0),
                                ids: self.lat(vec![to], false),
                            }
                        }
                    };
                    self.apply(Event::Private {
                        owner: self.opp(),
                        event: Box::new(event),
                    })?;
                }
                Some(())
            }
            KnowledgeEvent::Random {
                class,
                seat,
                n,
                value,
                drew,
            } => self.apply(Event::Random {
                class: *class,
                seat: *seat,
                n: Latent::new(n.known().copied().unwrap_or(0), SeatSet::ALL),
                value: Latent::new(value.known().expect("known").clone(), SeatSet::ALL),
                drew: *drew,
            }),
            KnowledgeEvent::TransformKind {
                seat,
                from,
                into,
                ids,
            } => {
                assert!(ids.known().is_none(), "not used by these boards");
                let old: Vec<InstanceId> = [ReserveZone::Hand, ReserveZone::Deck]
                    .into_iter()
                    .flat_map(|zone| self.zone(*seat, zone))
                    .filter(|&(_, kind)| kind == *from)
                    .map(|(id, _)| id)
                    .collect();
                let pairs = old.into_iter().map(|old| (old, self.fresh())).collect();
                let ids = self.lat(pairs, false);
                self.apply(Event::TransformKind {
                    seat: *seat,
                    from: *from,
                    into: *into,
                    ids,
                })
            }
            other => panic!("not used by these boards: {other:?}"),
        }
    }
}

/// 記録にある個体IDのうち、名前を結んだものをその名前に置き換える。
fn rename(event: &mut Event, names: &BTreeMap<InstanceId, InstanceId>) {
    visit(event, &mut |id| {
        if let Some((&name, _)) = names
            .iter()
            .find(|&(name, bound)| bound == id && name != id)
        {
            *id = name;
        }
    });
}

/// 記録の中の個体IDを順に訪ねる。
fn visit(event: &mut Event, f: &mut impl FnMut(&mut InstanceId)) {
    match event {
        Event::Enter { source, cards, .. } => {
            if let EnterSource::CopyOf { of, .. } = source {
                of.truth.iter_mut().for_each(&mut *f);
            }
            cards.truth.iter_mut().for_each(f);
        }
        Event::Leave { cards, .. } | Event::Gathered { cards, .. } => {
            cards.truth.iter_mut().for_each(f);
        }
        Event::Pick { picked, .. } => picked.truth.iter_mut().for_each(f),
        Event::Rekey { from, .. } => f(&mut from.truth),
        Event::TransformKind { ids, .. } => {
            for (old, new) in &mut ids.truth {
                f(old);
                f(new);
            }
        }
        Event::Transform { from, ids, .. } => {
            from.truth.iter_mut().for_each(&mut *f);
            ids.truth.iter_mut().for_each(f);
        }
        Event::HandGroupQueued { snapshot, .. } => {
            snapshot.truth.iter_mut().for_each(|(id, _)| f(id));
        }
        Event::Private { event, .. } => visit(event, f),
        _ => {}
    }
}

/// 総当たりで、知識に合う経歴とその確率を数える。
fn enumerate(db: &CardDb, knowledge: &PlayerKnowledge, deck: &[u32]) -> BTreeMap<String, f64> {
    let opp = knowledge.seat().other();
    let initial_hand = knowledge
        .events()
        .iter()
        .filter(|event| {
            matches!(
                event,
                KnowledgeEvent::Enter {
                    seat,
                    zone: ReserveZone::Hand,
                    source: KnowledgeSource::Initial { .. },
                    ..
                } if *seat == opp
            )
        })
        .count();
    let mut chooser = Chooser::default();
    // 抽選結果ごとの確率と、その結果に合う名前の結び方で作った経歴。
    let mut lots: BTreeMap<Vec<usize>, (f64, Vec<String>)> = BTreeMap::new();
    loop {
        let mut rest: Vec<CardId> = deck.iter().map(|&c| CardId::new(c)).collect();
        rest.sort_unstable();
        let hand = (0..initial_hand)
            .map(|_| rest.remove(chooser.choose(rest.len(), true)))
            .collect();
        let mut attempt = Attempt {
            db,
            knowledge,
            chooser: &mut chooser,
            replay: Replay::new(db, &[]),
            completed: Vec::new(),
            names: BTreeMap::new(),
            next_id: 5000,
            initial_hand: hand,
            deck_rest: rest,
            board_entry: BTreeMap::new(),
            returned: Vec::new(),
            last_pick: None,
        };
        let finished = knowledge
            .events()
            .iter()
            .enumerate()
            .all(|(at, known)| attempt.event(at, known).is_some());
        if finished {
            let mut completed = Trace::new();
            for mut event in core::mem::take(&mut attempt.completed) {
                rename(&mut event, &attempt.names);
                completed.push(event);
            }
            let mut opponent_deck: Vec<CardId> = deck.iter().map(|&c| CardId::new(c)).collect();
            opponent_deck.sort_unstable();
            let hypothesis = Hypothesis {
                opponent_deck,
                completed,
            };
            if check(db, knowledge, &hypothesis).passed() {
                let (key, p) = chooser.lottery();
                let entry = lots.entry(key).or_insert((p, Vec::new()));
                assert!(
                    (entry.0 - p).abs() < 1e-12,
                    "the same lots have the same chance"
                );
                entry.1.push(signature(db, opp, &hypothesis.completed));
            }
        }
        if !chooser.advance() {
            break;
        }
    }
    let total: f64 = lots.values().map(|(p, _)| p).sum();
    let mut out: BTreeMap<String, f64> = BTreeMap::new();
    for (p, histories) in lots.into_values() {
        let share = p / total / histories.len() as f64;
        for history in histories {
            *out.entry(history).or_default() += share;
        }
    }
    out
}

/// 経歴を比べる形。個体IDは名指された順の番号にし、初期のデッキの並びは種類の集まりにする。
///
/// 出来事ごとに1行で表す。行頭は出どころ、末尾は関わった個体の種類。記録の付け方の違いは含めない。
fn signature(db: &CardDb, opp: Seat, completed: &Trace) -> String {
    let mut replay = Replay::new(db, &[]);
    let mut labels: BTreeMap<InstanceId, u32> = BTreeMap::new();
    let mut out = String::new();
    let mut initial_deck: Vec<CardId> = Vec::new();
    for event in completed.events() {
        if let Event::Enter {
            seat,
            zone: ReserveZone::Deck,
            source: EnterSource::Initial { card },
            ..
        } = event
            && *seat == opp
        {
            initial_deck.push(card.truth);
            replay.apply(event).expect("replays");
            continue;
        }
        let kind = |replay: &Replay<'_>, id: InstanceId| {
            replay
                .reserves()
                .iter()
                .find_map(|r| r.get(id))
                .map(|(_, c)| c.card().raw())
        };
        let mut mentioned: Vec<InstanceId> = Vec::new();
        let mut shown = event.clone();
        order_sets(&mut shown, &labels);
        visit(&mut shown, &mut |id| {
            mentioned.push(*id);
            let next = u32::try_from(labels.len()).expect("few cards");
            *id = InstanceId(*labels.entry(*id).or_insert(next));
        });
        let before: Vec<Option<u32>> = mentioned.iter().map(|&id| kind(&replay, id)).collect();
        replay.apply(event).expect("replays");
        let kinds: Vec<u32> = mentioned
            .iter()
            .zip(before)
            .filter_map(|(&id, before)| before.or_else(|| kind(&replay, id)))
            .collect();
        out.push_str(&format!("{} {kinds:?}\n", describe(opp, &shown)));
    }
    initial_deck.sort_unstable();
    let reserve = &replay.reserves()[opp.index()];
    let hand: Vec<String> = reserve
        .hand
        .iter()
        .map(|c| format!("{:?} {:?} {:?}", labels.get(&c.id), c.card(), c.state()))
        .collect();
    let mut deck: Vec<String> = reserve
        .deck
        .iter()
        .map(|c| format!("{:?} {:?}", c.card(), c.state()))
        .collect();
    deck.sort();
    out.push_str(&format!("{initial_deck:?}\n{hand:?}\n{deck:?}"));
    out
}

/// 順に意味の無い個体の並び（乱数で選んだ個体と、まとめて動いた個体）を、番号の順にそろえる。
fn order_sets(event: &mut Event, labels: &BTreeMap<InstanceId, u32>) {
    let ids = match event {
        Event::Pick { picked, .. } => &mut picked.truth,
        Event::Enter {
            source: EnterSource::Moved { .. },
            cards,
            ..
        } => &mut cards.truth,
        _ => return,
    };
    ids.sort_by_key(|id| labels.get(id).copied().unwrap_or(u32::MAX));
}

fn describe(opp: Seat, event: &Event) -> String {
    match event {
        Event::Enter {
            seat,
            zone,
            at,
            source,
            cards,
            ..
        } => {
            let (tag, detail) = match source {
                EnterSource::Initial { .. } => ("initial", String::new()),
                EnterSource::Generated { card } => ("generated", format!("{card:?}")),
                EnterSource::Drawn { .. } => ("draw", String::new()),
                EnterSource::CopyOf { of, .. } => ("copy", format!("{:?}", of.truth)),
                EnterSource::Moved { .. } => ("moved", String::new()),
                EnterSource::Returned { card } => ("returned", format!("{card:?}")),
            };
            let owner = if *seat == opp { tag } else { "own" };
            format!("{owner} {zone:?} {at} {detail} {:?}", cards.truth)
        }
        Event::Leave { to, cards, .. } => format!("leave {to:?} {:?}", cards.truth),
        Event::Pick { picked, .. } => format!("pick {:?}", picked.truth),
        Event::Gathered { cards, .. } => format!("gathered {:?}", cards.truth),
        Event::Mutate { at, op } => format!("mutate {at:?} {op:?}"),
        Event::Rekey { from, .. } => format!("rekey {:?}", from.truth),
        Event::TransformKind { ids, .. } => format!("transform-kind {:?}", ids.truth),
        Event::Transform {
            from, into, ids, ..
        } => format!(
            "transform {:?} {:?} {:?}",
            from.truth, into.truth, ids.truth
        ),
        Event::HandGroupQueued { snapshot, .. } => format!("queued {:?}", snapshot.truth),
        Event::Private { event, .. } => format!("private {}", describe(opp, event)),
        other => format!("{:?}", core::mem::discriminant(other)),
    }
}

/// 経歴のうち非公開で決まった部分を1行に要約する。
fn summary(history: &str) -> String {
    history
        .lines()
        .filter_map(|line| {
            let tag = line.split(' ').next()?;
            ["initial", "draw", "pick", "copy", "private"]
                .contains(&tag)
                .then(|| {
                    let kinds = line.rsplit_once(" [").map_or("", |(_, k)| k);
                    format!("{tag}:{}", kinds.trim_end_matches(']'))
                })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// 総当たりの経歴と候補の出方を比べて表を出す。
/// 返すのは、経歴ごとの（出来事の要約, 総当たりの割合, 出た割合）。
fn assert_matches_enumeration(
    name: &str,
    db: &CardDb,
    game: &Game,
    deck: &[u32],
) -> Vec<(String, f64, f64)> {
    let knowledge = PlayerKnowledge::observe(game, Seat::Second).expect("knowledge");
    let expected = enumerate(db, &knowledge, deck);
    assert!(!expected.is_empty(), "{name}: no history");
    let truth = Hypothesis::from_truth(game, Seat::Second).expect("sealed");
    assert!(
        expected.contains_key(&signature(db, Seat::First, &truth.completed)),
        "{name}: the enumeration misses the truth"
    );
    let rarest = expected.values().copied().fold(1.0, f64::min);
    let seeds = (20.0 / rarest).ceil() as u64;
    assert!(
        seeds <= 200_000,
        "{name}: a history of {rarest} is too rare"
    );
    let prior = KnownList::new(deck.iter().map(|&c| CardId::new(c)).collect());
    let generator = Generator::new(db, &knowledge);
    let mut seen: BTreeMap<String, u64> = BTreeMap::new();
    for seed in 0..seeds {
        let candidate = generator
            .generate(&prior, seed)
            .unwrap_or_else(|e| panic!("{name}: seed {seed}: {e}"));
        let history = signature(db, Seat::First, &candidate.hypothesis.completed);
        assert!(
            expected.contains_key(&history),
            "{name}: seed {seed}: not an enumerated history\n{history}"
        );
        *seen.entry(history).or_default() += 1;
    }
    let ratio = |history: &String| seen.get(history).copied().unwrap_or(0) as f64 / seeds as f64;
    let mut rows: Vec<(&String, f64)> = expected.iter().map(|(h, &p)| (h, p)).collect();
    rows.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    println!(
        "== {name}: histories {}, seeds {seeds}, found {}",
        rows.len(),
        seen.len()
    );
    let distance: f64 = rows.iter().map(|&(h, p)| (p - ratio(h)).abs()).sum::<f64>() / 2.0;
    let lowest = rows
        .iter()
        .map(|&(h, p)| ratio(h) / p)
        .fold(f64::INFINITY, f64::min);
    let highest = rows.iter().map(|&(h, p)| ratio(h) / p).fold(0.0, f64::max);
    println!("total variation {distance:.4}, observed/expected {lowest:.2}..{highest:.2}");
    let below = rows.iter().filter(|&&(h, p)| ratio(h) < p / 2.0).count();
    println!("below half: {below}");
    for (i, &(history, p)) in rows.iter().enumerate() {
        let observed = ratio(history);
        let half = observed < p / 2.0;
        // 行の多い盤面は、多い順の先頭と、半分に届かないものだけを出す。
        if i < 20 || half || std::env::var_os("FULL_TABLE").is_some() {
            let mark = if half { "  <half" } else { "" };
            println!("{p:.4} {observed:.4} {}{mark}", summary(history));
        }
    }
    for &(history, p) in &rows {
        assert!(
            seen.contains_key(history),
            "{name}: a history of {p} never appears\n{history}"
        );
    }
    rows.iter()
        .map(|&(history, p)| (summary(history), p, ratio(history)))
        .collect()
}

/// 先攻が指し、後攻が見る盤面。
fn first_turn(db: &CardDb, hand: &[u32], deck: &[u32]) -> Game {
    world(db, hand, deck, &[], &[1; 6], 1)
}

fn whole(hand: &[u32], deck: &[u32]) -> Vec<u32> {
    hand.iter().chain(deck).copied().collect()
}

#[test]
fn two_cards_used_later_come_from_the_draws() {
    let db = db();
    let (hand, deck) = ([FREE_DRAW_SPELL, FREE_DRAW_SPELL], [1, 2, 3, BLANK_SPELL]);
    let mut game = first_turn(&db, &hand, &deck);
    next_draw_is(&mut game, Seat::First, 1);
    play(&mut game, &db, Seat::First, FREE_DRAW_SPELL);
    next_draw_is(&mut game, Seat::First, 2);
    play(&mut game, &db, Seat::First, FREE_DRAW_SPELL);
    play(&mut game, &db, Seat::First, 1);
    play(&mut game, &db, Seat::First, 2);
    assert_matches_enumeration("two later cards", &db, &game, &whole(&hand, &deck));
}

#[test]
fn a_discounted_card_was_drawn_before_the_discount() {
    let db = db();
    let (hand, deck) = (
        [FREE_DRAW_SPELL, BOOST_SPELL],
        [DISCOUNT_FOLLOWER, 1, 2, BLANK_SPELL],
    );
    let mut game = first_turn(&db, &hand, &deck);
    next_draw_is(&mut game, Seat::First, DISCOUNT_FOLLOWER);
    play(&mut game, &db, Seat::First, FREE_DRAW_SPELL);
    play(&mut game, &db, Seat::First, BOOST_SPELL);
    play(&mut game, &db, Seat::First, DISCOUNT_FOLLOWER);
    assert_matches_enumeration("discounted card", &db, &game, &whole(&hand, &deck));
}

#[test]
fn a_hidden_discard_takes_any_card_that_is_not_needed_later() {
    let db = db();
    let (hand, deck) = (
        [FREE_DRAW_SPELL, RANDOM_DISCARD_SPELL, 2],
        [1, 3, BLANK_SPELL],
    );
    let mut game = first_turn(&db, &hand, &deck);
    next_draw_is(&mut game, Seat::First, 1);
    play(&mut game, &db, Seat::First, FREE_DRAW_SPELL);
    give_hand_card(&mut game, 0, 2);
    play(&mut game, &db, Seat::First, RANDOM_DISCARD_SPELL);
    play(&mut game, &db, Seat::First, 1);
    assert_matches_enumeration("hidden discard", &db, &game, &whole(&hand, &deck));
}

#[test]
fn a_hidden_banish_takes_the_cheapest_card() {
    let db = db();
    let (hand, deck) = (
        [FREE_DRAW_SPELL, BANISH_HAND_SPELL, HEAVY],
        [1, COSTLY, BLANK_SPELL],
    );
    let mut game = first_turn(&db, &hand, &deck);
    next_draw_is(&mut game, Seat::First, 1);
    play(&mut game, &db, Seat::First, FREE_DRAW_SPELL);
    give_hand_card(&mut game, 1, 1);
    play(&mut game, &db, Seat::First, BANISH_HAND_SPELL);
    play(&mut game, &db, Seat::First, HEAVY);
    assert_matches_enumeration("hidden banish", &db, &game, &whole(&hand, &deck));
}

#[test]
fn a_filtered_draw_takes_a_card_that_matches() {
    let db = db();
    let (hand, deck) = (
        [CHEAP_DRAW_SPELL, FREE_DRAW_SPELL],
        [1, HEAVY, COSTLY, BLANK_SPELL],
    );
    let mut game = first_turn(&db, &hand, &deck);
    next_draw_is(&mut game, Seat::First, 1);
    play(&mut game, &db, Seat::First, CHEAP_DRAW_SPELL);
    next_draw_is(&mut game, Seat::First, HEAVY);
    play(&mut game, &db, Seat::First, FREE_DRAW_SPELL);
    play(&mut game, &db, Seat::First, HEAVY);
    assert_matches_enumeration("filtered draw", &db, &game, &whole(&hand, &deck));
}

#[test]
fn a_card_that_transformed_in_hand_was_held_before_the_boost() {
    let db = db();
    let (hand, deck) = (
        [FREE_DRAW_SPELL, BOOST_SPELL],
        [GROWING_SPELL, 1, 2, BLANK_SPELL],
    );
    let mut game = first_turn(&db, &hand, &deck);
    next_draw_is(&mut game, Seat::First, GROWING_SPELL);
    play(&mut game, &db, Seat::First, FREE_DRAW_SPELL);
    play(&mut game, &db, Seat::First, BOOST_SPELL);
    play(&mut game, &db, Seat::First, GROWN_TOKEN);
    assert_matches_enumeration("hand transform", &db, &game, &whole(&hand, &deck));
}

#[test]
fn a_card_of_a_changed_kind_may_have_been_either_kind_when_drawn() {
    let db = db();
    let (hand, deck) = (
        [FREE_DRAW_SPELL, KIND_TRANSFORM_SPELL],
        [2, 3, 1, BLANK_SPELL],
    );
    let mut game = first_turn(&db, &hand, &deck);
    next_draw_is(&mut game, Seat::First, 2);
    play(&mut game, &db, Seat::First, FREE_DRAW_SPELL);
    play(&mut game, &db, Seat::First, KIND_TRANSFORM_SPELL);
    play(&mut game, &db, Seat::First, 3);
    assert_matches_enumeration("kind transform", &db, &game, &whole(&hand, &deck));
}

#[test]
fn a_copy_of_a_hidden_card_needs_its_source_in_hand() {
    let db = db();
    let (hand, deck) = ([FREE_DRAW_SPELL, 2], [1, 3, COSTLY, BLANK_SPELL]);
    let mut game = world(&db, &hand, &deck, &[COPY_HAND_SPELL], &[1; 6], 1);
    next_draw_is(&mut game, Seat::First, 1);
    play(&mut game, &db, Seat::First, FREE_DRAW_SPELL);
    give(&mut game, Seat::Second, &[1], &[]);
    end_turn(&mut game, &db);
    give_hand_card(&mut game, 0, 2);
    play(&mut game, &db, Seat::Second, COPY_HAND_SPELL);
    assert_matches_enumeration("copy", &db, &game, &whole(&hand, &deck));
}

#[test]
fn a_hidden_pick_with_no_following_move_takes_one_card() {
    let db = db();
    let (hand, deck) = ([RANDOM_PICK_SPELL, 1, 2], [3, COSTLY, BLANK_SPELL]);
    let mut game = first_turn(&db, &hand, &deck);
    play(&mut game, &db, Seat::First, RANDOM_PICK_SPELL);
    play(&mut game, &db, Seat::First, 1);
    assert_matches_enumeration("hidden pick", &db, &game, &whole(&hand, &deck));
}

#[test]
fn two_cards_picked_to_go_back_to_the_deck_are_the_ones_that_move() {
    let db = db();
    let (hand, deck) = ([TWO_HAND_TO_DECK_SPELL, 1, 2, 3], [COSTLY, BLANK_SPELL]);
    let mut game = first_turn(&db, &hand, &deck);
    play(&mut game, &db, Seat::First, TWO_HAND_TO_DECK_SPELL);
    let kept = game.player(Seat::First).hand[0].card().raw();
    play(&mut game, &db, Seat::First, kept);
    assert_matches_enumeration("back to the deck", &db, &game, &whole(&hand, &deck));

    let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
    let prior = KnownList::new(
        whole(&hand, &deck)
            .iter()
            .map(|&c| CardId::new(c))
            .collect(),
    );
    for candidate in walked(&db, &knowledge, &prior) {
        let events: Vec<&Event> = candidate.hypothesis.completed.events().collect();
        let (mut picked, mut moved) = events
            .windows(2)
            .find_map(|pair| match pair {
                [
                    Event::Pick { picked, .. },
                    Event::Enter {
                        source: EnterSource::Moved { .. },
                        cards,
                        ..
                    },
                ] => Some((picked.truth.clone(), cards.truth.clone())),
                _ => None,
            })
            .expect("the pick is followed by the move");
        picked.sort();
        moved.sort();
        assert_eq!(picked.len(), 2);
        assert_eq!(picked, moved);
    }
}

#[test]
fn a_card_returned_in_the_mulligan_is_not_drawn_back() {
    let db = db();
    let deck = [FREE_DRAW_SPELL, 1, 2, 3, BLANK_SPELL, COSTLY];
    let ids: Vec<CardId> = deck.iter().map(|&c| CardId::new(c)).collect();
    let (mut game, card) = (0..200)
        .find_map(|seed| {
            let mut game =
                Game::new(&db, [ids.clone(), vec![CardId::new(1); 10]], seed).expect("setup");
            // 2枚戻すと、2枚目の引き直しの時点で1枚目に戻した札はデッキにある。
            game.step(&db, Action::Mulligan { swap: 0b11 })
                .expect("swap");
            game.step(&db, Action::Mulligan { swap: 0 }).expect("keep");
            let card = game
                .player(Seat::First)
                .hand
                .iter()
                .map(|c| c.card().raw())
                .find(|c| (1..=3).contains(c))?;
            (game.player(Seat::First).pp > 0).then_some((game, card))
        })
        .expect("a seed with a follower in hand");
    play(&mut game, &db, Seat::First, card);
    assert_matches_enumeration("mulligan", &db, &game, &deck);
}

#[test]
fn a_hidden_discount_on_one_card_leaves_both_arrivals_of_the_card_likely() {
    let db = db();
    // 1枚引いて手札全体のコストを1下げ、残りを引いて手札の1枚のコストを1下げる。その後、番号1を元のコストより1安く使う。
    // 番号1が先に来れば番号2を選び、後に来れば番号1を選ぶと合う。
    let (hand, deck) = (
        [
            FREE_DRAW_SPELL,
            HAND_DOWN_SPELL,
            FREE_DRAW_SPELL,
            PICK_SPELL,
        ],
        [HEAVY_LAST_WORDS, COSTLY],
    );
    let mut game = first_turn(&db, &hand, &deck);
    next_draw_is(&mut game, Seat::First, HEAVY_LAST_WORDS);
    play(&mut game, &db, Seat::First, FREE_DRAW_SPELL);
    play(&mut game, &db, Seat::First, HAND_DOWN_SPELL);
    next_draw_is(&mut game, Seat::First, COSTLY);
    play(&mut game, &db, Seat::First, FREE_DRAW_SPELL);
    play(&mut game, &db, Seat::First, PICK_SPELL);
    let pick = common::hand_index(&game, Seat::First, COSTLY);
    choose_hand(&mut game, &db, pick);
    play(&mut game, &db, Seat::First, HEAVY_LAST_WORDS);
    let rows = assert_matches_enumeration("discounted choice", &db, &game, &whole(&hand, &deck));
    // 経歴は初期手札の並びで細かく分かれるので、番号1がどの引きで来たかでまとめて比べる。
    for nth in [0, 1] {
        let came = |history: &str| {
            history
                .split_whitespace()
                .filter(|word| word.starts_with("draw:"))
                .nth(nth)
                == Some("draw:116")
        };
        let sum = |of: fn(&(String, f64, f64)) -> f64| -> f64 {
            rows.iter().filter(|r| came(&r.0)).map(of).sum()
        };
        let (expected, seen) = (sum(|r| r.1), sum(|r| r.2));
        assert!(seen >= expected / 2.0, "draw {nth}: {seen} of {expected}");
    }
    // 食い違いを1回目から覚えると、当たり外れのある選択に重みが寄り、割合が大きくずれる経歴が増える。
    let rare = rows.iter().filter(|r| r.2 < r.1 / 2.0).count();
    assert!(rare * 10 <= rows.len(), "{rare} of {}", rows.len());
}

/// 次の指し手で観測者の手札の0番にある `card` が選ばれるように乱数を指定する。
fn give_observer_card(game: &mut Game, card: u32) {
    game.give_values(vec![cardsim_core::RandomValue::HandCard {
        seat: Seat::Second,
        position: 0,
        card: CardId::new(card),
    }]);
}

/// どの経歴も、総当たりの割合の半分から2倍で出る。
fn assert_within_double(name: &str, rows: &[(String, f64, f64)]) {
    for (history, p, seen) in rows {
        assert!(
            *seen >= p / 2.0 && *seen <= p * 2.0,
            "{name}: {seen} of {p}: {history}"
        );
    }
}

/// 先攻が観測者の手札を1枚コピーした盤面。コピーした札はデッキから引いた札と区別できない。
/// 出どころの抽選でデッキを選ぶと、満たせない需要が残る。
#[test]
fn a_demand_that_no_choice_can_place_leaves_the_other_demands_weighed() {
    let db = db();
    let (hand, deck) = ([FREE_DRAW_SPELL, COPY_HAND_SPELL], [2, 1, 3, BLANK_SPELL]);
    let mut game = world(&db, &hand, &deck, &[2], &[1; 6], 1);
    next_draw_is(&mut game, Seat::First, 1);
    play(&mut game, &db, Seat::First, FREE_DRAW_SPELL);
    give_observer_card(&mut game, 2);
    play(&mut game, &db, Seat::First, COPY_HAND_SPELL);
    play(&mut game, &db, Seat::First, 2);
    play(&mut game, &db, Seat::First, 1);
    let name = "a demand nothing can place";
    let rows = assert_matches_enumeration(name, &db, &game, &whole(&hand, &deck));
    assert_within_double(name, &rows);
}

#[test]
fn demands_that_different_choices_cannot_place_are_dropped_from_all_of_them() {
    let db = db();
    let (hand, deck) = ([COPY_HAND_SPELL, FREE_DRAW_SPELL], [2, 1, 3, BLANK_SPELL]);
    let mut game = world(&db, &hand, &deck, &[2], &[1; 6], 1);
    give_observer_card(&mut game, 2);
    play(&mut game, &db, Seat::First, COPY_HAND_SPELL);
    play(&mut game, &db, Seat::First, 2);
    next_draw_is(&mut game, Seat::First, 1);
    play(&mut game, &db, Seat::First, FREE_DRAW_SPELL);
    play(&mut game, &db, Seat::First, 1);
    let name = "demands that differ by choice";
    let rows = assert_matches_enumeration(name, &db, &game, &whole(&hand, &deck));
    assert_within_double(name, &rows);
}

#[test]
fn several_demands_of_the_same_card_are_weighed_after_one_cannot_be_placed() {
    let db = db();
    let (hand, deck) = ([FREE_DRAW_SPELL, COPY_HAND_SPELL], [2, 2, 3, BLANK_SPELL]);
    let mut game = world(&db, &hand, &deck, &[2], &[1; 6], 1);
    next_draw_is(&mut game, Seat::First, 2);
    play(&mut game, &db, Seat::First, FREE_DRAW_SPELL);
    give_observer_card(&mut game, 2);
    play(&mut game, &db, Seat::First, COPY_HAND_SPELL);
    play(&mut game, &db, Seat::First, 2);
    play(&mut game, &db, Seat::First, 2);
    let name = "several demands of one card";
    let rows = assert_matches_enumeration(name, &db, &game, &whole(&hand, &deck));
    assert_within_double(name, &rows);
}
