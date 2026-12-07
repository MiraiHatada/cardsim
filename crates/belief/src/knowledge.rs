//! 観測者の知識：`Trace` の射影と、観測者に見える盤面 [arch:belief.knowledge]。
//!
//! 射影は許可した欄だけを書き込む。`Event` の網羅の `match` で、ケースごとに、写す欄を1つずつ書き、写さない欄は理由を1行で書く。
//! 観測者が知らない値は [`Reveal::Hidden`] で、値の代わりに何も持たない。
//! 枚数は、手札とデッキの増減として観測者に見えるときだけ別の欄に持つ。

use alloc::vec::Vec;

use cardsim_core::{
    CardFilter, CardId, EnterSource, Event, Game, GroupRef, HandOrigin, HandPublic, InstanceId,
    Latent, LeaveTo, Picker, PublicPlay, RandomClass, ReserveMutation, ReserveZone, Seat, Selector,
    Trace, UnordMap,
};

use crate::public::{OwnZones, PublicBoard};

/// 観測者が値を知っているか。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reveal<T> {
    Known(T),
    Hidden,
}

impl<T> Reveal<T> {
    pub fn known(&self) -> Option<&T> {
        match self {
            Reveal::Known(v) => Some(v),
            Reveal::Hidden => None,
        }
    }
}

/// `latent` を `seat` の目で見る。`known_to` に `seat` を含めば値、含まなければ `Hidden`。
fn reveal<T: Clone>(latent: &Latent<T>, seat: Seat) -> Reveal<T> {
    if latent.known_to.contains(seat) {
        Reveal::Known(latent.truth.clone())
    } else {
        Reveal::Hidden
    }
}

/// 射影した `Enter` の由来。
#[derive(Clone, Debug, PartialEq)]
pub enum KnowledgeSource {
    /// 初期リスト。カードの種類は持ち主だけが知る。
    Initial { card: Reveal<CardId> },
    /// 文面が名指ししたカード。非公開で加えたカードの種類は観測者に分からない。
    Generated { card: Reveal<CardId> },
    /// デッキから引いた。`filter` は絞って引いたときの条件で、効果の文面から決まる。
    Drawn { filter: Option<CardFilter> },
    /// ほかのカードのコピー。`from` は文面が決めるコピー元の集まり。
    CopyOf {
        from: Selector,
        of: Reveal<Vec<InstanceId>>,
    },
    /// 手札からデッキへ、デッキから手札へ移った。
    Moved { from: ReserveZone },
    /// 場から手札へ戻った。
    Returned { card: CardId },
}

