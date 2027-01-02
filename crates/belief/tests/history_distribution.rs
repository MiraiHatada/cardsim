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
    Action, CardDb, CardFilter, CardId, DrawMethod, EnterSource, Event, Game, InstanceId, Latent,
    LeaveTo, Narrow, Picker, ReserveZone, Seat, SeatSet, Selector, Trace,
};

mod common;
use common::{
    ADD_FUSE_SPELL, ADD_GROWING_SPELL, ADD_TO_DECK_SPELL, ADDED_TOKEN, BANISH_HAND_SPELL,
    BLANK_SPELL, BOOST_SPELL, CHEAP_DRAW_SPELL, COPY_HAND_SPELL, COSTLY, DISCOUNT_FOLLOWER,
    DRAW_ADD_DISCOUNT_SPELL, DRAW_FOLLOWER_SPELL, FREE_DRAW_SPELL, FUSE_SPELL, GROWING_SPELL,
    GROWN_TOKEN, HAND_DOWN_SPELL, HEAVY, HEAVY_LAST_WORDS, KIND_TRANSFORM_SPELL, PICK_SPELL,
    PROOF_FOLLOWER, RANDOM_DISCARD_SPELL, RANDOM_PICK_SPELL, SPELL_TRANSFORM_FOLLOWER,
    SPELLS_TRANSFORM_SPELL, TWO_FOLLOWERS_SPELL, TWO_HAND_TO_DECK_SPELL, choose_hand,
    choose_hand_with, db, draw_values, end_turn, end_turn_with, first_hand_value, next_draw_value,
    play, play_with, walked, world,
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

    /// 選択の候補。コストや位置で手札を絞るときは `resolve_selector` を使わずに手札から直接求める。
    fn selected(&self, from: &Selector) -> Vec<InstanceId> {
        let Selector::Zone {
            seat,
            zone: ReserveZone::Hand,
            filter,
            narrow: narrow @ (Narrow::LowestCost | Narrow::Leftmost(_)),
        } = from
        else {
            return self.ids(from);
        };
        assert_eq!(
            **filter,
            CardFilter::ANY,
            "these boards narrow the whole hand"
        );
        let hand = &self.replay.reserves()[seat.index()].hand;
        match narrow {
            // コストが最小の札だけが候補 [rule:leave.banish-hand]。
            Narrow::LowestCost => {
                let cost = |c: &cardsim_core::ReserveCard| c.cost(self.db.get(c.card()));
                let min = hand.iter().map(cost).min();
                hand.iter()
                    .filter(|&c| Some(cost(c)) == min)
                    .map(|c| c.id)
                    .collect()
            }
            // 手札の左から数える [rule:copy.hand-left]。
            Narrow::Leftmost(n) => hand.iter().take(usize::from(*n)).map(|c| c.id).collect(),
            Narrow::All | Narrow::Duplicates | Narrow::Except(_) => unreachable!("matched above"),
        }
    }

    fn lot(&mut self, candidates: &[InstanceId]) -> Option<InstanceId> {
        if candidates.is_empty() {
            return None;
        }
        Some(candidates[self.chooser.choose(candidates.len(), true)])
    }

    /// 山札にある同名のカードの組ごとに残す1枚を一様に選び、残りの個体を返す [rule:deck.dedupe]。
    fn all_but_one_of_each(&mut self, seat: Seat, candidates: &[InstanceId]) -> Vec<InstanceId> {
        let mut groups: BTreeMap<CardId, Vec<InstanceId>> = BTreeMap::new();
        for (id, card) in self.zone(seat, ReserveZone::Deck) {
            if candidates.contains(&id) {
                groups.entry(card).or_default().push(id);
            }
        }
        let mut out = Vec::new();
        for mut group in groups.into_values() {
            group.remove(self.chooser.choose(group.len(), true));
            out.extend(group);
        }
        out
    }

    /// 効果で山札を離れる個体の順序に意味は無いので、カードID順にそろえる。
    fn by_kind(&self, seat: Seat, mut ids: Vec<InstanceId>) -> Vec<InstanceId> {
        let deck = self.zone(seat, ReserveZone::Deck);
        ids.sort_by_key(|id| deck.iter().find(|c| c.0 == *id).map(|c| c.1));
        ids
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
                count,
                leaves,
                required,
            } => {
                let (ids, known) = match picked {
                    Reveal::Known(names) => {
                        let candidates = self.selected(from);
                        let mut ids = Vec::new();
                        for &name in names {
                            ids.push(self.name(name, &candidates, None)?);
                        }
                        (ids, true)
                    }
                    Reveal::Hidden => {
                        let mut candidates = self.selected(from);
                        let zone = match from {
                            Selector::Zone { seat, zone, .. }
                            | Selector::Choice { seat, zone, .. } => Some((*seat, *zone)),
                            _ => None,
                        };
                        let ids = match by {
                            Picker::Effect(_) => match (from, zone) {
                                (
                                    Selector::Zone {
                                        seat,
                                        narrow: Narrow::Duplicates,
                                        ..
                                    },
                                    _,
                                ) => self.all_but_one_of_each(*seat, &candidates),
                                (_, Some((seat, ReserveZone::Deck))) => {
                                    self.by_kind(seat, candidates)
                                }
                                _ => candidates,
                            },
                            _ => {
                                // 選ぶ枚数が非公開なら、候補がある限り1枚選ぶ。
                                let n = match count {
                                    Reveal::Known(n) => *n,
                                    Reveal::Hidden => candidates.len().min(1),
                                };
                                if n > candidates.len() || (n == 0 && !candidates.is_empty()) {
                                    return None;
                                }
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
                let shown = self.lat(ids.len(), count.known().is_some());
                let picked = self.lat(ids, known);
                self.apply(Event::Pick {
                    from: from.clone(),
                    count: shown,
                    by: *by,
                    out: *out,
                    picked,
                    leaves: *leaves,
                    required: *required,
                })
            }
            KnowledgeEvent::Mutate { at: selector, op } => self.apply(Event::Mutate {
                at: selector.clone(),
                op: op.clone(),
            }),
            KnowledgeEvent::Transform {
                at: selector,
                from: Reveal::Hidden,
                into: Reveal::Known(into),
                out,
                ids: Reveal::Hidden,
            } => {
                let old = self.ids(selector);
                let new = old.iter().map(|_| self.fresh()).collect();
                let (from, into) = (self.lat(old, false), self.lat(*into, true));
                let ids = self.lat(new, false);
                self.apply(Event::Transform {
                    at: selector.clone(),
                    from,
                    into,
                    out: *out,
                    ids,
                })
            }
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
            KnowledgeEvent::Gathered { group, cards, from } => {
                let (ids, known): (Vec<InstanceId>, bool) = match cards {
                    Reveal::Known(ids) => (
                        ids.iter()
                            .map(|id| self.names.get(id).copied().unwrap_or(*id))
                            .collect(),
                        true,
                    ),
                    // これらの盤面で見えない「それ」は、直前の段が加えた1枚。
                    Reveal::Hidden => (
                        vec![self.zone(self.opp(), ReserveZone::Hand).last()?.0],
                        false,
                    ),
                };
                let cards = self.lat(ids, known);
                self.apply(Event::Gathered {
                    group: *group,
                    cards,
                    from: from.clone(),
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
    // 半分から2倍の幅を揺れで外れないように、最も珍しい経歴も平均40回は出す。
    let seeds = (40.0 / rarest).ceil() as u64;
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
    let values = next_draw_value(&game, Seat::First, 1);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    let values = next_draw_value(&game, Seat::First, 2);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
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
    let values = next_draw_value(&game, Seat::First, DISCOUNT_FOLLOWER);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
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
    let values = next_draw_value(&game, Seat::First, 1);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    let values = first_hand_value(0, 2);
    play_with(&mut game, &db, Seat::First, RANDOM_DISCARD_SPELL, values);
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
    let values = next_draw_value(&game, Seat::First, 1);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    let values = first_hand_value(1, 1);
    play_with(&mut game, &db, Seat::First, BANISH_HAND_SPELL, values);
    play(&mut game, &db, Seat::First, HEAVY);
    assert_matches_enumeration("hidden banish", &db, &game, &whole(&hand, &deck));
}

/// 同じカードを2回使えるのは、コピーする時点でそのカードが手札の左から2枚以内にある場合だけ。
#[test]
fn a_copy_of_the_left_of_the_hand_takes_the_cards_that_are_left_of_it() {
    let db = db();
    let (hand, deck) = ([common::COPY_LEFT_TWO_SPELL, 1, 2, 3], [BLANK_SPELL]);
    let mut game = first_turn(&db, &hand, &deck);
    play(&mut game, &db, Seat::First, common::COPY_LEFT_TWO_SPELL);
    play(&mut game, &db, Seat::First, 1);
    play(&mut game, &db, Seat::First, 1);
    play(&mut game, &db, Seat::First, 3);
    let name = "a copy of the left of the hand";
    let rows = assert_matches_enumeration(name, &db, &game, &whole(&hand, &deck));
    assert_within_double(name, &rows);
}

#[test]
fn a_filtered_draw_takes_a_card_that_matches() {
    let db = db();
    let (hand, deck) = (
        [CHEAP_DRAW_SPELL, FREE_DRAW_SPELL],
        [1, HEAVY, COSTLY, BLANK_SPELL],
    );
    let mut game = first_turn(&db, &hand, &deck);
    let values = next_draw_value(&game, Seat::First, 1);
    play_with(&mut game, &db, Seat::First, CHEAP_DRAW_SPELL, values);
    let values = next_draw_value(&game, Seat::First, HEAVY);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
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
    let values = next_draw_value(&game, Seat::First, GROWING_SPELL);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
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
    let values = next_draw_value(&game, Seat::First, 2);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    play(&mut game, &db, Seat::First, KIND_TRANSFORM_SPELL);
    play(&mut game, &db, Seat::First, 3);
    assert_matches_enumeration("kind transform", &db, &game, &whole(&hand, &deck));
}

#[test]
fn a_copy_of_a_hidden_card_needs_its_source_in_hand() {
    let db = db();
    let (hand, deck) = ([FREE_DRAW_SPELL, 2], [1, 3, COSTLY, BLANK_SPELL]);
    let mut game = world(&db, &hand, &deck, &[COPY_HAND_SPELL], &[1; 6], 1);
    let values = next_draw_value(&game, Seat::First, 1);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    let values = draw_values(Seat::Second, &[1], &[]);
    end_turn_with(&mut game, &db, values);
    let values = first_hand_value(0, 2);
    play_with(&mut game, &db, Seat::Second, COPY_HAND_SPELL, values);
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
    let values = next_draw_value(&game, Seat::First, HEAVY_LAST_WORDS);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    play(&mut game, &db, Seat::First, HAND_DOWN_SPELL);
    let values = next_draw_value(&game, Seat::First, COSTLY);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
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

/// 観測者の手札の0番にある `card` を選ぶ値。
fn observer_card_value(card: u32) -> Vec<cardsim_core::RandomValue> {
    vec![cardsim_core::RandomValue::HandCard {
        seat: Seat::Second,
        position: 0,
        card: CardId::new(card),
    }]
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
    let values = next_draw_value(&game, Seat::First, 1);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    let values = observer_card_value(2);
    play_with(&mut game, &db, Seat::First, COPY_HAND_SPELL, values);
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
    let values = observer_card_value(2);
    play_with(&mut game, &db, Seat::First, COPY_HAND_SPELL, values);
    play(&mut game, &db, Seat::First, 2);
    let values = next_draw_value(&game, Seat::First, 1);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    play(&mut game, &db, Seat::First, 1);
    let name = "demands that differ by choice";
    let rows = assert_matches_enumeration(name, &db, &game, &whole(&hand, &deck));
    assert_within_double(name, &rows);
}

#[test]
fn a_copy_taken_by_a_card_the_deck_can_bring_leaves_another_card_without_a_source() {
    let db = db();
    // 番号2のうち1枚はコピーでしか手に入らない。番号1にコピーの枠を使うと、番号2が1枚足りなくなる。
    let (hand, deck) = (
        [FREE_DRAW_SPELL, FREE_DRAW_SPELL, COPY_HAND_SPELL],
        [1, 2, 3, BLANK_SPELL],
    );
    let mut game = world(&db, &hand, &deck, &[2], &[1; 6], 1);
    for card in [1, 2] {
        let values = next_draw_value(&game, Seat::First, card);
        play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    }
    let values = observer_card_value(2);
    play_with(&mut game, &db, Seat::First, COPY_HAND_SPELL, values);
    for card in [1, 2, 2] {
        play(&mut game, &db, Seat::First, card);
    }
    let name = "a copy taken by a card of the deck";
    let rows = assert_matches_enumeration(name, &db, &game, &whole(&hand, &deck));
    assert_within_double(name, &rows);
}

#[test]
fn a_card_that_a_made_card_turns_into_does_not_redraw_the_origins() {
    let db = db();
    // 手札に加えた札が変身し、山札からも同じ種類を引いて計2枚プレイする。
    // ほかの札にコピーの枠を使うと、抽選では2枚目の出どころが見つからない。
    let (hand, deck) = (
        [
            ADD_GROWING_SPELL,
            BOOST_SPELL,
            FREE_DRAW_SPELL,
            COPY_HAND_SPELL,
        ],
        [GROWN_TOKEN, 2],
    );
    let mut game = world(&db, &hand, &deck, &[2, GROWN_TOKEN], &[1; 6], 1);
    play(&mut game, &db, Seat::First, ADD_GROWING_SPELL);
    play(&mut game, &db, Seat::First, BOOST_SPELL);
    let values = next_draw_value(&game, Seat::First, GROWN_TOKEN);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    let values = observer_card_value(2);
    play_with(&mut game, &db, Seat::First, COPY_HAND_SPELL, values);
    for card in [2, GROWN_TOKEN, GROWN_TOKEN] {
        play(&mut game, &db, Seat::First, card);
    }
    let name = "a card a made card turns into";
    assert_matches_enumeration(name, &db, &game, &whole(&hand, &deck));
}

#[test]
fn a_card_of_the_deck_taken_as_a_transform_source_does_not_strand_the_card_that_held_it() {
    let db = db();
    // 山札から引いてプレイした札と同じ種類を手札に加え、変身させてからプレイする。
    // 抽選では山札の1枚しか変身元の候補にならない。これを変身元に割り当て、別の種類をコピーすると、先にプレイした分が足りない。
    let (hand, deck) = (
        [
            FREE_DRAW_SPELL,
            COPY_HAND_SPELL,
            ADD_GROWING_SPELL,
            BOOST_SPELL,
        ],
        [GROWING_SPELL, 2],
    );
    let mut game = world(&db, &hand, &deck, &[2], &[1; 6], 1);
    let values = observer_card_value(2);
    play_with(&mut game, &db, Seat::First, COPY_HAND_SPELL, values);
    play(&mut game, &db, Seat::First, 2);
    let values = next_draw_value(&game, Seat::First, GROWING_SPELL);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    play(&mut game, &db, Seat::First, GROWING_SPELL);
    play(&mut game, &db, Seat::First, ADD_GROWING_SPELL);
    play(&mut game, &db, Seat::First, BOOST_SPELL);
    play(&mut game, &db, Seat::First, GROWN_TOKEN);
    let name = "a transform source taken from the deck";
    let rows = assert_matches_enumeration(name, &db, &game, &whole(&hand, &deck));
    assert_within_double(name, &rows);
}

#[test]
fn a_hidden_discard_from_a_hand_of_needed_cards_takes_a_card_drawn_beside_them() {
    let db = db();
    // 1枚ずつしか無い番号1と2を後で使う。2枚引いた時点で両方そろうと、次に使うスペルも含めて手札に捨てられる余分な札が無い。
    let (hand, deck) = (
        [TWO_FOLLOWERS_SPELL, RANDOM_DISCARD_SPELL, FREE_DRAW_SPELL],
        [1, 2, 3, 4],
    );
    let mut game = first_turn(&db, &hand, &deck);
    let values = [1, 3]
        .map(|card| cardsim_core::RandomValue::DeckCard {
            seat: Seat::First,
            card: CardId::new(card),
            state: None,
        })
        .into();
    play_with(&mut game, &db, Seat::First, TWO_FOLLOWERS_SPELL, values);
    let values = first_hand_value(2, 3);
    play_with(&mut game, &db, Seat::First, RANDOM_DISCARD_SPELL, values);
    let values = next_draw_value(&game, Seat::First, 2);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    play(&mut game, &db, Seat::First, 1);
    play(&mut game, &db, Seat::First, 2);
    let name = "a card lost beside the needed ones";
    let rows = assert_matches_enumeration(name, &db, &game, &whole(&hand, &deck));
    assert_within_double(name, &rows);
}

#[test]
fn a_card_made_by_an_unseen_transform_needs_a_spell_in_hand() {
    let db = db();
    // 【ファンファーレ】で手札のスペル1枚を変身させる。後で変身先を使うにはスペルを引いておく必要がある。
    let (hand, deck) = (
        [FREE_DRAW_SPELL, FREE_DRAW_SPELL, PROOF_FOLLOWER],
        [BLANK_SPELL, BOOST_SPELL, 1, 2, 3],
    );
    let mut game = first_turn(&db, &hand, &deck);
    for card in [BLANK_SPELL, 1] {
        let values = next_draw_value(&game, Seat::First, card);
        play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    }
    let values = first_hand_value(0, BLANK_SPELL);
    play_with(&mut game, &db, Seat::First, PROOF_FOLLOWER, values);
    play(&mut game, &db, Seat::First, GROWN_TOKEN);
    play(&mut game, &db, Seat::First, 1);
    let name = "a spell turned into a card used later";
    let rows = assert_matches_enumeration(name, &db, &game, &whole(&hand, &deck));
    assert_within_double(name, &rows);
}

#[test]
fn a_card_used_later_may_come_from_a_transform_of_a_made_spell() {
    let db = db();
    // 手札のスペルは効果で加えた1枚だけ。そのスペルが変身した後で変身先を使う。
    let (hand, deck) = (
        [ADD_FUSE_SPELL, FREE_DRAW_SPELL, PROOF_FOLLOWER],
        [BLANK_SPELL, 1, 2, 3],
    );
    let mut game = first_turn(&db, &hand, &deck);
    play(&mut game, &db, Seat::First, ADD_FUSE_SPELL);
    let values = next_draw_value(&game, Seat::First, 2);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    let values = first_hand_value(0, FUSE_SPELL);
    play_with(&mut game, &db, Seat::First, PROOF_FOLLOWER, values);
    play(&mut game, &db, Seat::First, GROWN_TOKEN);
    play(&mut game, &db, Seat::First, 2);
    let name = "a made spell turned into a card used later";
    let rows = assert_matches_enumeration(name, &db, &game, &whole(&hand, &deck));
    assert_within_double(name, &rows);
}

#[test]
fn a_chosen_card_that_is_transformed_needs_a_spell_in_hand() {
    let db = db();
    // 選択と変身の間に別の出来事が入る。後で変身先を使うには、選択までにスペルを引いておく必要がある。
    let (hand, deck) = (
        [FREE_DRAW_SPELL, FREE_DRAW_SPELL, SPELL_TRANSFORM_FOLLOWER],
        [BLANK_SPELL, 1, 2, 3, 4],
    );
    let mut game = first_turn(&db, &hand, &deck);
    for card in [BLANK_SPELL, 1] {
        let values = next_draw_value(&game, Seat::First, card);
        play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    }
    play(&mut game, &db, Seat::First, SPELL_TRANSFORM_FOLLOWER);
    choose_hand(&mut game, &db, 0);
    play(&mut game, &db, Seat::First, GROWN_TOKEN);
    play(&mut game, &db, Seat::First, 1);
    let name = "a chosen spell turned into a card used later";
    let rows = assert_matches_enumeration(name, &db, &game, &whole(&hand, &deck));
    assert_within_double(name, &rows);
}

#[test]
fn every_spell_that_a_hand_wide_transform_turned_is_needed() {
    let db = db();
    // 変身先を2回使うので、変身の時点で手札にスペルが2枚要る。
    let (hand, deck) = (
        [FREE_DRAW_SPELL, FREE_DRAW_SPELL, SPELLS_TRANSFORM_SPELL],
        [BLANK_SPELL, BOOST_SPELL, 1, 2, 3],
    );
    let mut game = first_turn(&db, &hand, &deck);
    for card in [BLANK_SPELL, BOOST_SPELL] {
        let values = next_draw_value(&game, Seat::First, card);
        play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    }
    play(&mut game, &db, Seat::First, SPELLS_TRANSFORM_SPELL);
    play(&mut game, &db, Seat::First, GROWN_TOKEN);
    play(&mut game, &db, Seat::First, GROWN_TOKEN);
    let name = "two spells turned by one transform";
    let rows = assert_matches_enumeration(name, &db, &game, &whole(&hand, &deck));
    assert_within_double(name, &rows);
}

#[test]
fn several_demands_of_the_same_card_are_weighed_after_one_cannot_be_placed() {
    let db = db();
    let (hand, deck) = ([FREE_DRAW_SPELL, COPY_HAND_SPELL], [2, 2, 3, BLANK_SPELL]);
    let mut game = world(&db, &hand, &deck, &[2], &[1; 6], 1);
    let values = next_draw_value(&game, Seat::First, 2);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    let values = observer_card_value(2);
    play_with(&mut game, &db, Seat::First, COPY_HAND_SPELL, values);
    play(&mut game, &db, Seat::First, 2);
    play(&mut game, &db, Seat::First, 2);
    let name = "several demands of one card";
    let rows = assert_matches_enumeration(name, &db, &game, &whole(&hand, &deck));
    assert_within_double(name, &rows);
}

#[test]
fn a_discount_on_an_added_card_leaves_the_card_drawn_just_before_it_alone() {
    let db = db();
    // 1枚引いた次の段でトークンを加え、そのコストを下げる。後で元のコストで使う札は、どちらの引きで引いてもよい。
    let (hand, deck) = (
        [FREE_DRAW_SPELL, DRAW_ADD_DISCOUNT_SPELL],
        [HEAVY_LAST_WORDS, 1, 2, BLANK_SPELL],
    );
    let mut game = first_turn(&db, &hand, &deck);
    let values = next_draw_value(&game, Seat::First, 1);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    let values = next_draw_value(&game, Seat::First, HEAVY_LAST_WORDS);
    play_with(&mut game, &db, Seat::First, DRAW_ADD_DISCOUNT_SPELL, values);
    play(&mut game, &db, Seat::First, HEAVY_LAST_WORDS);
    let name = "an added card discounted after a draw";
    let rows = assert_matches_enumeration(name, &db, &game, &whole(&hand, &deck));
    assert_within_double(name, &rows);
}

/// デッキに1枚ある `ADDED_TOKEN` を非公開でもう1枚山札に加える。加える前に元の1枚を引いても、後の需要を満たせる。
///
/// 6枚の内訳は引くスペル2枚、加えるスペル1枚、`ADDED_TOKEN` 1枚、何もしないスペル2枚。
/// 引くスペル、加えるスペル、引くスペル、`ADDED_TOKEN` の順にプレイできる確率を手で数える。
/// - 初期手札に必要なスペルが3枚ともある確率は1/20。
///   最初に `ADDED_TOKEN` を引くか（1/3）、何もしないスペルを引いて（2/3）次に `ADDED_TOKEN` を引く（2/3）。
///   合計は7/180で、山札に加える前に `ADDED_TOKEN` を持つのはこのうち3/180。
/// - 初期手札に必要なスペルが2枚あり、最初の引きで残りの1枚を引く場合を考える。
///   初期手札のもう1枚が `ADDED_TOKEN` なら9/180、何もしないスペルなら12/180。
///
/// 山札に加える前に `ADDED_TOKEN` を持つ割合は `(3 + 9) / (7 + 9 + 12) = 3/7`。
#[test]
fn a_card_made_into_the_deck_is_not_needed_before_it_exists() {
    let db = db();
    let (hand, deck) = (
        [FREE_DRAW_SPELL, ADD_TO_DECK_SPELL, FREE_DRAW_SPELL],
        [ADDED_TOKEN, BLANK_SPELL, BLANK_SPELL],
    );
    let mut game = first_turn(&db, &hand, &deck);
    let values = next_draw_value(&game, Seat::First, BLANK_SPELL);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    play(&mut game, &db, Seat::First, ADD_TO_DECK_SPELL);
    let values = next_draw_value(&game, Seat::First, ADDED_TOKEN);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    play(&mut game, &db, Seat::First, ADDED_TOKEN);
    let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
    let prior = KnownList::new(
        whole(&hand, &deck)
            .iter()
            .map(|&c| CardId::new(c))
            .collect(),
    );
    let generator = Generator::new(&db, &knowledge);
    let token = CardId::new(ADDED_TOKEN);
    let (seeds, mut early) = (4000, 0);
    for seed in 0..seeds {
        let candidate = generator.generate(&prior, seed).expect("candidate");
        let mut replay = Replay::new(&db, &[]);
        for event in candidate.hypothesis.completed.events() {
            if matches!(
                event,
                Event::Enter {
                    seat: Seat::First,
                    zone: ReserveZone::Deck,
                    source: EnterSource::Generated { .. },
                    ..
                }
            ) {
                break;
            }
            replay.apply(event).expect("replays");
        }
        let held = &replay.reserves()[Seat::First.index()].hand;
        early += u64::from(held.iter().any(|c| c.card() == token));
    }
    let share = early as f64 / seeds as f64;
    println!("held before it was made: {share:.4}");
    assert!((share - 3.0 / 7.0).abs() < 0.04, "{share}");
}

/// 1枚引いた後、山札の残りすべてが非公開のまま消滅し、フォロワーを引けない。
///
/// 初期手札3枚と引いた1枚のうち3枚はプレイしたスペル。残る1枚はフォロワー1枚と何もしないスペル2枚のどれでもよい。
/// どの場合も山札の残り2枚が消滅して空になるので、手札にフォロワーが残る割合は1/3。
#[test]
fn a_card_banished_unseen_from_the_deck_need_not_have_been_drawn() {
    let db = db();
    let (hand, deck) = (
        [
            FREE_DRAW_SPELL,
            common::BANISH_CHEAP_DECK_SPELL,
            DRAW_FOLLOWER_SPELL,
        ],
        [1, BLANK_SPELL, BLANK_SPELL],
    );
    let mut game = first_turn(&db, &hand, &deck);
    let values = next_draw_value(&game, Seat::First, BLANK_SPELL);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    play(&mut game, &db, Seat::First, common::BANISH_CHEAP_DECK_SPELL);
    play(&mut game, &db, Seat::First, DRAW_FOLLOWER_SPELL);
    let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
    let prior = KnownList::new(
        whole(&hand, &deck)
            .iter()
            .map(|&c| CardId::new(c))
            .collect(),
    );
    let generator = Generator::new(&db, &knowledge);
    let (seeds, mut held) = (4000, 0);
    for seed in 0..seeds {
        let candidate = generator.generate(&prior, seed).expect("candidate");
        let mut replay = Replay::new(&db, &[]);
        for event in candidate.hypothesis.completed.events() {
            replay.apply(event).expect("replays");
        }
        let cards = &replay.reserves()[Seat::First.index()].hand;
        held += u64::from(cards.iter().any(|c| c.card() == CardId::new(1)));
    }
    let share = held as f64 / seeds as f64;
    println!("holds the follower: {share:.4}");
    assert!((share - 1.0 / 3.0).abs() < 0.04, "{share}");
}

/// 1枚引いた後、手札と山札のフォロワーが非公開のままスペルに変身し、フォロワーを引けない。
///
/// 初期手札3枚と引いた1枚のうち3枚はプレイしたスペル。残る1枚はフォロワー1枚と何もしないスペル2枚のどれでもよい。
/// どの場合も変身後の山札にフォロワーは無いので、変身前の手札にフォロワーがある割合は1/3。
#[test]
fn a_card_transformed_unseen_in_the_deck_need_not_have_been_drawn() {
    let db = db();
    let (hand, deck) = (
        [
            FREE_DRAW_SPELL,
            common::TO_SPELL_TRANSFORM_SPELL,
            DRAW_FOLLOWER_SPELL,
        ],
        [1, BLANK_SPELL, BLANK_SPELL],
    );
    let mut game = first_turn(&db, &hand, &deck);
    let values = next_draw_value(&game, Seat::First, BLANK_SPELL);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    play(
        &mut game,
        &db,
        Seat::First,
        common::TO_SPELL_TRANSFORM_SPELL,
    );
    play(&mut game, &db, Seat::First, DRAW_FOLLOWER_SPELL);
    let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
    let prior = KnownList::new(
        whole(&hand, &deck)
            .iter()
            .map(|&c| CardId::new(c))
            .collect(),
    );
    let generator = Generator::new(&db, &knowledge);
    let (seeds, mut held) = (4000, 0);
    for seed in 0..seeds {
        let candidate = generator.generate(&prior, seed).expect("candidate");
        let mut replay = Replay::new(&db, &[]);
        for event in candidate.hypothesis.completed.events() {
            if matches!(event, Event::TransformKind { .. }) {
                break;
            }
            replay.apply(event).expect("replays");
        }
        let cards = &replay.reserves()[Seat::First.index()].hand;
        held += u64::from(cards.iter().any(|c| c.card() == CardId::new(1)));
    }
    let share = held as f64 / seeds as f64;
    println!("drew the follower: {share:.4}");
    assert!((share - 1.0 / 3.0).abs() < 0.04, "{share}");
}

/// 経歴を一様に選ぶ誤りを検出できるように、総当たりで求めた経歴ごとの確率に差があることを確かめる。
fn assert_ratios_differ(name: &str, rows: &[(String, f64, f64)]) {
    let expected = rows.iter().map(|row| row.1);
    let lowest = expected.clone().fold(1.0, f64::min);
    let highest = expected.fold(0.0, f64::max);
    assert!(
        highest > lowest * 1.2,
        "{name}: {} histories, {lowest}..{highest}",
        rows.len()
    );
}

/// 1枚引き、元のコストが3以下のカードを消滅させ、もう1枚引く。
///
/// この初期手札なら、消滅したのが2枚と分かれば最初の引きは `1`（2枚）か `CHEAP`（1枚）に絞られる。山札には `HEAVY` と `COSTLY` が残る。
#[test]
fn a_deck_banish_leaves_only_the_cards_outside_its_condition() {
    let db = db();
    let (hand, deck) = (
        [
            FREE_DRAW_SPELL,
            common::BANISH_CHEAP_DECK_SPELL,
            FREE_DRAW_SPELL,
        ],
        [1, 1, common::CHEAP, HEAVY, COSTLY],
    );
    let mut game = first_turn(&db, &hand, &deck);
    let values = next_draw_value(&game, Seat::First, 1);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    play(&mut game, &db, Seat::First, common::BANISH_CHEAP_DECK_SPELL);
    let values = next_draw_value(&game, Seat::First, HEAVY);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    let name = "a deck banish";
    let rows = assert_matches_enumeration(name, &db, &game, &whole(&hand, &deck));
    assert_within_double(name, &rows);
    assert_ratios_differ(name, &rows);
}

/// 1枚引き、同名のカードを1枚ずつ残してほかを消滅させ、もう1枚引く。
///
/// この初期手札なら、最初に `HEAVY` を引くと3枚、`1` か `CHEAP` を引くと2枚消滅する。
#[test]
fn a_dedupe_leaves_one_card_of_each_kind() {
    let db = db();
    let (hand, deck) = (
        [FREE_DRAW_SPELL, common::DEDUPE_SPELL, FREE_DRAW_SPELL],
        [1, 1, 1, common::CHEAP, common::CHEAP, HEAVY],
    );
    let mut game = first_turn(&db, &hand, &deck);
    let values = next_draw_value(&game, Seat::First, 1);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    play(&mut game, &db, Seat::First, common::DEDUPE_SPELL);
    let values = next_draw_value(&game, Seat::First, HEAVY);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    let name = "a dedupe";
    let rows = assert_matches_enumeration(name, &db, &game, &whole(&hand, &deck));
    assert_within_double(name, &merge_hand_order(&rows));
    assert_ratios_differ(name, &rows);
}

/// 進め直しでは初期手札の位置の割り当てに偏りがある。位置を問わない盤面では初期手札の並びだけが違う経歴をまとめて比べる。
fn merge_hand_order(rows: &[(String, f64, f64)]) -> Vec<(String, f64, f64)> {
    let mut merged: BTreeMap<String, (f64, f64)> = BTreeMap::new();
    for (history, expected, got) in rows {
        let mut tokens: Vec<&str> = history.split(' ').collect();
        let hand = tokens
            .iter()
            .take_while(|t| t.starts_with("initial"))
            .count();
        tokens[..hand].sort_unstable();
        let entry = merged.entry(tokens.join(" ")).or_default();
        entry.0 += expected;
        entry.1 += got;
    }
    merged.into_iter().map(|(h, (e, g))| (h, e, g)).collect()
}

/// 引いた1枚を手札の一番左としてコピーし、コピー、元の順に使う。同じ種類は山札に1枚しかない。
///
/// 期待値は手で数える。手札2枚のスペル（引くスペルと、コピーして引くスペル）と、山札 `[1, 2, BLANK, BLANK]` の6枚。
/// 観測に合うのは、コピーの時点の手札が `1` の1枚だけの経歴で、2回目の引きは残りの `[2, BLANK, BLANK]` のどれか。
/// `2` を引く割合は1/3。コピー元は使うまで手札にあればよいので、本当の経歴の途中に置けない所は無い。
#[test]
fn a_copied_card_and_its_original_are_one_card_of_the_deck() {
    let db = db();
    let (hand, deck) = (
        [FREE_DRAW_SPELL, common::COPY_LEFT_DRAW_SPELL],
        [1, 2, BLANK_SPELL, BLANK_SPELL],
    );
    let mut game = first_turn(&db, &hand, &deck);
    let values = next_draw_value(&game, Seat::First, 1);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    let values = next_draw_value(&game, Seat::First, BLANK_SPELL);
    play_with(
        &mut game,
        &db,
        Seat::First,
        common::COPY_LEFT_DRAW_SPELL,
        values,
    );
    // 手札は元、コピー、引いた札の順。コピーを先に使う。
    game.step(&db, Action::Play { hand: 1 })
        .expect("play the copy");
    play(&mut game, &db, Seat::First, 1);
    let name = "a copy played before its original";
    let rows = assert_matches_enumeration(name, &db, &game, &whole(&hand, &deck));
    assert_within_double(name, &rows);
    let drew_two = |(history, expected, got): &(String, f64, f64)| {
        history
            .split_whitespace()
            .any(|token| token == "draw:2")
            .then_some((*expected, *got))
    };
    let (expected, got) = rows
        .iter()
        .filter_map(drew_two)
        .fold((0.0, 0.0), |(a, b), (e, g)| (a + e, b + g));
    assert!((expected - 1.0 / 3.0).abs() < 1e-9, "{expected}");
    assert!((got - 1.0 / 3.0).abs() < 0.04, "{got}");
    let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::Second).expect("truth");
    let followed = Generator::new(&db, &knowledge).follow(&truth);
    assert_eq!(followed.shut_out, None);
    assert!(
        followed.unplaceable.is_empty(),
        "{:?}",
        followed.unplaceable
    );
    assert!(followed.floored.is_empty(), "{:?}", followed.floored);
}

/// 相手が最初に引いた札の種類が `card` である候補の割合。
fn share_of_first_draw(db: &CardDb, game: &Game, deck: &[u32], card: u32, seeds: u64) -> f64 {
    let knowledge = PlayerKnowledge::observe(game, Seat::Second).expect("knowledge");
    let prior = KnownList::new(deck.iter().map(|&c| CardId::new(c)).collect());
    let generator = Generator::new(db, &knowledge);
    let mut hits = 0;
    for seed in 0..seeds {
        let candidate = generator.generate(&prior, seed).expect("candidate");
        let mut replay = Replay::new(db, &[]);
        for event in candidate.hypothesis.completed.events() {
            replay.apply(event).expect("replays");
            if let Event::Enter {
                seat: Seat::First,
                source: EnterSource::Drawn { .. },
                cards,
                ..
            } = event
            {
                let drawn = replay.reserves()[Seat::First.index()].get(cards.truth[0]);
                hits += u64::from(drawn.map(|(_, c)| c.card()) == Some(CardId::new(card)));
                break;
            }
        }
    }
    hits as f64 / seeds as f64
}

/// 手札のフォロワーを1枚選んで変身させた後に1枚引き、最後に `1` を使う。
///
/// 初期手札は変身させる札、引くスペル、`[1, 3, 4, 5]` のうち2枚。残り2枚が山札。
/// 初期手札に `1` があれば（1/2）、もう片方を変身させたとき（1/2）だけ `1` を使える。
/// 初期手札に `1` が無ければ（1/2）、どちらを変身させてもよく、`1` を引いたとき（1/2）だけ使える。
/// どちらも確率は1/4なので、`1` を引いた割合は1/2。変身させるときに後で使う札を考慮しないと、この割合が高くなる。
#[test]
fn a_transformed_choice_weighs_hands_by_their_chance_to_keep_a_card_for_later() {
    let db = db();
    let hand = [common::CHOOSE_TRANSFORM_FOLLOWER, FREE_DRAW_SPELL, 3, 4];
    let deck = [1, 5];
    let mut game = first_turn(&db, &hand, &deck);
    play(
        &mut game,
        &db,
        Seat::First,
        common::CHOOSE_TRANSFORM_FOLLOWER,
    );
    let chosen = common::hand_index(&game, Seat::First, 3);
    choose_hand(&mut game, &db, chosen);
    let values = next_draw_value(&game, Seat::First, 1);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    play(&mut game, &db, Seat::First, GROWN_TOKEN);
    play(&mut game, &db, Seat::First, 1);
    let share = share_of_first_draw(&db, &game, &whole(&hand, &deck), 1, 4000);
    println!("drew the card used later: {share:.4}");
    assert!((share - 0.5).abs() < 0.04, "{share}");
}

/// 山札を `ADDED_TOKEN` 1枚と何もしないスペル5枚に置き換えて1枚引く。
/// 手札の1枚を素材に【融合】して1枚引き、次の自分のターンにも1枚引いて `ADDED_TOKEN` を使う。
///
/// 素材の候補は最初に引いた札と `1`。最初に `ADDED_TOKEN` を引いた場合（1/6）、`1` を素材にしたとき（1/2）だけ使える。
/// 【融合】で引く場合（5/6×1/5）と次の自分のターンに引く場合（5/6×4/5×1/4）はどちらを素材にしてもよい。
/// 重みは順に1/12、1/6、1/6なので、最初に `ADDED_TOKEN` を引いた割合は1/5。素材にならない確率を掛けないと1/3になる。
#[test]
fn a_card_used_later_must_survive_a_later_fusion_taking_part_of_the_hand() {
    let db = db();
    let hand = [common::REPLACE_DECK_SPELL, FREE_DRAW_SPELL, FUSE_SPELL, 1];
    let deck = [1, 1, 1];
    let game = (0..64)
        .find_map(|seed| {
            let mut game = world(&db, &hand, &deck, &[], &[1; 6], seed);
            play(&mut game, &db, Seat::First, common::REPLACE_DECK_SPELL);
            play(&mut game, &db, Seat::First, FREE_DRAW_SPELL);
            let fused = common::hand_index(&game, Seat::First, FUSE_SPELL);
            game.step(&db, Action::Fuse { hand: fused }).expect("fuse");
            let material = common::hand_index(&game, Seat::First, 1);
            choose_hand(&mut game, &db, material);
            end_turn(&mut game, &db);
            end_turn(&mut game, &db);
            game.player(Seat::First)
                .hand
                .iter()
                .any(|card| card.card().raw() == ADDED_TOKEN)
                .then(|| {
                    play(&mut game, &db, Seat::First, ADDED_TOKEN);
                    game
                })
        })
        .expect("a seed where the token is drawn");
    let share = share_of_first_draw(&db, &game, &whole(&hand, &deck), ADDED_TOKEN, 4000);
    println!("drew the card used later first: {share:.4}");
    assert!((share - 1.0 / 5.0).abs() < 0.04, "got {share}");
}

/// 山札を `ADDED_TOKEN` 1枚と何もしないスペル5枚に置き換えて1枚引く。
/// 手札の1枚を非公開で変身させ、次の自分のターンに1枚引いて `ADDED_TOKEN` を使う。
///
/// 変身の候補は最初に引いた札と `1`。最初に `ADDED_TOKEN` を引いた場合（1/6）、`1` を変身させたとき（1/2）だけ使える。
/// 最初に引かなかった場合（5/6）はどちらを変身させてもよく、次に `ADDED_TOKEN` を引いたとき（1/5）だけ使える。
/// 重みは順に1/12と1/6なので、最初に `ADDED_TOKEN` を引いた割合は1/3。変身しない確率を掛けないと1/2になる。
#[test]
fn a_card_used_later_must_survive_a_later_choice_from_the_hand() {
    let db = db();
    let hand = [
        common::REPLACE_DECK_SPELL,
        FREE_DRAW_SPELL,
        common::SINGLE_TRANSFORM_SPELL,
        1,
    ];
    let deck = [1, 1, 1];
    let game = (0..64)
        .find_map(|seed| {
            let mut game = world(&db, &hand, &deck, &[], &[1; 6], seed);
            play(&mut game, &db, Seat::First, common::REPLACE_DECK_SPELL);
            play(&mut game, &db, Seat::First, FREE_DRAW_SPELL);
            play(&mut game, &db, Seat::First, common::SINGLE_TRANSFORM_SPELL);
            let chosen = common::hand_index(&game, Seat::First, 1);
            choose_hand(&mut game, &db, chosen);
            end_turn(&mut game, &db);
            end_turn(&mut game, &db);
            let drawn = game.player(Seat::First).hand.iter();
            let token = drawn.clone().any(|c| c.card() == CardId::new(ADDED_TOKEN));
            token.then(|| {
                play(&mut game, &db, Seat::First, ADDED_TOKEN);
                game
            })
        })
        .expect("a game that draws the token");
    let share = share_of_first_draw(&db, &game, &whole(&hand, &deck), ADDED_TOKEN, 4000);
    println!("drew the card used later first: {share:.4}");
    assert!((share - 1.0 / 3.0).abs() < 0.04, "{share}");
}

/// 素材2枚の【融合】の後に1枚引き、最後に `1` を使う。素材は観測者に見えない。
///
/// 初期手札は融合する札と `[1, 3, 4, 5]` のうち3枚。残り1枚が山札。
/// `1` が手札にある3通り（各1/4）では、`1` 以外の2枚を素材にしたとき（1/3）だけ `1` を使える。
/// `1` が山札にあれば（1/4）、どの2枚を素材にしても `1` を引いて使える。
/// 重みは1/12が3通りと1/4が1通りなので、`1` を引いた割合は1/2。最初の素材の選択にも見込みを使うとこの割合が低くなる。
#[test]
fn the_first_of_two_materials_does_not_skew_which_hand_is_likely() {
    let db = db();
    let hand = [common::DOUBLE_FUSE_SPELL, 1, 3, 4];
    let deck = [5];
    let mut game = first_turn(&db, &hand, &deck);
    let fused = common::hand_index(&game, Seat::First, common::DOUBLE_FUSE_SPELL);
    game.step(&db, Action::Fuse { hand: fused }).expect("fuse");
    let material = common::hand_index(&game, Seat::First, 3);
    choose_hand(&mut game, &db, material);
    let material = common::hand_index(&game, Seat::First, 4);
    let values = next_draw_value(&game, Seat::First, 5);
    choose_hand_with(&mut game, &db, material, values);
    play(&mut game, &db, Seat::First, 1);
    let share = share_of_first_draw(&db, &game, &whole(&hand, &deck), 1, 4000);
    println!("drew the card used later: {share:.4}");
    assert!((share - 0.5).abs() < 0.04, "{share}");
}

/// 観測者の山札 `[HEAVY, HEAVY, 1]` から1枚が見えずに消滅し、次の引きが燃えて `HEAVY` と分かる。最後に山札に残るのは `HEAVY` 1枚。
///
/// 観測者は自分の山札の中身を知るので、消滅したのは `1` しかない。残る `HEAVY` を燃やすと、後の山札と合わない経歴になる。
#[test]
fn the_card_left_in_the_observer_s_deck_is_not_the_one_that_burned() {
    let db = db();
    let hand = [
        common::BANISH_CHEAP_DECK_SPELL,
        common::FILL_SPELL,
        common::BURN_FOLLOWER_SPELL,
    ];
    let mut game = first_turn(&db, &hand, &[HEAVY, HEAVY, 1]);
    play(&mut game, &db, Seat::First, common::BANISH_CHEAP_DECK_SPELL);
    play(&mut game, &db, Seat::First, common::FILL_SPELL);
    let values = next_draw_value(&game, Seat::First, HEAVY);
    play_with(
        &mut game,
        &db,
        Seat::First,
        common::BURN_FOLLOWER_SPELL,
        values,
    );
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("truth");
    let prior = KnownList::new(truth.opponent_deck.clone());
    let generator = Generator::new(&db, &knowledge);
    for seed in 0..200 {
        let candidate = generator.generate(&prior, seed).expect("candidate");
        let mut replay = Replay::new(&db, &[]);
        for event in candidate.hypothesis.completed.events() {
            replay.apply(event).expect("replays");
        }
        let deck = &replay.reserves()[Seat::First.index()].deck;
        assert_eq!(
            deck.iter().map(|c| c.card().raw()).collect::<Vec<_>>(),
            [HEAVY],
            "seed {seed}"
        );
    }
}

/// 非公開の消滅の後で山札に加わった札が燃えても、本当の経歴をたどるときに条件を満たせる。
#[test]
fn a_burned_card_added_after_the_unseen_exit_does_not_rule_the_exit_out() {
    let db = db();
    let hand = [
        common::BANISH_CHEAP_DECK_SPELL,
        common::ADD_TO_DECK_SPELL,
        common::FILL_SPELL,
        common::BURN_FOLLOWER_SPELL,
    ];
    let mut game = first_turn(&db, &hand, &[HEAVY, HEAVY, 1]);
    for spell in [
        common::BANISH_CHEAP_DECK_SPELL,
        common::ADD_TO_DECK_SPELL,
        common::FILL_SPELL,
    ] {
        play(&mut game, &db, Seat::First, spell);
    }
    let values = next_draw_value(&game, Seat::First, common::ADDED_TOKEN);
    play_with(
        &mut game,
        &db,
        Seat::First,
        common::BURN_FOLLOWER_SPELL,
        values,
    );
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("truth");
    let followed = Generator::new(&db, &knowledge).follow(&truth);
    assert_eq!(followed.shut_out, None);
    assert!(
        followed.unplaceable.is_empty(),
        "{:?}",
        followed.unplaceable
    );
    assert!(followed.floored.is_empty(), "{:?}", followed.floored);
}
/// 後で山札から場に出る1枚は、その前に山札に作る札で足りる。元の1枚は先に引いてよい。
///
/// 手札は引くスペル・山札に加えるスペル・山札から場に出すスペル、山札は `ADDED_TOKEN` 1枚と何もしないスペル2枚。
/// `ADDED_TOKEN` を引いてから山札にもう1枚を作り、それが場に出る。
/// 進め直すときに作った札の種類を推測するので、割合ではなく本当の経歴を外さないことを確かめる。
#[test]
fn a_card_made_into_the_deck_can_stand_in_for_one_needed_later() {
    let db = db();
    let (hand, deck) = (
        [FREE_DRAW_SPELL, ADD_TO_DECK_SPELL, common::SUMMON_SPELL],
        [ADDED_TOKEN, BLANK_SPELL, BLANK_SPELL],
    );
    let mut game = world(&db, &hand, &deck, &[], &[1; 6], 3);
    let values = next_draw_value(&game, Seat::First, ADDED_TOKEN);
    play_with(&mut game, &db, Seat::First, FREE_DRAW_SPELL, values);
    play(&mut game, &db, Seat::First, ADD_TO_DECK_SPELL);
    let values = next_draw_value(&game, Seat::First, ADDED_TOKEN);
    play_with(&mut game, &db, Seat::First, common::SUMMON_SPELL, values);
    let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::Second).expect("truth");
    let prior = KnownList::new(
        whole(&hand, &deck)
            .iter()
            .map(|&c| CardId::new(c))
            .collect(),
    );
    let generator = Generator::new(&db, &knowledge);
    let followed = generator.follow(&truth);
    assert_eq!(followed.shut_out, None);
    assert!(followed.floored.is_empty(), "{:?}", followed.floored);
    let token = CardId::new(ADDED_TOKEN);
    let held = (0..2000)
        .filter(|&seed| {
            let candidate = generator.generate(&prior, seed).expect("candidate");
            let mut replay = Replay::new(&db, &[]);
            for event in candidate.hypothesis.completed.events() {
                if matches!(
                    event,
                    Event::Enter {
                        seat: Seat::First,
                        zone: ReserveZone::Deck,
                        source: EnterSource::Generated { .. },
                        ..
                    }
                ) {
                    break;
                }
                replay.apply(event).expect("replays");
            }
            let cards = &replay.reserves()[Seat::First.index()].hand;
            cards.iter().any(|c| c.card() == token)
        })
        .count();
    assert!(
        held > 0,
        "no history draws the card before the other is made"
    );
}
