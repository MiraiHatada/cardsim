//! 隠れた領域の知識。真の値で [`Trace`] をたどり直す。観測者の知識と、知識だけから作る候補の盤面。

#![no_std]

extern crate alloc;

use alloc::vec::Vec;

mod assemble;
mod candidate;
mod check;
mod hand;
mod history;
mod knowledge;
mod prior;
mod public;

pub use candidate::{ApproxKind, Approximation, Candidate};
pub use check::{CheckKind, CheckReport, Finding, Hypothesis, UncheckedKind, check};
pub use hand::{HandStep, hand_effect_is_replayable, option_effect_is_replayable};
pub use history::{
    ATTEMPT_LIMIT, ChoiceKind, Followed, GenerateError, Generator, ShutOut, generate,
};
pub use knowledge::{
    KnowledgeError, KnowledgeEvent, KnowledgeSource, PlayerKnowledge, Reveal, project,
};
pub use prior::{
    CardCounts, CountRanges, DeckPrior, KnownList, PriorError, count_cards, open_decklist,
};
pub use public::{
    OpponentHidden, OwnZones, PublicBoard, PublicPlayer, PublicUnit, UnitPrivate, Zones,
};

use cardsim_core::{
    CardDb, CardId, EnterSource, Event, GroupRef, HandOrigin, HandPublic, InstanceId, LeaveTo,
    Narrow, Picker, ReserveCard, ReserveMutation, ReserveZone, Seat, Selector, Trace, UnordMap,
};

/// 片方のプレイヤーの隠れた領域：手札の並びとデッキの集まり。
#[derive(Clone, Debug, Default)]
pub struct Reserve {
    /// 手札。並びに意味がある [rule:order.multi-enter]。
    pub hand: Vec<ReserveCard>,
    /// デッキ。順の無いカードの集まり。比べるときは中身で並べ替える。
    pub deck: Vec<ReserveCard>,
}

/// 山札のカードを中身と個体IDで並べる順。中身の順は `ReserveCard::deck_order`。
pub(crate) fn deck_order(a: &ReserveCard, b: &ReserveCard) -> core::cmp::Ordering {
    a.deck_order(b).then_with(|| a.id.cmp(&b.id))
}

impl PartialEq for Reserve {
    fn eq(&self, other: &Self) -> bool {
        if self.hand != other.hand || self.deck.len() != other.deck.len() {
            return false;
        }
        let mut a = self.deck.clone();
        let mut b = other.deck.clone();
        a.sort_by(deck_order);
        b.sort_by(deck_order);
        a == b
    }
}

impl Eq for Reserve {}

impl Reserve {
    /// 個体のカードと領域。
    pub fn get(&self, id: InstanceId) -> Option<(ReserveZone, &ReserveCard)> {
        self.position(id).map(|(zone, i)| match zone {
            ReserveZone::Hand => (zone, &self.hand[i]),
            ReserveZone::Deck => (zone, &self.deck[i]),
        })
    }

    /// 個体が手札かデッキにある位置（手札を先に探す）。
    pub(crate) fn position(&self, id: InstanceId) -> Option<(ReserveZone, usize)> {
        if let Some(i) = self.hand.iter().position(|h| h.id == id) {
            return Some((ReserveZone::Hand, i));
        }
        if let Some(i) = self.deck.iter().position(|h| h.id == id) {
            return Some((ReserveZone::Deck, i));
        }
        None
    }

    pub(crate) fn remove(&mut self, id: InstanceId) -> Result<ReserveCard, ReplayError> {
        let Some((zone, i)) = self.position(id) else {
            return Err(ReplayError::MissingInstance(id));
        };
        Ok(match zone {
            ReserveZone::Hand => self.hand.remove(i),
            ReserveZone::Deck => self.deck.remove(i),
        })
    }

    pub(crate) fn insert(&mut self, zone: ReserveZone, at: usize, card: ReserveCard) {
        match zone {
            ReserveZone::Hand => {
                let at = at.min(self.hand.len());
                self.hand.insert(at, card);
            }
            ReserveZone::Deck => {
                let at = at.min(self.deck.len());
                self.deck.insert(at, card);
            }
        }
    }
}