/// 射影した、隠れた領域の出来事。
#[derive(Clone, Debug, PartialEq)]
pub enum KnowledgeEvent {
    Enter {
        group: GroupRef,
        seat: Seat,
        zone: ReserveZone,
        at: usize,
        source: KnowledgeSource,
        /// 入った個体。枚数は手札とデッキの増減として見える。
        cards: Reveal<Vec<InstanceId>>,
        len: usize,
    },
    Leave {
        /// 出たカードの持ち主。手札とデッキの枚数の増減として見える。
        seat: Seat,
        to: LeaveTo,
        from: ReserveZone,
        played: Option<PublicPlay>,
        cards: Reveal<Vec<InstanceId>>,
        kinds: Reveal<Vec<CardId>>,
        /// 出た枚数。手札とデッキの増減として見える。
        len: usize,
    },
    /// 絞って引く効果が、適合するカードが無くて引けなかった。文面と手札が増えないことは見える。
    DrawMissed {
        seat: Seat,
        filter: CardFilter,
        distinct: bool,
    },
    Gathered {
        group: GroupRef,
        cards: Reveal<Vec<InstanceId>>,
    },
    Pick {
        from: Selector,
        by: Picker,
        out: GroupRef,
        picked: Reveal<Vec<InstanceId>>,
        /// 選んだ数。候補の数で決まるので、選んだ個体を知る者だけが知る [rule:choose.hand-hidden]。
        count: Reveal<usize>,
        required: bool,
    },
    Mutate {
        at: Selector,
        op: ReserveMutation,
    },
    Rekey {
        from: Reveal<InstanceId>,
        to: InstanceId,
    },
    TransformKind {
        seat: Seat,
        from: CardId,
        into: CardId,
        ids: Reveal<Vec<(InstanceId, InstanceId)>>,
    },
    Transform {
        at: Selector,
        from: Reveal<Vec<InstanceId>>,
        into: Reveal<CardId>,
        out: GroupRef,
        ids: Reveal<Vec<InstanceId>>,
    },
    HandGroupQueued {
        group: GroupRef,
        controller: Seat,
        origin: HandOrigin,
        snapshot: Reveal<Vec<(InstanceId, CardId)>>,
        subject: Option<InstanceId>,
        public: HandPublic,
    },
    HandGroupResolved {
        group: GroupRef,
        controller: Seat,
        origin: HandOrigin,
        public: HandPublic,
    },
    Random {
        class: RandomClass,
        seat: Seat,
        n: Reveal<usize>,
        /// 選んだ値。知る者は区分のとおり [arch:random.value]。
        value: Reveal<cardsim_core::RandomValue>,
        /// 山札から引いたカードとして選んだか（`DeckCard` のときだけ意味を持つ）。
        drew: bool,
    },
    /// 結果を隠す選択肢（`RandomOptions` の `Owner`）の一覧。選んだ結果は持ち主でない観測者に分からない [rule:visible.random-option-hidden]。
    /// 候補を作る側は、この一覧から選び直す。
    HiddenOptions {
        owner: Seat,
        /// 選択肢の当て先のまとまりの番号（`Event::Gathered` の `group`）。
        group: cardsim_core::GroupRef,
        n: u8,
        options: Vec<cardsim_core::Effect>,
    },
}

/// `HandOrigin` から、手札の個体で判定した値を落とす。
fn public_origin(origin: &HandOrigin, knows: bool) -> HandOrigin {
    match origin {
        HandOrigin::OwnTurnEnd { .. } if !knows => HandOrigin::OwnTurnEnd {
            settled: Vec::new(),
        },
        other => other.clone(),
    }
}

/// 相手の隠れた変身の個体のIDを、公開された順の番号に置き換える。IDの数は相手がした変身の回数を表す。
#[derive(Default)]
struct HiddenIds {
    published: UnordMap<InstanceId, InstanceId>,
}

impl HiddenIds {
    fn of(&mut self, id: InstanceId, seat: Seat) -> InstanceId {
        if id.hidden_owner() != Some(seat.other()) {
            return id;
        }
        let next = InstanceId(InstanceId::hidden_base(seat.other()) + self.published.len() as u32);
        *self.published.entry(id).or_insert(next)
    }

    fn reveal(&mut self, ids: &Latent<Vec<InstanceId>>, seat: Seat) -> Reveal<Vec<InstanceId>> {
        match reveal(ids, seat) {
            Reveal::Known(ids) => {
                Reveal::Known(ids.into_iter().map(|id| self.of(id, seat)).collect())
            }
            Reveal::Hidden => Reveal::Hidden,
        }
    }
}

/// `trace` を `seat` の目で射影する。観測者が結果を知らない乱数の出来事は、あったこと自体が秘密を表す（引いた回数が選んだ枚数に表れる）ので落とす。
/// 持ち主だけが知る出来事は、ほかの者には無かったことになる [arch:trace.private] [rule:visible.hand-events]。
pub fn project(trace: &Trace, seat: Seat) -> Vec<KnowledgeEvent> {
    let mut hidden = HiddenIds::default();
    trace
        .events()
        .filter_map(|e| match e {
            Event::Random { value, .. } if !value.known_to.contains(seat) => None,
            // ターンの始まりは、値の行をまとめるために記録に要るだけで、観測者の知識ではない。
            Event::TurnStart { .. } => None,
            Event::Private { owner, .. } if *owner != seat => None,
            Event::Private { event, .. } => Some(project_event(event, seat, &mut hidden)),
            _ => Some(project_event(e, seat, &mut hidden)),
        })
        .collect()
}

