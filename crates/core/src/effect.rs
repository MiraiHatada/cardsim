//! カードの能力を単なるデータとして表す。カードのスクリプトがこれらの値を組み立て、エンジンが解釈する（`resolve/`）。
//! クロージャではなくデータにしておくと、比べられ、表示でき、数値化の特徴にも使える。

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use crate::card::{CardDb, CardId, CardKind, Class, Keywords, SigilKind, Tribes};
use crate::occurrence::{DrawnCard, Occurrence};
use crate::state::{InstanceId, Seat};

/// 出来事に反応するための誘発条件。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Watch {
    pub event: Event,
    pub actor: Actor,
    pub zone: Zone,
    pub filter: SubjectFilter,
    /// 誘発時に判定する条件。偽なら能力を積まない。解決時に判定する条件は `Cond`。
    pub at_trigger: AtTrigger,
}

impl Watch {
    /// 場で `event` を見張る条件。絞り込みと誘発時の条件は指定しない。
    /// 本人がいる出来事は `Actor::This`、いない出来事は `Actor::Nobody`。
    #[must_use]
    pub const fn on(event: Event) -> Self {
        Self {
            event,
            actor: if event.has_actor() {
                Actor::This
            } else {
                Actor::Nobody
            },
            zone: Zone::FIELD,
            filter: SubjectFilter::ANY,
            at_trigger: AtTrigger::None,
        }
    }

    #[must_use]
    pub const fn by(mut self, actor: Actor) -> Self {
        self.actor = actor;
        self
    }

    #[must_use]
    pub const fn at(mut self, zone: Zone) -> Self {
        self.zone = zone;
        self
    }

    #[must_use]
    pub const fn kind(mut self, kind: CardKind) -> Self {
        self.filter.kind = SubjectKind::Card(kind);
        self
    }

    #[must_use]
    pub const fn kinds(mut self, kind: SubjectKind) -> Self {
        self.filter.kind = kind;
        self
    }

    #[must_use]
    pub const fn tribe(mut self, tribe: Tribes) -> Self {
        self.filter.tribe = tribe;
        self
    }

    #[must_use]
    pub const fn keyword(mut self, keyword: Keywords) -> Self {
        self.filter.keyword = keyword;
        self
    }

    #[must_use]
    pub const fn card(mut self, card: CardId) -> Self {
        self.filter.card = Some(card);
        self
    }

    #[must_use]
    pub const fn class(mut self, class: Class) -> Self {
        self.filter.class = Some(class);
        self
    }

    #[must_use]
    pub const fn min_original_cost(mut self, cost: u8) -> Self {
        self.filter.min_original_cost = Some(cost);
        self
    }

    #[must_use]
    pub const fn original_cost(mut self, cost: u8) -> Self {
        self.filter.original_cost = Some(cost);
        self
    }

    #[must_use]
    pub const fn cost_in(mut self, mask: u16) -> Self {
        self.filter.cost_in = Some(mask);
        self
    }

    #[must_use]
    pub const fn super_evolved(mut self) -> Self {
        self.filter.super_evolved = true;
        self
    }

    #[must_use]
    pub const fn cost_changed(mut self) -> Self {
        self.filter.cost_changed = true;
        self
    }

    #[must_use]
    pub const fn enhanced(mut self) -> Self {
        self.filter.enhanced = true;
        self
    }

    #[must_use]
    pub const fn loot(mut self) -> Self {
        self.filter.loot = true;
        self
    }

    #[must_use]
    pub const fn amulet_material(mut self) -> Self {
        self.filter.amulet_material = true;
        self
    }

    #[must_use]
    pub const fn at_trigger(mut self, at: AtTrigger) -> Self {
        self.at_trigger = at;
        self
    }
}

impl Event {
    /// 照合に本人の個体IDを使う出来事か。
    pub const fn has_actor(self) -> bool {
        !matches!(
            self,
            Event::Fused
                | Event::Left
                | Event::LeaderHealed
                | Event::LeaderDamaged
                | Event::EarthRite
                | Event::Engaged
                | Event::TurnStart(_)
                | Event::TurnEnd(_)
        )
    }
}

/// 出来事の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Event {
    /// 場に出た。
    Entered,
    /// 直接召喚で場に出た。
    DirectSummoned,
    /// プレイした。
    Played,
    /// プレイしたか融合した。
    PlayedOrFused,
    /// 融合した。
    Fused,
    /// 進化した。
    Evolved {
        kind: EvolutionKind,
        method: EvolutionMethod,
    },
    /// 攻撃した。
    Attacked { target: AttackTargetKind },
    /// 交戦した。
    Clashed,
    /// 破壊された。
    Destroyed,
    /// 場を離れた。
    Left,
    /// 消滅した。
    Banished,
    /// ダメージを受けて生き残った。
    SurvivedDamage,
    /// 体力を下げられた。
    LifeLowered,
    /// 攻撃力か体力が上がった。
    StatRaised,
    /// リーダーが回復した。
    LeaderHealed,
    /// リーダーがダメージを受けた。0ダメージも数える [rule:damage.leader-damaged-zero]。
    LeaderDamaged,
    /// 引いた。
    Drawn,
    /// 捨てられた。
    Discarded,
    /// スペルブーストした。
    Spellboosted,
    /// 土の秘術。
    EarthRite,
    /// アクトした。
    Engaged,
    /// クレストを持った。
    CrestGained,
    /// ターン開始。
    TurnStart(TurnSide),
    /// ターン終了。
    TurnEnd(TurnSide),
}

/// 進化の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EvolutionKind {
    Evolved,
    SuperEvolved,
    Either,
}

/// 進化の方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EvolutionMethod {
    /// EP・SEPを使った進化。
    Points,
    /// 効果による進化。
    Effect,
    Either,
}

/// 攻撃の相手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AttackTargetKind {
    Follower,
    Leader,
    Either,
}

/// 能力を持つ個体の持ち主から見たターンの側。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TurnSide {
    Own,
    Opponent,
    Either,
}

/// 出来事の本人と、能力を持つ個体との関係。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Actor {
    /// これ自身。
    This,
    /// 同じ持ち主。これ自身も含む。
    Ally,
    /// 同じ持ち主で、これ自身ではない。
    OtherAlly,
    /// 相手プレイヤーのもの。
    Enemy,
    /// 持ち主を問わない。
    Either,
    /// 本人がいない。
    Nobody,
}

/// 能力の働く所を表すビット集合。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Zone(u8);

impl Zone {
    /// 場とクレスト。
    pub const FIELD: Self = Self(1);
    /// 手札。
    pub const HAND: Self = Self(2);
    /// デッキ。
    pub const DECK: Self = Self(4);

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// `self` が `zone` を含む。
    pub const fn contains(self, zone: Self) -> bool {
        self.0 & zone.0 == zone.0
    }
}

/// 絞り込む対象の種類。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SubjectKind {
    #[default]
    Any,
    Card(CardKind),
    /// フォロワーかアミュレット。
    FollowerOrAmulet,
}

/// 出来事の本人や融合素材の絞り込み。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SubjectFilter {
    pub kind: SubjectKind,
    pub tribe: Tribes,
    pub keyword: Keywords,
    pub card: Option<CardId>,
    pub class: Option<Class>,
    pub min_original_cost: Option<u8>,
    pub original_cost: Option<u8>,
    pub cost_in: Option<u16>,
    pub super_evolved: bool,
    pub cost_changed: bool,
    pub enhanced: bool,
    pub loot: bool,
    pub amulet_material: bool,
}

impl SubjectFilter {
    /// 出来事の主体となったカードの中身で絞り込むか。
    /// 欄を追加したら、カードの中身と出来事の性質のどちらを参照するかここで区別する。
    pub(crate) fn asks_card(&self) -> bool {
        let Self {
            kind,
            tribe,
            keyword,
            card,
            class,
            min_original_cost,
            original_cost,
            cost_in,
            super_evolved: _,
            cost_changed: _,
            enhanced: _,
            loot: _,
            amulet_material: _,
        } = *self;
        kind != SubjectKind::Any
            || tribe != Tribes::NONE
            || keyword != Keywords::NONE
            || card.is_some()
            || class.is_some()
            || min_original_cost.is_some()
            || original_cost.is_some()
            || cost_in.is_some()
    }

    pub const ANY: Self = Self {
        kind: SubjectKind::Any,
        tribe: Tribes::NONE,
        keyword: Keywords::NONE,
        card: None,
        class: None,
        min_original_cost: None,
        original_cost: None,
        cost_in: None,
        super_evolved: false,
        cost_changed: false,
        enhanced: false,
        loot: false,
        amulet_material: false,
    };
}

/// プレイ時の公開情報。場と手札の見張りに渡す出来事はこの値から作る [rule:play.stage] [rule:in-hand.card-played]。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlayFacts {
    /// プレイした形のカードID。
    pub card: CardId,
    /// 【エンハンス】でプレイした。
    pub enhanced: bool,
    /// 財宝カードをプレイした。
    pub loot: bool,
    /// コストが変わったフォロワーをプレイした。
    /// `None` は、観測者の記録で相手に伏せた値（プレイする直前の手札のコストで決まり、払ったPPからは分からない）。
    pub cost_changed_follower: Option<bool>,
    /// 場に同じ元のコストの別のカードがあった。
    pub same_cost_on_board: bool,
    /// プレイ時にそのカードが持つキーワード。付与されたものも含む。
    pub keywords: Keywords,
}

impl PlayFacts {
    pub(crate) fn event(&self, db: &CardDb, seat: Seat, actor: InstanceId) -> WatchEvent {
        let def = db.get(self.card);
        let mut event = WatchEvent::from_stored(
            Event::Played,
            seat,
            Some(actor),
            Some(self.card),
            Some(def.kind),
            Some(def.class),
            def.tribes,
            Keywords::NONE,
            None,
            false,
        );
        event.subject = Some(actor);
        event.keywords = self.keywords;
        event.cost_changed = self.cost_changed_follower == Some(true);
        event.enhanced = self.enhanced;
        event.loot = self.loot;
        event.same_cost_on_board = self.same_cost_on_board;
        event
    }
}

/// 誘発した時点で判定する条件。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AtTrigger {
    #[default]
    None,
    /// 場に同じ元のコストの別のカードがあった。
    AllyCardPlayedSameCostOnBoard,
}

/// 誘発条件との照合に使う出来事の情報。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WatchEvent {
    pub(crate) event: Event,
    pub(crate) seat: Seat,
    /// 出来事の本人。`Event::has_actor` が真なら `Some`、偽なら `None`。
    actor: Option<InstanceId>,
    pub(crate) subject: Option<InstanceId>,
    pub(crate) card: Option<CardId>,
    pub(crate) kind: Option<CardKind>,
    pub(crate) class: Option<Class>,
    pub(crate) tribes: Tribes,
    pub(crate) keywords: Keywords,
    pub(crate) cost: Option<u8>,
    pub(crate) super_evolved: bool,
    pub(crate) cost_changed: bool,
    pub(crate) enhanced: bool,
    pub(crate) loot: bool,
    pub(crate) same_cost_on_board: bool,
    pub(crate) amulet_material: bool,
    pub(crate) turn: Option<Seat>,
}

/// 照合の共通の欄。`Occurrence` か、出来事の時点で保持した値から作る。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WatchCommon {
    pub(crate) seat: Seat,
    actor: Option<InstanceId>,
    pub(crate) card: Option<CardId>,
    pub(crate) kind: Option<CardKind>,
    pub(crate) class: Option<Class>,
    pub(crate) tribes: Tribes,
    pub(crate) keywords: Keywords,
    pub(crate) cost: Option<u8>,
    pub(crate) super_evolved: bool,
}

impl WatchCommon {
    /// 出来事の本人。
    pub(crate) fn actor(&self) -> Option<InstanceId> {
        self.actor
    }

    /// `Occurrence` が持つ事実から照合の共通データを作る。
    pub(crate) fn from_occurrence(occurrence: &Occurrence<'_>) -> Self {
        let (seat, actor, card, kind, class, tribes, keywords, cost, super_evolved) =
            match occurrence {
                Occurrence::Played {
                    seat,
                    id,
                    card,
                    kind,
                    class,
                    tribes,
                    played,
                    ..
                } => (
                    *seat,
                    Some(*id),
                    Some(played.played_as.unwrap_or(*card)),
                    Some(*kind),
                    Some(*class),
                    *tribes,
                    Keywords::NONE,
                    None,
                    false,
                ),
                Occurrence::Evolved {
                    seat,
                    unit,
                    super_evolve,
                    card,
                    kind,
                    class,
                    tribes,
                    keywords,
                    ..
                } => (
                    *seat,
                    Some(*unit),
                    Some(*card),
                    Some(*kind),
                    Some(*class),
                    *tribes,
                    *keywords,
                    None,
                    *super_evolve,
                ),
                Occurrence::Entered {
                    seat,
                    unit,
                    card,
                    kind,
                    class,
                    tribes,
                    keywords,
                    super_evolved,
                    ..
                } => (
                    *seat,
                    Some(*unit),
                    Some(*card),
                    Some(*kind),
                    Some(*class),
                    *tribes,
                    *keywords,
                    None,
                    *super_evolved,
                ),
                Occurrence::Attacked {
                    seat,
                    attacker,
                    card,
                    kind,
                    class,
                    tribes,
                    keywords,
                    super_evolved,
                    ..
                } => (
                    *seat,
                    Some(*attacker),
                    Some(*card),
                    Some(*kind),
                    Some(*class),
                    *tribes,
                    *keywords,
                    None,
                    *super_evolved,
                ),
                Occurrence::StatsChanged {
                    seat,
                    unit,
                    card,
                    kind,
                    class,
                    tribes,
                    keywords,
                    super_evolved,
                    ..
                } => (
                    *seat,
                    Some(*unit),
                    Some(*card),
                    Some(*kind),
                    Some(*class),
                    *tribes,
                    *keywords,
                    None,
                    *super_evolved,
                ),
                Occurrence::Destroyed {
                    seat,
                    unit,
                    card,
                    kind,
                    class,
                    tribes,
                    keywords,
                    super_evolved,
                    ..
                }
                | Occurrence::Banished {
                    seat,
                    unit,
                    card,
                    kind,
                    class,
                    tribes,
                    keywords,
                    super_evolved,
                } => (
                    *seat,
                    Some(*unit),
                    Some(*card),
                    Some(*kind),
                    Some(*class),
                    *tribes,
                    *keywords,
                    None,
                    *super_evolved,
                ),
                Occurrence::Drawn {
                    seat, id, drawn, ..
                } => match *drawn {
                    DrawnCard::Seen {
                        card,
                        kind,
                        class,
                        tribes,
                        cost,
                        keywords,
                    } => (
                        *seat,
                        Some(*id),
                        Some(card),
                        Some(kind),
                        Some(class),
                        tribes,
                        keywords,
                        Some(cost),
                        false,
                    ),
                    // 欄が空なので、中身で絞る見張りは `Trigger::asks_about_card` で先に止める。
                    DrawnCard::Unseen => (
                        *seat,
                        Some(*id),
                        None,
                        None,
                        None,
                        Tribes::NONE,
                        Keywords::NONE,
                        None,
                        false,
                    ),
                },
                Occurrence::Discarded {
                    seat,
                    id,
                    card,
                    kind,
                    class,
                    tribes,
                    keywords,
                    ..
                } => (
                    *seat,
                    Some(*id),
                    Some(*card),
                    Some(*kind),
                    Some(*class),
                    *tribes,
                    *keywords,
                    None,
                    false,
                ),
                Occurrence::Engaged {
                    seat,
                    card,
                    kind,
                    class,
                    tribes,
                    keywords,
                } => (
                    *seat,
                    None,
                    Some(*card),
                    Some(*kind),
                    Some(*class),
                    *tribes,
                    *keywords,
                    None,
                    false,
                ),
                Occurrence::CrestGained {
                    seat,
                    id,
                    card,
                    kind,
                    class,
                    tribes,
                    keywords,
                }
                | Occurrence::CrestLost {
                    seat,
                    id,
                    card,
                    kind,
                    class,
                    tribes,
                    keywords,
                } => (
                    *seat,
                    Some(*id),
                    Some(*card),
                    Some(*kind),
                    Some(*class),
                    *tribes,
                    *keywords,
                    None,
                    false,
                ),
                Occurrence::LeaderHealed { seat, .. } | Occurrence::LeaderDamaged { seat, .. } => (
                    *seat,
                    None,
                    None,
                    None,
                    None,
                    Tribes::NONE,
                    Keywords::NONE,
                    None,
                    false,
                ),
                Occurrence::FuseMaterials { seat, .. } | Occurrence::TurnEnded { seat } => (
                    *seat,
                    None,
                    None,
                    None,
                    None,
                    Tribes::NONE,
                    Keywords::NONE,
                    None,
                    false,
                ),
                _ => unreachable!("this occurrence has no watch event"),
            };
        Self {
            seat,
            actor,
            card,
            kind,
            class,
            tribes,
            keywords,
            cost,
            super_evolved,
        }
    }

    /// `commit` を伴わない照合では、保存済みの値を使う。
    #[expect(clippy::too_many_arguments, reason = "照合の共通の欄を1か所で写す")]
    pub(crate) fn from_stored(
        seat: Seat,
        actor: Option<InstanceId>,
        card: Option<CardId>,
        kind: Option<CardKind>,
        class: Option<Class>,
        tribes: Tribes,
        keywords: Keywords,
        cost: Option<u8>,
        super_evolved: bool,
    ) -> Self {
        Self {
            seat,
            actor,
            card,
            kind,
            class,
            tribes,
            keywords,
            cost,
            super_evolved,
        }
    }

    /// 共通の欄を `WatchEvent` に写す。`event` は呼び出し側が決める。
    pub(crate) fn event(self, event: Event) -> WatchEvent {
        let mut out = if event.has_actor() {
            let actor = self.actor.expect("an event with an actor has one");
            WatchEvent::with_actor(event, self.seat, actor)
        } else {
            debug_assert!(self.actor.is_none(), "an event without an actor has none");
            WatchEvent::without_actor(event, self.seat)
        };
        out.card = self.card;
        out.kind = self.kind;
        out.class = self.class;
        out.tribes = self.tribes;
        out.keywords = self.keywords;
        out.cost = self.cost;
        out.super_evolved = self.super_evolved;
        out
    }
}

impl WatchEvent {
    /// `Occurrence` が持つ事実から `WatchEvent` を作る。
    /// 見張る側によって変わる値と、確定後に決まる値は呼び出し側で補う。
    pub(crate) fn from_occurrence(event: Event, occurrence: &Occurrence<'_>) -> Self {
        WatchCommon::from_occurrence(occurrence).event(event)
    }

    /// `commit` を伴わない照合に使う `WatchEvent` を保存済みの値から作る。
    #[expect(clippy::too_many_arguments, reason = "照合の共通の欄を1か所で写す")]
    pub(crate) fn from_stored(
        event: Event,
        seat: Seat,
        actor: Option<InstanceId>,
        card: Option<CardId>,
        kind: Option<CardKind>,
        class: Option<Class>,
        tribes: Tribes,
        keywords: Keywords,
        cost: Option<u8>,
        super_evolved: bool,
    ) -> Self {
        WatchCommon::from_stored(
            seat,
            actor,
            card,
            kind,
            class,
            tribes,
            keywords,
            cost,
            super_evolved,
        )
        .event(event)
    }
}

impl WatchEvent {
    const fn base(event: Event, seat: Seat) -> Self {
        Self {
            event,
            seat,
            actor: None,
            subject: None,
            card: None,
            kind: None,
            class: None,
            tribes: Tribes::NONE,
            keywords: Keywords::NONE,
            cost: None,
            super_evolved: false,
            cost_changed: false,
            enhanced: false,
            loot: false,
            same_cost_on_board: false,
            amulet_material: false,
            turn: None,
        }
    }

    /// 本人の個体IDを持つ出来事を作る。
    pub(crate) fn with_actor(event: Event, seat: Seat, actor: InstanceId) -> Self {
        debug_assert!(event.has_actor(), "{event:?} is not an event with an actor");
        let mut base = Self::base(event, seat);
        base.actor = Some(actor);
        #[cfg(test)]
        test_log::record(base);
        base
    }

    /// 本人の個体IDを持たない出来事を作る。
    pub(crate) fn without_actor(event: Event, seat: Seat) -> Self {
        debug_assert!(!event.has_actor(), "{event:?} is an event with an actor");
        let base = Self::base(event, seat);
        #[cfg(test)]
        test_log::record(base);
        base
    }

    /// カードIDとカード定義の値を書き込む。
    pub(crate) fn set_card(&mut self, db: &CardDb, card: CardId) {
        let def = db.get(card);
        self.card = Some(card);
        self.kind = Some(def.kind);
        self.class = Some(def.class);
        self.tribes = def.tribes;
        self.keywords = def.marks();
    }

    /// 出来事が起きた時点のユニットのタイプ・キーワード・超進化の状態を書き込む。
    pub(crate) fn set_unit_state(
        &mut self,
        tribes: Tribes,
        keywords: Keywords,
        super_evolved: bool,
    ) {
        self.tribes = tribes;
        self.keywords = keywords;
        self.super_evolved = super_evolved;
    }

    /// 出来事の本人。
    pub(crate) fn actor(&self) -> Option<InstanceId> {
        self.actor
    }
}

/// テスト中に作られた `WatchEvent` の集計。
#[cfg(test)]
pub(crate) mod test_log {
    use super::{Event, WatchEvent};
    use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

    /// 観測した出来事の種類（`Event` の列挙子ごとに1ビット）。
    static SEEN: AtomicU32 = AtomicU32::new(0);
    /// `actor` の有無が `Event::has_actor` と食い違った数。
    static MISMATCHES: AtomicUsize = AtomicUsize::new(0);

