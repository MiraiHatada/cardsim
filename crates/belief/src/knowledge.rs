//! 観測者の知識：`Trace` の射影と、観測者に見える盤面。
//!
//! 射影は許可した欄だけを書き込む。`Event` の網羅の `match` で、ケースごとに、写す欄を1つずつ書き、写さない欄は理由を1行で書く。
//! 観測者が知らない値は [`Reveal::Hidden`] で、値の代わりに何も持たない。
//! 枚数は、手札とデッキの増減として観測者に見えるときだけ別の欄に持つ。

use alloc::vec::Vec;

use cardsim_core::{
    CardFilter, CardId, DrawFilter, DrawMethod, EnterSource, Event, Game, GroupRef, HandOrigin,
    HandPublic, InstanceId, Latent, LeaveTo, Picker, PublicPlay, RandomClass, ReserveMutation,
    ReserveZone, Seat, Selector, Trace, UnordMap,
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
    /// デッキから引いた。引き方は効果の文面から決まり、両者に見える。
    Drawn { method: DrawMethod },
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
        /// カードが入った位置の添え字。領域内の並びを復元するために使う。
        /// 実機では相手の手札に加わったカードは左端に見えるが、プレイされたカードの元の位置は分からない [fact:hand.position]。
        /// 相手の初期デッキの格納位置は `None`。
        at: Option<usize>,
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
    /// デッキから引いたカードが手札の上限で燃えた [rule:zones.hand-limit]。引き方は両者に見える。
    Burned {
        seat: Seat,
        method: DrawMethod,
        card: Reveal<InstanceId>,
        kind: Reveal<CardId>,
    },
    /// 絞って引く効果が、適合するカードが無くて引けなかった。文面と手札が増えないことは見える。
    DeckLacks {
        seat: Seat,
        filter: DrawFilter,
        distinct: bool,
    },
    Gathered {
        group: GroupRef,
        cards: Reveal<Vec<InstanceId>>,
        /// まとまりの札を加えた `Enter` の番号。札が見えなくても分かる。加えた札でなければ `None`。
        from: Option<Vec<GroupRef>>,
    },
    /// まとまり `group` のうち `filter` に合う札を場に出した。`all` なら、残った札はどれも合わない [rule:draw.summon-drawn]。
    PutFromGroup {
        group: GroupRef,
        filter: CardFilter,
        units: Vec<InstanceId>,
        all: bool,
    },
    Pick {
        from: Selector,
        by: Picker,
        out: GroupRef,
        picked: Reveal<Vec<InstanceId>>,
        /// 選んだ枚数。公開範囲は選択を記録する処理が決める [rule:visible.counts] [rule:visible.hand-events]。
        count: Reveal<usize>,
        /// 選んだ札がすべて直後の出来事で領域を出るか。
        leaves: bool,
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
        /// 選んだ値。知る者は `RandomClass` のとおり。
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
        /// 選択肢が働いたときの手番の席。公開の情報。
        active: Option<Seat>,
    },
}

/// 相手の非公開のまとまりに観測者が振る最初の番号。候補の復元で振る番号との衝突を避ける。
const HIDDEN_GROUP_BASE: u32 = 1 << 31;

/// 相手の個体IDは観測者に初めて見えた順の名前に置き換える。
/// 見えない個体に名前を振らず、秘密の変身の回数や初期デッキで振られたIDを漏らさない。
/// 観測者自身の個体IDは変えない。
#[derive(Default)]
struct HiddenIds {
    published: UnordMap<InstanceId, InstanceId>,
    owner: UnordMap<InstanceId, Seat>,
    groups: UnordMap<GroupRef, GroupRef>,
}

impl HiddenIds {
    fn record(&mut self, id: InstanceId, seat: Seat) {
        self.owner.entry(id).or_insert(seat);
    }

    fn record_all(&mut self, ids: &[InstanceId], seat: Seat) {
        for &id in ids {
            self.record(id, seat);
        }
    }

    fn owner_of(&self, id: InstanceId) -> Option<Seat> {
        self.owner.get(&id).copied().or_else(|| id.hidden_owner())
    }