fn project_event(event: &Event, seat: Seat, hidden: &mut HiddenIds) -> KnowledgeEvent {
    match event {
        Event::Enter {
            group,
            seat: owner,
            zone,
            at,
            source,
            cards,
        } => {
            let source = match source {
                // 種類は `card` の `known_to` の者だけが知る。
                EnterSource::Initial { card } => KnowledgeSource::Initial {
                    card: reveal(card, seat),
                },
                // 非公開で加えたカードの種類は、個体を知る者だけが知る。
                EnterSource::Generated { card } => KnowledgeSource::Generated {
                    card: if cards.known_to.contains(seat) {
                        Reveal::Known(*card)
                    } else {
                        Reveal::Hidden
                    },
                },
                EnterSource::Drawn { filter } => KnowledgeSource::Drawn {
                    filter: filter.clone(),
                },
                EnterSource::CopyOf { from, of } => KnowledgeSource::CopyOf {
                    from: from.clone(),
                    of: hidden.reveal(of, seat),
                },
                EnterSource::Moved { from } => KnowledgeSource::Moved { from: *from },
                EnterSource::Returned { card } => KnowledgeSource::Returned { card: *card },
            };
            KnowledgeEvent::Enter {
                group: *group,
                seat: *owner,
                zone: *zone,
                at: *at,
                source,
                cards: hidden.reveal(cards, seat),
                len: cards.truth.len(),
            }
        }
        Event::Leave {
            seat: owner,
            to,
            from,
            played,
            cards,
            kinds,
        } => KnowledgeEvent::Leave {
            seat: *owner,
            to: *to,
            from: *from,
            played: *played,
            cards: hidden.reveal(cards, seat),
            kinds: reveal(kinds, seat),
            len: cards.truth.len(),
        },
        // ターンの始まりは値の行をまとめるためだけのもので、知識には写さない。
        Event::TurnStart { .. } => {
            unreachable!("turn starts are dropped by project")
        }
        Event::DrawMissed {
            seat: owner,
            filter,
            distinct,
        } => KnowledgeEvent::DrawMissed {
            seat: *owner,
            filter: filter.clone(),
            distinct: *distinct,
        },
        Event::Gathered { group, cards } => KnowledgeEvent::Gathered {
            group: *group,
            cards: hidden.reveal(cards, seat),
        },
        Event::Pick {
            from,
            count,
            by,
            out,
            picked,
            required,
        } => KnowledgeEvent::Pick {
            from: from.clone(),
            by: *by,
            out: *out,
            picked: hidden.reveal(picked, seat),
            count: if picked.known_to.contains(seat) {
                Reveal::Known(*count)
            } else {
                Reveal::Hidden
            },
            required: *required,
        },
        Event::HiddenOptions {
            owner,
            group,
            n,
            options,
        } => KnowledgeEvent::HiddenOptions {
            owner: *owner,
            group: *group,
            n: *n,
            options: options.clone(),
        },
        Event::Mutate { at, op } => KnowledgeEvent::Mutate {
            at: at.clone(),
            op: match op {
                // 素材の種類は融合したプレイヤーだけが知る [rule:fusion.revealed]。素材の枚数は手札の減り方として `Leave` に見える。
                ReserveMutation::Fuse { turn, .. } => ReserveMutation::Fuse {
                    materials: Vec::new(),
                    turn: *turn,
                },
                other => other.clone(),
            },
        },
        Event::Rekey { from, to } => KnowledgeEvent::Rekey {
            from: match reveal(from, seat) {
                Reveal::Known(id) => Reveal::Known(hidden.of(id, seat)),
                Reveal::Hidden => Reveal::Hidden,
            },
            to: *to,
        },
        Event::TransformKind {
            seat: owner,
            from,
            into,
            ids,
        } => KnowledgeEvent::TransformKind {
            seat: *owner,
            from: *from,
            into: *into,
            ids: reveal(ids, seat),
        },
        Event::Transform {
            at,
            from,
            into,
            out,
            ids,
        } => KnowledgeEvent::Transform {
            at: at.clone(),
            from: hidden.reveal(from, seat),
            into: reveal(into, seat),
            out: *out,
            ids: hidden.reveal(ids, seat),
        },
        Event::HandGroupQueued {
            group,
            controller,
            origin,
            snapshot,
            subject,
            public,
        } => KnowledgeEvent::HandGroupQueued {
            group: *group,
            controller: *controller,
            origin: public_origin(origin, snapshot.known_to.contains(seat)),
            snapshot: reveal(snapshot, seat),
            subject: *subject,
            public: *public,
        },
        Event::HandGroupResolved {
            group,
            controller,
            origin,
            public,
        } => KnowledgeEvent::HandGroupResolved {
            group: *group,
            controller: *controller,
            origin: public_origin(origin, *controller == seat),
            public: *public,
        },
        Event::Private { event, .. } => project_event(event, seat, hidden),
        Event::Random {
            class,
            seat: owner,
            n,
            value,
            drew,
        } => KnowledgeEvent::Random {
            class: *class,
            seat: *owner,
            n: reveal(n, seat),
            value: reveal(value, seat),
            drew: *drew,
        },
    }
}