    fn index(event: Event) -> u32 {
        match event {
            Event::Entered => 0,
            Event::DirectSummoned => 1,
            Event::Played => 2,
            Event::PlayedOrFused => 3,
            Event::Fused => 4,
            Event::Evolved { .. } => 5,
            Event::Attacked { .. } => 6,
            Event::Clashed => 7,
            Event::Destroyed => 8,
            Event::Left => 9,
            Event::Banished => 10,
            Event::SurvivedDamage => 11,
            Event::LifeLowered => 12,
            Event::StatRaised => 13,
            Event::LeaderHealed => 14,
            Event::Drawn => 15,
            Event::Discarded => 16,
            Event::Spellboosted => 17,
            Event::EarthRite => 18,
            Event::Engaged => 19,
            Event::CrestGained => 20,
            Event::TurnStart(_) => 21,
            Event::TurnEnd(_) => 22,
            Event::LeaderDamaged => 23,
        }
    }

    pub(crate) fn record(event: WatchEvent) {
        if event.actor().is_some() != event.event.has_actor() {
            MISMATCHES.fetch_add(1, Ordering::SeqCst);
        }
        SEEN.fetch_or(1 << index(event.event), Ordering::SeqCst);
    }

    pub(crate) struct Seen {
        bits: u32,
        mismatches: usize,
    }

    impl Seen {
        pub(crate) fn has(&self, event: Event) -> bool {
            self.bits & (1 << index(event)) != 0
        }

        pub(crate) fn mismatches(&self) -> usize {
            self.mismatches
        }
    }

    /// 集計を取り出して0に戻す。
    pub(crate) fn take() -> Seen {
        Seen {
            bits: SEEN.swap(0, Ordering::SeqCst),
            mismatches: MISMATCHES.swap(0, Ordering::SeqCst),
        }
    }
}

pub(crate) struct WatchMatch {
    pub(crate) subject: Option<InstanceId>,
}

/// 能力が働く時。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Trigger {
    /// 【ファンファーレ】：手札からプレイして場に出たとき。
    Fanfare,
    /// プレイしたスペルの効果。
    Spell,
    /// 【進化時】：EP・SEPを使って進化・超進化したとき（効果による進化では働かない）。
    Evolve,
    /// 【超進化時】：SEPを使って超進化したとき（効果による超進化では働かない）。
    SuperEvolve,
    /// 場のアミュレットの「コストn【アクト】」：1ターンに1回、n PPを払って働く [rule:amulet.act]。
    Engage(u8),
    /// 【融合】：能力の1つだけの選択の枠（`ChoiceFilter::FusionMaterial`）が素材を選び、効果は「これに【融合】したとき」（無いカードは `Seq(vec![])`）。
    /// 融合はプレイではない [rule:enter.fanfare-play-only]。`Target::This` がこの手札のカード。
    Fused,
    /// 出来事を見張る誘発条件。
    On(Watch),
}

impl From<Watch> for Trigger {
    fn from(watch: Watch) -> Self {
        Trigger::On(watch)
    }
}

impl Trigger {
    /// 【ラストワード】：破壊されたとき。
    pub const fn last_words() -> Self {
        Self::On(Watch::on(Event::Destroyed))
    }

    /// 【攻撃時】：これが攻撃したとき。
    pub const fn strike() -> Self {
        Self::On(Watch::on(Event::Attacked {
            target: AttackTargetKind::Either,
        }))
    }

    /// 【交戦時】：これが交戦したとき。
    pub const fn clash() -> Self {
        Self::On(Watch::on(Event::Clashed))
    }

    /// 【スペルブースト時】：このカードがスペルブーストしたとき。
    pub const fn spellboosted() -> Self {
        Self::On(Watch::on(Event::Spellboosted).at(Zone::HAND.union(Zone::DECK)))
    }

    /// 出来事を見張る条件なら、その部品の組を返す。
    pub const fn watch(self) -> Option<Watch> {
        match self {
            Trigger::On(watch) => Some(watch),
            _ => None,
        }
    }

    /// 【ラストワード】の組（破壊された×これ自身×場）か。
    pub fn is_last_words(self) -> bool {
        let Trigger::On(watch) = self else {
            return false;
        };
        watch.event == Event::Destroyed
            && watch.actor == Actor::This
            && watch.zone == Zone::FIELD
            && watch.filter == SubjectFilter::ANY
            && watch.at_trigger == AtTrigger::None
    }

    /// 【スペルブースト時】（このカードがスペルブーストした）の能力か。
    /// 領域などの絞り込みはこの判定に含めない。
    pub fn is_spellboosted(self) -> bool {
        let Trigger::On(watch) = self else {
            return false;
        };
        watch.event == Event::Spellboosted && watch.actor == Actor::This
    }

    /// 「手札で働く」：カードが手札にある間だけ働く（`Target::This` が手札のカード）。
    pub fn works_in_hand(self) -> bool {
        matches!(self, Trigger::On(w) if w.zone == Zone::HAND && w.actor != Actor::This)
    }

    /// 場のフォロワー `source`（カード `card`）自身の進化を、種類 `kind` と方法 `method` で照合する。
    /// 【進化時】・【超進化時】はEP・SEPを使った進化でのみ働く [rule:evolve.on-evolve-triggers]。
    pub fn fires_on_evolution(
        self,
        db: &CardDb,
        source: InstanceId,
        controller: Seat,
        card: CardId,
        tribes: Tribes,
        keywords: Keywords,
        kind: EvolutionKind,
        method: EvolutionMethod,
    ) -> bool {
        match self {
            Trigger::Evolve => method == EvolutionMethod::Points,
            Trigger::SuperEvolve => {
                method == EvolutionMethod::Points && kind == EvolutionKind::SuperEvolved
            }
            Trigger::On(watch) => {
                let event = WatchEvent::from_stored(
                    Event::Evolved { kind, method },
                    controller,
                    Some(source),
                    Some(card),
                    Some(CardKind::Follower),
                    Some(db.get(card).class),
                    tribes,
                    keywords,
                    None,
                    kind == EvolutionKind::SuperEvolved,
                );
                watch
                    .fires(
                        db,
                        source,
                        controller,
                        AbilityHome::Card,
                        Zone::FIELD,
                        &event,
                    )
                    .is_some()
            }
            _ => false,
        }
    }

    /// 中身の無い札に関する `event` で、この見張りの判定にカードの中身が要るか。
    /// 絞り込みを外すと適合し、元の絞り込みがカードの中身を参照するなら要る。
    pub(crate) fn asks_about_card(
        &self,
        db: &CardDb,
        source: InstanceId,
        controller: Seat,
        home: AbilityHome,
        actual_zone: Zone,
        event: &WatchEvent,
    ) -> bool {
        let Self::On(watch) = self else {
            return false;
        };
        watch.actor != Actor::This
            && watch.filter.asks_card()
            && Watch {
                filter: SubjectFilter::ANY,
                ..*watch
            }
            .fires(db, source, controller, home, actual_zone, event)
            .is_some()
    }

    /// 誘発条件が出来事に適合すれば、能力に渡す対象を返す。
    pub(crate) fn fires(
        &self,
        db: &CardDb,
        source: InstanceId,
        controller: Seat,
        home: AbilityHome,
        actual_zone: Zone,
        event: &WatchEvent,
    ) -> Option<WatchMatch> {
        let Trigger::On(watch) = self else {
            return None;
        };
        watch.fires(db, source, controller, home, actual_zone, event)
    }
}

impl Watch {
    pub(crate) fn fires(
        &self,
        db: &CardDb,
        source: InstanceId,
        controller: Seat,
        home: AbilityHome,
        actual_zone: Zone,
        event: &WatchEvent,
    ) -> Option<WatchMatch> {
        if home != AbilityHome::Faith && !self.zone.contains(actual_zone) {
            return None;
        }
        if !event_matches(self.event, event, controller) {
            return None;
        }
        if !actor_matches(self.actor, event, source, controller) {
            return None;
        }
        if !filter_matches(self.filter, db, event) {
            return None;
        }
        if !at_trigger_matches(self.at_trigger, event) {
            return None;
        }
        Some(WatchMatch {
            subject: event.subject,
        })
    }
}

fn event_matches(pattern: Event, event: &WatchEvent, controller: Seat) -> bool {
    match (pattern, event.event) {
        (Event::PlayedOrFused, Event::Played | Event::Fused) => true,
        (
            Event::Evolved { kind, method },
            Event::Evolved {
                kind: actual_kind,
                method: actual_method,
            },
        ) => {
            (kind == EvolutionKind::Either || kind == actual_kind)
                && (method == EvolutionMethod::Either || method == actual_method)
        }
        (Event::Attacked { target }, Event::Attacked { target: actual }) => {
            target == AttackTargetKind::Either || target == actual
        }
        (Event::TurnStart(side), Event::TurnStart(_))
        | (Event::TurnEnd(side), Event::TurnEnd(_)) => {
            let actual = match event.turn {
                Some(seat) if seat == controller => TurnSide::Own,
                _ => TurnSide::Opponent,
            };
            side == TurnSide::Either || side == actual
        }
        (a, b) => a == b,
    }
}

fn actor_matches(actor: Actor, event: &WatchEvent, source: InstanceId, controller: Seat) -> bool {
    match actor {
        Actor::This => event.actor == Some(source),
        Actor::Ally => event.seat == controller,
        Actor::OtherAlly => event.seat == controller && event.actor.is_some_and(|id| id != source),
        Actor::Enemy => event.seat != controller,
        Actor::Either => true,
        Actor::Nobody => event.actor.is_none(),
    }
}

fn filter_matches(filter: SubjectFilter, db: &CardDb, event: &WatchEvent) -> bool {
    let kind_ok = match filter.kind {
        SubjectKind::Any => true,
        SubjectKind::Card(kind) => event.kind == Some(kind),
        SubjectKind::FollowerOrAmulet => {
            matches!(event.kind, Some(CardKind::Follower | CardKind::Amulet))
        }
    };
    if !kind_ok {
        return false;
    }
    if !event.tribes.matches(filter.tribe) {
        return false;
    }
    if !event.keywords.contains(filter.keyword) {
        return false;
    }
    if let Some(class) = filter.class
        && event.class != Some(class)
    {
        return false;
    }
    if let Some(named) = filter.card {
        let Some(card) = event.card else {
            return false;
        };
        if named != card {
            return false;
        }
    }
    if let Some(min) = filter.min_original_cost {
        let Some(card) = event.card else {
            return false;
        };
        if db.get(card).cost < min {
            return false;
        }
    }
    if let Some(exact) = filter.original_cost {
        let Some(card) = event.card else {
            return false;
        };
        if db.get(card).cost != exact {
            return false;
        }
    }
    if let Some(mask) = filter.cost_in {
        let Some(cost) = event.cost else {
            return false;
        };
        if cost >= 16 || mask & (1 << cost) == 0 {
            return false;
        }
    }
    if filter.super_evolved && !event.super_evolved {
        return false;
    }
    if filter.cost_changed && !event.cost_changed {
        return false;
    }
    if filter.enhanced && !event.enhanced {
        return false;
    }
    if filter.loot && !event.loot {
        return false;
    }
    if filter.amulet_material && !event.amulet_material {
        return false;
    }
    true
}

fn at_trigger_matches(at: AtTrigger, event: &WatchEvent) -> bool {
    match at {
        AtTrigger::None => true,
        AtTrigger::AllyCardPlayedSameCostOnBoard => event.same_cost_on_board,
    }
}

/// 能力が解決するとき（か選ぶとき）に計算する数。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Value {
    Const(i32),
    /// Xは、選んだカードのコストを合計した値：解決中の能力がここまでに捨てたカードのコストの合計（無ければ0）。
    DiscardedCost,
    /// 「Xはこれのコスト」：解決中のカードを、プレイしたか捨てたときのコスト。
    ThisCost,
    /// Xは、自分の場のフォロワーを数えた値：持ち主の場の生きているフォロワー。
    AllyFollowerCount,
    /// Xは、両方の場のフォロワーを数えた値：両方の場の生きているフォロワー。
    AllFollowerCount,
    /// Xは、ここまでに引いたカードのコストを合計した値：解決中の能力の前の段が引いた・加えたカードの今のコストの合計（無ければ0）。
    /// 「それ」のまとまり（`Target::Added`）ではなく、能力全体の合計 [rule:referent.same-sentence]。
    AddedCost,
    /// 「Xはこれで回復した値」：解決中の能力の前の回復の段が実際に回復した体力（体力が減っていなければ0）。
    LastHealed,
    /// Xは自分の【コンボ】の値：計算する時点の持ち主の `Player::combo`。
    Combo,
    /// 「Xはこれの攻撃力である」：元のユニットの今の攻撃力（場にいなければ0）。
    ThisAtk,
    /// 「Yはこれの体力である」：元のユニットの今の体力（場にいなければ0）。
    ThisLife,
    /// Xは、自分の場の別のフォロワーを数えた値（元のカードは除く）。
    OtherAllyFollowerCount,
    /// Xは、このバトルで自分の場に出たアーティファクトフォロワーの種類数。
    ArtifactKinds,
    /// 今解決している融合で、これに融合したカードのコストを合計した値（手札でのコスト）。
    FusedCost,
    /// Xはこれに融合したカードの種類数。同名の素材はまとめて1種類と数える [fact:card-id.same-name]。
    FusedKinds,
    /// Xは、自分の場の【守護】持ちのフォロワーの数。
    AllyWardFollowerCount,
    /// Xは、自分の手札にあるアミュレットの数。
    HandAmuletCount,
    /// Xは、これでデッキに戻したカードの数：解決中の能力の最後の `Effect::HandAllToDeck` がデッキに戻したカード。
    ReturnedCount,
    /// 初期値nに【スペルブースト時】の能力で増えた分を足したX（`n + ReserveState::x_raised`）。
    /// (card:10131320) なら `n = 2`。プレイしたカードのXはプレイ時点の値 [rule:spellboost.x-raised]。
    XFrom(i32),
    /// Xは、自分の場のその種類の印の数（土の印・証拠）。
    AllySigils(SigilKind),
    /// このバトルで自分の場に出た、同名の別のカードの数（(card:10931110)）。
    /// 場に出たものだけを数え（場の上限で出られなかったもの・変身は数えない）、解決中のこれ自身は除く [rule:count.same-name-entered]（《カードQ&A:10931110》）。
    EnteredThisBattleNamed(CardId),
    /// 合計が信仰値になるようランダムに分けたX/Y/Zのn番目（0 = X、1 = Y、2 = Z）。
    /// `Effect::SplitFaith` が決めた値を読む [rule:faith.random-split]。
    FaithSplit(u8),
    /// Xは、場のフォロワーの数から自分の場のフォロワーの数を引いた値（(card:10811110)）。
    /// 相手の場のフォロワーの数 − 自分の場のフォロワーの数（負になることもある。0以下なら何もしない側で止める）。
    EnemyMinusAllyFollowerCount,
    /// 「Xは選んだカードの攻撃力である」（(card:10473110)）：選んだカードの今の攻撃力。
    /// 手札では `atk_mod` 込みの値（コスト変更と同じく手札での変更を反映する） [rule:damage.x-chosen-attack]、場ではそのままの値。
    ChosenAttack(usize),
    /// Xは、自分の場の元のコストがn以上のフォロワーの数（(card:10674110) の【超進化時】）。
    /// コスト変更は無視する [rule:cond.original-cost]。
    AllyFollowersOfOriginalCostAtLeast(u8),
    /// `-v`（「-0/-X」のXをそのまま体力の減少に使う。(card:10714110)）。
    Neg(Box<Value>),
    /// （条件が成り立つときの値、成り立たないときの値）
    If(Box<Cond>, Box<Value>, Box<Value>),
    /// Xは、自分の手札のカードの数（(card:10111130)、(card:10113120)）：持ち主の手札のうちフィルターに適合するカードの枚数。
    /// プレイしているカードはもう手札に無く、同じ能力の前の段で引いたカードは数える（《カードQ&A:10111130》：手札が埋まっていれば9）。
    /// 手札のコストは今のコストで判定する（`CardFilter::matches_at`）。
    HandCount(CardFilter),
    /// Xは、自分の場の指定タイプのフォロワーの数（(card:10132120)）。
    AllyFollowerCountOfTribe(Tribes),
    /// Xは、自分の場の他のカードの数（(card:10371110)、(card:10373110)、(card:10374110)）。
    /// 解決中のカードを除いた、持ち主の場のフォロワーとアミュレット。
    OtherAllyCardCount,
    /// Xは、自分のクレストの数（(card:10362210)、(card:10363210)、(card:10364112) ほか）：持ち主が持つクレスト。
    /// 解決中のクレストも数え、信仰は数えない [rule:crest.count-includes-self] [rule:crest.count-excludes-faith]。
    CrestCount,
    /// Xは、これで破壊したカードの数（(card:10163110)）。
    /// 解決中の能力の破壊の段がここまでに場から取り除いたカード（ダメージの段で死んだものは数えない [rule:count.destroyed-by-ability]）。
    DestroyedCount,
    /// 「Xは選んだカードの体力である」（(card:10262310)）：選択の枠nで選んだカードの今の体力。
    /// 手札では `life_mod` 込み、場ではそのまま（体力の `ChosenAttack`）。
    ChosenLife(usize),
    /// このターンに破壊された、そのタイプの自分のフォロワーの印刷された攻撃力の合計（(card:90034120)）。
    /// そのようなフォロワーをすべて数える。破壊されたフォロワーは印刷の値で数え、これ自身も含む 《FAQ:s99nerwk4》。
    DestroyedTribeAtkThisTurn(Tribes),
    /// `DestroyedTribeAtkThisTurn` の、印刷された体力版（(card:90034120) のY）。
    DestroyedTribeLifeThisTurn(Tribes),
    /// デッキから取り除いた枚数のX（(card:10543110)）：解決中の能力の `Effect::BanishDeck` が消滅させた枚数。
    DeckBanishedCount,
    /// Xは、これで捨てた枚数（(card:11044110)）：解決中の能力の捨てる段がここまでに捨てたカード。
    DiscardedCount,
    /// 相手リーダーの最大体力から現在体力を引いた差をXにする（(card:11044120)）。
    EnemyLeaderMissingLife,
    /// 能力の持ち主（場のカードかクレスト）の現在のカウント。持ち主が残っていないか、カウントを持たなければ0。
    ThisCountdown,
}

impl Value {
    pub fn when(cond: Cond, then: i32, otherwise: i32) -> Self {
        Value::If(
            Box::new(cond),
            Box::new(Value::Const(then)),
            Box::new(Value::Const(otherwise)),
        )
    }
}

impl From<i32> for Value {
    fn from(v: i32) -> Self {
        Value::Const(v)
    }
}

/// コストの変え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CostChange {
    /// 今のコストに足す。
    Add(i8),
    /// このコストにする。それまでの変更は上書きする [rule:stats.set-overrides]。
    Set(u8),
}

