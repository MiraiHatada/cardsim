//! 実機で起きたこと（`Occurrence`）と、それを書き込む `Game::commit`。
//!
//! 出来事が起きた順に履歴の数を更新し、封をしていれば知識（`trace`）に記録する。画面や進行役が聞いていれば `moments` を通じて知らせる。
//! `cards_created`・`cards_sent_to_cemetery` は保存則の検査に使うため、履歴の数には含めない。

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use crate::card::{CardDb, CardId, CardKind, Class, Keywords, Tribes};
use crate::effect::{CardFilter, WatchCommon};
use crate::enact::Enactment;
use crate::moments::{AttackTarget, KeywordChange, StatsChange, ViewEvent};
use crate::random::RandomValue;
use crate::state::{Evolution, Game, InstanceId, ReserveMutation, ReserveZone, Seat};
use crate::trace::{
    Decided, DrawFilterRef, DrawMethod, EnterSource, GroupRef, Latent, LeaveTo, Narrow, PublicPlay,
    RandomClass, SeatSet, Selector,
};

/// 場に出たカードが手札・デッキを離れたときの記録に使う値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BoardLeave {
    pub from: ReserveZone,
    pub id: InstanceId,
    pub known_to: SeatSet,
    pub kinds_known_to: SeatSet,
}

/// 隠れた領域に入る出来事の由来。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EnterSpec<'a> {
    Initial {
        card: CardId,
        card_known_to: SeatSet,
    },
    Drawn {
        method: DrawMethod<DrawFilterRef<'a>>,
    },
    Generated {
        card: CardId,
    },
}

/// 手札に加わったカードの由来。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AddedSource<'a> {
    Generated,
    CopyOf {
        from: &'a Selector,
        source: InstanceId,
        source_known_to: SeatSet,
    },
}

/// 手札に入った札の中身。中身が無くても引いたプレイヤーと個体は `Occurrence::Drawn` が持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DrawnCard {
    Seen {
        card: CardId,
        kind: CardKind,
        class: Class,
        tribes: Tribes,
        cost: u8,
        keywords: Keywords,
    },
    Unseen,
}