/// たどり直せなかった理由。何もしない成功として隠さない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplayError {
    /// 記録が指す個体が、たどり直した盤面に無い。
    MissingInstance(InstanceId),
    /// 記録が指すまとまりが無い。
    UnknownGroup(GroupRef),
    /// コピー元の個体が無い。
    MissingCopySource(InstanceId),
    /// 変身前の個体が手札にもデッキにも存在しない。
    NotInReserve(InstanceId),
    /// 一括変身で置き換えるカードの種類が、指定された変身元の種類と異なる。
    TransformKindSource {
        id: InstanceId,
        expected: CardId,
        found: CardId,
    },
    /// コピー元の領域が、たどり直した盤面と一致しない。
    CopyZoneMismatch { from: ReserveZone, at: ReserveZone },
    /// 出る個体が、記録された席と領域に存在しない。
    LeaveMismatch {
        id: InstanceId,
        seat: Seat,
        zone: ReserveZone,
    },
    /// 新しい個体のIDが手札かデッキにすでにあるか、同じ出来事の中で重複している。
    DuplicateInstance(InstanceId),
    /// 引く以外の方法で、手札の埋まった位置にカードを加えようとした。
    OccupiedHandPosition { seat: Seat, at: usize },
    /// マリガンで戻した札を同じ引き直しで引いた [rule:deck.mulligan-redraw]。
    RedrawnReturnedCard(InstanceId),
    /// 一括変身の対象が記録された席に存在しない。
    TransformKindSeat { id: InstanceId, seat: Seat },
    /// まだ扱えない出来事。
    Unsupported(&'static str),
    /// 記録の当て先を評価した集合が、真の当て先と違う（検証を有効にした対局だけ）。
    SelectorMismatch {
        index: usize,
        expected: Vec<InstanceId>,
        resolved: Vec<InstanceId>,
    },
}

impl core::fmt::Display for ReplayError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            ReplayError::MissingInstance(id) => write!(f, "instance {id:?} is not in the reserve"),
            ReplayError::UnknownGroup(group) => write!(f, "group {group:?} is not in the trace"),
            ReplayError::MissingCopySource(id) => write!(f, "copy source {id:?} is missing"),
            ReplayError::NotInReserve(id) => write!(f, "instance {id:?} is not in the reserve"),
            ReplayError::TransformKindSource {
                id,
                expected,
                found,
            } => write!(
                f,
                "instance {id:?} is {found:?}, not the transform source {expected:?}"
            ),
            ReplayError::CopyZoneMismatch { from, at } => {
                write!(f, "copy source is in {at:?}, the trace says {from:?}")
            }
            ReplayError::LeaveMismatch { id, seat, zone } => {
                write!(f, "instance {id:?} is not in the {zone:?} of {seat:?}")
            }
            ReplayError::DuplicateInstance(id) => {
                write!(f, "instance {id:?} enters the reserve twice")
            }
            ReplayError::OccupiedHandPosition { seat, at } => write!(
                f,
                "only a draw can enter the occupied hand position {at} of {seat:?}"
            ),
            ReplayError::RedrawnReturnedCard(id) => write!(
                f,
                "instance {id:?} is redrawn by the redraw that returned it"
            ),
            ReplayError::TransformKindSeat { id, seat } => {
                write!(f, "instance {id:?} is not held by {seat:?}")
            }
            ReplayError::Unsupported(what) => write!(f, "unsupported: {what}"),
            ReplayError::SelectorMismatch {
                index,
                expected,
                resolved,
            } => write!(
                f,
                "event {index}: the selector resolves to {resolved:?}, the truth is {expected:?}"
            ),
        }
    }
}

impl core::error::Error for ReplayError {}