/// 能力が働く条件。`Effect::If`・`Effect::IfElse`・`Value::If` が読む。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Cond {
    /// 【エンハンス_n】を適用してプレイした。
    Enhanced(u8),
    /// 【覚醒】：持ち主のPPの最大値が7以上。
    Overflow,
    /// 働かせた進化が超進化。
    SuperEvolving,
    MaxPpAtLeast(u8),
    OwnLeaderLifeAtMost(i32),
    /// 「超進化可能ターン」：持ち主の自分のターン数が超進化を許す（SEPが残っているかは問わない [rule:evolve.super-turn]）。
    SuperEvolveTurn,
    /// 自分の手札のスペルの数がn以上（解決中のカード自身は手札に無い）。
    HandSpellsAtLeast(u8),
    /// 自分の場のカードの数がn以上（フォロワーとアミュレット）。
    OwnBoardAtLeast(u8),
    /// 自分の場に超進化済みのフォロワーがいるとき。
    OwnSuperEvolvedFollower,
    /// 自分の場に進化済みのフォロワーがいるとき（超進化したものも数える）。
    OwnEvolvedFollower,
    /// 「これが進化後なら」（超進化も進化として数える）。
    /// 【ラストワード】では、盤面ではなく破壊された時点のカードと進化を読む（`Ctx::gone` の小さな姿） [rule:grant.lastword-evolved-state]。
    ThisEvolved,
    /// 捨てることについての「〜を選んだなら」：解決中の能力がこの種類のカードを捨てた。
    DiscardedKind(CardKind),
    /// 「これのコストがnなら」（プレイしたか捨てたときのコスト。`Value::ThisCost` を参照）。
    ThisCostIs(u8),
    /// 「これのコストがn以下なら」。プレイしたか捨てた時点の手札でのコストを参照する [rule:cost.own-cost-at-play]。
    ThisCostAtMost(u8),
    /// 自分のリーダーが今のターンに1度でもダメージを受けたか [rule:damage.leader-damaged-this-turn]。
    OwnLeaderDamagedThisTurn,
    /// 「フォロワーへの攻撃なら」（【攻撃時】の能力の中で）。
    AttackingFollower,
    /// 攻撃先のフォロワーの体力が減っている：交戦相手の現在体力が最大値より低い。
    EngagedDamaged,
    /// 自分の手札の元のコストが大きい順にn枚の合計が、相手の手札の元のコストが大きい順にn枚の合計より大きい（n枚未満ならある分すべて） [rule:cost.top-three-sum]。
    HandTopOriginalCostsExceed(u8),
    /// 前の自分のターンに、自分のフォロワーが相手リーダーへ攻撃していたとき：持ち主の前のターンに、相手プレイヤーのリーダーへの攻撃を宣言した [rule:combat.attacked-last-turn]。
    AttackedLeaderLastTurn,
    /// 【連携_n】：持ち主の `followers_entered >= n`。
    RallyAtLeast(u8),
    /// 「自分のターンなら」：手番の席が持ち主。
    OwnTurn,
    /// 【奥義】／【解放奥義】のゲージがn以上。
    /// ゲージはプレイ時の持ち主の `turns_taken` と、そのカードの `evolutions_seen` の合計。
    GaugeAtLeast(u8),
    /// 【コンボ_n】：持ち主の `Player::combo >= n`。計算する時点で読む。
    /// そのためターン終了時の判定は、そのターンの最後の数を読む [rule:combo.turn-end]。
    ComboAtLeast(u8),
    /// このバトルで自分の場に出たアーティファクトフォロワーの種類がn以上なら。
    ArtifactKindsAtLeast(u8),
    /// 自分の場に元のコストがn以上のフォロワーがいるとき。コスト変更は無視する [rule:cond.original-cost]。
    OwnFollowerOriginalCostAtLeast(u8),
    /// `Value::FusedCost >= n`。
    FusedCostAtLeast(u8),
    /// `Value::FusedKinds >= n`（これに融合していたなら1）。
    FusedKindsAtLeast(u8),
    /// 自分のデッキに同じカードIDのカードが2枚以上無い [fact:card-id.same-name]。
    /// デッキが1枚でも0枚でも成り立つ [rule:cond.highlander-one] [rule:cond.highlander-zero]。
    DeckHighlander,
    /// 自分の場にあるアミュレットの数がn以上なら。
    OwnAmuletsAtLeast(u8),
    /// 「自分の場に元のコストn以上のカードがあるなら」（フォロワーとアミュレット）。
    OwnCardOriginalCostAtLeast(u8),
    /// 「自分の場の（他の）元のコストnのカードの枚数がm以上なら」：フォロワーとアミュレットを数える（証拠も数える） [rule:cond.original-cost-count]。
    /// `other` はこれ自身を除く。
    /// コスト変更は参照しない [rule:cond.original-cost]。
    OwnCardsOfOriginalCostAtLeast {
        cost: u8,
        count: u8,
        other: bool,
    },
    /// 「選んだなら」：選択の枠が何かを選んだ。
    Chose(usize),
    /// 選択の枠nが、選んだときに持ち主の場にあったその種類のカードを選んだ。
    /// 選んだカードが後の段で場を離れても答えは変わらない。
    ChoseAlly(usize, CardKind),
    /// 自分の手札に同じコストのカードがn枚以上あるなら（今のコスト） [rule:cond.hand-same-cost]。
    HandSameCostAtLeast(u8),
    /// 自分のリーダーの体力が、相手プレイヤーのリーダーの残り体力より大きいとき（同点は満たさない [rule:cond.leader-life-greater]）。
    OwnLifeAboveEnemy,
    /// 自分のリーダーの残り体力が相手のリーダーより少ないとき。
    OwnLifeBelowEnemy,
    /// 自分の手札とデッキに条件に適合するカードが合わせてn枚以上あるなら。
    /// コストはカードがある領域での現在の値で判定する。
    HandAndDeckAtLeast(CardFilter, u8),
    /// 自分の場に、ラストワードを持ったカードがあるとき（印刷されていて失っていないもの、または付与されたもの）。
    OwnLastWordsCard,
    /// Xの増加分がn以上なら。初期値は含めない [rule:spellboost.x-raised]。
    /// 例：(card:10834110)。
    XRaisedAtLeast(u8),
    /// このバトルで自分の場に出た、同名の別のカードがn枚以上なら（(card:10931110) [rule:count.same-name-entered]）。
    /// `Value::EnteredThisBattleNamed` と同じ数え方。
    EnteredThisBattleNamedAtLeast(CardId, u8),
    /// 「自分の場にカードXがあるなら」（(card:90023110)、(card:90014320)、(card:10364112)）。
    /// カードXと同名の場の生きているユニット [fact:card-id.same-name]。
    /// フォロワーもアミュレットも。
    OwnNamedOnBoard(CardId),
    /// 自分と相手プレイヤーのPP最大値がnのとき（(card:10304120)）：両方のプレイヤーのPPの最大値がn以上。
    /// 最大値は10で止まるので、「10なら」は「10以上」と同じ条件。
    BothMaxPpAtLeast(u8),
    /// このターン、自分のフォロワーがまだ攻撃していないとき：持ち主のフォロワーがこのターンに攻撃を宣言していない。
    /// 攻撃してから場を離れたフォロワーも数える [rule:combat.rest]。
    NoAllyFollowerAttackedThisTurn,
    /// 「これの体力がn以下なら」（(card:10343110)）：解決中の場のカードの今の体力（場にいなければ成り立たない）。
    ThisLifeAtMost(i32),
    /// これの攻撃力が体力を下回るなら：解決中の場のカードの今の攻撃力が今の体力より小さい。
    /// 等しいときは成り立たない。
    ThisAtkLessThanLife,
    /// これの攻撃力が体力を上回るなら：解決中の場のカードの今の攻撃力が今の体力より大きい。
    /// 等しいときは成り立たない。
    ThisAtkGreaterThanLife,
    /// このターンに自分がアクトした（タイプの）アミュレットがあるなら：持ち主がこのターンに【アクト】したアミュレットのうち、タイプに適合するものがある（`Tribes::NONE` はどのアミュレットでも）。
    /// アクトしたアミュレットがもう場に無くても成り立つ [rule:amulet.act-this-turn]。
    ActedAmuletThisTurn(Tribes),
    /// 「自分の手札の枚数がn以上なら」（(card:10174112)）：手札のすべてのカード（解決中のカード自身は手札に無い）。
    HandCountAtLeast(u8),
    /// 「これが超進化後なら」（(card:10153110)）：解決中のユニットの進化が超進化（ふつうの進化は数えない。`Cond::ThisEvolved` はどちらでも成り立つ）。
    /// 【ラストワード】では、`ThisEvolved` と同じく破壊された時点のユニットを読む [rule:cond.barrier-under-super]。
    ThisSuperEvolved,
    /// 持ち主のフォロワーがこのバトルでn回以上進化した（`Tally::battle_evolves`）。
    /// 効果による進化も超進化も数える [rule:ougi.battle-evolve-count]。
    BattleEvolvesAtLeast(u16),
    /// 持ち主がバトル中に出したカードの印刷コストの集合が、ビットの集合のすべてを含む（(card:10903210)、(card:10904110)）。
    /// ビットnがコストn。
    PlayedOriginalCostsInclude(u16),
    /// 場に、これ以外の元のコストnのカードがある（(card:10501110)）：両方の場のフォロワーとアミュレット。
    OtherCardOfOriginalCostOnBoard(u8),
    /// `DeckHighlander` を、カードをプレイした時点で判定する。同じカードの能力や前の段が引いても答えは変わらない [rule:cond.highlander-at-play]。
    /// 置いてよいのは【ファンファーレ】とスペルの能力の、`If`・`IfElse`・`Value::If` の条件で、`Afterwards` の中には置かない（`crates/cards` のテストが見張る）。
    /// 選択の枚数の中の条件は、選ぶ段階でその場で読む。同じプレイの中なので答えは変わらない。
    DeckHighlanderAtPlay,
    Not(Box<Cond>),
}

/// `Effect::DamageRandom` が選ぶ範囲。どれも等しい確率で、回ごとに場を見て引き直す。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RandomDamagePool {
    /// 相手の場のフォロワーと相手のリーダー。
    EnemyFollowersAndLeader,
    /// 場の他のフォロワーとリーダーすべて。
    OtherFollowersAndLeaders,
}

/// 手札やデッキのカードを絞り込む条件。
/// `None` の欄は any。
/// [`CardFilter::ANY`] から始めてカードの文面にあることだけを書く（`CardFilter { kind: Some(CardKind::Follower), ..CardFilter::ANY }`）。
/// こうすれば欄を足しても `crates/cards` を直さずに済む。
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct CardFilter {
    pub kind: Option<CardKind>,
    pub class: Option<Class>,
    /// 「（タイプ）・カード」：カードが持つべきタイプ（`Tribes::NONE` は any）。
    pub tribe: Tribes,
    pub min_cost: Option<u8>,
    pub max_cost: Option<u8>,
    /// 「コストXのカード」：コストがちょうどX。Xは解決中の能力の `Value` から読む（(card:10111140)：X =【コンボ】）。
    /// [`CardFilter::matches_at`] はこれを読めないので、`Game::filter_matches` が計算する。
    /// `Value::HandCount` が `CardFilter` を持つので `Box` にしている。
    pub cost: Option<Box<Value>>,
    /// 特定のカード（「自分のデッキから…を引く」）。
    pub card: Option<CardId>,
    /// 「【…】を持つ」：カードが持つべき常時のキーワード（`Keywords::NONE` は any）。
    pub keywords: Keywords,
    /// 「体力nのフォロワー」：カードの定義の体力で見る（デッキを見る(card:10363112)）。
    /// 場のフォロワーは `Target::EnemyFollowersWithLife` が今の体力で見る [rule:cond.life-current]。
    pub life: Option<u8>,
    /// 「【融合】を持つ」：能力の選択の枠に `ChoiceFilter::FusionMaterial` を持つカード（(card:11072110)）。
    pub fusion: bool,
    /// 「元のコストn以上の」：印刷されたコスト。コスト変更は参照しない [rule:cond.original-cost]。
    pub min_original_cost: Option<u8>,
    /// 印刷されたコストの上限（(card:11044110)）。
    /// コスト変更は参照しない [rule:cond.original-cost] [rule:cond.original-cost-deck]。
    pub max_original_cost: Option<u8>,
    /// 現在のコストとして許す値のビット集合（(card:10543110)）。ビットnがコストn。
    pub cost_in: Option<u16>,
}

impl CardFilter {
    /// すべての欄が既定の値で、どのカードにも適合する。
    pub const ANY: CardFilter = CardFilter {
        kind: None,
        class: None,
        tribe: Tribes::NONE,
        min_cost: None,
        max_cost: None,
        cost: None,
        card: None,
        keywords: Keywords::NONE,
        life: None,
        fusion: false,
        min_original_cost: None,
        max_original_cost: None,
        cost_in: None,
    };
}

/// 能力を働かせるときにプレイヤーが選ぶもの（「〜を選ぶ」）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChoiceFilter {
    /// 相手の場のフォロワー（オーラ・潜伏を除く）。
    EnemyFollower,
    /// 相手の場のフォロワー、または相手プレイヤーのリーダー（フォロワーの候補はオーラ・潜伏を除く）。
    EnemyFollowerOrLeader,
    /// 自分の場の別のフォロワー。
    OtherAllyFollower,
    /// 自分の手札のフォロワー。
    AllyHandFollower,
    /// 自分の手札（どのカードでも）。スペル自身のカードは候補にならない。
    AllyHandCard,
    /// 自分の手札のスペル。
    AllyHandSpell,
    /// 自分の手札にある【スペルブースト時】持ちのカード（`CardDef::has_spellboost`。スクリプトから）。
    AllyHandSpellboost,
    /// 自分の場のフォロワー（どのフィルターとも同じく、能力を持つカード自身は除く）。
    AllyFollower,
    /// 自分の場のカード（フォロワーとアミュレット）。
    AllyCard,
    /// 場のカード：両方の側のフォロワーとアミュレット（相手のオーラ・潜伏は除く）。
    BoardCard,
    /// 相手の場の体力n以下のフォロワー（オーラ・潜伏を除く）。
    EnemyFollowerLifeAtMost(u8),
    /// 相手の場の体力の減っているフォロワー（オーラ・潜伏を除く）。
    EnemyDamagedFollower,
    /// 自分の場の別の、進化前のフォロワー。
    OtherAllyUnevolvedFollower,
    /// 「自分の場のカードX 1枚」（(card:10632310)・(card:10932110)・(card:10933110)）。
    /// 同名で絞る [fact:card-id.same-name]。
    AllyFollowerNamed(CardId),
    /// 「自分の場の指定タイプのフォロワー1枚」（(card:10032110) のゴーレム）。
    /// `Tribes::NONE` はどのフォロワーでも。
    AllyFollowerOfTribe(Tribes),
    /// 「自分の手札の指定タイプのフォロワー1枚」（(card:10473110)、(card:10572110)）。
    /// `max_cost` は「コストn以下」（手札での今のコストで判定する。コストが上がったカードは選べない 《FAQ:c3tyt-ib2f》）。
    AllyHandFollowerOfTribe { tribe: Tribes, max_cost: Option<u8> },
    /// 「自分の場の元のコストn以上のフォロワー1枚」（(card:90074320)）：コスト変更は無視する [rule:cond.original-cost]。
    AllyFollowerOfOriginalCostAtLeast(u8),
    /// 「場の他のフォロワー1枚」（(card:10534120)）：両方の盤面から選べて、能力を持つカード自身（「他の」）は除く。
    /// このターンに攻撃したフォロワーも選べる。相手の盤面ではオーラ・潜伏を除く（`chosen_by_enemy`）。
    OtherFollower,
    /// 【融合】の素材。フィルターに適合する手札の他のカードを何枚でも（1枚以上。`Pick::Done` で選び終える）。
    FusionMaterial(FusionFilter),
    /// 【モード】：能力のn個の選択肢（`Effect::Modes`）から選ぶ。選ぶ数が選択肢の数に届くときは、聞かずにすべてを取る。
    Mode(u8),
    /// 自分の手札にあるアミュレット1枚（(card:10161110)）：手札のアミュレットだけ。
    AllyHandAmulet,
    /// 「相手の場のカード1枚」（(card:10204110)）。
    /// フォロワーとアミュレット（相手のカードを選ぶときはいつもどおり、オーラ・潜伏と印を持つアミュレットを除く [rule:earth-sigil.untargetable] [rule:evidence.untargetable]）。
    EnemyBoardCard,
    /// 「場のフォロワー1枚」（(card:10201310)）：両方の側のフォロワー。アミュレットは選ばない（`BoardCard` との違い）。
    /// 相手の側はオーラ・潜伏を除く。
    BoardFollower,
    /// 相手の場の超進化済みのフォロワー1枚（(card:10261110)）。効果による超進化でも超進化済み（出来事ではなく状態で判定する）。
    EnemySuperEvolvedFollower,
    /// 「相手の場の攻撃力n以下のフォロワー1枚」（(card:10272120)）：今の攻撃力（バフとダメージを含む）。
    EnemyFollowerAtkAtMost(u8),
    /// 「自分の場の【…】を持つフォロワー1枚」（(card:10262310)）：付与されたキーワードも数える。
    AllyFollowerWithKeyword(Keywords),
}

impl ChoiceFilter {
    /// 手札かデッキのカードを選ぶ枠か（[`crate::trace::Selector::Choice`] で書けるか）。
    pub const fn picks_reserve(&self) -> bool {
        matches!(
            self,
            ChoiceFilter::AllyHandFollower
                | ChoiceFilter::AllyHandCard
                | ChoiceFilter::AllyHandSpell
                | ChoiceFilter::AllyHandSpellboost
                | ChoiceFilter::AllyHandAmulet
                | ChoiceFilter::AllyHandFollowerOfTribe { .. }
                | ChoiceFilter::FusionMaterial(_)
        )
    }
    /// 手札かデッキのカードがこのフィルターの候補になるか。
    /// [crate::trace::Selector::Choice] の判定は `Game::candidates_excluding` の手札とデッキの分と同じ規則で、選んだカード・能力の発生源を除くかは呼び出し側が決める。
    ///
    /// # Panics
    ///
    /// 中身の無い札。
    pub fn matches_reserve_card(
        &self,
        db: &crate::card::CardDb,
        card: &crate::state::ReserveCard,
    ) -> bool {
        self.try_matches_reserve_card(db, card)
            .expect("a normal board has no unseen card")
    }

    /// 控えの札が選択条件に適合するか。中身の無い札では `Unseen` を返す。
    pub(crate) fn try_matches_reserve_card(
        &self,
        db: &crate::card::CardDb,
        card: &crate::state::ReserveCard,
    ) -> Result<bool, crate::state::Unseen> {
        let (id, state) = card.seen()?;
        let def = db.get(id);
        Ok(match *self {
            ChoiceFilter::AllyHandFollower => def.kind == CardKind::Follower,
            ChoiceFilter::AllyHandCard => true,
            ChoiceFilter::AllyHandSpell => def.kind == CardKind::Spell,
            ChoiceFilter::AllyHandAmulet => def.kind == CardKind::Amulet,
            ChoiceFilter::AllyHandSpellboost => def.has_spellboost,
            ChoiceFilter::AllyHandFollowerOfTribe { tribe, max_cost } => {
                def.kind == CardKind::Follower
                    && def.tribes.matches(tribe)
                    && max_cost.is_none_or(|m| state.cost(def) <= m)
            }
            ChoiceFilter::FusionMaterial(filter) => filter.matches(def),
            // 手札もデッキも選ばない枠。新しい枠を足したらここでコンパイルが止まる。
            ChoiceFilter::EnemyFollower
            | ChoiceFilter::EnemyFollowerOrLeader
            | ChoiceFilter::OtherAllyFollower
            | ChoiceFilter::AllyFollower
            | ChoiceFilter::AllyCard
            | ChoiceFilter::BoardCard
            | ChoiceFilter::EnemyFollowerLifeAtMost(_)
            | ChoiceFilter::EnemyDamagedFollower
            | ChoiceFilter::OtherAllyUnevolvedFollower
            | ChoiceFilter::AllyFollowerNamed(_)
            | ChoiceFilter::AllyFollowerOfTribe(_)
            | ChoiceFilter::AllyFollowerOfOriginalCostAtLeast(_)
            | ChoiceFilter::OtherFollower
            | ChoiceFilter::Mode(_)
            | ChoiceFilter::EnemyBoardCard
            | ChoiceFilter::BoardFollower
            | ChoiceFilter::EnemySuperEvolvedFollower
            | ChoiceFilter::EnemyFollowerAtkAtMost(_)
            | ChoiceFilter::AllyFollowerWithKeyword(_) => false,
        })
    }
}

/// カードの【信仰】（信仰値の初期値と、増える条件）。印刷された性質なのでカードのスクリプトに書く。
/// カードと一緒に見せる文面は公式サイトのデータ（`specific_effect_card_info` の type 4）から来る。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FaithDef {
    pub start: u32,
    pub gain: FaithGain,
}

/// 【信仰】の値を1上げるもの [rule:faith.increase]。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FaithGain {
    /// 【モード】を選ぶカードをプレイしたとき（いくつ選んでも+1）。
    ModePlay,
    /// 持ち主のフォロワーが進化するとき。
    AllyEvolved,
    /// 【エンハンス】でカードをプレイしたとき。
    EnhancedPlay,
    /// 名指しのカードが自分の場に出たとき。
    CardEntered(CardId),
    /// 持ち主のアミュレットの破壊時。
    AmuletDestroyed,
}

/// カードに融合してよい手札のカード（「【融合】…」）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FusionFilter {
    /// 「（クラス・）（タイプ・）カード／アミュレット」：`None`・`Tribes::NONE` は any。
    Kind {
        kind: Option<CardKind>,
        class: Option<Class>,
        tribe: Tribes,
    },
    /// 「カードAやカードB」。
    Names(CardId, CardId),
}

/// 【モード】の能力が持てる選択肢の数の最大（行動の空間の大きさ）。
pub const MAX_MODES: usize = 4;

/// 能力の選択の枠1つの仕様。何をいくつ選ぶか。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ChoiceSpec {
    pub filter: ChoiceFilter,
    /// 選ぶ数。能力を働かせるときに計算する。
    pub count: Value,
}

/// `Target::RandomAllyWhere` がどの自分のフォロワーから選ぶか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct AllyFilter {
    /// 「他の」：元のカードを除く。
    pub other: bool,
    /// 「進化前の」。
    pub unevolved: bool,
    /// このターンにまだ攻撃していない。
    pub not_attacked: bool,
    /// 「【…】を持つ」（`Keywords::NONE` は any）。
    pub keywords: Keywords,
    /// 「元のコストn以上の」（コスト変更を参照しない） [rule:cond.original-cost]。
    pub min_original_cost: Option<u8>,
    /// 「（タイプ）・フォロワー」（`Tribes::NONE` は any）。
    pub tribe: Tribes,
}