/// 知識・再生・履歴の数の元になる、実機で起きたこと。
#[derive(Debug)]
pub(crate) enum Occurrence<'a> {
    /// 手札からプレイした（プレイした元のコスト・手札を離れた・再生）。
    Played {
        seat: Seat,
        id: InstanceId,
        card: CardId,
        kind: CardKind,
        class: Class,
        tribes: Tribes,
        played: PublicPlay,
        original_cost: u8,
    },
    /// 進化・超進化（進化の回数・手札の進化回数・再生）。
    Evolved {
        seat: Seat,
        unit: InstanceId,
        super_evolve: bool,
        card: CardId,
        kind: CardKind,
        class: Class,
        tribes: Tribes,
        keywords: Keywords,
        hand_mutated: &'a [InstanceId],
    },
    /// 場に出た（個体IDの付け替え・手札やデッキを離れた記録・場に出たカードの数・再生）。
    Entered {
        seat: Seat,
        unit: InstanceId,
        card: CardId,
        kind: CardKind,
        class: Class,
        tribes: Tribes,
        keywords: Keywords,
        super_evolved: bool,
        rekey: Option<(InstanceId, InstanceId)>,
        leave: Option<BoardLeave>,
    },
    /// 攻撃を宣言した（潜伏の解除・数の2欄・再生）。
    Attacked {
        seat: Seat,
        attacker: InstanceId,
        target: AttackTarget,
        card: CardId,
        kind: CardKind,
        class: Class,
        tribes: Tribes,
        keywords: Keywords,
        super_evolved: bool,
        ambushed: bool,
    },
    UnitDamaged {
        unit: InstanceId,
        amount: i32,
    },
    LeaderDamaged {
        seat: Seat,
        amount: i32,
    },
    LeaderHealed {
        seat: Seat,
        amount: i32,
    },
    StatsChanged {
        seat: Seat,
        unit: InstanceId,
        card: CardId,
        kind: CardKind,
        class: Class,
        tribes: Tribes,
        keywords: Keywords,
        super_evolved: bool,
        change: StatsChange,
    },
    KeywordsChanged {
        unit: InstanceId,
        change: KeywordChange,
    },
    TextGranted {
        unit: InstanceId,
        card: CardId,
        ability: u8,
    },
    LastWordsLost {
        unit: InstanceId,
    },
    LeaderLifeSet {
        seat: Seat,
        life: i32,
    },
    /// 破壊された（再生・破壊された数の欄）。
    Destroyed {
        seat: Seat,
        unit: InstanceId,
        card: CardId,
        follower: bool,
        kind: CardKind,
        class: Class,
        tribes: Tribes,
        keywords: Keywords,
        super_evolved: bool,
    },
    Banished {
        seat: Seat,
        unit: InstanceId,
        card: CardId,
        kind: CardKind,
        class: Class,
        tribes: Tribes,
        keywords: Keywords,
        super_evolved: bool,
    },
    ReturnedToHand {
        seat: Seat,
        unit: InstanceId,
        card: CardId,
        id: InstanceId,
        at: usize,
    },
    SentToCemetery {
        seat: Seat,
        unit: InstanceId,
        card: CardId,
    },
    PutInCemetery {
        seat: Seat,
        card: CardId,
    },
    CemeteryChanged {
        seat: Seat,
        amount: i32,
    },
    Drawn {
        seat: Seat,
        id: InstanceId,
        at: usize,
        drawn: DrawnCard,
        method: DrawMethod<DrawFilterRef<'a>>,
    },
    AddedToHand {
        seat: Seat,
        id: InstanceId,
        at: usize,
        card: CardId,
        known_to: SeatSet,
        source: AddedSource<'a>,
    },
    Burned {
        seat: Seat,
        card: CardId,
        known_to: SeatSet,
        /// デッキから引いて燃えたカードの個体と引き方。作ったカードやコピーは `None`。
        from_deck: Option<(InstanceId, DrawMethod<DrawFilterRef<'a>>)>,
    },
    Discarded {
        seat: Seat,
        id: InstanceId,
        card: CardId,
        kind: CardKind,
        class: Class,
        tribes: Tribes,
        keywords: Keywords,
        known_to: SeatSet,
    },
    Transformed {
        from: InstanceId,
        to: InstanceId,
        card: CardId,
    },
    Transform {
        at: Selector,
        from: &'a [InstanceId],
        into: Latent<CardId>,
        ids: &'a [InstanceId],
        known_to: SeatSet,
    },
    TransformKind {
        seat: Seat,
        from: CardId,
        into: CardId,
        ids: Vec<(InstanceId, InstanceId)>,
    },
    /// 融合の素材が手札を離れ、手札が減った。`card` は融合したカード。
    FuseMaterials {
        seat: Seat,
        card: CardId,
        cards: &'a [(InstanceId, CardId)],
        how: Decided,
    },
    HandReduced {
        seat: Seat,
        count: usize,
    },
    HandToDeck {
        seat: Seat,
        at: usize,
        ids: &'a [InstanceId],
        how: Decided,
    },
    /// アミュレットを【アクト】した。宣言時のタイプを履歴に加える。
    Engaged {
        seat: Seat,
        card: CardId,
        kind: CardKind,
        class: Class,
        tribes: Tribes,
        keywords: Keywords,
    },
    CrestGained {
        seat: Seat,
        id: InstanceId,
        card: CardId,
        kind: CardKind,
        class: Class,
        tribes: Tribes,
        keywords: Keywords,
    },
    CrestLost {
        seat: Seat,
        id: InstanceId,
        card: CardId,
        kind: CardKind,
        class: Class,
        tribes: Tribes,
        keywords: Keywords,
    },
    FaithChanged {
        seat: Seat,
        faith: CardId,
        value: u32,
    },
    SigilsChanged {
        unit: InstanceId,
    },
    CountdownChanged {
        unit: InstanceId,
        countdown: u8,
    },
    AbilityFired {
        seat: Seat,
        source: Option<InstanceId>,
        card: CardId,
    },
    DirectAbilityStarted {
        seat: Seat,
        source: Option<InstanceId>,
        card: CardId,
    },
    AbilityEnded {
        seat: Seat,
        card: CardId,
    },
    /// ターン開始（知識・ターンごとの数の初期化・再生）。
    TurnStarted {
        seat: Seat,
    },
    TurnEnded {
        seat: Seat,
    },
    EnterReserve {
        seat: Seat,
        zone: ReserveZone,
        at: usize,
        source: EnterSpec<'a>,
        ids: &'a [InstanceId],
        known_to: SeatSet,
    },
    LeaveReserve {
        seat: Seat,
        to: LeaveTo,
        from: ReserveZone,
        cards: &'a [(InstanceId, CardId)],
        known_to: SeatSet,
        kinds_known_to: SeatSet,
        how: Decided,
    },
    Random {
        class: RandomClass,
        seat: Seat,
        n: usize,
        value: &'a RandomValue,
        drew: bool,
    },
    DeckLacks {
        seat: Seat,
        filter: DrawFilterRef<'a>,
        distinct: bool,
    },
    Mutate {
        at: Option<Selector>,
        op: ReserveMutation,
        applied: &'a [InstanceId],
    },
}