/// 出来事を1つずつ当てて、両方のプレイヤーの手札とデッキを更新する、たどり直しの状態。
///
/// 状態の更新は [`ReserveCard::apply_mutation`] を使う（通常の解決と同じ演算）。
pub struct Replay<'a> {
    db: &'a CardDb,
    reserves: [Reserve; 2],
    groups: UnordMap<GroupRef, Vec<InstanceId>>,
    /// 検証用の記録（真の当て先・真の候補）。持たなければ検証しない。
    expected: Vec<(usize, Vec<InstanceId>)>,
    /// 次に当てる出来事の番号。
    index: usize,
    /// 席ごとの、最後にプレイしたときの手札（プレイしたカードを除く）。
    played_hand: [Vec<(InstanceId, CardId)>; 2],
    /// 席ごとの、最後に手札へ引いた個体。
    last_drawn: [Option<InstanceId>; 2],
    /// プレイヤーごとに、最後にプレイしたカードの手札での個体ID。
    last_played: [Option<InstanceId>; 2],
    /// 最後に【スペルブースト】の回数を上げた個体。
    last_boosted: Vec<InstanceId>,
    /// 積んだ起点グループ（まとまり → 持ち主・起点・個体・積んだ時点の公開の値）。
    hand_groups: UnordMap<GroupRef, QueuedHandGroup>,
    /// マリガンで引き直している席と、その引き直しで戻した個体。
    redraw: Option<(Seat, Vec<InstanceId>)>,
}

/// たどり直しが覚えている、積んだ起点グループ。
#[derive(Clone, Debug)]
pub(crate) struct QueuedHandGroup {
    pub controller: Seat,
    pub origin: HandOrigin,
    pub snapshot: Vec<(InstanceId, CardId)>,
    pub actor: Option<InstanceId>,
    pub public: HandPublic,
}

impl<'a> Replay<'a> {
    /// 空の状態から始める。`expected` は検証用の記録（`Trace::verification`）。
    pub fn new(db: &'a CardDb, expected: &[(usize, Vec<InstanceId>)]) -> Self {
        Self {
            db,
            reserves: [Reserve::default(), Reserve::default()],
            groups: UnordMap::new(),
            expected: expected.to_vec(),
            index: 0,
            played_hand: [Vec::new(), Vec::new()],
            last_drawn: [None, None],
            last_played: [None, None],
            last_boosted: Vec::new(),
            hand_groups: UnordMap::new(),
            redraw: None,
        }
    }

    /// 今の手札とデッキ。
    pub fn reserves(&self) -> &[Reserve; 2] {
        &self.reserves
    }

    /// 今のまとまり。
    pub fn groups(&self) -> &UnordMap<GroupRef, Vec<InstanceId>> {
        &self.groups
    }

    /// 番号が `from` の `Enter` が加えた個体。加えた順。
    pub(crate) fn added_by(&self, from: &[GroupRef]) -> Vec<InstanceId> {
        from.iter()
            .flat_map(|group| self.groups.get(group).into_iter().flatten().copied())
            .collect()
    }

    /// 出来事を当てた数。
    pub fn applied(&self) -> usize {
        self.index
    }

    /// `selector` を今の状態で評価する（当て先の席・領域・位置）。
    pub fn resolve(
        &self,
        selector: &Selector,
    ) -> Result<Vec<(Seat, ReserveZone, usize)>, ReplayError> {
        resolve_selector(self.db, selector, &self.reserves, &self.groups)
    }

    /// 起点グループを積んだ時点の個体を、たどり直した今の状態から求める。
    pub fn expected_snapshot(
        &self,
        controller: Seat,
        origin: &HandOrigin,
    ) -> Vec<(InstanceId, CardId)> {
        let reserve = &self.reserves[controller.index()];
        match origin {
            // ブーストした個体のうち手札かデッキにあるもの [rule:in-hand.held-at-resolve]。
            HandOrigin::Spellboosted => self
                .last_boosted
                .iter()
                .filter_map(|&id| reserve.get(id).map(|(_, c)| (id, c.card())))
                .collect(),
            // プレイした時点の手札 [rule:in-hand.card-played]。
            HandOrigin::CardPlayed { .. } => self.played_hand[controller.index()].clone(),
            HandOrigin::Drawn { .. } => self.last_drawn[controller.index()]
                .and_then(|id| reserve.get(id).map(|(_, c)| (id, c.card())))
                .into_iter()
                .collect(),
            _ => reserve.hand.iter().map(|c| (c.id, c.card())).collect(),
        }
    }