/// 効果の段が働く相手。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    /// 能力の選択の枠 `n` で選んだものすべて。
    Chosen(usize),
    /// 能力のすべての選択の枠で選んだ場のカードすべて（(card:10151310)）。1段で同時に働く [rule:lastword.destroyed-order]。
    /// 手札の選択には使わない（記録の当て先を持たない）。
    AllChosen,
    /// 能力を持つカード（これ）。
    This,
    /// 今の段のまとまりが出したユニット（「それ」）：1つの文（【モード】なら1つの選択肢）の段のうち、まだ読まれていないもの。
    /// まとまりを読む段はまとまりを終わらせず、次に出す段が新しいまとまりを始める [rule:referent.same-sentence]。
    Summoned,
    EnemyFollowers,
    /// 相手の場にいるフォロワーから無作為にn枚：段が解決するときに引く、生きている相手のフォロワーn枚（重複なし）。
    /// オーラと潜伏は守らない [rule:random.distinct]。
    RandomEnemyFollowers(u8),
    /// 相手の場のフォロワーのうち、選択の枠 `slot` が選んだものを除いたn枚をランダムに選ぶ。
    /// 枚数と重複の扱いは `RandomEnemyFollowers` と同じ。
    RandomEnemyFollowersNotChosen(usize, u8),
    /// 自分の場にいるフォロワーから無作為にn枚（場にいればこれも含む）。
    RandomAllyFollowers(u8),
    /// 自分の場の超進化済みのフォロワーから無作為にn枚（これも含む）。
    RandomAllySuperEvolved(u8),
    /// 自分の場のフォロワー全部（これも含む）。
    AllyFollowers,
    /// 自分の場の別のフォロワー全部。
    OtherAllyFollowers,
    /// 自分の場にいる進化前のフォロワー全部（これも含む）。
    AllyUnevolvedFollowers,
    /// 「自分の場の他の（クラス）・フォロワーすべて」（これは除く）。
    OtherAllyFollowersOfClass(Class),
    /// 「自分の場の指定タイプのフォロワーすべて」（これも含む）。
    AllyFollowersOfTribe(Tribes),
    /// 「自分の場のカードXすべて」。カードXの場の生きているユニット、古い順。
    AllyNamed(CardId),
    /// 場のフォロワーすべて（両方の側、これも含む）。
    AllFollowers,
    /// 「場の（タイプ）でないフォロワーすべて」（両方の側） [rule:choose.non-type-all-both-sides]。
    AllFollowersNotOfTribe(Tribes),
    /// 場の別のフォロワー全部（両方の側、これは除く）。
    OtherFollowers,
    /// 「場のアミュレットすべて」（両方の側）。
    AllAmulets,
    /// 場に出たときの見張りを働かせたフォロワー（「それ」）。
    Entering,
    /// 今の段のまとまりが加えた・引いた手札のカード（「…を引く。それのコストを…」の「それ」）。
    /// まとまりの終わり方は `Summoned` と同じ [rule:referent.same-sentence]。`Value::AddedCost` は能力全体を合計する。
    Added,
    /// 効果の元のカードに紐づく信仰 [rule:faith.linked]。`Game::faith_of` で引く。
    LinkedFaith,
    /// 同じ発動（能力の働かせ方）の、この能力より前の能力が加えた・引いた手札のカード。発動をまたがない。
    /// (card:10514110) の【超進化時】の「それ」が、同じ超進化の【進化時】で加えたコピーを指す [rule:referent.evolve-and-super]。
    /// 同じ能力の中の「それ」は `Added`。
    AddedThisActivation,
    /// 「交戦相手」：これが攻撃しているフォロワー（【攻撃時】の能力の中で）。
    Engaged,
    /// 場で体力が最大のフォロワー全部：両方の場の生きているフォロワーのうち、今の体力が場で最大のもの（同点はすべて） [rule:damage.highest-life-followers]。
    MaxLifeFollowers,
    /// 体力が最大のリーダー全部：今の体力が大きい方のリーダー（同じなら両方 [rule:damage.highest-life-leaders]）。
    MaxLifeLeaders,
    /// 相手の場で攻撃力が最大のフォロワーから無作為にn枚：今の攻撃力が最大の、生きている相手のフォロワーから無作為にn枚（重複なし） [rule:random.highest-attack]。
    RandomEnemyMaxAtk(u8),
    /// 両方の場で攻撃力が最大のフォロワーから無作為にn枚。今の攻撃力で比べる [rule:random.highest-attack-both]。
    RandomMaxAtkFollowers(u8),
    /// 相手の場の【…】持ちのフォロワーから無作為にn枚。
    RandomEnemyFollowersWith(Keywords, u8),
    /// 相手の手札のフォロワー全部（手札のカード。バフは手札での攻撃力・体力を変える）。
    EnemyHandFollowers,
    /// 自分の手札のフォロワー全部（手札のカード）。
    AllyHandFollowers,
    /// 「相手の場の体力nのフォロワーすべて」（今の体力 == n）。
    EnemyFollowersWithLife(i32),
    /// 相手の場の体力の減っているフォロワー全部（今の体力 < 最大の体力 [rule:damage.damaged-follower]）。
    EnemyDamagedFollowers,
    /// 「相手の場の体力n以下のフォロワーすべて」。
    EnemyFollowersLifeAtMost(u8),
    /// 自分の場のアミュレット全部。
    AllyAmulets,
    /// 「自分の場の（タイプ）・アミュレットすべて」（(card:11053310)）：自分の場の、そのタイプを持つアミュレット全部（証拠はタイプ21）。
    AllyAmuletsOfTribe(Tribes),
    /// 「自分の場のカードXからランダムn枚」。
    RandomAllyNamed(CardId, u8),
    /// 「自分の場の（条件）フォロワーからランダムn枚」。
    RandomAllyWhere(AllyFilter, u8),
    /// 場の別のフォロワーから無作為にn枚（両方の側）。
    RandomOtherFollowers(u8),
    /// 自分の場にいる【ラストワード】持ちのカードから無作為にn枚（`Cond::OwnLastWordsCard` を参照）。
    RandomAllyWithLastWords(u8),
    /// 「自分の手札の（クラス）・カードすべて」。
    AllyHandCardsOfClass(Class),
    /// 「自分の手札の（タイプ）・スペルすべて」（マナリア・スペル。(card:10833110) の【進化時】）。
    /// `Tribes::NONE` は手札のスペルすべて。
    AllyHandSpellsOfTribe(Tribes),
    /// 「自分の手札すべて」。
    AllyHandCards,
    /// 同じ能力の前の段で `Effect::Remember` が覚えたもの（ランダムに選んだ後の「それ」）。
    Remembered,
    EnemyLeader,
    OwnLeader,
    /// 「リーダーすべて」。
    AllLeaders,
    /// 体力が最小のリーダー全部（同じなら両方） [rule:damage.lowest-life-leaders]。
    MinLifeLeaders,
    /// 自分の場の別のカード全部（(card:10371110)・(card:10373110)・(card:10374110)）。
    /// 解決中のカードを除いた、持ち主のフォロワーとアミュレット（古い順）。
    OtherAllyCards,
    /// 「相手の手札すべて」（(card:90044310)）：相手の手札のすべてのカード、左から。
    EnemyHandCards,
    /// 相手の場で交戦相手ではないフォロワーから無作為にn枚（(card:10263110)）：交戦相手のフォロワー（`Target::Engaged`）を除く。
    /// 交戦相手がいなければ、相手のどのフォロワーからも [rule:random.not-engaged]。
    RandomEnemyFollowersExceptEngaged(u8),
    /// 相手の場で攻撃力がn以下のフォロワーから無作為にX枚（(card:10364112)）：Xは2つ目の値（解決中の能力のX）。
    /// 今の攻撃力で判定する。
    RandomEnemyFollowersAtkAtMost(u8, Value),
    /// 「自分の手札の指定タイプのフォロワーすべて」（(card:10172130)）：`AllyHandSpellsOfTribe` のフォロワー版（`Tribes::NONE` は any）。
    AllyHandFollowersOfTribe(Tribes),
    /// 相手の場の、それと同名のフォロワー全部（(card:10334110)）。
    /// 同じ働かせ方の前の能力が選んだカードと同名の、生きている相手のフォロワー [fact:card-id.same-name]。
    /// 【超進化時】の「それ」が【進化時】で選んだものを指す [rule:referent.evolve-and-super]。
    EnemySameNameAsChosen,
    /// 相手の場のフォロワー全部と相手プレイヤーのリーダー：フォロワーと相手のリーダーが1つの段で同じ効果を受ける（`Effect::Damage`：「…にXダメージ」） [rule:damage.followers-and-leader] か、
    /// 割りふりの余りを受ける（`Effect::SplitDamage`）。
    /// (card:10363210)・(card:10364122)・(card:90024310) がこの形 [rule:damage.distribute-with-leader]。
    EnemyFollowersAndLeader,
    /// 相手の場のフォロワー全部とリーダー全部（(card:10852120)）：相手のフォロワーと両方のリーダーが1つの段で効果を受ける [rule:damage.followers-and-all-leaders]。
    EnemyFollowersAndAllLeaders,
    /// 自分の場のフォロワー全部と自分のリーダー（(card:10402110)、(card:10404112)、(card:10411110)）。
    /// 1つの段で回復する [rule:damage.heal-followers-and-leader]。
    AllyFollowersAndLeader,
    /// 「自分の手札の（条件）・カードすべて」（(card:10114120)）。
    /// フィルターに適合する手札のすべてのカード（`CardFilter` を持つ `Target::AllyHandCards`）。ほかの手札の対象と同じく手札のカードの id。
    AllyHandCardsMatching(CardFilter),
    /// 「自分の手札の（条件）・カードからランダムn枚」（(card:10334120)）。
    /// フィルターに適合する手札のカードからn枚（重複なし）、段が解決するときに `Game` の乱数で引く。
    RandomAllyHandCardsMatching(CardFilter, u8),
    /// 「自分の場の（クラス）・フォロワー左から1枚」（(card:10423310)）：最も古いもの。
    LeftmostAllyFollowerOfClass(Class),
    /// 場の古い順の先頭n枚を対象にする（(card:11043310)）。
    LeftmostAllyFollowers(u8),
}

/// 「進化／超進化」（効果が与えられる2つの進化）。「超進化するのではなく進化する」はこの型の積で書ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EvolveKind {
    Evolve,
    SuperEvolve,
}

impl EvolveKind {
    pub const fn is_super(self) -> bool {
        matches!(self, EvolveKind::SuperEvolve)
    }
}

/// 能力の選択肢からランダムに選んだ結果を、誰が知るか [rule:visible.random-option] [rule:visible.random-option-hidden]。
///
/// 見え方はカードで決まり、効果文からは読めないので、スクリプトが選ぶ。既定値は無い。`RandomOptions` が使う。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OptionReveal {
    /// 選んだ結果がどれも見えるか、働いた能力を示す表示（詳細のグレーアウト）がある。両者が知る。
    Both,
    /// 結果の見えない選択肢を持ち、働いた能力を示す表示も無い。持ち主だけが知る。
    Owner,
}

/// 付与の期限。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Until {
    /// 永続。
    Permanent,
    /// このターンの終了まで。
    EndOfTurn,
    /// 相手のターン終了まで。付与したプレイヤーと付与時の手番から期限を決める [rule:grant.until-opponent-turn-end]。
    OpponentTurnEnd,
}

impl Until {
    /// 期限の席。永続なら `None` [rule:grant.expiry-seat]。
    /// `active` は変更が働いたときの手番の席、`owner` は効果の持ち主の席。
    /// 「ターン終了まで」は手番の席、「相手のターン終了まで」は持ち主から見た相手の席を返す。
    /// 期限つきの変更が働くときは手番の席が必要。無ければ `debug_assert!` で落ちる。
    pub fn expiry_seat(self, active: Option<Seat>, owner: Seat) -> Option<Seat> {
        match self {
            Until::Permanent => None,
            Until::EndOfTurn => {
                debug_assert!(
                    active.is_some(),
                    "an until-turn-end change worked without a turn seat"
                );
                active
            }
            Until::OpponentTurnEnd => {
                debug_assert!(
                    active.is_some(),
                    "an until-opponent-turn-end change worked without a turn seat"
                );
                Some(owner.other())
            }
        }
    }
}

/// 印刷または付与で持つ常時の書き換え。結果の重ね方は `Rewrite::stacking` が表す。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rewrite {
    /// 1ターンにn回攻撃できる（2か3）。
    AttacksPerTurn(u8),
    /// フォロワーもリーダーも攻撃できない。
    CannotAttack,
    /// 持ち主が【覚醒】状態でない間は攻撃できない [rule:keyword.cannot-attack-without-overflow]。
    CannotAttackWithoutOverflow,
    /// 【守護】を無視して攻撃できる。
    IgnoreWard,
    /// 能力によって破壊できない。
    IndestructibleByAbilities,
    /// 受ける `at_least` 以上のダメージを `to` にする。
    DamageCap { at_least: u8, to: u8 },
    /// 受けるダメージを+nする（重なる） [rule:damage.taken-plus-one-stacks]。
    DamageTakenPlus(u8),
    /// 相手は能力でこれしか選べない。
    ChoiceLock,
    /// 場を離れるとき、行き先を消滅に置き換える [rule:leave.ghost] [rule:leave.ghost-bounce]。
    BanishOnLeave,
    /// プレイの合法手から除く。融合の可否には影響しない。
    Unplayable,
    /// クレストの持ち主側のフォロワーは【ファンファーレ】と【エンハンス】が働かない [rule:play.fanfare-enhance-suppressed]。
    SuppressFollowerFanfare,
    /// 【モード】の選択数がn増える 《カードQ&A:10354110》。
    ModeCountPlus(u8),
}

/// `Keywords` の場の印では表せない書き換え。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NotAFieldMark;

/// 同種の書き換えが重なったときの結果の合わせ方。期限や保持方法は決めない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stacking {
    /// いくつ重なっても単独の場合と結果は同じ。
    Once,
    /// 値を足す。
    Add,
    /// 最大値を使う。
    Max,
}

impl Rewrite {
    /// ユニットが持つ場の印に変換する。
    /// 場の印にしない書き換えは `Ok(None)`、印で表せない値は `Err(NotAFieldMark)`。
    pub const fn field_keyword(self) -> Result<Option<Keywords>, NotAFieldMark> {
        Ok(Some(match self {
            Rewrite::AttacksPerTurn(2) => Keywords::DOUBLE_ATTACK,
            Rewrite::AttacksPerTurn(3) => Keywords::TRIPLE_ATTACK,
            Rewrite::AttacksPerTurn(_) => return Err(NotAFieldMark),
            Rewrite::CannotAttack => Keywords::CANNOT_ATTACK,
            Rewrite::CannotAttackWithoutOverflow => Keywords::CANNOT_ATTACK_WITHOUT_OVERFLOW,
            Rewrite::IgnoreWard => Keywords::IGNORE_WARD,
            Rewrite::IndestructibleByAbilities => Keywords::INDESTRUCTIBLE,
            Rewrite::DamageCap { at_least: 4, to: 3 } => Keywords::DAMAGE_CAP_3,
            Rewrite::DamageCap { .. } | Rewrite::DamageTakenPlus(_) => {
                return Err(NotAFieldMark);
            }
            Rewrite::ChoiceLock => Keywords::CHOICE_LOCK,
            Rewrite::BanishOnLeave => Keywords::BANISH_ON_LEAVE,
            Rewrite::Unplayable | Rewrite::SuppressFollowerFanfare | Rewrite::ModeCountPlus(_) => {
                return Ok(None);
            }
        }))
    }

    /// 同種の書き換えが重なったときの結果の合わせ方を返す。
    pub const fn stacking(self) -> Stacking {
        match self {
            Rewrite::DamageTakenPlus(_) | Rewrite::ModeCountPlus(_) => Stacking::Add,
            Rewrite::AttacksPerTurn(_) => Stacking::Max,
            Rewrite::CannotAttack
            | Rewrite::CannotAttackWithoutOverflow
            | Rewrite::IgnoreWard
            | Rewrite::IndestructibleByAbilities
            | Rewrite::DamageCap { .. }
            | Rewrite::ChoiceLock
            | Rewrite::BanishOnLeave
            | Rewrite::Unplayable
            | Rewrite::SuppressFollowerFanfare => Stacking::Once,
        }
    }
}

/// 付与するキーワード・書き換えとその期限。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Gift {
    pub keywords: Keywords,
    /// 文面の順に並べた書き換え。
    pub rewrites: Vec<Rewrite>,
    pub until: Until,
}

impl From<Keywords> for Gift {
    fn from(keywords: Keywords) -> Self {
        Self {
            keywords,
            rewrites: Vec::new(),
            until: Until::Permanent,
        }
    }
}

impl From<Rewrite> for Gift {
    fn from(rewrite: Rewrite) -> Self {
        Self {
            keywords: Keywords::NONE,
            rewrites: vec![rewrite],
            until: Until::Permanent,
        }
    }
}

/// `.and` で付与に足すキーワードか書き換え。追加する項目は期限を持たず、`Gift` の期限が付与全体にかかる。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GiftItem {
    keywords: Keywords,
    rewrites: Vec<Rewrite>,
}

impl From<Keywords> for GiftItem {
    fn from(keywords: Keywords) -> Self {
        Self {
            keywords,
            rewrites: Vec::new(),
        }
    }
}

impl From<Rewrite> for GiftItem {
    fn from(rewrite: Rewrite) -> Self {
        Self {
            keywords: Keywords::NONE,
            rewrites: vec![rewrite],
        }
    }
}

impl Gift {
    /// 付与の期限を変える。
    #[must_use]
    pub fn until(self, until: Until) -> Self {
        Self { until, ..self }
    }

    /// 期限は左辺のまま。キーワードは和を取り、書き換えは右辺の分を末尾に加える。
    #[must_use]
    pub fn and(self, what: impl Into<GiftItem>) -> Self {
        let item = what.into();
        let mut rewrites = self.rewrites;
        rewrites.extend(item.rewrites);
        Self {
            keywords: self.keywords.union(item.keywords),
            rewrites,
            until: self.until,
        }
    }
}

// `Keywords` から付与用の `Gift` を作るメソッド。
impl Keywords {
    /// 付与の期限を付ける。
    #[must_use]
    pub fn until(self, until: Until) -> Gift {
        Gift::from(self).until(until)
    }

    /// このキーワードに別のキーワードか書き換えを加えて `Gift` を作る。
    #[must_use]
    pub fn and(self, what: impl Into<GiftItem>) -> Gift {
        Gift::from(self).and(what)
    }
}

impl Rewrite {
    /// 付与の期限を付ける。
    #[must_use]
    pub fn until(self, until: Until) -> Gift {
        Gift::from(self).until(until)
    }

    /// この書き換えにキーワードか別の書き換えを加えて `Gift` を作る。
    #[must_use]
    pub fn and(self, what: impl Into<GiftItem>) -> Gift {
        Gift::from(self).and(what)
    }
}

/// 付与の対象の区分。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GrantReceiver {
    /// 場のフォロワー・アミュレット。
    Field,
    /// 場のアミュレットだけ。
    FieldAmulets,
    /// 手札・デッキのカード。
    Reserve,
    /// リーダー。
    Leader,
    /// フォロワーとリーダーの両方。付与の写し先は未定義。
    Mixed,
    /// 効果の元のカードに紐づく信仰。
    Faith,
}

/// 付与を盤面の状態に反映するための形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GrantShape {
    /// 場のユニットのキーワードの印。
    FieldKeywords(Keywords),
    /// 手札・デッキのカードのキーワードの印。
    ReserveKeywords(Keywords),
    /// リーダーの【バリア】 [rule:damage.leader-barrier]。
    LeaderBarrier,
    /// リーダーが受ける1以上のダメージを期限つきで無効にする [rule:damage.leader-zero-shield]。
    LeaderShield,
    /// リーダーが受けるダメージに足す値。
    LeaderDamageTakenPlus(u8),
    /// 信仰に付与する永続の書き換え。
    FaithRewrites,
}