    fn of(&mut self, id: InstanceId, seat: Seat) -> InstanceId {
        if self.owner_of(id) != Some(seat.other()) {
            return id;
        }
        let next = InstanceId(InstanceId::hidden_base(seat.other()) + self.published.len() as u32);
        *self.published.entry(id).or_insert(next)
    }

    fn reveal_id(&mut self, id: &Latent<InstanceId>, seat: Seat) -> Reveal<InstanceId> {
        match reveal(id, seat) {
            Reveal::Known(id) => Reveal::Known(self.of(id, seat)),
            Reveal::Hidden => Reveal::Hidden,
        }
    }

    fn reveal(&mut self, ids: &Latent<Vec<InstanceId>>, seat: Seat) -> Reveal<Vec<InstanceId>> {
        match reveal(ids, seat) {
            Reveal::Known(ids) => {
                Reveal::Known(ids.into_iter().map(|id| self.of(id, seat)).collect())
            }
            Reveal::Hidden => Reveal::Hidden,
        }
    }

    fn reveal_pairs(
        &mut self,
        ids: &Latent<Vec<(InstanceId, InstanceId)>>,
        seat: Seat,
    ) -> Reveal<Vec<(InstanceId, InstanceId)>> {
        match reveal(ids, seat) {
            Reveal::Known(pairs) => Reveal::Known(
                pairs
                    .into_iter()
                    .map(|(old, new)| (self.of(old, seat), self.of(new, seat)))
                    .collect(),
            ),
            Reveal::Hidden => Reveal::Hidden,
        }
    }

    fn reveal_snapshot(
        &mut self,
        snapshot: &Latent<Vec<(InstanceId, CardId)>>,
        seat: Seat,
    ) -> Reveal<Vec<(InstanceId, CardId)>> {
        match reveal(snapshot, seat) {
            Reveal::Known(list) => Reveal::Known(
                list.into_iter()
                    .map(|(id, card)| (self.of(id, seat), card))
                    .collect(),
            ),
            Reveal::Hidden => Reveal::Hidden,
        }
    }

    /// 相手の非公開のまとまりに、観測者に初めて見えた順で番号を振り直す。
    /// 観測者に見えないまとまりを数えないので、秘密の出来事の回数は漏れない。
    fn group(&mut self, group: GroupRef, seat: Seat) -> GroupRef {
        if group.owner != Some(seat.other()) {
            return group;
        }
        if let Some(&mapped) = self.groups.get(&group) {
            return mapped;
        }
        let mapped = GroupRef::private(seat.other(), HIDDEN_GROUP_BASE + self.groups.len() as u32);
        self.groups.insert(group, mapped);
        mapped
    }

    fn selector(&mut self, selector: &Selector, observer: Seat) -> Selector {
        match selector {
            Selector::Group(group) => Selector::Group(self.group(*group, observer)),
            Selector::Element { group, index } => Selector::Element {
                group: self.group(*group, observer),
                index: *index,
            },
            Selector::Choice {
                seat,
                zone,
                filter,
                exclude,
            } => Selector::Choice {
                seat: *seat,
                zone: *zone,
                filter: *filter,
                exclude: exclude
                    .iter()
                    .map(|inner| self.selector(inner, observer))
                    .collect(),
            },
            Selector::Zone { .. } | Selector::FuseTarget { .. } => selector.clone(),
        }
    }

    fn selector_seat(selector: &Selector) -> Option<Seat> {
        match selector {
            Selector::Zone { seat, .. }
            | Selector::Choice { seat, .. }
            | Selector::FuseTarget { seat, .. } => Some(*seat),
            Selector::Group(group) | Selector::Element { group, .. } => group.owner,
        }
    }