/// 知識を作れない理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KnowledgeError {
    /// 封をしていない（`Trace` が無い）。真の状態から知識を推測して補わない。
    NoSetup,
    /// 処理待ちが空でない（能力を解決している途中）。
    Busy,
    /// 相手が選択している。観測者の行動を受け付ける境界ではない。
    OpponentChoosing,
}

impl core::fmt::Display for KnowledgeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            KnowledgeError::NoSetup => write!(f, "the game is not sealed, so it has no trace"),
            KnowledgeError::Busy => write!(f, "the game is resolving an ability"),
            KnowledgeError::OpponentChoosing => {
                write!(
                    f,
                    "the opponent is choosing, not at the observer's boundary"
                )
            }
        }
    }
}

impl core::error::Error for KnowledgeError {}

/// 観測者の知識。射影・公開の盤面・観測者本人の隠れた値・自分のデッキのリスト。`Game`・`Trace` は持たない。
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerKnowledge {
    seat: Seat,
    events: Vec<KnowledgeEvent>,
    board: PublicBoard,
    own: OwnZones,
    /// 観測者のデッキのリスト（カードの種類の並び、昇順）。
    own_deck_list: Vec<CardId>,
}

impl PlayerKnowledge {
    /// `game` から `seat` の知識を作る [arch:belief.knowledge]。
    pub fn observe(game: &Game, seat: Seat) -> Result<Self, KnowledgeError> {
        let trace = game.trace().ok_or(KnowledgeError::NoSetup)?;
        if game.is_resolving() {
            return Err(KnowledgeError::Busy);
        }
        let (board, own) =
            PublicBoard::from_game(game, seat).ok_or(KnowledgeError::OpponentChoosing)?;
        let events = project(trace, seat);
        let mut own_deck_list: Vec<CardId> = events
            .iter()
            .filter_map(|e| match e {
                KnowledgeEvent::Enter {
                    seat: owner,
                    source:
                        KnowledgeSource::Initial {
                            card: Reveal::Known(card),
                        },
                    ..
                } if *owner == seat => Some(*card),
                _ => None,
            })
            .collect();
        own_deck_list.sort_unstable();
        Ok(Self {
            seat,
            events,
            board,
            own,
            own_deck_list,
        })
    }

    /// 観測者の席。
    pub fn seat(&self) -> Seat {
        self.seat
    }

    /// 射影した出来事。
    pub fn events(&self) -> &[KnowledgeEvent] {
        &self.events
    }

    /// 観測者に見える盤面。
    pub fn board(&self) -> &PublicBoard {
        &self.board
    }

    /// 観測者本人の手札・デッキ・消滅。
    pub fn own(&self) -> &OwnZones {
        &self.own
    }

    /// 観測者のデッキのリスト（初期リストのカードの種類、昇順）。
    pub fn own_deck_list(&self) -> &[CardId] {
        &self.own_deck_list
    }
}