impl Target {
    /// 付与の対象の区分。`Chosen` や `Remembered` などは場の対象に分類する。
    pub fn grant_receiver(&self) -> GrantReceiver {
        match self {
            Target::OwnLeader
            | Target::EnemyLeader
            | Target::AllLeaders
            | Target::MaxLifeLeaders
            | Target::MinLifeLeaders => GrantReceiver::Leader,
            Target::EnemyFollowersAndLeader
            | Target::EnemyFollowersAndAllLeaders
            | Target::AllyFollowersAndLeader => GrantReceiver::Mixed,
            Target::AllAmulets | Target::AllyAmulets | Target::AllyAmuletsOfTribe(_) => {
                GrantReceiver::FieldAmulets
            }
            Target::Added
            | Target::AddedThisActivation
            | Target::AllyHandCards
            | Target::AllyHandCardsMatching(_)
            | Target::AllyHandCardsOfClass(_)
            | Target::AllyHandFollowers
            | Target::AllyHandFollowersOfTribe(_)
            | Target::AllyHandSpellsOfTribe(_)
            | Target::EnemyHandCards
            | Target::EnemyHandFollowers
            | Target::RandomAllyHandCardsMatching(..) => GrantReceiver::Reserve,
            Target::LinkedFaith => GrantReceiver::Faith,
            Target::Chosen(_)
            | Target::AllChosen
            | Target::This
            | Target::Summoned
            | Target::EnemyFollowers
            | Target::RandomEnemyFollowers(_)
            | Target::RandomEnemyFollowersNotChosen(..)
            | Target::RandomAllyFollowers(_)
            | Target::RandomAllySuperEvolved(_)
            | Target::AllyFollowers
            | Target::OtherAllyFollowers
            | Target::AllyUnevolvedFollowers
            | Target::OtherAllyFollowersOfClass(_)
            | Target::AllyFollowersOfTribe(_)
            | Target::AllyNamed(_)
            | Target::AllFollowers
            | Target::AllFollowersNotOfTribe(_)
            | Target::OtherFollowers
            | Target::Entering
            | Target::Engaged
            | Target::MaxLifeFollowers
            | Target::RandomEnemyMaxAtk(_)
            | Target::RandomMaxAtkFollowers(_)
            | Target::RandomEnemyFollowersWith(..)
            | Target::EnemyFollowersWithLife(_)
            | Target::EnemyDamagedFollowers
            | Target::EnemyFollowersLifeAtMost(_)
            | Target::RandomAllyNamed(..)
            | Target::RandomAllyWhere(..)
            | Target::RandomOtherFollowers(_)
            | Target::RandomAllyWithLastWords(_)
            | Target::Remembered
            | Target::OtherAllyCards
            | Target::RandomEnemyFollowersExceptEngaged(_)
            | Target::RandomEnemyFollowersAtkAtMost(..)
            | Target::EnemySameNameAsChosen
            | Target::LeftmostAllyFollowerOfClass(_)
            | Target::LeftmostAllyFollowers(_) => GrantReceiver::Field,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Effect {
    Seq(Vec<Effect>),
    /// 「…なら、X。」は、条件が成り立てば中の効果を働かせる。成り立たなければ何もしない。
    If(Cond, Box<Effect>),
    /// 「…なら、X。そうでないなら、Y。」／「X。【…】XではなくY。」の形。答えが2つある1つの文。
    /// 条件は段の始まりで1度だけ読み、1つの支流だけが働く。
    /// `Seq([If(c, X), If(Not(c), Y)])` はXの後に2つ目の条件を読むので、Xが副作用で条件(c)を変えるとYも働いてしまう（そこが違う）。
    /// 文面が1つの条件に2つの答えを持つ所に書く（アーティファクトの変身の表、(card:10424120) など）。
    IfElse(Cond, Box<Effect>, Box<Effect>),
    /// 「その後、」に続く効果。中の条件は効果が働くときに判定する [rule:resolve.afterwards]。
    /// ターン終了時の能力でも、ターン終了を押した時点では判定しない [rule:turn-end.settled]。
    /// 手札の枠が黄色に光るかを判定するときも、中の条件は数えない [fact:screen.card-frames]。
    Afterwards(Box<Effect>),
    Damage(Target, Value),
    /// 対象の全部にX点を割りふる：対象を場の並び（古い順）に、それぞれ今の体力まで与え、残りを最後のものに与える [rule:damage.distribute]。
    /// 対象が無ければ何もしない。
    /// 対象にリーダーを含む形（`Target::EnemyFollowersAndLeader`）では、残りはリーダーへ [rule:damage.distribute-with-leader]。
    SplitDamage(Target, Value),
    /// +攻撃力／+体力（体力は最大値も上げる）。
    Buff(Target, i32, i32),
    /// 値を段の始まりで1度だけ計算する `Buff`（「これは+X/+Xする」）。
    BuffX(Target, Value, Value),
    /// 手札のカードの攻撃力と体力を交換する（手札での増減を含めた今の値どうし）。
    /// 場のユニットには働かない（この文面は手札で働く能力だけが持つ）。
    SwapStats(Target),
    /// `Target` が指す対象に `Gift` のキーワードと書き換えを与える。
    /// 公式のキーワードは `keywords`、常時の書き換えは `rewrites` に書く。
    /// `Effect::grant_shape` が対象の区分に応じて保持用の表現に変換する。
    /// 期限なしで付与した印は期限つきの管理から外す [rule:grant.until-end-keeps-own] [rule:grant.until-opponent-turn-end-own]。
    /// 手札・デッキのカードはプレイされるまでキーワードを保つ [rule:grant.hand-keyword]。
    Grant(Target, Gift),
    Heal(Target, Value),
    /// 「〜を上限まで回復」。
    HealToFull(Target),
    /// 「…n枚」の `card` を持ち主の場に出す。
    /// nを `Value` にするのは、「n枚ではなくm枚」という文面を、条件を1度だけ読む1つの段（`Value::when`）にするため。
    /// 段の始まりで1度だけ読む（0以下なら何もしない）。
    Summon(CardId, Value),
    /// 「…n枚」の `card` を相手の場に出す（枚数 `Value` については `Summon` と同じ）。
    SummonForOpponent(CardId, Value),
    /// 「…n枚を自分の手札に加える」（枚数 `Value` については `Summon` と同じ）。
    AddToHand(CardId, Value),
    /// 「…n枚を引く」：n枚を引く。デッキが空ならゲームが終わり（相手プレイヤーの勝ち）、引くのも止まる。
    /// nを `Value` にするのは、「X枚を引く」や「n枚を引くのではなくm枚を引く」のとき、段の始まりで枚数を1度だけ決定できるようにするため（0以下なら何もしない）。
    Draw(Value),
    /// フィルターに適合するデッキのカードをn枚まで引く（条件に合うカードを集まりから一様に選ぶ）。
    /// デッキが足りなくても負けない [rule:draw.conditional-none]。
    DrawFiltered(CardFilter, u8),
    RaiseMaxPp(u8),
    /// 「自分のPPをn回復」：PPの最大値まで [rule:zones.pp-recover-cap]。回復値 `Value` については `Draw` と同じ。
    RecoverPp(Value),
    /// 「〜は（超）進化する」：対象ごとに古い順に、効果による進化（EP・SEPを使わず、【進化時】・【超進化時】は働かない [rule:evolve.by-effect-free]）。
    /// 「これは進化する」は `EvolveTargets(This, EvolveKind::Evolve)`、「これは超進化する」は `EvolveTargets(This, EvolveKind::SuperEvolve)`（同じ1つの形）。
    EvolveTargets(Target, EvolveKind),
    /// 「破壊」：ラストワードが働く。超進化したユニットは自分のターンには破壊されない。
    /// 解決中のカードがクレストなら、リーダーエリアから取り除く（墓場は増えない） [rule:crest.destroyed-no-graveyard]。
    Destroy(Target),
    /// 「消滅」：ラストワード無しで、墓場にも行かずに取り除く [rule:leave.banish]。
    Banish(Target),
    /// 手札のコストが最小のカードから1枚を乱数で消滅させる（(card:90061140)）：今のコストが最小の手札のカードから1枚を乱数で選び、消滅させる [rule:leave.banish-hand]。
    /// 手札が無ければ何もしない。
    BanishCheapestHandCard,
    /// 「…をn回行う」。中の効果をn回働かせ、ランダムの対象を選び直す [rule:random.repeat-redraw]。
    Repeat(u8, Box<Effect>),
    /// 「…をX回行う」：Xを段の始まりで1度だけ計算する `Repeat`（負なら0）。文面の「X枚を引く」はこれではなく `Draw(X)`。
    RepeatX(Value, Box<Effect>),
    /// 【モード】の選択肢。能力の `ChoiceFilter::Mode` の枠で選んだ選択肢ごとに、文面の順に働かせる [rule:mode.text-order]。
    /// 選択肢の中で対象を選んではいけない。
    Modes(Vec<Effect>),
    /// 「それを捨てる」：選択の枠 `n` で選んだ手札のカードを左から捨てる。
    /// 何も選んでいなければ何もしない（ファンファーレはそれでもプレイできる） [rule:discard.fanfare-noop]。
    Discard(usize),
    /// 自分の手札を全部捨てる。
    DiscardHand,
    /// 「…を手札に戻す」：場のユニットを新しいカードとして持ち主の手札に戻す。
    /// 手札が埋まっていれば、ラストワード無しで墓場に送る [rule:bounce.new-card] [rule:zones.hand-limit]。
    ReturnToHand(Target),
    /// 選択の枠 `n` で選んだ手札のカードの「それを自分の場に出す」（プレイではない：【ファンファーレ】も【コンボ】も無い。場に出たときの能力は働く）。
    /// 場が埋まっていれば手札に残る [rule:enter.fanfare-play-only] [rule:zones.board-overflow-kept]。
    PutFromHand(usize),
    /// 「その中の…すべてを自分の場に出す」：`target` の手札のカードのうち `filter` に適合するものを、手札の左から自分の場に出す（プレイではない [rule:enter.fanfare-play-only]）。
    /// 場が埋まっていれば残りは手札に残る [rule:zones.board-overflow-kept]。引いたカードが燃えたときは対象に無い [rule:draw.summon-drawn]。
    PutOnBoard(Target, CardFilter),
    /// 選択の枠 `n` で選んだ手札のカードの「それをデッキに戻す」。
    /// 何も選んでいなければ何もしない（ファンファーレはそれでも出せる） [rule:hand-to-deck.choose]。
    HandToDeck(usize),
    /// 能力を順に1つずつ働かせる。ユニットもクレストも次の番号を `seq_step` に記録する。
    /// 最後の番号の後は（1）へ戻る [rule:amulet.sequential] [rule:amulet.sequential-end] [rule:crest.sequential]。
    InTurn(Vec<Effect>),
    /// まだ働いていない選択肢のうち最初の能力を働かせる（(card:11033312)）。
    /// 働いた選択肢はユニット・クレストの `options_used` に記録する。
    /// クレストもフォロワーも、すべての選択肢が働いた後は何もしない [rule:crest.sequential] [rule:mode.sequential-unused]。
    NextUnusedOption(Vec<Effect>),
    /// 「自分の手札左からn枚のコピー1枚ずつを（非公開で）自分の手札に加える」 [rule:copy.hand-left]。
    CopyHandLeft(u8),
    /// 相手の手札から無作為にn枚を選び、そのコピーを1枚ずつ、公開せずに自分の手札へ加える（重複なし。コピーは元の変化を持つ。`Target::Added` が「それ」 [rule:copy.enemy-hand-random]）。
    CopyEnemyHand(u8),
    /// 相手のデッキのカードからn枚をランダムに選び、そのコピーを1枚ずつ、公開せずに自分の手札へ加える（重複なしのデッキのカード。相手のデッキは変わらない [rule:copy.enemy-deck-random]）。
    CopyEnemyDeck(u8),
    /// 「自分のデッキの（条件）からランダムn枚（`distinct`：n種類）を自分の場に出す」：プレイではない（【ファンファーレ】は無い）。
    /// `Target::Summoned` が「それ」。場が埋まれば残りはデッキに残る [rule:zones.board-overflow-kept]。
    SummonFromDeck {
        filter: CardFilter,
        count: u8,
        distinct: bool,
    },
    /// 「ターン終了まで、+n/+0する」（場のユニットだけ）。
    BuffUntilEndOfTurn(Target, i32),
    /// 「〜を失う」。
    Lose(Target, Keywords),
    /// 「それは能力すべてを失う」（場のユニット）：印刷された能力が働かなくなり、キーワードと付与された能力を失う。
    /// ステータスの変化は残り、後からの付与は働く [rule:silence.scope] [rule:silence.keeps-buffs] [rule:silence.later-grants]。
    LoseAbilities(Target),
    /// 「それは…に変身する」（場のユニット）。ユニットは場を離れずに、場の同じ位置で新しいカードになる（ラストワードも「場に出たとき」も無い）。
    /// ダメージ、効果、このターンの攻撃は引き継がない [rule:transform.state-not-kept] [rule:transform.not-leave]。
    Transform(Target, CardId),
    /// これのカウントを±nする（カウントダウンの無いユニットは変わらない。0になれば破壊される）。
    /// これを-XカウントするためにXを `Value` にしている（(card:10362210)・(card:10363210) の【アクト】、X = クレストの数）。
    AddCountdown(Value),
    /// 「…のカウントを±nする」（カウントダウンの無いユニットは変わらない。0になれば破壊される）。
    AddCountdownTo(Target, i8),
    /// 「それのコストをnにする」（手札のカード）。
    SetCost(Target, u8),
    /// 「それのコストを±nする」（手札のカード。中の値は負になってよく、見せるのと払うのは0 [rule:cost.negative]）。
    ModifyCost(Target, i8),
    /// ターンが終わるまで、そのコストを±nする（手札のカード。変化は `SetCostUntilEndOfTurn` と同じくそのターンで終わる。`ReserveState::cost` を参照）。
    /// 受けるたびに重なる。
    ModifyCostUntilEndOfTurn(Target, i8),
    /// ターンが終わるまで、そのコストをnにする（手札のカード。`ReserveState::cost` を参照 [rule:cost.temp-set-then-mod]）。
    SetCostUntilEndOfTurn(Target, u8),
    /// 自分のデッキのカードのコストを全部半分にする（`Player::deck_cost_halvings`） [rule:cost.halve-deck]。
    HalveDeckCosts,
    /// 「それは「…」を持つ」：ユニット（か、それを場に持ち込む手札のカード。(card:10272310)）が、このカードのn番の能力を自分のテキストとして得る。
    /// 場で働くテキストは固有の誘発条件を持つ。【ラストワード】は `Trigger::last_words()`、ターン終了時は `Event::TurnEnd` の見張り。
    /// このカード自身では働かず、その中の「自分」「これ」は受け取ったカードから読む [rule:text.works-as-holder]。
    GrantText(Target, u8),
    /// ラストワードを失う効果。
    /// 印刷されたものと付与されたラストワード（場のユニットと手札のカード。手札のカードはプレイしても失ったまま [rule:grant.lose-lastword]）。
    LoseLastWords(Target),
    /// 「自分は（クレスト名）を持つ」（`enemy` は「相手は…を持つ」）。同じクレストを2つ持つことはない [rule:crest.no-duplicate]。
    /// クレストのカウントダウンは【カウントダウン_n】から始まる。
    GainCrest {
        crest: CardId,
        enemy: bool,
    },
    /// 「自分の（クレスト名）のカウントを±nする」（0になれば取り除かれ、ラストワードが続く）。
    AddCrestCountdown(CardId, i8),
    /// 「クレストすべてを消滅」：両方のプレイヤーのクレストが消える（ラストワードは働かない [rule:crest.banish-all]）。
    BanishAllCrests,
    /// クレストか場のユニットの、自分のターンに1回だけ働く能力：持ち主のターンごとに高々1回働き、相手のターンには働かない [rule:crest.once-per-own-turn]。
    OncePerTurn(Box<Effect>),
    /// 「自分の【コンボ】を+nする」：数そのものを上げるので、このターンの後の判定にも反映される [rule:combo.plus-one]。
    AddCombo(u8),
    /// 手札で働く能力の「これは…に変身する」。
    /// 解決時に本人が手札かデッキにあれば働く [rule:in-hand.held-at-resolve]。
    /// 新しいカードになる（新しい同一性、手札での変化は無し、このターンにもう一度融合できる [rule:fusion.again-after-transform] [rule:transform.in-hand-new]）。
    TransformThis(CardId),
    /// 「信仰値を-nして、…」。このカードに紐づく【信仰】から払って続く文を働かせる。n未満なら何も起きず、値もそのまま [rule:faith.spend]。
    /// 紐づく信仰が無ければ払わない [rule:faith.linked-absent]。
    PayFaith {
        cost: u8,
        then: Box<Effect>,
    },
    /// 「自分の信仰は「…」を持つ」：このカードに紐づく【信仰】に、このカードのn番の能力がずっと加わる。
    /// もう一度与えれば重なる [rule:faith.granted-stack]。
    /// 能力は本来のトリガーを持ったまま `AbilityHome::Faith` の印を持ち、カードからではなく信仰からだけ働く。
    /// 紐づく信仰が無ければ何もしない [rule:faith.linked-absent]。
    GrantFaith(u8),
    /// 自分のリーダーの最大体力をnにする（体力がそれより上ならそこまで下がる）。
    SetOwnLeaderMaxLife(i32),
    /// 自分の手札のカードの奥義ゲージを全部+n（`ReserveState::evolutions_seen`）。
    AddGaugeToHand(u8),
    /// このバトルで破壊された、タイプで絞った自分のフォロワーから、ランダムにn種類を選び、それぞれと同名のカードを1枚ずつ、公開せずに自分の手札へ加える。
    /// 加えるのは新しいカード（`Target::Added` [rule:count.destroyed-same-name-new]）。
    AddDestroyedCopies {
        tribe: Tribes,
        count: u8,
        distinct: bool,
    },
    /// `Target` のユニット（今解決する。ランダムに選ぶものも含む）を、同じ能力の後の段のために覚える（`Target::Remembered`）：ランダムに選んだ1枚を進化させ、そのあと+1/+1する、など。
    Remember(Target),
    /// 「自分の手札からランダムn枚をデッキに戻す」（手札が少なければその分）。
    RandomHandToDeck(u8),
    /// 自分の手札を全部デッキに戻す（`Value::ReturnedCount` に数える）。
    HandAllToDeck,
    /// 名指しのカードをn枚、自分のデッキに加える。
    AddToDeck(CardId, u8),
    /// 「カードA・カードBからランダム1枚を（相手の）場に出す」。
    SummonOneOf {
        cards: [CardId; 2],
        enemy: bool,
    },
    /// このバトルで破壊された自分のアミュレットのうち、元のコストがn以下で【ラストワード】を持つものから、ランダムにn種類を選び、それぞれと同名のカードを1枚ずつ自分の場に出す。
    /// `highest_cost`：ほかの条件が残したカードのうち、元のコストが最大のものだけを候補に残す（(card:10162130)）。
    SummonDestroyedAmulets {
        max_cost: u8,
        last_words: bool,
        count: u8,
        distinct: bool,
        highest_cost: bool,
    },
    /// 【ネクロマンス_n】。持ち主の墓場がn以上ならnを使って続く文を働かせる（選べない [rule:necromance.forced]）。足りなければ何も起きない。
    Necromancy {
        cost: u8,
        then: Box<Effect>,
    },
    /// 【リアニメイト_n】：
    /// 持ち主がこのバトルで失ったフォロワー（元のコストn以下で最大、同点はランダム、繰り返しの分だけ重く）の新しいコピーを、死者でもあるものとして出す [rule:reanimate.pick]。
    /// 場が埋まっていれば、選んだフォロワーは一度現れてすぐ消滅する [rule:zones.board-overflow-created]。
    /// `Target::Summoned` が「それ」（あふれたときは積まない）。
    Reanimate(u8),
    /// 「自分の墓場を+nする」。
    AddCemetery(u8),
    /// 「自分のEPをn回復」（始めのEPまで） [rule:zones.ep-recover-cap]。
    RecoverEp(u8),
    /// それを消滅させ、そのコピーを自分の場に出す：コピーはダメージと効果を持ち [rule:copy.inherits]、新しいカードとして持ち主の場に出る。
    /// 場が埋まっていればすぐ消滅する。
    StealCopy(Target),
    /// 付与されたラストワードの中の、これと同名のカードを1枚、自分の場に出す効果 [fact:card-id.same-name]：死んだユニットのカード。
    SummonDeadCard,
    /// 「自分の（クレスト名）を破壊」。取り除き、ラストワードが続く [rule:crest.destroy-by-effect]。
    DestroyOwnCrest(CardId),
    /// 対象はn回スペルブーストする：`Target` の手札のカードのスペルブーストの回数をn上げ、その【スペルブースト時】の能力をn回、処理待ちに積む [rule:spellboost.n-times-order]。
    Spellboost(Target, Value),
    /// このカードのXをn増やす。同じ能力の後続の段は更新後のXを読む [rule:spellboost.x-raised]。
    /// ほかのカードのXを増やす文面は無いので、対象を持たない。
    RaiseX(u8),
    /// 「自分の場の土の印を+nする」：土の印のアミュレットが自分の場にあるならその数を+nし、無ければ `token`（(card:90031210)）を場に出してその印をnにする [rule:earth-sigil.add]。
    /// 場が埋まっていて出せないときは何も起きない [rule:zones.board-overflow-created]。
    AddEarthSigils {
        token: CardId,
        count: u8,
    },
    /// 「自分の場の証拠を-nして、…」：自分の場のその種類の印の数をn減らし、0になったら破壊する（破壊なので墓場が増え、ラストワードが働く）[rule:evidence.subtract]。
    /// 印が無いかnに足りなければ何も起きず、続き（`then`）も働かない。0になったときは破壊してから続きを働かせる。
    ConsumeSigil {
        kind: SigilKind,
        count: u8,
        then: Option<Box<Effect>>,
    },
    /// 【土の秘術_n】：自分の場の土の印がn以上ならn消費して `then` を実行する。足りなければ何もしない。
    /// 選ばずに必ず消費する（選択肢にしない） [rule:earth-rite.spend] [rule:earth-rite.forced]。
    EarthRite {
        cost: u8,
        then: Box<Effect>,
    },
    /// 相手プレイヤーは自身のデッキからn枚引く（(card:10832110)）：相手のふつうのドロー。
    /// その「これを引いたとき」と「持ち主がドローしたとき」は働く [rule:draw.when-drawn-by-opponent]。
    /// デッキが空なら相手の負け。手札が埋まっていればカードは手札に加わらず墓場を増やす [rule:zones.hand-limit]。
    DrawForOpponent(u8),
    /// 相手のリーダーの最大体力を-nする（(card:10534112)）。
    /// 最大値は0で止まり、今の体力がそれより上ならそこまで下がる [rule:stats.leader-max-life] [rule:stats.leader-max-life-zero]。
    LowerEnemyLeaderMaxLife(u8),
    /// 自分の場のフォロワー全部の攻撃力と体力が2倍になる（(card:10233312) の【土の秘術_10】）。
    /// それぞれの今の攻撃力・体力と同じだけ足し、体力の分は最大値も上げる [rule:stats.double]。
    DoubleStats(Target),
    /// 「下記の能力からランダムn個の能力が働く」（(card:10532310)）：重複なしのn個の選択肢を `Game` の乱数で引き、文面の順に働かせる [rule:random.two-options]。
    /// 選んだ結果を誰が知るかは `OptionReveal` で選ぶ。見え方はカードで決まる [rule:visible.random-option] [rule:visible.random-option-hidden]。
    RandomOptions(OptionReveal, u8, Vec<Effect>),
    /// 自分の場のフォロワーが1体ずつ、自分のデッキにいるフォロワーからランダムに選んだ1枚のコピーに変身する（(card:10533310)）：フォロワーごとに別々に引く。
    /// デッキは減らず、「場に出たとき」の能力は働かない [rule:transform.deck-copy-no-decrease] [rule:transform.no-enter]。
    TransformAllToDeckFollower,
    /// 「自分のPPをn消費して、…」（(card:10934110) の【融合】したとき）：使えるPP（有効化したエクストラPPの権利を含む）がn未満なら何もしない。
    /// カードをプレイするときと同じく、今のPPが足りなければ有効化した権利を使う [rule:fusion.extra-pp-cost]。
    /// 足りなければ消費もしないので、PPが1のときの融合ではその1が残る。
    PayPp {
        cost: u8,
        then: Box<Effect>,
    },
    /// 合計が信仰値になるようランダムに分けたX/Y/Z（(card:90034330)）：解決中のカードに紐づく【信仰】の1点ずつを、X/Y/Zのどれかにランダムに割り当てる。
    /// 取り分は `Value::FaithSplit` が読む [rule:faith.random-split]。紐づく【信仰】が無いか0なら3つとも0 [rule:faith.linked-absent]。
    SplitFaith,
    /// 相手の場にいるフォロワーから無作為にX枚を破壊（(card:10811110)）。
    /// 段が解決するときに選ぶ、生きている相手のフォロワーX枚（重複なし。`Target::RandomEnemyFollowers` と同じくオーラと潜伏は守らない）。
    /// Xが0以下なら何も壊さない [rule:cond.board-difference-at-resolve]。
    DestroyRandomEnemyFollowers(Value),
    /// 自分のデッキにいるフォロワー全部に+n/+n（(card:10714112)）：この時点の持ち主のデッキのすべてのフォロワーのカードに+攻撃力／+体力。
    /// 名指しのデッキのカードへの `Effect::Buff` と同じ [rule:deck.buff-followers]（デッキのカードは `ReserveCard`）。
    /// デッキのカードは一度も引かれていない間は固有の同一性を持たないので、`Target` を通さずにデッキに直接働く。
    BuffDeckFollowers(i32, i32),
    /// 「自分のデッキから（条件）をn種類引く」（(card:10574120) の【超進化時】）。
    /// 条件に合うカードを `DrawFiltered` と同様に引く。ただし同名のカードは1枚までとし、n種類に満たなければあるだけ引く [fact:card-id.same-name]。
    /// どのドローもふつうのドロー（`Target::Added` が「それ」）。
    DrawFilteredDistinct(CardFilter, u8),
    /// 自分の手札の…を選び、そのコピーを1枚、自分の場に出す（(card:10572110)）：選択の枠nで選んだカードのコピーが新しいカードとして場に出る（元は手札に残る）。
    /// プレイではないので【ファンファーレ】は働かず、「これが場に出たとき」は働く。コピーは手札での変化を持つ [rule:hand-to-board.copy]。
    CopyChosenToBoard(usize),
    /// それと同名のカードを1枚、公開せずに自分の手札へ加える [fact:card-id.same-name]（(card:90074320)）：選択の枠nで選んだカード（場のユニット）の新しいカード。
    /// `ctx` に記録する（`Target::Added`、`Value::AddedCost`）。
    /// 手札が埋まっていれば手札に加わらず墓場を増やす [rule:count.destroyed-same-name-new]。
    AddChosenCardToHand(usize),
    /// 下記の能力のうち、まだ働いていないものから1つをランダムに選んで働かせる（(card:10574110)）：まだ働いていない選択肢を1つ `Game` の乱数で引いて働かせる。
    /// 元のカードはどれが働いたかを覚える（`Unit::options_used`・`Crest::options_used`）。
    /// すべて使えば何も起きない [rule:random.unused-option] [rule:random.unused-option-per-card]。
    /// 働いた選択肢は詳細のグレーアウトで両者に見える [rule:visible.random-option] ので、結果はいつも公開（`pick_public`）。
    RandomUnusedOption(Vec<Effect>),
    /// 相手のターンが終わるまで、そのコストを±nする（(card:90044310)）：手札のカード。
    /// 変化は相手のターンの終わりの後に終わる（`ReserveState::cost`） [rule:cost.opponent-hand-until-their-end]。
    /// 作ったターンで終わる `ModifyCostUntilEndOfTurn` とは終わる時点が違う。
    ModifyCostUntilOpponentTurnEnd(Target, i8),
    /// 自分のクレストのカウントを全部±nする（(card:90064310)）：持ち主のクレストそれぞれ（0になれば取り除かれ、ラストワードが続く）。
    /// 信仰はクレストではない。
    AddAllCrestCountdown(Value),
    /// 「それは攻撃力/体力がnになる」（(card:10113110)、(card:10132320)、(card:10364110)）。
    /// 値そのものを決めるので、「+された」ではない [rule:stat-up.plus] [rule:stat-down.set-not-minus]。
    /// `None` の側はそのまま。
    /// 攻撃力は何であっても `n` になり、体力は今の体力と最大値の両方が `n` になる [rule:stats.set-life]。
    /// ステータスの変化の後と同じく、破壊の判定が続く。
    SetStats {
        target: Target,
        atk: Option<Value>,
        life: Option<Value>,
    },
    /// 「これのコピーn枚を自分の場に出す」（(card:10333110)）。
    /// 対象それぞれの今の状態（ダメージ、ステータスの変化、付与された能力）のn枚のコピーが、このターンの新しいカードとして持ち主の場に出る [rule:copy.inherits]。
    /// プレイではないので【ファンファーレ】は働かず、「これが場に出たとき」は働く [rule:copy.self-to-board]。
    /// このターンに攻撃・アクトしたかは写さない [rule:copy.no-attack-state]。場が埋まっていればコピーはすぐ消滅する。
    /// 枚数を `Value` にするのは、「コピー2枚」を1つの段にするため（`Summon` と同じく段の始まりで1度だけ読む）。
    /// `Target::Summoned` が「それ」。
    CopyToBoard(Target, Value),
    /// 場で消滅したフォロワー（`Ctx::gone` の全体の姿）のコピーを1枚、自分の場に出す（(card:11064120)）。
    /// 消滅する直前の状態（ダメージ・ステータスの変化・付与された能力）を引き継いだ新しいカードが場に出る [rule:copy.inherits] [rule:copy.banished]。
    /// プレイではないので【ファンファーレ】は働かず、「これが場に出たとき」は働く [rule:copy.self-to-board]。場が埋まっていれば出た直後に消滅する。
    /// 消えたユニットが無ければ何もしない。
    CopyBanishedToBoard,
    /// 相手のリーダーの最大体力をnにする（(card:90004310)）：今の体力がそれより上ならそこまで下がる（`SetOwnLeaderMaxLife` と同じ読み） [rule:stats.leader-max-life]。
    SetEnemyLeaderMaxLife(i32),
    /// 「自分のデッキの（条件）カードのコストを±nする」（(card:10334120)）か「nにする」。
    /// 解決時にデッキにあるカードが対象。変更は現在のコストに働き、引いた後も残る [rule:cost.deck-mod-and-halve] [rule:cost.deck-set]。
    ModifyDeckCosts {
        filter: CardFilter,
        change: CostChange,
    },
    /// デッキ内で条件に適合し、現在のコストが最大のカードから無作為に1枚引く [rule:deck.draw-highest-cost]。
    DrawHighestCost(CardFilter),
    /// 名指しのカードをn枚、相手の手札に加える。加わったカードは両者が知る [rule:zones.hand-add-opponent]。
    AddToOpponentHand(CardId, Value),
    /// 場のカードにタイプを与える [rule:grant.tribe]。
    GrantTribes(Target, Tribes),
    /// 自分のデッキで重複するカードを、同名のカードごとに1枚だけ残して消滅させる（(card:10303210)）：残した1枚以外を消滅させる（墓場もラストワードも無い） [rule:deck.dedupe]。
    /// `Cond::DeckHighlander` と同じく同名で重複を判定する [fact:card-id.same-name]。
    /// 同名の組に状態の違いがあれば、残す1枚をランダムに選ぶ。
    /// 状態も同じなら、乱数を使わず個体IDが最小のカードを残す。
    DedupeDeck,
    /// 【直接召喚】：デッキのこのカードを場に出す。
    /// デッキで働くターン開始・終了時の能力にだけ付ける目印。`Game::direct_summon` が参照し、効果としては解決しない。
    DirectSummon,
    /// 範囲からランダム1枚にnダメージ（`Trigger` の例は(card:10404110)）。
    /// (card:10524110) も使う。フォロワーとリーダーを同じ確率で選ぶ 《カードQ&A:10404110》。
    DamageRandom {
        pool: RandomDamagePool,
        amount: i32,
    },
    /// 「自分のSEPをn回復」（始めのSEPまで） [rule:zones.sep-recover-cap]。
    RecoverSep(u8),
    /// 自分のデッキのカードのうち適合するものすべてを消滅。枚数は `Value::DeckBanishedCount`。
    BanishDeck(CardFilter),
    /// 破壊済みフォロワーの記録からランダムにn枚（`distinct`：n種類）を選び、同じカードを持ち主の場に出す（(card:10903210)）。
    /// プレイではない。
    SummonDestroyedFollowers {
        count: u8,
        distinct: bool,
    },
    /// 破壊済みフォロワーの記録のうち印刷コストが最大のものから1枚を選び、同じカードを持ち主だけが知る形でデッキに加える（(card:10901310)）。
    AddDestroyedHighestCostToDeck,
    /// 自分の手札とデッキの `from` すべてを `into` に変身させる（(card:10741310)）。
    /// カードの変化は引き継がず、同じ位置に新しいカードとして置く [rule:transform.in-hand-new]。枚数は持ち主だけが知る。
    TransformHandAndDeck {
        from: CardId,
        into: CardId,
    },
    /// 選択の枠nで選んだ手札のカードを、相手のデッキの1枚をランダムに写した種類に置き換える（(card:10602210)）。
    /// 相手のデッキは変わらない。変化はコピーせず、カードの種類だけを写す [rule:transform.in-hand-new]。
    TransformChosenToEnemyDeckCopy(usize),
    /// 解決中のカードの【ファンファーレ】の能力をもう一度実行する（(card:10604110)）。
    /// そのカードの `Trigger::Fanfare` の能力を、もう一度この段で働かせる [rule:enter.activate-again]。
    ActivateOwnFanfare,
    /// 自分のデッキを決まったカードの並びに置き換える [rule:deck.replaced]。
    ReplaceDeck(Vec<CardId>),
    /// デッキの下の死神のカードを勝利のカードに変身させる [rule:zones.deck-out]。
    TransformDeckBottomToVictory,
    /// 手札の、名指しのカードではないものをすべて捨てる。
    DiscardHandExcept(CardId),
    /// 「自分の手札の（条件）・カードすべてを捨てる」（(card:11044110)）：フィルターに適合する手札のカードを左から捨てる。
    /// 捨てた枚数は `Value::DiscardedCount`。
    DiscardHandMatching(CardFilter),
    /// 手札の条件に適合するカードを1枚だけ乱数で捨てる（(card:11042310)・(card:11043110)）。
    /// 捨てたら `then` を働かせる。
    /// 候補と、その中のどれを選んだか、捨てたカードは持ち主だけが知る [rule:discard.hidden]。
    /// 相手には手札から墓場へ1枚動いたことだけが見える。
    /// 候補が無ければ何もしない（`then` も働かない）。
    DiscardRandomHandMatching {
        filter: CardFilter,
        then: Box<Effect>,
    },
    /// 相手リーダーの最大体力を切り上げで半分にし、今の体力がそれより上ならそこまで下げる（(card:11074110)）[rule:stats.leader-max-life]。
    HalveEnemyLeaderMaxLife,
}

impl Cond {
    /// 解決中の能力の前の段がしたこと（選んだもの・捨てたもの）を読むので、能力が働く前には決められない。
    pub fn reads_resolution(&self) -> bool {
        match self {
            Cond::Chose(_) | Cond::ChoseAlly(..) | Cond::DiscardedKind(_) => true,
            Cond::Not(inner) => inner.reads_resolution(),
            Cond::HandAndDeckAtLeast(filter, _) => {
                filter.cost.as_deref().is_some_and(Value::reads_resolution)
            }
            // ほかの条件は前の段を読まない。新しい条件を足したらここでコンパイルが止まる。
            Cond::Enhanced(_)
            | Cond::Overflow
            | Cond::SuperEvolving
            | Cond::MaxPpAtLeast(_)
            | Cond::OwnLeaderLifeAtMost(_)
            | Cond::SuperEvolveTurn
            | Cond::HandSpellsAtLeast(_)
            | Cond::OwnBoardAtLeast(_)
            | Cond::OwnSuperEvolvedFollower
            | Cond::OwnEvolvedFollower
            | Cond::ThisEvolved
            | Cond::ThisCostIs(_)
            | Cond::ThisCostAtMost(_)
            | Cond::OwnLeaderDamagedThisTurn
            | Cond::AttackingFollower
            | Cond::EngagedDamaged
            | Cond::HandTopOriginalCostsExceed(_)
            | Cond::AttackedLeaderLastTurn
            | Cond::RallyAtLeast(_)
            | Cond::OwnTurn
            | Cond::GaugeAtLeast(_)
            | Cond::ComboAtLeast(_)
            | Cond::ArtifactKindsAtLeast(_)
            | Cond::OwnFollowerOriginalCostAtLeast(_)
            | Cond::FusedCostAtLeast(_)
            | Cond::FusedKindsAtLeast(_)
            | Cond::DeckHighlander
            | Cond::OwnAmuletsAtLeast(_)
            | Cond::OwnCardOriginalCostAtLeast(_)
            | Cond::OwnCardsOfOriginalCostAtLeast { .. }
            | Cond::HandSameCostAtLeast(_)
            | Cond::OwnLifeAboveEnemy
            | Cond::OwnLifeBelowEnemy
            | Cond::OwnLastWordsCard
            | Cond::XRaisedAtLeast(_)
            | Cond::EnteredThisBattleNamedAtLeast(..)
            | Cond::OwnNamedOnBoard(_)
            | Cond::BothMaxPpAtLeast(_)
            | Cond::NoAllyFollowerAttackedThisTurn
            | Cond::ThisLifeAtMost(_)
            | Cond::ThisAtkLessThanLife
            | Cond::ThisAtkGreaterThanLife
            | Cond::ActedAmuletThisTurn(_)
            | Cond::HandCountAtLeast(_)
            | Cond::ThisSuperEvolved
            | Cond::BattleEvolvesAtLeast(_)
            | Cond::PlayedOriginalCostsInclude(_)
            | Cond::OtherCardOfOriginalCostOnBoard(_)
            | Cond::DeckHighlanderAtPlay => false,
        }
    }
}

/// 能力が読む条件・値と、実行する段。[`Ability::reads`] が文面の順に並べる。
#[derive(Clone, Copy, Debug)]
pub enum AbilityRead<'a> {
    Cond(&'a Cond),
    Value(&'a Value),
    /// ここで段が働く。後に並ぶ読みは、この段の結果を見る。
    Step(&'a Effect),
}

impl Ability {
    /// この能力を処理待ちに積む時点で判定する条件を、判定結果の保存順に返す。
    /// 誘発能力（`Trigger::On`）の条件は契機の時点で決まる [rule:resolve.condition-at-event]。
    /// 支払えるかどうかは能力の番が来てから判定するので含めない [rule:resolve.payment-at-start]。
    pub(crate) fn settled(&self) -> Vec<&Cond> {
        if self.trigger.watch().is_none() {
            return Vec::new();
        }
        self.effect.settled_conds()
    }

    /// 能力が読む条件と値を、段（`AbilityRead::Step`）とともに文面の順に返す。
    /// 選択の枚数、`Effect` の値、フィルターのコストも含む。入れ子の条件と値は外側から内側の順に返す。
    pub fn reads(&self) -> Vec<AbilityRead<'_>> {
        let mut out = Vec::new();
        for ChoiceSpec { filter: _, count } in &self.choices {
            count.collect_reads(&mut out);
        }
        self.effect.collect_reads(&mut out);
        out
    }

    /// 場にいるカードの能力が、これから働きうるか。プレイしたときと融合したときの能力は、もう働かない。
    pub fn works_on_board(&self) -> bool {
        match self.trigger {
            Trigger::Fanfare | Trigger::Spell | Trigger::Fused => false,
            Trigger::Evolve | Trigger::SuperEvolve | Trigger::Engage(_) => true,
            Trigger::On(watch) => watch.zone.contains(Zone::FIELD),
        }
    }
}

impl Value {
    /// 能力の前の段か選択の結果を読むため、解決前には値が決まらないか。
    pub fn reads_resolution(&self) -> bool {
        match self {
            Value::DiscardedCost
            | Value::AddedCost
            | Value::LastHealed
            | Value::FusedCost
            | Value::ReturnedCount
            | Value::FaithSplit(_)
            | Value::ChosenAttack(_)
            | Value::ChosenLife(_)
            | Value::DestroyedCount
            | Value::DeckBanishedCount
            | Value::DiscardedCount => true,
            Value::Neg(inner) => inner.reads_resolution(),
            Value::If(cond, then, otherwise) => {
                cond.reads_resolution() || then.reads_resolution() || otherwise.reads_resolution()
            }
            Value::HandCount(filter) => filter.cost.as_deref().is_some_and(Value::reads_resolution),
            // ほかの値は前の段を読まない。新しい値を足したらここでコンパイルが止まる。
            Value::Const(_)
            | Value::ThisCost
            | Value::AllyFollowerCount
            | Value::AllFollowerCount
            | Value::Combo
            | Value::ThisAtk
            | Value::ThisLife
            | Value::OtherAllyFollowerCount
            | Value::ArtifactKinds
            | Value::FusedKinds
            | Value::AllyWardFollowerCount
            | Value::HandAmuletCount
            | Value::XFrom(_)
            | Value::AllySigils(_)
            | Value::EnteredThisBattleNamed(_)
            | Value::EnemyMinusAllyFollowerCount
            | Value::AllyFollowersOfOriginalCostAtLeast(_)
            | Value::AllyFollowerCountOfTribe(_)
            | Value::OtherAllyCardCount
            | Value::CrestCount
            | Value::DestroyedTribeAtkThisTurn(_)
            | Value::DestroyedTribeLifeThisTurn(_)
            | Value::EnemyLeaderMissingLife
            | Value::ThisCountdown => false,
        }
    }

    fn collect_reads<'a>(&'a self, out: &mut Vec<AbilityRead<'a>>) {
        out.push(AbilityRead::Value(self));
        match self {
            Value::Neg(inner) => inner.collect_reads(out),
            Value::If(cond, then, otherwise) => {
                cond.collect_reads(out);
                then.collect_reads(out);
                otherwise.collect_reads(out);
            }
            Value::HandCount(filter) => filter.collect_reads(out),
            // 中に読むものの無い値。新しい値を足したらここでコンパイルが止まる。
            Value::Const(_)
            | Value::DiscardedCost
            | Value::ThisCost
            | Value::AllyFollowerCount
            | Value::AllFollowerCount
            | Value::AddedCost
            | Value::LastHealed
            | Value::Combo
            | Value::ThisAtk
            | Value::ThisLife
            | Value::OtherAllyFollowerCount
            | Value::ArtifactKinds
            | Value::FusedCost
            | Value::FusedKinds
            | Value::AllyWardFollowerCount
            | Value::HandAmuletCount
            | Value::ReturnedCount
            | Value::XFrom(_)
            | Value::AllySigils(_)
            | Value::EnteredThisBattleNamed(_)
            | Value::FaithSplit(_)
            | Value::EnemyMinusAllyFollowerCount
            | Value::ChosenAttack(_)
            | Value::AllyFollowersOfOriginalCostAtLeast(_)
            | Value::AllyFollowerCountOfTribe(_)
            | Value::OtherAllyCardCount
            | Value::CrestCount
            | Value::DestroyedCount
            | Value::ChosenLife(_)
            | Value::DestroyedTribeAtkThisTurn(_)
            | Value::DestroyedTribeLifeThisTurn(_)
            | Value::DeckBanishedCount
            | Value::DiscardedCount
            | Value::EnemyLeaderMissingLife
            | Value::ThisCountdown => {}
        }
    }
}

impl CardFilter {
    /// 絞り込みの「コストX」のX。
    fn cost_value(&self) -> Option<&Value> {
        // 欄を足したらここでコンパイルが止まる。
        let CardFilter {
            kind: _,
            class: _,
            tribe: _,
            min_cost: _,
            max_cost: _,
            cost,
            card: _,
            keywords: _,
            life: _,
            fusion: _,
            min_original_cost: _,
            max_original_cost: _,
            cost_in: _,
        } = self;
        cost.as_deref()
    }

    fn collect_reads<'a>(&'a self, out: &mut Vec<AbilityRead<'a>>) {
        if let Some(cost) = self.cost_value() {
            cost.collect_reads(out);
        }
    }
}

impl Cond {
    fn collect_reads<'a>(&'a self, out: &mut Vec<AbilityRead<'a>>) {
        out.push(AbilityRead::Cond(self));
        match self {
            Cond::Not(inner) => inner.collect_reads(out),
            Cond::HandAndDeckAtLeast(filter, _) => filter.collect_reads(out),
            // 中に読むものの無い条件。新しい条件を足したらここでコンパイルが止まる。
            Cond::Enhanced(_)
            | Cond::Overflow
            | Cond::SuperEvolving
            | Cond::MaxPpAtLeast(_)
            | Cond::OwnLeaderLifeAtMost(_)
            | Cond::SuperEvolveTurn
            | Cond::HandSpellsAtLeast(_)
            | Cond::OwnBoardAtLeast(_)
            | Cond::OwnSuperEvolvedFollower
            | Cond::OwnEvolvedFollower
            | Cond::ThisEvolved
            | Cond::DiscardedKind(_)
            | Cond::ThisCostIs(_)
            | Cond::ThisCostAtMost(_)
            | Cond::OwnLeaderDamagedThisTurn
            | Cond::AttackingFollower
            | Cond::EngagedDamaged
            | Cond::HandTopOriginalCostsExceed(_)
            | Cond::AttackedLeaderLastTurn
            | Cond::RallyAtLeast(_)
            | Cond::OwnTurn
            | Cond::GaugeAtLeast(_)
            | Cond::ComboAtLeast(_)
            | Cond::ArtifactKindsAtLeast(_)
            | Cond::OwnFollowerOriginalCostAtLeast(_)
            | Cond::FusedCostAtLeast(_)
            | Cond::FusedKindsAtLeast(_)
            | Cond::DeckHighlander
            | Cond::OwnAmuletsAtLeast(_)
            | Cond::OwnCardOriginalCostAtLeast(_)
            | Cond::OwnCardsOfOriginalCostAtLeast { .. }
            | Cond::Chose(_)
            | Cond::ChoseAlly(..)
            | Cond::HandSameCostAtLeast(_)
            | Cond::OwnLifeAboveEnemy
            | Cond::OwnLifeBelowEnemy
            | Cond::OwnLastWordsCard
            | Cond::XRaisedAtLeast(_)
            | Cond::EnteredThisBattleNamedAtLeast(..)
            | Cond::OwnNamedOnBoard(_)
            | Cond::BothMaxPpAtLeast(_)
            | Cond::NoAllyFollowerAttackedThisTurn
            | Cond::ThisLifeAtMost(_)
            | Cond::ThisAtkLessThanLife
            | Cond::ThisAtkGreaterThanLife
            | Cond::ActedAmuletThisTurn(_)
            | Cond::HandCountAtLeast(_)
            | Cond::ThisSuperEvolved
            | Cond::BattleEvolvesAtLeast(_)
            | Cond::PlayedOriginalCostsInclude(_)
            | Cond::OtherCardOfOriginalCostOnBoard(_)
            | Cond::DeckHighlanderAtPlay => {}
        }
    }
}

impl Target {
    /// 対象を決めるのに読む値。
    fn value(&self) -> Option<&Value> {
        match self {
            Target::AllyHandCardsMatching(filter)
            | Target::RandomAllyHandCardsMatching(filter, _) => filter.cost_value(),
            Target::RandomEnemyFollowersAtkAtMost(_, value) => Some(value),
            // 値を持たない対象。新しい対象を足したらここでコンパイルが止まる。
            Target::Chosen(_)
            | Target::AllChosen
            | Target::This
            | Target::Summoned
            | Target::EnemyFollowers
            | Target::RandomEnemyFollowers(_)
            | Target::RandomEnemyFollowersNotChosen(..)
            | Target::RandomAllyFollowers(_)
            | Target::RandomAllySuperEvolved(_)
            | Target::AllyFollowers
            | Target::OtherAllyFollowers
            | Target::AllyUnevolvedFollowers
            | Target::OtherAllyFollowersOfClass(_)
            | Target::AllyFollowersOfTribe(_)
            | Target::AllyNamed(_)
            | Target::AllFollowers
            | Target::AllFollowersNotOfTribe(_)
            | Target::OtherFollowers
            | Target::AllAmulets
            | Target::Entering
            | Target::Added
            | Target::LinkedFaith
            | Target::AddedThisActivation
            | Target::Engaged
            | Target::MaxLifeFollowers
            | Target::MaxLifeLeaders
            | Target::RandomEnemyMaxAtk(_)
            | Target::RandomMaxAtkFollowers(_)
            | Target::RandomEnemyFollowersWith(..)
            | Target::EnemyHandFollowers
            | Target::AllyHandFollowers
            | Target::EnemyFollowersWithLife(_)
            | Target::EnemyDamagedFollowers
            | Target::EnemyFollowersLifeAtMost(_)
            | Target::AllyAmulets
            | Target::AllyAmuletsOfTribe(_)
            | Target::RandomAllyNamed(..)
            | Target::RandomAllyWhere(..)
            | Target::RandomOtherFollowers(_)
            | Target::RandomAllyWithLastWords(_)
            | Target::AllyHandCardsOfClass(_)
            | Target::AllyHandSpellsOfTribe(_)
            | Target::AllyHandCards
            | Target::Remembered
            | Target::EnemyLeader
            | Target::OwnLeader
            | Target::AllLeaders
            | Target::MinLifeLeaders
            | Target::OtherAllyCards
            | Target::EnemyHandCards
            | Target::RandomEnemyFollowersExceptEngaged(_)
            | Target::AllyHandFollowersOfTribe(_)
            | Target::EnemySameNameAsChosen
            | Target::EnemyFollowersAndLeader
            | Target::EnemyFollowersAndAllLeaders
            | Target::AllyFollowersAndLeader
            | Target::LeftmostAllyFollowerOfClass(_)
            | Target::LeftmostAllyFollowers(_) => None,
        }
    }
}

impl Effect {
    /// この効果が直接参照する値を文面の順に返す。対象を決める値や絞り込みに使うコストも含む。
    /// 条件や入れ子の効果が参照する値は含まない。
    pub(crate) fn own_values(&self) -> Vec<&Value> {
        let mut out = Vec::new();
        match self {
            Effect::Damage(target, value)
            | Effect::SplitDamage(target, value)
            | Effect::Heal(target, value)
            | Effect::CopyToBoard(target, value)
            | Effect::Spellboost(target, value) => {
                out.extend(target.value());
                out.push(value);
            }
            Effect::BuffX(target, atk, life) => {
                out.extend(target.value());
                out.extend([atk, life]);
            }
            Effect::SetStats { target, atk, life } => {
                out.extend(target.value());
                out.extend([atk, life].into_iter().flatten());
            }
            Effect::Summon(_, value)
            | Effect::SummonForOpponent(_, value)
            | Effect::AddToHand(_, value)
            | Effect::AddToOpponentHand(_, value)
            | Effect::Draw(value)
            | Effect::RecoverPp(value)
            | Effect::RepeatX(value, _)
            | Effect::AddCountdown(value)
            | Effect::AddAllCrestCountdown(value)
            | Effect::DestroyRandomEnemyFollowers(value) => out.push(value),
            Effect::Buff(target, _, _)
            | Effect::SwapStats(target)
            | Effect::Grant(target, _)
            | Effect::HealToFull(target)
            | Effect::EvolveTargets(target, _)
            | Effect::Destroy(target)
            | Effect::Banish(target)
            | Effect::ReturnToHand(target)
            | Effect::BuffUntilEndOfTurn(target, _)
            | Effect::Lose(target, _)
            | Effect::LoseAbilities(target)
            | Effect::Transform(target, _)
            | Effect::AddCountdownTo(target, _)
            | Effect::SetCost(target, _)
            | Effect::ModifyCost(target, _)
            | Effect::ModifyCostUntilEndOfTurn(target, _)
            | Effect::SetCostUntilEndOfTurn(target, _)
            | Effect::GrantText(target, _)
            | Effect::LoseLastWords(target)
            | Effect::Remember(target)
            | Effect::StealCopy(target)
            | Effect::DoubleStats(target)
            | Effect::ModifyCostUntilOpponentTurnEnd(target, _)
            | Effect::GrantTribes(target, _) => out.extend(target.value()),
            Effect::PutOnBoard(target, filter) => {
                out.extend(target.value());
                out.extend(filter.cost_value());
            }
            Effect::DrawFiltered(filter, _)
            | Effect::DrawFilteredDistinct(filter, _)
            | Effect::DrawHighestCost(filter)
            | Effect::DiscardHandMatching(filter)
            | Effect::ModifyDeckCosts { filter, change: _ }
            | Effect::SummonFromDeck {
                filter,
                count: _,
                distinct: _,
            }
            | Effect::DiscardRandomHandMatching { filter, then: _ } => {
                out.extend(filter.cost_value());
            }
            // 値も対象も持たない段。新しい段を足したらここでコンパイルが止まる。
            Effect::Seq(_)
            | Effect::If(..)
            | Effect::IfElse(..)
            | Effect::Afterwards(_)
            | Effect::RaiseMaxPp(_)
            | Effect::BanishCheapestHandCard
            | Effect::Repeat(..)
            | Effect::Modes(_)
            | Effect::Discard(_)
            | Effect::DiscardHand
            | Effect::PutFromHand(_)
            | Effect::HandToDeck(_)
            | Effect::InTurn(_)
            | Effect::NextUnusedOption(_)
            | Effect::CopyHandLeft(_)
            | Effect::CopyEnemyHand(_)
            | Effect::CopyEnemyDeck(_)
            | Effect::HalveDeckCosts
            | Effect::GainCrest { .. }
            | Effect::AddCrestCountdown(..)
            | Effect::BanishAllCrests
            | Effect::OncePerTurn(_)
            | Effect::AddCombo(_)
            | Effect::TransformThis(_)
            | Effect::PayFaith { .. }
            | Effect::GrantFaith(_)
            | Effect::SetOwnLeaderMaxLife(_)
            | Effect::AddGaugeToHand(_)
            | Effect::AddDestroyedCopies { .. }
            | Effect::RandomHandToDeck(_)
            | Effect::HandAllToDeck
            | Effect::AddToDeck(..)
            | Effect::SummonOneOf { .. }
            | Effect::SummonDestroyedAmulets { .. }
            | Effect::Necromancy { .. }
            | Effect::Reanimate(_)
            | Effect::AddCemetery(_)
            | Effect::RecoverEp(_)
            | Effect::SummonDeadCard
            | Effect::DestroyOwnCrest(_)
            | Effect::RaiseX(_)
            | Effect::AddEarthSigils { .. }
            | Effect::ConsumeSigil { .. }
            | Effect::EarthRite { .. }
            | Effect::DrawForOpponent(_)
            | Effect::LowerEnemyLeaderMaxLife(_)
            | Effect::RandomOptions(..)
            | Effect::TransformAllToDeckFollower
            | Effect::PayPp { .. }
            | Effect::SplitFaith
            | Effect::BuffDeckFollowers(..)
            | Effect::CopyChosenToBoard(_)
            | Effect::AddChosenCardToHand(_)
            | Effect::RandomUnusedOption(_)
            | Effect::CopyBanishedToBoard
            | Effect::SetEnemyLeaderMaxLife(_)
            | Effect::DedupeDeck
            | Effect::DirectSummon
            | Effect::DamageRandom { .. }
            | Effect::RecoverSep(_)
            | Effect::BanishDeck(_)
            | Effect::SummonDestroyedFollowers { .. }
            | Effect::AddDestroyedHighestCostToDeck
            | Effect::TransformHandAndDeck { .. }
            | Effect::TransformChosenToEnemyDeckCopy(_)
            | Effect::ActivateOwnFanfare
            | Effect::ReplaceDeck(_)
            | Effect::TransformDeckBottomToVictory
            | Effect::DiscardHandExcept(_)
            | Effect::HalveEnemyLeaderMaxLife => {}
        }
        out
    }