    /// 出来事から個体の持ち主を記録する。
    /// 観測者に見えない出来事も参照するのは、個体が後で公開されたときに振り直すべきIDを識別するため。
    fn note(&mut self, event: &Event, private_owner: Option<Seat>) {
        match event {
            Event::Private { owner, event } => self.note(event, Some(*owner)),
            Event::Enter {
                seat,
                source,
                cards,
                ..
            } => {
                self.record_all(&cards.truth, *seat);
                if let EnterSource::CopyOf { from, of } = source
                    && let Some(source_seat) = Self::selector_seat(from)
                {
                    self.record_all(&of.truth, source_seat);
                }
            }
            Event::Leave { seat, cards, .. } => {
                self.record_all(&cards.truth, *seat);
            }
            Event::Burned { seat, card, .. } => self.record(card.truth, *seat),
            Event::Gathered { cards, .. } => {
                if let Some(owner) = private_owner {
                    self.record_all(&cards.truth, owner);
                }
            }
            Event::Pick {
                from, by, picked, ..
            } => {
                let seat = Self::selector_seat(from).unwrap_or(match by {
                    Picker::Player(seat) | Picker::Random(seat) | Picker::Effect(seat) => *seat,
                });
                for &id in &picked.truth {
                    self.record(id, seat);
                }
            }
            Event::Rekey { from, .. } => {
                if let Some(owner) = from.truth.hidden_owner() {
                    self.record(from.truth, owner);
                }
            }
            Event::Transform { at, from, ids, .. } => {
                let fallback = Self::selector_seat(at).or(private_owner);
                for (&old, &new) in from.truth.iter().zip(ids.truth.iter()) {
                    let Some(owner) = self.owner_of(old).or(fallback) else {
                        continue;
                    };
                    self.record(old, owner);
                    self.record(new, owner);
                }
                for &new in &ids.truth {
                    if !self.owner.contains_key(&new)
                        && let Some(owner) = fallback
                    {
                        self.record(new, owner);
                    }
                }
            }
            Event::TransformKind { seat, ids, .. } => {
                for &(old, new) in &ids.truth {
                    self.record(old, *seat);
                    self.record(new, *seat);
                }
            }
            _ => {}
        }
    }
}