    /// 積んだ起点グループの能力を働かせた結果の段。
    pub fn hand_steps(
        &self,
        group: GroupRef,
        resolved: HandPublic,
    ) -> Result<Vec<HandStep>, ReplayError> {
        let queued = self
            .hand_groups
            .get(&group)
            .ok_or(ReplayError::UnknownGroup(group))?;
        Ok(hand::steps(
            self.db,
            &self.reserves[queued.controller.index()],
            queued,
            resolved,
        ))
    }

    /// 出来事を1つ当てる。
    pub fn apply(&mut self, event: &Event) -> Result<(), ReplayError> {
        if let Event::Private { event, .. } = event {
            return self.apply(event);
        }
        let db = self.db;
        let index = self.index;
        self.index += 1;
        // 引き直しの記録では `Enter` が連続する。ほかの出来事が来たら、戻した札の記録を消す。
        if !matches!(event, Event::Enter { .. }) {
            self.redraw = None;
        }
        let reserves = &mut self.reserves;
        let groups = &mut self.groups;
        let expected = self.expected.as_slice();
        match event {
            Event::Enter {
                group,
                seat,
                zone,
                at,
                source,
                cards,
            } => {
                groups.insert(*group, cards.truth.clone());
                let drawn = matches!(source, EnterSource::Drawn { .. });
                let occupied =
                    *zone == ReserveZone::Hand && *at < reserves[seat.index()].hand.len();
                if occupied && !drawn {
                    return Err(ReplayError::OccupiedHandPosition {
                        seat: *seat,
                        at: *at,
                    });
                }
                // 手札の埋まっている位置に引くのは、マリガンの引き直し。
                let mut returned = match self.redraw.take() {
                    Some((redrawing, returned)) if occupied && redrawing == *seat => returned,
                    _ => Vec::new(),
                };
                if let Some(&id) = cards.truth.iter().find(|id| returned.contains(id)) {
                    return Err(ReplayError::RedrawnReturnedCard(id));
                }
                let entering = entering_cards(db, reserves, *seat, *zone, source, &cards.truth)?;
                // 引き直しは、そこにあったカードをデッキへ戻す。
                if occupied {
                    let old = reserves[seat.index()].hand.remove(*at);
                    returned.push(old.id);
                    self.redraw = Some((*seat, returned));
                    reserves[seat.index()].deck.push(old);
                }
                for (i, card) in entering.into_iter().enumerate() {
                    reserves[seat.index()].insert(*zone, *at + i, card);
                }
                if *zone == ReserveZone::Hand && matches!(source, EnterSource::Drawn { .. }) {
                    self.last_drawn[seat.index()] = cards.truth.last().copied();
                }
            }
            Event::Leave {
                seat,
                to,
                from,
                cards,
                ..
            } => {
                for &id in &cards.truth {
                    match reserves[seat.index()].position(id) {
                        Some((zone, _)) if zone == *from => {
                            reserves[seat.index()].remove(id)?;
                        }
                        None if reserves[seat.other().index()].position(id).is_none() => {
                            return Err(ReplayError::MissingInstance(id));
                        }
                        _ => {
                            return Err(ReplayError::LeaveMismatch {
                                id,
                                seat: *seat,
                                zone: *from,
                            });
                        }
                    }
                }
                if *to == LeaveTo::Played {
                    self.last_played[seat.index()] = cards.truth.first().copied();
                    self.played_hand[seat.index()] = reserves[seat.index()]
                        .hand
                        .iter()
                        .map(|c| (c.id, c.card()))
                        .collect();
                }
            }
            // `Event::Burned` に記録するのはデッキから引いて燃えたカードだけ。
            Event::Burned { seat, card, .. } => {
                let reserve = &mut reserves[seat.index()];
                if !matches!(reserve.position(card.truth), Some((ReserveZone::Deck, _))) {
                    return Err(ReplayError::MissingInstance(card.truth));
                }
                reserve.remove(card.truth)?;
            }
            Event::Random { .. } | Event::DeckLacks { .. } | Event::PutFromGroup { .. } => {}
            Event::TurnStart { .. } => {}
            Event::Private { .. } => unreachable!("unwrapped above"),
            Event::Pick {
                from, out, picked, ..
            } => {
                // 検証：この時点の盤面と記録のまとまりで `from` を評価し、真の候補と比べる。
                verify_selector(db, index, from, expected, reserves, groups)?;
                // 同じ枠の次の `Pick` は、同じまとまりに足す。
                groups
                    .entry(*out)
                    .or_default()
                    .extend(picked.truth.iter().copied());
            }
            Event::Mutate { at, op } => {
                // 検証：当てる直前の盤面と記録のまとまりで `at` を評価し、真の当て先と比べる。
                verify_selector(db, index, at, expected, reserves, groups)?;
                if matches!(op, ReserveMutation::AddSpellboosts(_)) {
                    self.last_boosted = resolve_selector(db, at, reserves, groups)?
                        .into_iter()
                        .map(|(seat, zone, i)| match zone {
                            ReserveZone::Hand => reserves[seat.index()].hand[i].id,
                            ReserveZone::Deck => reserves[seat.index()].deck[i].id,
                        })
                        .collect();
                }
                // 当て先を、たどり直した当時の状態で評価して当てる（フィルターも当時の属性で判定する）。
                for (seat, zone, index) in resolve_selector(db, at, reserves, groups)? {
                    let reserve = &mut reserves[seat.index()];
                    let card = match zone {
                        ReserveZone::Hand => &mut reserve.hand[index],
                        ReserveZone::Deck => &mut reserve.deck[index],
                    };
                    card.apply_mutation(db, zone, op);
                }
            }
            Event::TransformKind {
                seat,
                from,
                into,
                ids,
            } => {
                for &(old, new) in &ids.truth {
                    if reserves[seat.index()].position(old).is_none() {
                        return Err(if reserves[seat.other().index()].position(old).is_some() {
                            ReplayError::TransformKindSeat {
                                id: old,
                                seat: *seat,
                            }
                        } else {
                            ReplayError::MissingInstance(old)
                        });
                    }
                    let Reserve { hand, deck } = &mut reserves[seat.index()];
                    let card = hand
                        .iter_mut()
                        .chain(deck.iter_mut())
                        .find(|c| c.id == old)
                        .expect("the position was found");
                    if card.card() != *from {
                        return Err(ReplayError::TransformKindSource {
                            id: old,
                            expected: *from,
                            found: card.card(),
                        });
                    }
                    *card = ReserveCard::new(new, *into);
                }
            }
            Event::Transform {
                at,
                from,
                into,
                out,
                ids,
            } => {
                verify_selector(db, index, at, expected, reserves, groups)?;
                groups.insert(*out, ids.truth.clone());
                for (&old, &new) in from.truth.iter().zip(ids.truth.iter()) {
                    let Some(seat) = [Seat::First, Seat::Second]
                        .into_iter()
                        .find(|&seat| reserves[seat.index()].position(old).is_some())
                    else {
                        return Err(ReplayError::NotInReserve(old));
                    };
                    let reserve = &mut reserves[seat.index()];
                    let Some((zone, i)) = reserve.position(old) else {
                        return Err(ReplayError::NotInReserve(old));
                    };
                    let card = match zone {
                        ReserveZone::Hand => &mut reserve.hand[i],
                        ReserveZone::Deck => &mut reserve.deck[i],
                    };
                    *card = ReserveCard::new(new, into.truth);
                }
            }
            Event::HandGroupQueued {
                group,
                controller,
                origin,
                snapshot,
                subject,
                public,
            } => {
                let actor = match origin {
                    HandOrigin::AllyEvolved { .. }
                    | HandOrigin::EnemySuperEvolved { .. }
                    | HandOrigin::CardEnters { .. } => *subject,
                    HandOrigin::CardPlayed { .. } => self.last_played[controller.index()],
                    HandOrigin::Drawn { .. } => self.last_drawn[controller.index()],
                    _ => None,
                };
                groups.insert(*group, snapshot.truth.iter().map(|&(id, _)| id).collect());
                self.hand_groups.insert(
                    *group,
                    QueuedHandGroup {
                        controller: *controller,
                        origin: origin.clone(),
                        snapshot: snapshot.truth.clone(),
                        actor,
                        public: *public,
                    },
                );
            }
            Event::Gathered { group, cards, .. } => {
                groups.insert(*group, cards.truth.clone());
            }
            Event::HandGroupResolved { .. } => {}
            // 結果を隠す選択肢の一覧。選んだ結果ではないので、たどり直しの状態は変えない。
            Event::HiddenOptions { .. } => {}
            // 場に出た個体の新しいIDの対応。隠れた領域の状態は変わらない。
            Event::Rekey { .. } => {}
        }
        Ok(())
    }
}