    fn collect_reads<'a>(&'a self, out: &mut Vec<AbilityRead<'a>>) {
        if let Effect::If(cond, _) | Effect::IfElse(cond, _, _) = self {
            cond.collect_reads(out);
        }
        for value in self.own_values() {
            value.collect_reads(out);
        }
        out.push(AbilityRead::Step(self));
        for inner in self.nested() {
            inner.collect_reads(out);
        }
    }
}

impl Value {
    fn collect_conds<'a>(&'a self, out: &mut Vec<&'a Cond>) {
        if let Value::If(c, a, b) = self {
            if !c.reads_resolution() {
                out.push(c);
            }
            a.collect_conds(out);
            b.collect_conds(out);
        }
    }
}

impl Effect {
    /// 対象の区分に応じて付与をキーワードの印かリーダー用の形に写す。未対応の組み合わせは `None`。
    pub fn grant_shape(&self, receiver: GrantReceiver) -> Option<GrantShape> {
        let Effect::Grant(
            _,
            Gift {
                keywords,
                rewrites,
                until,
            },
        ) = self
        else {
            return None;
        };
        match receiver {
            GrantReceiver::Field => {
                let mut marks = *keywords;
                for rewrite in rewrites {
                    let keyword = rewrite.field_keyword().ok().flatten()?;
                    marks = marks.union(keyword);
                }
                Some(GrantShape::FieldKeywords(marks))
            }
            GrantReceiver::FieldAmulets => {
                if !rewrites.is_empty() {
                    return None;
                }
                Some(GrantShape::FieldKeywords(*keywords))
            }
            GrantReceiver::Reserve => {
                if *until != Until::Permanent {
                    return None;
                }
                let mut marks = *keywords;
                for rewrite in rewrites {
                    let keyword = rewrite.field_keyword().ok().flatten()?;
                    marks = marks.union(keyword);
                }
                Some(GrantShape::ReserveKeywords(marks))
            }
            GrantReceiver::Leader => {
                if *keywords == Keywords::BARRIER && rewrites.is_empty() {
                    return Some(GrantShape::LeaderBarrier);
                }
                if *keywords == Keywords::NONE
                    && !rewrites.is_empty()
                    && rewrites
                        .iter()
                        .all(|rewrite| matches!(rewrite, Rewrite::DamageCap { at_least: 1, to: 0 }))
                {
                    return Some(GrantShape::LeaderShield);
                }
                // 受けるダメージの増加は同じ付与に含まれる分も飽和加算する [rule:damage.taken-plus-one-stacks]。
                if *keywords == Keywords::NONE && *until == Until::Permanent && !rewrites.is_empty()
                {
                    let mut total = 0u8;
                    for rewrite in rewrites {
                        let Rewrite::DamageTakenPlus(n) = rewrite else {
                            return None;
                        };
                        total = total.saturating_add(*n);
                    }
                    return Some(GrantShape::LeaderDamageTakenPlus(total));
                }
                None
            }
            GrantReceiver::Faith => {
                if *until != Until::Permanent
                    || *keywords != Keywords::NONE
                    || rewrites.is_empty()
                    || !rewrites
                        .iter()
                        .all(|rewrite| matches!(rewrite, Rewrite::ModeCountPlus(_)))
                {
                    return None;
                }
                Some(GrantShape::FaithRewrites)
            }
            GrantReceiver::Mixed => None,
        }
    }