/// `trace` を `seat` の目で射影する。観測者が結果を知らない乱数の出来事は、あったこと自体が秘密を表す（引いた回数が選んだ枚数に表れる）ので落とす。
/// 持ち主だけが知る出来事は、ほかの者には無かったことになる [rule:visible.hand-events]。
/// 相手の初期デッキの個体IDと格納位置は伏せ、相手の個体には観測者に初めて見えた順に名前を振る。
pub fn project(trace: &Trace, seat: Seat) -> Vec<KnowledgeEvent> {
    let mut hidden = HiddenIds::default();
    let mut out = Vec::new();
    for event in trace.events() {
        hidden.note(event, None);
        match event {
            Event::Random { value, .. } if !value.known_to.contains(seat) => {}
            // ターンの始まりは、値の行をまとめるために記録に要るだけで、観測者の知識ではない。
            Event::TurnStart { .. } => {}
            Event::Private { owner, .. } if *owner != seat => {}
            Event::Private { event, .. } => {
                out.push(project_event(event, seat, &mut hidden));
            }
            _ => out.push(project_event(event, seat, &mut hidden)),
        }
    }
    out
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
            // 相手の初期デッキから観測者に渡すのは枚数だけ。
            let opponent_initial_deck = *owner != seat
                && *zone == ReserveZone::Deck
                && matches!(source, EnterSource::Initial { .. });
            let len = cards.truth.len();
            let source = match source {
                // 種類は `card` の `known_to` の者だけが知る。
                EnterSource::Initial { card } => KnowledgeSource::Initial {
                    card: if opponent_initial_deck {
                        Reveal::Hidden
                    } else {
                        reveal(card, seat)
                    },
                },
                // 非公開で加えたカードの種類は、個体を知る者だけが知る。
                EnterSource::Generated { card } => KnowledgeSource::Generated {
                    card: if cards.known_to.contains(seat) {
                        Reveal::Known(*card)
                    } else {
                        Reveal::Hidden
                    },
                },
                EnterSource::Drawn { method } => KnowledgeSource::Drawn {
                    method: method.clone(),
                },
                EnterSource::CopyOf { from, of } => KnowledgeSource::CopyOf {
                    from: hidden.selector(from, seat),
                    of: hidden.reveal(of, seat),
                },
                EnterSource::Moved { from } => KnowledgeSource::Moved { from: *from },
                EnterSource::Returned { card } => KnowledgeSource::Returned { card: *card },
            };
            KnowledgeEvent::Enter {
                group: hidden.group(*group, seat),
                seat: *owner,
                zone: *zone,
                at: if opponent_initial_deck {
                    None
                } else {
                    Some(*at)
                },
                source,
                cards: if opponent_initial_deck {
                    Reveal::Hidden
                } else {
                    hidden.reveal(cards, seat)
                },
                len,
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
            played: played.clone(),
            cards: hidden.reveal(cards, seat),
            kinds: reveal(kinds, seat),
            len: cards.truth.len(),
        },
        Event::Burned {
            seat: owner,
            method,
            card,
            kind,
        } => KnowledgeEvent::Burned {
            seat: *owner,
            method: method.clone(),
            card: hidden.reveal_id(card, seat),
            kind: reveal(kind, seat),
        },
        // ターンの始まりは値の行をまとめるためだけのもので、知識には写さない。
        Event::TurnStart { .. } => {
            unreachable!("turn starts are dropped by project")
        }
        Event::DeckLacks {
            seat: owner,
            filter,
            distinct,
        } => KnowledgeEvent::DeckLacks {
            seat: *owner,
            filter: filter.clone(),
            distinct: *distinct,
        },
        // 効果の文面も、場に出た個体も、場の空きも公開。
        Event::PutFromGroup {
            group,
            filter,
            units,
            all,
        } => KnowledgeEvent::PutFromGroup {
            group: hidden.group(*group, seat),
            filter: filter.clone(),
            units: units.clone(),
            all: *all,
        },
        Event::Gathered { group, cards, from } => KnowledgeEvent::Gathered {
            group: hidden.group(*group, seat),
            cards: hidden.reveal(cards, seat),
            from: from.as_ref().map(|from| {
                from.iter()
                    .map(|&group| hidden.group(group, seat))
                    .collect()
            }),
        },
        Event::Pick {
            from,
            count,
            by,
            out,
            picked,
            leaves,
            required,
        } => KnowledgeEvent::Pick {
            from: hidden.selector(from, seat),
            by: *by,
            out: hidden.group(*out, seat),
            picked: hidden.reveal(picked, seat),
            count: reveal(count, seat),
            leaves: *leaves,
            required: *required,
        },
        Event::HiddenOptions {
            owner,
            group,
            n,
            options,
            active,
        } => KnowledgeEvent::HiddenOptions {
            owner: *owner,
            group: hidden.group(*group, seat),
            n: *n,
            options: options.clone(),
            active: *active,
        },
        Event::Mutate { at, op } => KnowledgeEvent::Mutate {
            at: hidden.selector(at, seat),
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
            from: hidden.reveal_id(from, seat),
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
            ids: hidden.reveal_pairs(ids, seat),
        },
        Event::Transform {
            at,
            from,
            into,
            out,
            ids,
        } => KnowledgeEvent::Transform {
            at: hidden.selector(at, seat),
            from: hidden.reveal(from, seat),
            into: reveal(into, seat),
            out: hidden.group(*out, seat),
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
            group: hidden.group(*group, seat),
            controller: *controller,
            origin: origin.as_seen_by(snapshot.known_to.contains(seat)),
            snapshot: hidden.reveal_snapshot(snapshot, seat),
            subject: *subject,
            public: *public,
        },
        Event::HandGroupResolved {
            group,
            controller,
            origin,
            public,
        } => KnowledgeEvent::HandGroupResolved {
            group: hidden.group(*group, seat),
            controller: *controller,
            origin: origin.as_seen_by(*controller == seat),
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
}

impl core::fmt::Display for KnowledgeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            KnowledgeError::NoSetup => write!(f, "the game is not sealed, so it has no trace"),
            KnowledgeError::Busy => write!(f, "the game is resolving an ability"),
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
    /// `game` から `seat` の知識を作る。
    pub fn observe(game: &Game, seat: Seat) -> Result<Self, KnowledgeError> {
        let trace = game.trace().ok_or(KnowledgeError::NoSetup)?;
        if game.is_resolving() {
            return Err(KnowledgeError::Busy);
        }
        let (board, own) = PublicBoard::from_game(game, seat);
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