/// 真の値で `trace` をたどり直し、両方のプレイヤーの手札とデッキを返す。
pub fn replay_truth(db: &CardDb, trace: &Trace) -> Result<[Reserve; 2], ReplayError> {
    let mut replay = Replay::new(db, trace.verification());
    for event in trace.events() {
        replay.apply(event)?;
    }
    Ok(replay.reserves)
}
/// `Enter` が入れるカードを、たどり直した盤面から作る。
/// `Selector` を、たどり直した当時の状態で評価して、当てる先（席・領域・位置）を返す。
/// `Group`・`Element` は記録のまとまりの個体のうち、その時点で隠れた領域にあるもの。
/// 検証：`selector` を、たどり直した当時の盤面と記録のまとまりで評価し、検証用の記録の真の集合と比べる。違えば `ReplayError::SelectorMismatch`。
/// 真の集合が空でも比べる。
fn verify_selector(
    db: &CardDb,
    index: usize,
    selector: &Selector,
    expected: &[(usize, Vec<InstanceId>)],
    reserves: &[Reserve; 2],
    groups: &UnordMap<GroupRef, Vec<InstanceId>>,
) -> Result<(), ReplayError> {
    let Some((_, truth)) = expected.iter().find(|(i, _)| *i == index) else {
        return Ok(());
    };
    let mut resolved: Vec<InstanceId> = resolve_selector(db, selector, reserves, groups)?
        .into_iter()
        .map(|(seat, zone, index)| match zone {
            ReserveZone::Hand => reserves[seat.index()].hand[index].id,
            ReserveZone::Deck => reserves[seat.index()].deck[index].id,
        })
        .collect();
    let mut truth = truth.clone();
    resolved.sort_unstable();
    truth.sort_unstable();
    if resolved != truth {
        return Err(ReplayError::SelectorMismatch {
            index,
            expected: truth,
            resolved,
        });
    }
    Ok(())
}