    /// 誘発能力の条件のうち、契機の時点で判定するものを決まった順に返す。
    /// `Effect::If`・`Effect::IfElse`・`Value::If` の条件を集める。
    /// `Effect::Afterwards` の中の条件と、前の段の結果を参照する条件は除く [rule:resolve.condition-at-event] [rule:resolve.afterwards]。
    pub fn settled_conds(&self) -> Vec<&Cond> {
        let mut out = Vec::new();
        self.collect_conds(&mut out);
        out
    }

    /// 能力の番が来たときに支払えるかを判定する段を返す [rule:resolve.payment-at-start]。
    /// 各選択肢の中と「その後、」に続く支払いは、それぞれの処理に進んでから判定するので除く。
    pub fn payment_steps(&self) -> Vec<&Effect> {
        match self {
            Effect::Modes(_)
            | Effect::InTurn(_)
            | Effect::NextUnusedOption(_)
            | Effect::RandomUnusedOption(_)
            | Effect::RandomOptions(..)
            | Effect::Afterwards(_) => Vec::new(),
            _ => {
                let own = matches!(
                    self,
                    Effect::Necromancy { .. }
                        | Effect::EarthRite { .. }
                        | Effect::PayFaith { .. }
                        | Effect::ConsumeSigil { .. }
                );
                own.then_some(self)
                    .into_iter()
                    .chain(self.nested().into_iter().flat_map(Effect::payment_steps))
                    .collect()
            }
        }
    }

    /// 直下の入れ子の効果。
    pub fn nested(&self) -> Vec<&Effect> {
        match self {
            Effect::Seq(steps)
            | Effect::Modes(steps)
            | Effect::InTurn(steps)
            | Effect::NextUnusedOption(steps)
            | Effect::RandomUnusedOption(steps)
            | Effect::RandomOptions(_, _, steps) => steps.iter().collect(),
            Effect::IfElse(_, then, otherwise) => vec![then, otherwise],
            Effect::If(_, inner)
            | Effect::Afterwards(inner)
            | Effect::OncePerTurn(inner)
            | Effect::Repeat(_, inner)
            | Effect::RepeatX(_, inner)
            | Effect::PayFaith { then: inner, .. }
            | Effect::Necromancy { then: inner, .. }
            | Effect::EarthRite { then: inner, .. }
            | Effect::PayPp { then: inner, .. }
            | Effect::DiscardRandomHandMatching { then: inner, .. }
            | Effect::ConsumeSigil {
                then: Some(inner), ..
            } => vec![inner],
            // 入れ子を持たない効果。新しい効果を足したらここでコンパイルが止まる。
            Effect::Damage(..)
            | Effect::SplitDamage(..)
            | Effect::Buff(..)
            | Effect::BuffX(..)
            | Effect::SwapStats(..)
            | Effect::Grant(..)
            | Effect::Heal(..)
            | Effect::HealToFull(..)
            | Effect::Summon(..)
            | Effect::SummonForOpponent(..)
            | Effect::AddToHand(..)
            | Effect::Draw(..)
            | Effect::DrawFiltered(..)
            | Effect::RaiseMaxPp(..)
            | Effect::RecoverPp(..)
            | Effect::EvolveTargets(..)
            | Effect::Destroy(..)
            | Effect::Banish(..)
            | Effect::BanishCheapestHandCard
            | Effect::Discard(..)
            | Effect::DiscardHand
            | Effect::ReturnToHand(..)
            | Effect::PutFromHand(..)
            | Effect::PutOnBoard(..)
            | Effect::HandToDeck(..)
            | Effect::CopyHandLeft(..)
            | Effect::CopyEnemyHand(..)
            | Effect::CopyEnemyDeck(..)
            | Effect::SummonFromDeck { .. }
            | Effect::BuffUntilEndOfTurn(..)
            | Effect::Lose(..)
            | Effect::LoseAbilities(..)
            | Effect::Transform(..)
            | Effect::AddCountdown(..)
            | Effect::AddCountdownTo(..)
            | Effect::SetCost(..)
            | Effect::ModifyCost(..)
            | Effect::ModifyCostUntilEndOfTurn(..)
            | Effect::SetCostUntilEndOfTurn(..)
            | Effect::HalveDeckCosts
            | Effect::GrantText(..)
            | Effect::LoseLastWords(..)
            | Effect::GainCrest { .. }
            | Effect::AddCrestCountdown(..)
            | Effect::BanishAllCrests
            | Effect::AddCombo(..)
            | Effect::TransformThis(..)
            | Effect::GrantFaith(..)
            | Effect::SetOwnLeaderMaxLife(..)
            | Effect::AddGaugeToHand(..)
            | Effect::AddDestroyedCopies { .. }
            | Effect::Remember(..)
            | Effect::RandomHandToDeck(..)
            | Effect::HandAllToDeck
            | Effect::AddToDeck(..)
            | Effect::SummonOneOf { .. }
            | Effect::SummonDestroyedAmulets { .. }
            | Effect::Reanimate(..)
            | Effect::AddCemetery(..)
            | Effect::RecoverEp(..)
            | Effect::StealCopy(..)
            | Effect::SummonDeadCard
            | Effect::DestroyOwnCrest(..)
            | Effect::Spellboost(..)
            | Effect::RaiseX(..)
            | Effect::AddEarthSigils { .. }
            | Effect::ConsumeSigil { then: None, .. }
            | Effect::DrawForOpponent(..)
            | Effect::LowerEnemyLeaderMaxLife(..)
            | Effect::DoubleStats(..)
            | Effect::TransformAllToDeckFollower
            | Effect::SplitFaith
            | Effect::DestroyRandomEnemyFollowers(..)
            | Effect::BuffDeckFollowers(..)
            | Effect::DrawFilteredDistinct(..)
            | Effect::CopyChosenToBoard(..)
            | Effect::AddChosenCardToHand(..)
            | Effect::ModifyCostUntilOpponentTurnEnd(..)
            | Effect::AddAllCrestCountdown(..)
            | Effect::SetStats { .. }
            | Effect::CopyToBoard(..)
            | Effect::CopyBanishedToBoard
            | Effect::SetEnemyLeaderMaxLife(..)
            | Effect::ModifyDeckCosts { .. }
            | Effect::DrawHighestCost(..)
            | Effect::AddToOpponentHand(..)
            | Effect::GrantTribes(..)
            | Effect::DedupeDeck
            | Effect::DirectSummon
            | Effect::DamageRandom { .. }
            | Effect::RecoverSep(..)
            | Effect::BanishDeck(..)
            | Effect::SummonDestroyedFollowers { .. }
            | Effect::AddDestroyedHighestCostToDeck
            | Effect::TransformHandAndDeck { .. }
            | Effect::TransformChosenToEnemyDeckCopy(..)
            | Effect::ActivateOwnFanfare
            | Effect::ReplaceDeck(..)
            | Effect::TransformDeckBottomToVictory
            | Effect::DiscardHandExcept(..)
            | Effect::DiscardHandMatching(..)
            | Effect::HalveEnemyLeaderMaxLife => Vec::new(),
        }
    }

    /// プレイした時点で決める条件（`Cond::DeckHighlanderAtPlay`）。
    pub fn at_play_conds(&self) -> Vec<&Cond> {
        self.settled_conds()
            .into_iter()
            .filter(|c| matches!(c, Cond::DeckHighlanderAtPlay))
            .collect()
    }