impl Game {
    /// ユニットの照合に渡す出来事の時点の値。
    pub(crate) fn unit_watch_facts(
        &self,
        db: &crate::card::CardDb,
        id: InstanceId,
    ) -> (CardId, CardKind, Class, Tribes, Keywords, bool) {
        let (seat, i) = self.find_unit(id).expect("the unit is on the board");
        let u = &self.players[seat.index()].board[i];
        (
            u.card,
            u.kind,
            db.get(u.card).class,
            u.tribes,
            u.keywords,
            u.evolution == Evolution::SuperEvolved,
        )
    }

    /// 成立した行動の記録を書く。進化は手札の変化を伴うので `commit_evolved_enactment` を使う。
    /// 照合に渡す共通の欄は、`commit` した `Occurrence` から作って返す。
    pub(crate) fn commit_enactment(
        &mut self,
        db: &CardDb,
        enactment: &Enactment,
    ) -> Option<WatchCommon> {
        match enactment {
            Enactment::Play {
                seat,
                id,
                card,
                played,
                original_cost,
                ..
            } => {
                let def = db.get(played.played_as.unwrap_or(*card));
                let occurrence = Occurrence::Played {
                    seat: *seat,
                    id: *id,
                    card: *card,
                    kind: def.kind,
                    class: def.class,
                    tribes: def.tribes,
                    played: played.clone(),
                    original_cost: *original_cost,
                };
                let common = WatchCommon::from_occurrence(&occurrence);
                self.commit(occurrence);
                Some(common)
            }
            Enactment::Engage {
                seat, card, tribes, ..
            } => {
                let def = db.get(*card);
                let occurrence = Occurrence::Engaged {
                    seat: *seat,
                    card: *card,
                    kind: def.kind,
                    class: def.class,
                    tribes: *tribes,
                    keywords: def.marks(),
                };
                let common = WatchCommon::from_occurrence(&occurrence);
                self.commit(occurrence);
                Some(common)
            }
            Enactment::Attack {
                seat,
                attacker,
                target,
                ambushed,
                ..
            } => {
                let (card, kind, class, tribes, keywords, super_evolved) =
                    self.unit_watch_facts(db, *attacker);
                let occurrence = Occurrence::Attacked {
                    seat: *seat,
                    attacker: *attacker,
                    target: *target,
                    card,
                    kind,
                    class,
                    tribes,
                    keywords,
                    super_evolved,
                    ambushed: *ambushed,
                };
                let common = WatchCommon::from_occurrence(&occurrence);
                self.commit(occurrence);
                Some(common)
            }
            Enactment::EndTurn { seat, .. } => {
                let occurrence = Occurrence::TurnEnded { seat: *seat };
                let common = WatchCommon::from_occurrence(&occurrence);
                self.commit(occurrence);
                Some(common)
            }
            Enactment::Evolve { .. } | Enactment::Fuse { .. } | Enactment::ArmExtraPp { .. } => {
                None
            }
        }
    }