pub(crate) fn resolve_selector(
    db: &CardDb,
    at: &Selector,
    reserves: &[Reserve; 2],
    groups: &UnordMap<GroupRef, Vec<InstanceId>>,
) -> Result<Vec<(Seat, ReserveZone, usize)>, ReplayError> {
    let mut out = Vec::new();
    match at {
        Selector::Zone {
            seat,
            zone,
            filter,
            narrow,
        } => {
            debug_assert!(
                filter.cost.is_none(),
                "the recorded selector's filter has a cost expression"
            );
            let cards: &[ReserveCard] = match zone {
                ReserveZone::Hand => &reserves[seat.index()].hand,
                ReserveZone::Deck => &reserves[seat.index()].deck,
            };
            let cost = |card: &ReserveCard| {
                let def = db.get(card.card());
                match zone {
                    ReserveZone::Hand => card.cost(def),
                    ReserveZone::Deck => cardsim_core::state::deck_card_cost(card, def),
                }
            };
            for (i, card) in cards.iter().enumerate() {
                if filter.matches_at(db.get(card.card()), cost(card)) {
                    out.push((*seat, *zone, i));
                }
            }
            match *narrow {
                Narrow::All => {}
                Narrow::LowestCost => {
                    let min = out.iter().map(|&(_, _, i)| cost(&cards[i])).min();
                    out.retain(|&(_, _, i)| Some(cost(&cards[i])) == min);
                }
                Narrow::Leftmost(n) => {
                    debug_assert!(*zone == ReserveZone::Hand, "the deck has no order");
                    out.truncate(usize::from(n));
                }
                Narrow::Except(kept) => out.retain(|&(_, _, i)| cards[i].card() != kept),
                Narrow::Duplicates => {
                    let kinds: Vec<CardId> = out.iter().map(|&(_, _, i)| cards[i].card()).collect();
                    out.retain(|&(_, _, i)| {
                        kinds
                            .iter()
                            .filter(|&&kind| kind == cards[i].card())
                            .count()
                            > 1
                    });
                }
            }
        }
        Selector::Choice {
            seat,
            zone,
            filter,
            exclude,
        } => {
            let mut excluded: Vec<InstanceId> = Vec::new();
            for selector in exclude {
                for (seat, zone, index) in resolve_selector(db, selector, reserves, groups)? {
                    let id = match zone {
                        ReserveZone::Hand => reserves[seat.index()].hand[index].id,
                        ReserveZone::Deck => reserves[seat.index()].deck[index].id,
                    };
                    excluded.push(id);
                }
            }
            let cards: &[ReserveCard] = match zone {
                ReserveZone::Hand => &reserves[seat.index()].hand,
                ReserveZone::Deck => &reserves[seat.index()].deck,
            };
            for (i, card) in cards.iter().enumerate() {
                if filter.matches_reserve_card(db, card) && !excluded.contains(&card.id) {
                    out.push((*seat, *zone, i));
                }
            }
        }
        Selector::Group(group) => {
            let ids = groups.get(group).ok_or(ReplayError::UnknownGroup(*group))?;
            for &id in ids {
                push_position(&mut out, id, reserves);
            }
        }
        Selector::Element { group, index } => {
            let ids = groups.get(group).ok_or(ReplayError::UnknownGroup(*group))?;
            let &id = ids.get(*index).ok_or(ReplayError::UnknownGroup(*group))?;
            push_position(&mut out, id, reserves);
        }
        Selector::FuseTarget { seat, card, turn } => {
            for (i, held) in reserves[seat.index()].hand.iter().enumerate() {
                if held.card() == *card && held.state().fused_turn != *turn {
                    out.push((*seat, ReserveZone::Hand, i));
                }
            }
        }
    }
    Ok(out)
}