    fn collect_conds<'a>(&'a self, out: &mut Vec<&'a Cond>) {
        match self {
            Effect::Seq(steps)
            | Effect::Modes(steps)
            | Effect::InTurn(steps)
            | Effect::NextUnusedOption(steps)
            | Effect::RandomUnusedOption(steps)
            | Effect::RandomOptions(_, _, steps) => {
                for step in steps {
                    step.collect_conds(out);
                }
            }
            Effect::If(c, inner) => {
                if !c.reads_resolution() {
                    out.push(c);
                }
                inner.collect_conds(out);
            }
            // 両方の支流を決める：文面の条件は成り立っても成り立たなくても読まれる（支流は互いに排他なので、もう一度見られるのは高々1つ）。
            Effect::IfElse(c, then, otherwise) => {
                if !c.reads_resolution() {
                    out.push(c);
                }
                then.collect_conds(out);
                otherwise.collect_conds(out);
            }
            Effect::Afterwards(_) => {}
            Effect::Repeat(_, inner) | Effect::OncePerTurn(inner) => inner.collect_conds(out),
            Effect::PayFaith { then, .. }
            | Effect::Necromancy { then, .. }
            | Effect::PayPp { then, .. }
            | Effect::EarthRite { then, .. } => then.collect_conds(out),
            Effect::ConsumeSigil {
                then: Some(then), ..
            } => then.collect_conds(out),
            Effect::RepeatX(v, inner) => {
                v.collect_conds(out);
                inner.collect_conds(out);
            }
            Effect::Damage(_, v) | Effect::SplitDamage(_, v) | Effect::Heal(_, v) => {
                v.collect_conds(out);
            }
            Effect::Summon(_, v)
            | Effect::SummonForOpponent(_, v)
            | Effect::AddToHand(_, v)
            | Effect::AddToOpponentHand(_, v)
            | Effect::Draw(v)
            | Effect::RecoverPp(v)
            | Effect::CopyToBoard(_, v) => v.collect_conds(out),
            Effect::CopyBanishedToBoard => {}
            Effect::DestroyRandomEnemyFollowers(v)
            | Effect::AddCountdown(v)
            | Effect::AddAllCrestCountdown(v) => v.collect_conds(out),
            Effect::SetStats { atk, life, .. } => {
                for v in [atk, life].into_iter().flatten() {
                    v.collect_conds(out);
                }
            }
            Effect::Spellboost(_, v) => v.collect_conds(out),
            Effect::ModifyDeckCosts { filter, .. } => {
                if let Some(v) = &filter.cost {
                    v.collect_conds(out);
                }
            }
            Effect::PutOnBoard(_, filter) => {
                if let Some(v) = &filter.cost {
                    v.collect_conds(out);
                }
            }
            Effect::DiscardHandMatching(filter) => {
                if let Some(v) = &filter.cost {
                    v.collect_conds(out);
                }
            }
            Effect::DiscardRandomHandMatching { filter, then } => {
                if let Some(v) = &filter.cost {
                    v.collect_conds(out);
                }
                then.collect_conds(out);
            }
            Effect::BuffX(_, a, b) => {
                a.collect_conds(out);
                b.collect_conds(out);
            }
            Effect::Buff(..)
            | Effect::SwapStats(_)
            | Effect::Grant(..)
            | Effect::GrantTribes(..)
            | Effect::HealToFull(_)
            | Effect::DrawFiltered(..)
            | Effect::DrawHighestCost(..)
            | Effect::RaiseMaxPp(_)
            | Effect::EvolveTargets(..)
            | Effect::Destroy(_)
            | Effect::Banish(_)
            | Effect::BanishCheapestHandCard
            | Effect::Discard(_)
            | Effect::DiscardHand
            | Effect::ReturnToHand(_)
            | Effect::PutFromHand(_)
            | Effect::HandToDeck(_)
            | Effect::CopyHandLeft(_)
            | Effect::CopyEnemyHand(_)
            | Effect::CopyEnemyDeck(_)
            | Effect::SummonFromDeck { .. }
            | Effect::BuffUntilEndOfTurn(..)
            | Effect::Lose(..)
            | Effect::LoseAbilities(_)
            | Effect::Transform(..)
            | Effect::AddCountdownTo(..)
            | Effect::SetCost(..)
            | Effect::ModifyCost(..)
            | Effect::ModifyCostUntilEndOfTurn(..)
            | Effect::ModifyCostUntilOpponentTurnEnd(..)
            | Effect::SetCostUntilEndOfTurn(..)
            | Effect::HalveDeckCosts
            | Effect::GrantText(..)
            | Effect::LoseLastWords(_)
            | Effect::GainCrest { .. }
            | Effect::AddCrestCountdown(..)
            | Effect::BanishAllCrests
            | Effect::AddCombo(_)
            | Effect::TransformThis(_)
            | Effect::GrantFaith(_)
            | Effect::SetOwnLeaderMaxLife(_)
            | Effect::AddGaugeToHand(_)
            | Effect::AddDestroyedCopies { .. }
            | Effect::Remember(_)
            | Effect::RandomHandToDeck(_)
            | Effect::HandAllToDeck
            | Effect::AddToDeck(..)
            | Effect::SummonOneOf { .. }
            | Effect::SummonDestroyedAmulets { .. }
            | Effect::Reanimate(_)
            | Effect::AddCemetery(_)
            | Effect::RecoverEp(_)
            | Effect::StealCopy(_)
            | Effect::SummonDeadCard
            | Effect::DestroyOwnCrest(_)
            | Effect::RaiseX(_)
            | Effect::AddEarthSigils { .. }
            | Effect::ConsumeSigil { then: None, .. }
            | Effect::DrawForOpponent(_)
            | Effect::LowerEnemyLeaderMaxLife(_)
            | Effect::DoubleStats(_)
            | Effect::TransformAllToDeckFollower
            | Effect::BuffDeckFollowers(_, _)
            | Effect::DrawFilteredDistinct(_, _)
            | Effect::CopyChosenToBoard(_)
            | Effect::AddChosenCardToHand(_)
            | Effect::SetEnemyLeaderMaxLife(_)
            | Effect::DedupeDeck
            | Effect::DirectSummon
            | Effect::DamageRandom { .. }
            | Effect::RecoverSep(_)
            | Effect::BanishDeck(_)
            | Effect::SummonDestroyedFollowers { .. }
            | Effect::AddDestroyedHighestCostToDeck
            | Effect::TransformHandAndDeck { .. }
            | Effect::TransformChosenToEnemyDeckCopy(_)
            | Effect::ActivateOwnFanfare
            | Effect::ReplaceDeck(_)
            | Effect::TransformDeckBottomToVictory
            | Effect::DiscardHandExcept(_)
            | Effect::HalveEnemyLeaderMaxLife
            | Effect::SplitFaith => {}
        }
    }
}

/// 能力が働く場所。
/// `Faith`・`Granted` の能力をカードに書くのは、`Effect::GrantFaith(n)`・`Effect::GrantText(_, n)` が番号で指せるようにするためだけ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AbilityHome {
    /// カード自身の能力。働く領域とタイミングはトリガーに従う。
    #[default]
    Card,
    /// 【信仰】の雛形。リーダーエリアの信仰からのみ働く（`Game::queue_stage`）。
    Faith,
    /// 他のカードに与えるテキストの雛形：`Effect::GrantText` で与えた先のカードの能力としてだけ働く（`Unit::granted_abilities`、`ReserveState::granted`）。
    /// `Ability::granted` が設定する。
    Granted,
}

/// カードが持つ能力。働くタイミング、選択の枠、効果。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Ability {
    pub trigger: Trigger,
    pub choices: Vec<ChoiceSpec>,
    pub effect: Effect,
    /// 能力が働く場所（`AbilityHome`）。
    /// 番号（`CardDef::abilities` の添え字）は、どの場所でも `Effect::GrantFaith`・`Effect::GrantText` と `Held` のビットが指す。
    pub home: AbilityHome,
}

impl Ability {
    /// カード自身の能力を作る。
    pub fn new(trigger: impl Into<Trigger>, effect: Effect) -> Self {
        Self::at(trigger.into(), effect, AbilityHome::Card)
    }

    /// `Effect::GrantText` で他のカードに与えるテキストの雛形を作る。
    /// 能力は受け取ったカードでのみ働く。
    pub fn granted(trigger: impl Into<Trigger>, effect: Effect) -> Self {
        Self::at(trigger.into(), effect, AbilityHome::Granted)
    }

    /// 「自分の信仰は「…」を持つ」：このカードが与える【信仰】の能力。
    /// カード自身からは働かず、リーダーエリアの信仰からだけ働く（`Effect::GrantFaith`）。
    pub fn faith(trigger: impl Into<Trigger>, effect: Effect) -> Self {
        Self::at(trigger.into(), effect, AbilityHome::Faith)
    }

    pub fn at(trigger: Trigger, effect: Effect, home: AbilityHome) -> Self {
        Self {
            trigger,
            choices: Vec::new(),
            effect,
            home,
        }
    }

    #[must_use]
    pub fn choose(mut self, filter: ChoiceFilter, count: impl Into<Value>) -> Self {
        self.choices.push(ChoiceSpec {
            filter,
            count: count.into(),
        });
        self
    }
}

impl Cond {
    /// 融合した素材だけで決まる条件の答え。ほかの条件は `None`。
    pub(crate) fn on_materials(&self, cost: i32, kinds: usize) -> Option<bool> {
        match self {
            Cond::FusedCostAtLeast(n) => Some(cost >= i32::from(*n)),
            Cond::FusedKindsAtLeast(n) => Some(kinds >= usize::from(*n)),
            _ => None,
        }
    }
}

impl Effect {
    /// 自身のコストの条件がどれも合わず、何も起きないか。ほかの条件や対象の有無は見ない。
    pub(crate) fn idle_at_cost(&self, cost: u8) -> bool {
        match self {
            Effect::Seq(parts) => parts.iter().all(|part| part.idle_at_cost(cost)),
            Effect::If(Cond::ThisCostIs(n), then) => *n != cost || then.idle_at_cost(cost),
            _ => false,
        }
    }
    /// 「これに【融合】したとき」の効果が、これを変身させるカード。[`crate::CardDef::transformed_when_fused`] の1つの能力の分。
    pub(crate) fn transformed_when_fused(&self, cost: i32, kinds: usize) -> Option<Option<CardId>> {
        match self {
            Effect::TransformThis(card) => Some(Some(*card)),
            Effect::Seq(steps) => {
                let mut result = None;
                for step in steps {
                    result = result.or(step.transformed_when_fused(cost, kinds)?);
                }
                Some(result)
            }
            Effect::If(cond, then) => {
                if cond.on_materials(cost, kinds)? {
                    then.transformed_when_fused(cost, kinds)
                } else {
                    Some(None)
                }
            }
            Effect::IfElse(cond, then, otherwise) => {
                if cond.on_materials(cost, kinds)? {
                    then.transformed_when_fused(cost, kinds)
                } else {
                    otherwise.transformed_when_fused(cost, kinds)
                }
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::Class;
    use crate::moments::AttackTarget;
    use crate::occurrence::Occurrence;
    use crate::state::{InstanceId, Seat};
    use crate::trace::PublicPlay;

    const FOLLOWER: CardId = CardId::new(101);
    const AMULET: CardId = CardId::new(102);
    const CREST: CardId = CardId::new(103);

    #[expect(
        clippy::too_many_arguments,
        reason = "共通の欄を1つの期待値にまとめて比べる"
    )]
    fn expected(
        event: Event,
        seat: Seat,
        actor: Option<InstanceId>,
        subject: Option<InstanceId>,
        card: Option<CardId>,
        kind: Option<CardKind>,
        class: Option<Class>,
        tribes: Tribes,
        keywords: Keywords,
        cost: Option<u8>,
        super_evolved: bool,
    ) -> WatchEvent {
        WatchEvent {
            event,
            seat,
            actor,
            subject,
            card,
            kind,
            class,
            tribes,
            keywords,
            cost,
            super_evolved,
            cost_changed: false,
            enhanced: false,
            loot: false,
            same_cost_on_board: false,
            amulet_material: false,
            turn: None,
        }
    }

    /// 起きたことの種類ごとに、照合の共通の欄を手で書いた値と比べる。
    #[test]
    fn every_occurrence_builds_the_watch_common_fields_from_the_event() {
        let second = Seat::Second;
        let first = Seat::First;
        let id = InstanceId(900);
        let other = InstanceId(901);

        let played = Occurrence::Played {
            seat: second,
            id,
            card: FOLLOWER,
            kind: CardKind::Follower,
            class: Class::Forest,
            tribes: Tribes::OFFICER,
            played: PublicPlay {
                paid: 3,
                enhance: 0,
                played_as: None,
                entry: None,
            },
            original_cost: 3,
        };
        assert_eq!(
            WatchEvent::from_occurrence(Event::Played, &played),
            expected(
                Event::Played,
                second,
                Some(id),
                None,
                Some(FOLLOWER),
                Some(CardKind::Follower),
                Some(Class::Forest),
                Tribes::OFFICER,
                Keywords::NONE,
                None,
                false,
            )
        );

        let evolved = Occurrence::Evolved {
            seat: second,
            unit: id,
            super_evolve: true,
            card: FOLLOWER,
            kind: CardKind::Follower,
            class: Class::Forest,
            tribes: Tribes::PIXIE,
            keywords: Keywords::STORM,
            hand_mutated: &[],
        };
        assert_eq!(
            WatchEvent::from_occurrence(
                Event::Evolved {
                    kind: EvolutionKind::SuperEvolved,
                    method: EvolutionMethod::Points,
                },
                &evolved,
            ),
            expected(
                Event::Evolved {
                    kind: EvolutionKind::SuperEvolved,
                    method: EvolutionMethod::Points,
                },
                second,
                Some(id),
                None,
                Some(FOLLOWER),
                Some(CardKind::Follower),
                Some(Class::Forest),
                Tribes::PIXIE,
                Keywords::STORM,
                None,
                true,
            )
        );

        let entered = Occurrence::Entered {
            seat: second,
            unit: id,
            card: FOLLOWER,
            kind: CardKind::Follower,
            class: Class::Forest,
            tribes: Tribes::PIXIE,
            keywords: Keywords::STORM,
            super_evolved: true,
            rekey: None,
            leave: None,
        };
        let expected_entered = expected(
            Event::Entered,
            second,
            Some(id),
            None,
            Some(FOLLOWER),
            Some(CardKind::Follower),
            Some(Class::Forest),
            Tribes::PIXIE,
            Keywords::STORM,
            None,
            true,
        );
        assert_eq!(
            WatchEvent::from_occurrence(Event::Entered, &entered),
            expected_entered
        );
        assert_eq!(
            WatchEvent::from_occurrence(Event::DirectSummoned, &entered),
            WatchEvent {
                event: Event::DirectSummoned,
                ..expected_entered
            }
        );

        let attacked = Occurrence::Attacked {
            seat: second,
            attacker: id,
            target: AttackTarget::Unit(other),
            card: FOLLOWER,
            kind: CardKind::Follower,
            class: Class::Forest,
            tribes: Tribes::PIXIE,
            keywords: Keywords::STORM,
            super_evolved: true,
            ambushed: false,
        };
        assert_eq!(
            WatchEvent::from_occurrence(
                Event::Attacked {
                    target: AttackTargetKind::Follower,
                },
                &attacked,
            ),
            expected(
                Event::Attacked {
                    target: AttackTargetKind::Follower,
                },
                second,
                Some(id),
                None,
                Some(FOLLOWER),
                Some(CardKind::Follower),
                Some(Class::Forest),
                Tribes::PIXIE,
                Keywords::STORM,
                None,
                true,
            )
        );
        let attacked_leader = Occurrence::Attacked {
            seat: second,
            attacker: id,
            target: AttackTarget::Leader,
            card: FOLLOWER,
            kind: CardKind::Follower,
            class: Class::Forest,
            tribes: Tribes::PIXIE,
            keywords: Keywords::STORM,
            super_evolved: true,
            ambushed: false,
        };
        assert_eq!(
            WatchEvent::from_occurrence(
                Event::Attacked {
                    target: AttackTargetKind::Leader,
                },
                &attacked_leader,
            ),
            expected(
                Event::Attacked {
                    target: AttackTargetKind::Leader,
                },
                second,
                Some(id),
                None,
                Some(FOLLOWER),
                Some(CardKind::Follower),
                Some(Class::Forest),
                Tribes::PIXIE,
                Keywords::STORM,
                None,
                true,
            )
        );

        let stats = Occurrence::StatsChanged {
            seat: second,
            unit: id,
            card: FOLLOWER,
            kind: CardKind::Follower,
            class: Class::Forest,
            tribes: Tribes::PIXIE,
            keywords: Keywords::STORM,
            super_evolved: true,
            change: crate::StatsChange::Added {
                atk: 1,
                life: 1,
                until: None,
            },
        };
        let expected_stats = expected(
            Event::StatRaised,
            second,
            Some(id),
            None,
            Some(FOLLOWER),
            Some(CardKind::Follower),
            Some(Class::Forest),
            Tribes::PIXIE,
            Keywords::STORM,
            None,
            true,
        );
        assert_eq!(
            WatchEvent::from_occurrence(Event::StatRaised, &stats),
            expected_stats
        );
        assert_eq!(
            WatchEvent::from_occurrence(Event::LifeLowered, &stats),
            WatchEvent {
                event: Event::LifeLowered,
                ..expected_stats
            }
        );

        let destroyed = Occurrence::Destroyed {
            seat: second,
            unit: id,
            card: FOLLOWER,
            follower: true,
            kind: CardKind::Follower,
            class: Class::Forest,
            tribes: Tribes::PIXIE,
            keywords: Keywords::STORM,
            super_evolved: true,
        };
        assert_eq!(
            WatchEvent::from_occurrence(Event::Destroyed, &destroyed),
            expected(
                Event::Destroyed,
                second,
                Some(id),
                None,
                Some(FOLLOWER),
                Some(CardKind::Follower),
                Some(Class::Forest),
                Tribes::PIXIE,
                Keywords::STORM,
                None,
                true,
            )
        );

        let banished = Occurrence::Banished {
            seat: second,
            unit: id,
            card: FOLLOWER,
            kind: CardKind::Follower,
            class: Class::Forest,
            tribes: Tribes::PIXIE,
            keywords: Keywords::STORM,
            super_evolved: true,
        };
        assert_eq!(
            WatchEvent::from_occurrence(Event::Banished, &banished),
            expected(
                Event::Banished,
                second,
                Some(id),
                None,
                Some(FOLLOWER),
                Some(CardKind::Follower),
                Some(Class::Forest),
                Tribes::PIXIE,
                Keywords::STORM,
                None,
                true,
            )
        );

        let drawn = Occurrence::Drawn {
            seat: second,
            id,
            at: 0,
            drawn: DrawnCard::Seen {
                card: AMULET,
                kind: CardKind::Amulet,
                class: Class::Rune,
                tribes: Tribes::EARTH_SIGIL,
                cost: 2,
                keywords: Keywords::WARD,
            },
            method: crate::DrawMethod::Any,
        };
        assert_eq!(
            WatchEvent::from_occurrence(Event::Drawn, &drawn),
            expected(
                Event::Drawn,
                second,
                Some(id),
                None,
                Some(AMULET),
                Some(CardKind::Amulet),
                Some(Class::Rune),
                Tribes::EARTH_SIGIL,
                Keywords::WARD,
                Some(2),
                false,
            )
        );

        let discarded = Occurrence::Discarded {
            seat: second,
            id,
            card: AMULET,
            kind: CardKind::Amulet,
            class: Class::Rune,
            tribes: Tribes::EARTH_SIGIL,
            keywords: Keywords::WARD,
            known_to: crate::trace::SeatSet::ALL,
        };
        assert_eq!(
            WatchEvent::from_occurrence(Event::Discarded, &discarded),
            expected(
                Event::Discarded,
                second,
                Some(id),
                None,
                Some(AMULET),
                Some(CardKind::Amulet),
                Some(Class::Rune),
                Tribes::EARTH_SIGIL,
                Keywords::WARD,
                None,
                false,
            )
        );

        let engaged = Occurrence::Engaged {
            seat: second,
            card: AMULET,
            kind: CardKind::Amulet,
            class: Class::Rune,
            tribes: Tribes::EARTH_SIGIL,
            keywords: Keywords::BANE,
        };
        assert_eq!(
            WatchEvent::from_occurrence(Event::Engaged, &engaged),
            expected(
                Event::Engaged,
                second,
                None,
                None,
                Some(AMULET),
                Some(CardKind::Amulet),
                Some(Class::Rune),
                Tribes::EARTH_SIGIL,
                Keywords::BANE,
                None,
                false,
            )
        );

        let gained = Occurrence::CrestGained {
            seat: second,
            id,
            card: CREST,
            kind: CardKind::Crest,
            class: Class::Dragon,
            tribes: Tribes::LOOT,
            keywords: Keywords::WARD,
        };
        assert_eq!(
            WatchEvent::from_occurrence(Event::CrestGained, &gained),
            expected(
                Event::CrestGained,
                second,
                Some(id),
                None,
                Some(CREST),
                Some(CardKind::Crest),
                Some(Class::Dragon),
                Tribes::LOOT,
                Keywords::WARD,
                None,
                false,
            )
        );

        let lost = Occurrence::CrestLost {
            seat: second,
            id,
            card: CREST,
            kind: CardKind::Crest,
            class: Class::Dragon,
            tribes: Tribes::LOOT,
            keywords: Keywords::WARD,
        };
        assert_eq!(
            WatchEvent::from_occurrence(Event::Destroyed, &lost),
            expected(
                Event::Destroyed,
                second,
                Some(id),
                None,
                Some(CREST),
                Some(CardKind::Crest),
                Some(Class::Dragon),
                Tribes::LOOT,
                Keywords::WARD,
                None,
                false,
            )
        );

        let healed = Occurrence::LeaderHealed {
            seat: second,
            amount: 3,
        };
        assert_eq!(
            WatchEvent::from_occurrence(Event::LeaderHealed, &healed),
            expected(
                Event::LeaderHealed,
                second,
                None,
                None,
                None,
                None,
                None,
                Tribes::NONE,
                Keywords::NONE,
                None,
                false,
            )
        );

        let fused = Occurrence::FuseMaterials {
            seat: second,
            card: CardId::new(1),
            cards: &[],
            how: crate::trace::Decided::Whole,
        };
        assert_eq!(
            WatchEvent::from_occurrence(Event::Fused, &fused),
            expected(
                Event::Fused,
                second,
                None,
                None,
                None,
                None,
                None,
                Tribes::NONE,
                Keywords::NONE,
                None,
                false,
            )
        );

        let ended = Occurrence::TurnEnded { seat: first };
        assert_eq!(
            WatchEvent::from_occurrence(Event::TurnEnd(TurnSide::Own), &ended),
            expected(
                Event::TurnEnd(TurnSide::Own),
                first,
                None,
                None,
                None,
                None,
                None,
                Tribes::NONE,
                Keywords::NONE,
                None,
                false,
            )
        );
    }
}