    /// 進化の成立を書く。手札の進化回数への操作も含む。
    pub(crate) fn commit_evolved_enactment(
        &mut self,
        db: &CardDb,
        enactment: &Enactment,
        hand_mutated: &[InstanceId],
    ) -> WatchCommon {
        let Enactment::Evolve {
            seat,
            unit,
            super_evolve,
            manual,
            ..
        } = enactment
        else {
            panic!("the enactment is not an evolution");
        };
        if *manual {
            self.player_mut(*seat).evolved_this_turn = true;
        }
        let (card, kind, class, tribes, keywords, _) = self.unit_watch_facts(db, *unit);
        let occurrence = Occurrence::Evolved {
            seat: *seat,
            unit: *unit,
            super_evolve: *super_evolve,
            card,
            kind,
            class,
            tribes,
            keywords,
            hand_mutated,
        };
        let common = WatchCommon::from_occurrence(&occurrence);
        self.commit(occurrence);
        common
    }

    /// 場のユニットの攻撃力・体力の変化を表す `Occurrence`。`change` は値を変えた処理が渡す。
    pub(crate) fn stats_changed_occurrence(
        &self,
        db: &CardDb,
        unit: InstanceId,
        change: StatsChange,
    ) -> Option<Occurrence<'static>> {
        let (seat, i) = self.find_unit(unit)?;
        let u = &self.players[seat.index()].board[i];
        Some(Occurrence::StatsChanged {
            seat,
            unit,
            card: u.card,
            kind: u.kind,
            class: db.get(u.card).class,
            tribes: u.tribes,
            keywords: u.keywords,
            super_evolved: u.evolution == Evolution::SuperEvolved,
            change,
        })
    }

    /// 場のユニットのステータスが変わったことを書く。
    pub(crate) fn commit_stats_changed(
        &mut self,
        db: &CardDb,
        unit: InstanceId,
        change: StatsChange,
    ) -> Option<WatchCommon> {
        let occurrence = self.stats_changed_occurrence(db, unit, change)?;
        let common = WatchCommon::from_occurrence(&occurrence);
        self.commit(occurrence);
        Some(common)
    }

    /// 出来事を集計し、封をしていれば知識に記録する。聞き手がいれば出来事を知らせる。
    /// 知識の出来事に割り振ったまとまりの番号を返す。封をしていなければ `None`。
    pub(crate) fn commit(&mut self, occurrence: Occurrence<'_>) -> Option<GroupRef> {
        for seat in [Seat::First, Seat::Second] {
            self.players[seat.index()].tally.fold(seat, &occurrence);
        }
        match occurrence {
            Occurrence::Played {
                seat,
                id,
                card,
                played,
                original_cost: _,
                kind: _,
                class: _,
                tribes: _,
            } => {
                let (paid, enhance, played_as) = (played.paid, played.enhance, played.played_as);
                if self.is_sealed() {
                    self.trace_played(seat, id, card, played);
                }
                self.record(|| ViewEvent::Played {
                    seat,
                    card,
                    paid,
                    enhance,
                    played_as,
                });
                None
            }
            Occurrence::Evolved {
                seat,
                unit,
                super_evolve,
                card: _,
                kind: _,
                class: _,
                tribes: _,
                keywords: _,
                hand_mutated,
            } => {
                if self.is_sealed() {
                    let at = Selector::Zone {
                        seat,
                        zone: ReserveZone::Hand,
                        filter: Box::new(CardFilter::ANY),
                        narrow: Narrow::All,
                    };
                    self.trace_mutate(at, ReserveMutation::AddEvolutions(1), hand_mutated);
                }
                self.record(|| ViewEvent::Evolved { unit, super_evolve });
                None
            }
            Occurrence::Entered {
                seat,
                unit,
                card,
                kind: _,
                class: _,
                tribes: _,
                keywords: _,
                super_evolved: _,
                rekey,
                leave,
            } => {
                if self.is_sealed() {
                    if let Some((from, to)) = rekey {
                        self.trace_rekey(from, to, SeatSet::ALL);
                    }
                    if let Some(leave) = leave {
                        self.trace_leave(
                            seat,
                            LeaveTo::Board(unit),
                            leave.from,
                            &[(leave.id, card)],
                            leave.known_to,
                            leave.kinds_known_to,
                        );
                    }
                }
                self.record(|| ViewEvent::Entered { seat, unit, card });
                None
            }
            Occurrence::Attacked {
                seat: _,
                attacker,
                target,
                card: _,
                kind: _,
                class: _,
                tribes: _,
                keywords: _,
                super_evolved: _,
                ambushed,
            } => {
                if ambushed {
                    self.record(|| ViewEvent::KeywordsChanged {
                        unit: attacker,
                        change: KeywordChange::Lost {
                            keywords: Keywords::AMBUSH,
                        },
                    });
                }
                self.record(|| ViewEvent::Attacked { attacker, target });
                None
            }
            Occurrence::UnitDamaged { unit, amount } => {
                self.record(|| ViewEvent::UnitDamaged { unit, amount });
                None
            }
            Occurrence::LeaderDamaged { seat, amount } => {
                self.record(|| ViewEvent::LeaderDamaged { seat, amount });
                None
            }
            Occurrence::LeaderHealed { seat, amount } => {
                self.record(|| ViewEvent::LeaderHealed { seat, amount });
                None
            }
            Occurrence::StatsChanged {
                seat: _,
                unit,
                card: _,
                kind: _,
                class: _,
                tribes: _,
                keywords: _,
                super_evolved: _,
                change,
            } => {
                self.record(|| ViewEvent::StatsChanged { unit, change });
                None
            }
            Occurrence::KeywordsChanged { unit, change } => {
                self.record(|| ViewEvent::KeywordsChanged { unit, change });
                None
            }
            Occurrence::TextGranted {
                unit,
                card,
                ability,
            } => {
                self.record(|| ViewEvent::TextGranted {
                    unit,
                    card,
                    ability,
                });
                None
            }
            Occurrence::LastWordsLost { unit } => {
                self.record(|| ViewEvent::LastWordsLost { unit });
                None
            }
            Occurrence::LeaderLifeSet { seat, life } => {
                self.record(|| ViewEvent::LeaderLifeSet { seat, life });
                None
            }
            Occurrence::Destroyed {
                seat,
                unit,
                card,
                follower: _,
                kind: _,
                class: _,
                tribes: _,
                keywords: _,
                super_evolved: _,
            } => {
                self.record(|| ViewEvent::Destroyed { seat, unit, card });
                None
            }
            Occurrence::Banished {
                seat,
                unit,
                card,
                kind: _,
                class: _,
                tribes: _,
                keywords: _,
                super_evolved: _,
            } => {
                self.record(|| ViewEvent::Banished { seat, unit, card });
                None
            }
            Occurrence::ReturnedToHand {
                seat,
                unit,
                card,
                id,
                at,
            } => {
                let mut out = None;
                if self.is_sealed() {
                    // 場に出ていたカードは公開なので、新しい個体は誰もが知る。
                    out = self.trace_enter(
                        seat,
                        ReserveZone::Hand,
                        at,
                        EnterSource::Returned { card },
                        &[id],
                        SeatSet::ALL,
                    );
                }
                self.record(|| ViewEvent::ReturnedToHand { seat, unit, card });
                out
            }
            Occurrence::SentToCemetery { seat, unit, card } => {
                self.record(|| ViewEvent::SentToCemetery { seat, unit, card });
                None
            }
            Occurrence::PutInCemetery { seat, card } => {
                self.record(|| ViewEvent::PutInCemetery { seat, card });
                None
            }
            Occurrence::CemeteryChanged { seat, amount } => {
                self.record(|| ViewEvent::CemeteryChanged { seat, amount });
                None
            }
            Occurrence::Drawn {
                seat,
                id,
                at,
                drawn,
                method,
            } => {
                let mut out = None;
                if self.is_sealed() {
                    out = self.trace_enter(
                        seat,
                        ReserveZone::Hand,
                        at,
                        EnterSource::Drawn {
                            method: method.owned(),
                        },
                        &[id],
                        SeatSet::of(seat),
                    );
                }
                // 中身の無い札を引いたことは `ViewEvent` で表せないため、`HiddenGame` には聞き手を付けない。
                if let DrawnCard::Seen { card, .. } = drawn {
                    self.record(|| ViewEvent::Drawn {
                        seat,
                        card: Latent::new(card, SeatSet::of(seat)),
                    });
                }
                out
            }
            Occurrence::AddedToHand {
                seat,
                id,
                at,
                card,
                known_to,
                source,
            } => {
                let mut out = None;
                if self.is_sealed() {
                    let source = match source {
                        AddedSource::Generated => EnterSource::Generated { card },
                        AddedSource::CopyOf {
                            from,
                            source,
                            source_known_to,
                        } => EnterSource::CopyOf {
                            from: from.clone(),
                            of: Latent::new(vec![source], source_known_to),
                        },
                    };
                    out = self.trace_enter(seat, ReserveZone::Hand, at, source, &[id], known_to);
                }
                self.record(|| ViewEvent::AddedToHand {
                    seat,
                    card: Latent::new(card, known_to),
                });
                out
            }
            Occurrence::Burned {
                seat,
                card,
                known_to,
                from_deck,
            } => {
                let drawn = from_deck.is_some();
                if self.is_sealed()
                    && let Some((id, method)) = from_deck
                {
                    self.trace_burned(seat, method.owned(), id, card);
                }
                self.record(|| ViewEvent::Burned {
                    seat,
                    card: Latent::new(card, known_to),
                    from_deck: drawn,
                });
                None
            }
            Occurrence::Discarded {
                seat,
                id: _,
                card,
                kind: _,
                class: _,
                tribes: _,
                keywords: _,
                known_to,
            } => {
                self.record(|| ViewEvent::Discarded {
                    seat,
                    card: Latent::new(card, known_to),
                });
                None
            }
            Occurrence::Transformed { from, to, card } => {
                self.record(|| ViewEvent::Transformed { from, to, card });
                None
            }
            Occurrence::Transform {
                at,
                from,
                into,
                ids,
                known_to,
            } => {
                if self.is_sealed() {
                    return self.trace_transform(at, from, into, ids, known_to);
                }
                None
            }
            Occurrence::TransformKind {
                seat,
                from,
                into,
                ids,
            } => {
                if self.is_sealed() {
                    self.trace_transform_kind(seat, from, into, ids);
                }
                None
            }
            Occurrence::FuseMaterials {
                seat,
                card,
                cards,
                how,
            } => {
                how.debug_check(self.is_sealed(), SeatSet::of(seat), SeatSet::of(seat));
                if self.is_sealed() {
                    self.trace_leave(
                        seat,
                        LeaveTo::Banished,
                        ReserveZone::Hand,
                        cards,
                        SeatSet::of(seat),
                        SeatSet::of(seat),
                    );
                }
                if !cards.is_empty() {
                    self.record(|| ViewEvent::Fused {
                        seat,
                        card,
                        materials: cards.len(),
                    });
                }
                None
            }
            Occurrence::HandReduced { seat, count } => {
                self.record(|| ViewEvent::HandReduced { seat, count });
                None
            }
            Occurrence::HandToDeck { seat, at, ids, how } => {
                how.debug_check(self.is_sealed(), SeatSet::of(seat), SeatSet::of(seat));
                let mut out = None;
                if self.is_sealed() {
                    out = self.trace_enter(
                        seat,
                        ReserveZone::Deck,
                        at,
                        EnterSource::Moved {
                            from: ReserveZone::Hand,
                        },
                        ids,
                        SeatSet::of(seat),
                    );
                }
                self.record(|| ViewEvent::HandReduced {
                    seat,
                    count: ids.len(),
                });
                out
            }
            Occurrence::Engaged {
                seat: _,
                card: _,
                kind: _,
                class: _,
                tribes: _,
                keywords: _,
            } => None,
            Occurrence::CrestGained {
                seat,
                id: _,
                card,
                kind: _,
                class: _,
                tribes: _,
                keywords: _,
            } => {
                self.record(|| ViewEvent::CrestGained { seat, card });
                None
            }
            Occurrence::CrestLost {
                seat,
                id: _,
                card,
                kind: _,
                class: _,
                tribes: _,
                keywords: _,
            } => {
                self.record(|| ViewEvent::CrestLost { seat, card });
                None
            }
            Occurrence::FaithChanged { seat, faith, value } => {
                self.record(|| ViewEvent::FaithChanged { seat, faith, value });
                None
            }
            Occurrence::SigilsChanged { unit } => {
                self.record(|| ViewEvent::SigilsChanged { unit });
                None
            }
            Occurrence::CountdownChanged { unit, countdown } => {
                self.record(|| ViewEvent::CountdownChanged { unit, countdown });
                None
            }
            Occurrence::AbilityFired { seat, source, card } => {
                self.record(|| ViewEvent::AbilityFired { seat, source, card });
                None
            }
            Occurrence::DirectAbilityStarted { seat, source, card } => {
                self.record(|| ViewEvent::DirectAbilityStarted { seat, source, card });
                None
            }
            Occurrence::AbilityEnded { seat, card } => {
                self.record(|| ViewEvent::AbilityEnded { seat, card });
                None
            }
            Occurrence::TurnStarted { seat } => {
                if self.is_sealed() {
                    self.trace_turn_start(seat);
                }
                self.player_mut(seat).evolved_this_turn = false;
                self.record(|| ViewEvent::TurnStarted { seat });
                None
            }
            Occurrence::TurnEnded { seat } => {
                self.record(|| ViewEvent::TurnEnded { seat });
                None
            }
            Occurrence::EnterReserve {
                seat,
                zone,
                at,
                source,
                ids,
                known_to,
            } => {
                if self.is_sealed() {
                    let source = match source {
                        EnterSpec::Initial {
                            card,
                            card_known_to,
                        } => EnterSource::Initial {
                            card: Latent::new(card, card_known_to),
                        },
                        EnterSpec::Drawn { method } => EnterSource::Drawn {
                            method: method.owned(),
                        },
                        EnterSpec::Generated { card } => EnterSource::Generated { card },
                    };
                    return self.trace_enter(seat, zone, at, source, ids, known_to);
                }
                None
            }
            Occurrence::LeaveReserve {
                seat,
                to,
                from,
                cards,
                known_to,
                kinds_known_to,
                how,
            } => {
                how.debug_check(self.is_sealed(), known_to, kinds_known_to);
                if self.is_sealed() {
                    self.trace_leave(seat, to, from, cards, known_to, kinds_known_to);
                }
                // 手札からの消滅は枚数だけが見える [rule:leave.banish-hand-hidden]。
                if from == ReserveZone::Hand && to == LeaveTo::Banished {
                    let count = cards.len();
                    self.record(|| ViewEvent::BanishedFromHand { seat, count });
                }
                None
            }
            Occurrence::Random {
                class,
                seat,
                n,
                value,
                drew,
            } => {
                if self.is_sealed() {
                    self.trace_random(class, seat, n, value.clone(), drew);
                }
                None
            }
            Occurrence::DeckLacks {
                seat,
                filter,
                distinct,
            } => {
                if self.is_sealed() {
                    self.trace_deck_lacks(seat, filter.seen(), distinct);
                }
                None
            }
            Occurrence::Mutate { at, op, applied } => {
                if self.is_sealed() {
                    if let Some(at) = at {
                        self.trace_mutate(at, op, applied);
                    }
                }
                None
            }
        }
    }
}