/// `id` が今いる領域を `out` に足す。隠れた領域に無ければ何もしない（まとまりの個体は、その時点でもう場に出ていることがある）。
fn push_position(
    out: &mut Vec<(Seat, ReserveZone, usize)>,
    id: InstanceId,
    reserves: &[Reserve; 2],
) {
    for seat in [Seat::First, Seat::Second] {
        if let Some((zone, i)) = reserves[seat.index()].position(id) {
            out.push((seat, zone, i));
            return;
        }
    }
}

fn entering_cards(
    db: &CardDb,
    reserves: &mut [Reserve; 2],
    seat: Seat,
    zone: ReserveZone,
    source: &cardsim_core::EnterSource,
    ids: &[InstanceId],
) -> Result<Vec<ReserveCard>, ReplayError> {
    use cardsim_core::EnterSource;
    if !matches!(
        source,
        EnterSource::Drawn { .. } | EnterSource::Moved { .. }
    ) {
        for (i, &id) in ids.iter().enumerate() {
            if ids[..i].contains(&id) || reserves.iter().any(|r| r.position(id).is_some()) {
                return Err(ReplayError::DuplicateInstance(id));
            }
        }
    }
    match source {
        EnterSource::Initial { card } => Ok(ids
            .iter()
            .map(|&id| ReserveCard::new(id, card.truth))
            .collect()),
        EnterSource::Generated { card } => {
            Ok(ids.iter().map(|&id| ReserveCard::new(id, *card)).collect())
        }
        EnterSource::Returned { card } => {
            Ok(ids.iter().map(|&id| ReserveCard::new(id, *card)).collect())
        }
        EnterSource::Drawn { .. } | EnterSource::Moved { .. } => {
            let from = match source {
                EnterSource::Drawn { .. } => ReserveZone::Deck,
                EnterSource::Moved { from } => *from,
                _ => unreachable!("matched above"),
            };
            let mut out = Vec::with_capacity(ids.len());
            for &id in ids {
                let reserve = &mut reserves[seat.index()];
                let Some((at, _)) = reserve.position(id) else {
                    return Err(ReplayError::MissingInstance(id));
                };
                if at != from {
                    return Err(ReplayError::CopyZoneMismatch { from, at });
                }
                let mut card = reserve.remove(id)?;
                // デッキから手札へ移るときは、デッキでのコストの変化を手札の表現へ移す [rule:hand-to-deck.keeps]。
                if zone == ReserveZone::Hand && from == ReserveZone::Deck {
                    card.apply_mutation(db, ReserveZone::Deck, &ReserveMutation::EnterHandFromDeck);
                }
                out.push(card);
            }
            Ok(out)
        }
        EnterSource::CopyOf { from, of } => {
            let from_zone = match from {
                Selector::Zone { zone, .. } => Some(*zone),
                Selector::Choice { .. }
                | Selector::Group(_)
                | Selector::Element { .. }
                | Selector::FuseTarget { .. } => None,
            };
            let mut out = Vec::with_capacity(ids.len());
            for (&new_id, &source_id) in ids.iter().zip(of.truth.iter()) {
                let owner = [Seat::First, Seat::Second]
                    .into_iter()
                    .find(|&seat| reserves[seat.index()].position(source_id).is_some())
                    .ok_or(ReplayError::MissingCopySource(source_id))?;
                let (at, _) = reserves[owner.index()]
                    .position(source_id)
                    .ok_or(ReplayError::MissingCopySource(source_id))?;
                if let Some(from_zone) = from_zone
                    && from_zone != at
                {
                    return Err(ReplayError::CopyZoneMismatch {
                        from: from_zone,
                        at,
                    });
                }
                let (at, i) = reserves[owner.index()]
                    .position(source_id)
                    .ok_or(ReplayError::MissingCopySource(source_id))?;
                let mut copy = match at {
                    ReserveZone::Hand => reserves[owner.index()].hand[i].clone(),
                    ReserveZone::Deck => reserves[owner.index()].deck[i].clone(),
                };
                copy.id = new_id;
                if at == ReserveZone::Deck {
                    // デッキからのコピーは、コピーした時点のデッキでのコストを手札の表現へ移す [rule:copy.enemy-deck-inherits]。
                    copy.apply_mutation(db, ReserveZone::Deck, &ReserveMutation::EnterHandFromDeck);
                }
                out.push(copy);
            }
            Ok(out)
        }
    }
}

/// `Trace` の中の出来事の数（不変条件を確かめた回数として使う）。
pub fn event_count(trace: &Trace) -> usize {
    trace.len()
}

/// 記録の中で `Pick` が作ったまとまりの数。
pub fn pick_groups(trace: &Trace) -> usize {
    trace
        .events()
        .filter(|event| {
            matches!(
                event,
                Event::Pick {
                    by: Picker::Player(_),
                    ..
                }
            )
        })
        .count()
}

/// カード定義のIDで、たどり直した手札を比べる（テストと fuzz の報告用）。
pub fn hand_cards(reserve: &Reserve) -> Vec<CardId> {
    reserve.hand.iter().map(ReserveCard::card).collect()
}
