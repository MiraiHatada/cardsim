//! 記録の一覧の絞り込み。
//!
//! 条件は [`RecordFilter`] が持ち、記録1件が適合するかは [`RecordFilter::matches`] が決める。
//! 画面は条件を集めて並べるだけで、適合するかの判定を持たない。
//! 選択肢は絞り込む前の全部の記録から作る。
//! 期間の基準の時刻は引数で受ける（この crate は時計を読まない）。

use std::cmp::Reverse;
use std::collections::BTreeMap;

use cardsim_store::{ArchetypeId, DeckId, MatchKind, PlayerId, VariantId};

use crate::{
    Class, Environment, PlayerName, RecordPlayer, RecordSummary, Seat, SeatArchetypeSource,
};

/// 期間の絞り込みの日数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterPeriod {
    /// この7日。
    Week,
    /// この30日。
    Month,
    /// この90日。
    Quarter,
}

impl FilterPeriod {
    /// 日数の一覧。画面はこの順に並べる。
    pub const ALL: [Self; 3] = [Self::Week, Self::Month, Self::Quarter];

    /// 基準の時刻から何秒さかのぼるか。
    pub const fn seconds(self) -> i64 {
        self.days() as i64 * 24 * 60 * 60
    }

    /// 日数。
    pub const fn days(self) -> u32 {
        match self {
            Self::Week => 7,
            Self::Month => 30,
            Self::Quarter => 90,
        }
    }
}

/// プレイヤーの絞り込み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerFilter {
    /// 「自分」を当てた席がある。
    SelfSeat,
    /// 「不明」を当てた席がある。
    Unknown,
    /// 名前のあるプレイヤーを当てた席がある。
    Named(PlayerId),
}

/// タグの絞り込み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TagFilter {
    /// そのタグを持つ。
    Tag(String),
    /// タグを1つも持たない。
    None,
}

/// 自分から見た勝ち・負け・引き分け。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SelfOutcome {
    Win,
    Loss,
    Draw,
}

impl SelfOutcome {
    /// 選べる勝敗の並び。
    pub const ALL: [SelfOutcome; 3] = [SelfOutcome::Win, SelfOutcome::Loss, SelfOutcome::Draw];
}

/// 記録の絞り込みの条件。「すべて」の欄は `None` か空（`needs_self` は `false`）で、欄どうしは「かつ」で結ぶ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecordFilter {
    /// どちらかの席に当てたプレイヤー。「すべて」なら `None`。
    pub player: Option<PlayerFilter>,
    /// 対戦の種類。空なら「すべて」。1つでも入っていれば、そのどれか（または）。
    pub kinds: Vec<MatchKind>,
    /// 「自分」の席に結んだデッキ。「すべて」なら `None`。
    pub deck: Option<DeckId>,
    /// 環境。「すべて」なら `None`。
    pub environment: Option<Environment>,
    /// 期間。「すべて」なら `None`。
    pub period: Option<FilterPeriod>,
    /// 相手のクラス。空なら「すべて」。1つでも入っていれば、そのどれか（または）。
    pub opponent_classes: Vec<Class>,
    /// タグ。「すべて」なら `None`。
    pub tag: Option<TagFilter>,
    /// 「自分が未設定」の記録だけにするか。
    pub needs_self: bool,
    /// 自分の席のアーキタイプ。空なら絞らず、複数指定したらいずれかに一致する記録を残す。
    pub self_archetypes: Vec<ArchetypeId>,
    /// 「自分」の席の細分。
    pub self_variants: Vec<VariantId>,
    /// 「自分」の席のアーキタイプの属性。選んだ属性のどれかを持つアーキタイプ。
    pub self_attributes: Vec<String>,
    /// 相手の席のアーキタイプ。
    pub opponent_archetypes: Vec<ArchetypeId>,
    /// 相手の席の細分。
    pub opponent_variants: Vec<VariantId>,
    /// 相手の席のアーキタイプの属性。
    pub opponent_attributes: Vec<String>,
    /// 相手のアーキタイプが未確認（未確認と自動）の記録だけにするか。
    pub opponent_archetype_unconfirmed: bool,
    /// 自分から見た勝敗。空なら「すべて」。
    pub self_outcomes: Vec<SelfOutcome>,
    /// リビジョンを問わず指定した弾に絞る。空なら絞らず、複数指定したらいずれかに一致する記録を残す。
    pub card_sets: Vec<u32>,
}

impl RecordFilter {
    /// 対戦の種類の並び。画面はこの順に並べる。
    pub const KINDS: [MatchKind; 5] = [
        MatchKind::Ranked,
        MatchKind::Room,
        MatchKind::Tournament,
        MatchKind::Cpu,
        MatchKind::Unknown,
    ];

    /// 相手のクラスの並び。画面はこの順に並べる。
    pub const OPPONENT_CLASSES: [Class; 7] = [
        Class::Forest,
        Class::Sword,
        Class::Rune,
        Class::Dragon,
        Class::Abyss,
        Class::Haven,
        Class::Portal,
    ];

    /// 効いている条件の数。「すべて」でない欄の数。
    ///
    /// 対戦の種類と相手のクラスは、1つ以上選んでいれば1つと数える。
    pub fn active_count(&self) -> usize {
        usize::from(self.player.is_some())
            + usize::from(!self.kinds.is_empty())
            + usize::from(self.deck.is_some())
            + usize::from(self.environment.is_some())
            + usize::from(self.period.is_some())
            + usize::from(!self.opponent_classes.is_empty())
            + usize::from(self.tag.is_some())
            + usize::from(self.needs_self)
            + usize::from(!self.self_archetypes.is_empty())
            + usize::from(!self.self_variants.is_empty())
            + usize::from(!self.self_attributes.is_empty())
            + usize::from(!self.opponent_archetypes.is_empty())
            + usize::from(!self.opponent_variants.is_empty())
            + usize::from(!self.opponent_attributes.is_empty())
            + usize::from(self.opponent_archetype_unconfirmed)
            + usize::from(!self.self_outcomes.is_empty())
            + usize::from(!self.card_sets.is_empty())
    }

    /// 条件が1つも効いていないか。
    pub fn is_empty(&self) -> bool {
        self.active_count() == 0
    }

    /// 全部の条件を外す。
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// 対戦の種類の選択を切り替える。並びは [`Self::KINDS`] の順に保つ。
    pub fn toggle_kind(&mut self, kind: MatchKind) {
        toggle(&mut self.kinds, kind, &Self::KINDS);
    }

    /// 相手のクラスの選択を切り替える。並びは [`Self::OPPONENT_CLASSES`] の順に保つ。
    pub fn toggle_opponent_class(&mut self, class: Class) {
        toggle(&mut self.opponent_classes, class, &Self::OPPONENT_CLASSES);
    }

    /// 自分の席のアーキタイプの選択を切り替える。
    pub fn toggle_self_archetype(&mut self, archetype: ArchetypeId) {
        toggle_id(&mut self.self_archetypes, archetype);
    }

    /// 自分の席の細分の選択を切り替える。
    pub fn toggle_self_variant(&mut self, variant: VariantId) {
        toggle_id(&mut self.self_variants, variant);
    }

    /// 相手の席のアーキタイプの選択を切り替える。
    pub fn toggle_opponent_archetype(&mut self, archetype: ArchetypeId) {
        toggle_id(&mut self.opponent_archetypes, archetype);
    }

    /// 相手の席の細分の選択を切り替える。
    pub fn toggle_opponent_variant(&mut self, variant: VariantId) {
        toggle_id(&mut self.opponent_variants, variant);
    }

    /// 自分の席のアーキタイプの属性の選択を切り替える。
    pub fn toggle_self_attribute(&mut self, attribute: &str) {
        toggle_string(&mut self.self_attributes, attribute);
    }

    /// 相手の席のアーキタイプの属性の選択を切り替える。
    pub fn toggle_opponent_attribute(&mut self, attribute: &str) {
        toggle_string(&mut self.opponent_attributes, attribute);
    }

    /// 自分から見た勝敗の選択を切り替える。並びは [`SelfOutcome::ALL`] の順に保つ。
    pub fn toggle_self_outcome(&mut self, outcome: SelfOutcome) {
        toggle(&mut self.self_outcomes, outcome, &SelfOutcome::ALL);
    }

    /// 弾の選択を切り替える。
    pub fn toggle_card_set(&mut self, card_set: u32) {
        toggle_id(&mut self.card_sets, card_set);
    }

    /// `summary` が全部の条件に適合するか。`now` は期間の基準の時刻（UNIXの秒）。
    /// 「自分」の席は `summary.self_seat`。
    pub fn matches(&self, summary: &RecordSummary, now: i64) -> bool {
        self.matches_at(summary, now, summary.self_seat, false)
    }

    /// `summary` が絞り込み条件をすべて満たすか。自分と相手は `viewpoint` を基準に判定する。
    /// `played_period_only` が真なら対戦時刻だけを期間と照らし合わせ、対戦時刻が無い記録は期間で絞り込まない。
    pub(crate) fn matches_at(
        &self,
        summary: &RecordSummary,
        now: i64,
        viewpoint: Option<Seat>,
        played_period_only: bool,
    ) -> bool {
        if let Some(player) = &self.player
            && !summary
                .players
                .iter()
                .any(|seat| seat.player_id == Some(player.id()))
        {
            return false;
        }
        if !self.kinds.is_empty() && !self.kinds.contains(&summary.match_kind) {
            return false;
        }
        if let Some(deck) = self.deck
            && !viewpoint.is_some_and(|seat| {
                summary.players[seat.index()]
                    .deck_version
                    .as_ref()
                    .is_some_and(|link| link.deck_id == deck)
            })
        {
            return false;
        }
        if let Some(environment) = self.environment
            && summary.environment() != Some(environment)
        {
            return false;
        }
        if let Some(period) = self.period {
            let time = if played_period_only {
                summary.played_at_seconds
            } else {
                Some(summary.time_seconds())
            };
            if time.is_some_and(|time| now.saturating_sub(time) > period.seconds()) {
                return false;
            }
        }
        if !self.opponent_classes.is_empty() {
            let Some(seat) = viewpoint else {
                return false;
            };
            let opponent = summary.players[seat.other().index()].seat_class();
            if !opponent.is_some_and(|class| self.opponent_classes.contains(&class)) {
                return false;
            }
        }
        match &self.tag {
            Some(TagFilter::Tag(tag)) => {
                if !summary.tags.iter().any(|current| current == tag) {
                    return false;
                }
            }
            Some(TagFilter::None) => {
                if !summary.tags.is_empty() {
                    return false;
                }
            }
            None => {}
        }
        let archetype_matches = |player: &RecordPlayer,
                                 types: &[ArchetypeId],
                                 variants: &[VariantId],
                                 attributes: &[String]|
         -> bool {
            let Some(tag) = &player.archetype.archetype else {
                return types.is_empty() && variants.is_empty() && attributes.is_empty();
            };
            if !types.is_empty() && !types.contains(&tag.id) {
                return false;
            }
            if !variants.is_empty()
                && !player
                    .archetype
                    .variant
                    .as_ref()
                    .is_some_and(|variant| variants.contains(&variant.id))
            {
                return false;
            }
            if !attributes.is_empty()
                && !tag
                    .attributes
                    .iter()
                    .any(|attribute| attributes.contains(&attribute.name))
            {
                return false;
            }
            true
        };
        if !self.self_archetypes.is_empty()
            || !self.self_variants.is_empty()
            || !self.self_attributes.is_empty()
        {
            let Some(seat) = viewpoint else {
                return false;
            };
            if !archetype_matches(
                &summary.players[seat.index()],
                &self.self_archetypes,
                &self.self_variants,
                &self.self_attributes,
            ) {
                return false;
            }
        }
        if !self.opponent_archetypes.is_empty()
            || !self.opponent_variants.is_empty()
            || !self.opponent_attributes.is_empty()
        {
            let Some(seat) = viewpoint else {
                return false;
            };
            if !archetype_matches(
                &summary.players[seat.other().index()],
                &self.opponent_archetypes,
                &self.opponent_variants,
                &self.opponent_attributes,
            ) {
                return false;
            }
        }
        if self.opponent_archetype_unconfirmed {
            let Some(seat) = viewpoint else {
                return false;
            };
            let source = summary.players[seat.other().index()].archetype.source;
            if !matches!(
                source,
                SeatArchetypeSource::Unconfirmed | SeatArchetypeSource::Auto
            ) {
                return false;
            }
        }
        if !self.self_outcomes.is_empty() {
            let Some(seat) = viewpoint else {
                return false;
            };
            let outcome = match summary.outcome {
                crate::RecordOutcome::FirstWins => Some(if seat == crate::Seat::First {
                    SelfOutcome::Win
                } else {
                    SelfOutcome::Loss
                }),
                crate::RecordOutcome::SecondWins => Some(if seat == crate::Seat::Second {
                    SelfOutcome::Win
                } else {
                    SelfOutcome::Loss
                }),
                crate::RecordOutcome::Draw => Some(SelfOutcome::Draw),
                crate::RecordOutcome::Unfinished | crate::RecordOutcome::Unknown => None,
            };
            let Some(outcome) = outcome else {
                return false;
            };
            if !self.self_outcomes.contains(&outcome) {
                return false;
            }
        }
        if !self.card_sets.is_empty() && !self.card_sets.contains(&summary.card_set) {
            return false;
        }
        !(self.needs_self && !summary.self_unset())
    }
}

impl PlayerFilter {
    /// 絞り込むプレイヤーのID。
    pub const fn id(self) -> PlayerId {
        match self {
            Self::SelfSeat => PlayerId::SELF,
            Self::Unknown => PlayerId::UNKNOWN,
            Self::Named(id) => id,
        }
    }
}

/// 絞り込みの欄に出す、名前のあるプレイヤー。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterPlayer {
    pub id: PlayerId,
    pub name: String,
}

/// 絞り込みの欄に出す、自分のデッキ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterDeck {
    pub id: DeckId,
    pub name: String,
}

/// 絞り込みの欄に出す、タグとその件数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterTag {
    pub name: String,
    pub count: usize,
}

/// 絞り込みの欄に出す、アーキタイプとそのアーキタイプを持つ記録の数。同じ名前のアーキタイプが別のクラスにもありうる。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterArchetype {
    pub id: ArchetypeId,
    pub class: Class,
    pub name: String,
    pub count: usize,
}

/// 絞り込みの欄に出す、細分とその数。同じ名前の細分が別のアーキタイプにもありうる。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterVariant {
    pub id: VariantId,
    /// この細分のアーキタイプ。
    pub archetype: ArchetypeId,
    pub name: String,
    pub count: usize,
}

/// 絞り込みの欄に出す、アーキタイプの属性とその数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterAttribute {
    pub name: String,
    pub count: usize,
}

/// 絞り込みの欄に出す、弾とその数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterCardSet {
    pub card_set: u32,
    pub count: usize,
}

/// 自分か相手の席に対するアーキタイプの絞り込みの選択肢。
/// 件数はその席だけを数える。他の条件を指定せずにその項目で絞ったときに残る記録の数。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilterSeatArchetypes {
    /// アーキタイプ（多い順、同じならIDの昇順）。
    pub types: Vec<FilterArchetype>,
    /// 細分（多い順、同じならIDの昇順）。
    pub variants: Vec<FilterVariant>,
    /// アーキタイプの属性（多い順、同じなら名前の昇順）。
    pub attributes: Vec<FilterAttribute>,
}

impl FilterSeatArchetypes {
    fn of<'a>(players: impl Iterator<Item = &'a RecordPlayer>) -> Self {
        let mut types: BTreeMap<ArchetypeId, FilterArchetype> = BTreeMap::new();
        let mut variants: BTreeMap<VariantId, FilterVariant> = BTreeMap::new();
        let mut attributes: BTreeMap<&str, usize> = BTreeMap::new();
        for player in players {
            let Some(tag) = &player.archetype.archetype else {
                continue;
            };
            types
                .entry(tag.id)
                .or_insert_with(|| FilterArchetype {
                    id: tag.id,
                    class: tag.class,
                    name: tag.name.clone(),
                    count: 0,
                })
                .count += 1;
            if let Some(variant) = &player.archetype.variant {
                variants
                    .entry(variant.id)
                    .or_insert_with(|| FilterVariant {
                        id: variant.id,
                        archetype: tag.id,
                        name: variant.name.clone(),
                        count: 0,
                    })
                    .count += 1;
            }
            for attribute in &tag.attributes {
                *attributes.entry(&attribute.name).or_default() += 1;
            }
        }
        // 安定ソートで同数の選択肢の順序を保つ。アーキタイプと細分はID順、属性は名前順。
        let mut types: Vec<FilterArchetype> = types.into_values().collect();
        types.sort_by_key(|choice| Reverse(choice.count));
        let mut variants: Vec<FilterVariant> = variants.into_values().collect();
        variants.sort_by_key(|choice| Reverse(choice.count));
        let mut attributes: Vec<FilterAttribute> = attributes
            .into_iter()
            .map(|(name, count)| FilterAttribute {
                name: name.to_string(),
                count,
            })
            .collect();
        attributes.sort_by_key(|choice| Reverse(choice.count));
        Self {
            types,
            variants,
            attributes,
        }
    }
}

/// 絞り込みの欄の選択肢。絞り込む前の全部の記録から作る。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecordFilterChoices {
    /// 記録のどれかの席に当たっている、名前のあるプレイヤー（名前の昇順）。
    pub players: Vec<FilterPlayer>,
    /// 「自分」の席に結んだデッキ（名前の昇順）。
    pub decks: Vec<FilterDeck>,
    /// 記録にある環境（新しい順）。
    pub environments: Vec<Environment>,
    /// タグと、そのタグを持つ記録の数（多い順、同じなら文字列の昇順）。
    pub tags: Vec<FilterTag>,
    /// タグを1つも持たない記録の数。
    pub untagged: usize,
    /// 「自分が未設定」の記録の数。
    pub needs_self: usize,
    /// 「自分」の席のアーキタイプ。
    pub self_archetypes: FilterSeatArchetypes,
    /// 相手の席のアーキタイプ。「自分」の席がある記録だけで数える。
    pub opponent_archetypes: FilterSeatArchetypes,
    /// 記録にある弾と件数（新しい順）。
    pub card_sets: Vec<FilterCardSet>,
}

impl RecordFilterChoices {
    /// 記録の並びから選択肢を作る。ごみ箱の外の記録だけを渡す。
    pub fn of(records: &[RecordSummary]) -> Self {
        let mut players: Vec<FilterPlayer> = Vec::new();
        let mut decks: Vec<FilterDeck> = Vec::new();
        let mut environments: Vec<Environment> = Vec::new();
        let mut tags: Vec<FilterTag> = Vec::new();
        let mut untagged = 0;
        let mut needs_self = 0;
        let mut card_sets: BTreeMap<u32, usize> = BTreeMap::new();
        for summary in records {
            *card_sets.entry(summary.card_set).or_default() += 1;
            for seat in &summary.players {
                let Some(id) = seat.player_id else {
                    continue;
                };
                if id == PlayerId::SELF || id == PlayerId::UNKNOWN {
                    continue;
                }
                if let PlayerName::Named(name) = &seat.name
                    && !players.iter().any(|player| player.id == id)
                {
                    players.push(FilterPlayer {
                        id,
                        name: name.clone(),
                    });
                }
            }
            if let Some(seat) = summary.self_seat
                && let Some(link) = &summary.players[seat.index()].deck_version
                && !decks.iter().any(|deck| deck.id == link.deck_id)
            {
                decks.push(FilterDeck {
                    id: link.deck_id,
                    name: link.deck_name.clone(),
                });
            }
            if let Some(environment) = summary.environment()
                && !environments.contains(&environment)
            {
                environments.push(environment);
            }
            if summary.tags.is_empty() {
                untagged += 1;
            }
            for tag in &summary.tags {
                match tags.iter_mut().find(|choice| &choice.name == tag) {
                    Some(choice) => choice.count += 1,
                    None => tags.push(FilterTag {
                        name: tag.clone(),
                        count: 1,
                    }),
                }
            }
            if summary.self_unset() {
                needs_self += 1;
            }
        }
        players.sort_by(|left, right| left.name.cmp(&right.name).then(left.id.cmp(&right.id)));
        decks.sort_by(|left, right| left.name.cmp(&right.name).then(left.id.cmp(&right.id)));
        environments.sort_by(|left, right| right.cmp(left));
        tags.sort_by(|left, right| {
            right
                .count
                .cmp(&left.count)
                .then_with(|| left.name.cmp(&right.name))
        });
        let card_sets = card_sets
            .into_iter()
            .rev()
            .map(|(card_set, count)| FilterCardSet { card_set, count })
            .collect();
        let seats = |opponent: bool| {
            records.iter().filter_map(move |summary| {
                let seat = summary.self_seat?;
                let seat = if opponent { seat.other() } else { seat };
                Some(&summary.players[seat.index()])
            })
        };
        Self {
            players,
            decks,
            environments,
            tags,
            untagged,
            needs_self,
            self_archetypes: FilterSeatArchetypes::of(seats(false)),
            opponent_archetypes: FilterSeatArchetypes::of(seats(true)),
            card_sets,
        }
    }
}

/// IDがあれば取り除き、無ければ末尾に追加する。ID順には並べ替えない。
fn toggle_id<T: PartialEq + Copy>(values: &mut Vec<T>, value: T) {
    match values.iter().position(|current| *current == value) {
        Some(index) => {
            values.remove(index);
        }
        None => values.push(value),
    }
}

fn toggle_string(values: &mut Vec<String>, value: &str) {
    match values.iter().position(|current| current == value) {
        Some(index) => {
            values.remove(index);
        }
        None => values.push(value.to_string()),
    }
}

/// `values` に `value` を入れるか外す。並びは `order` の順に保つ。
fn toggle<T: PartialEq + Copy>(values: &mut Vec<T>, value: T, order: &[T]) {
    match values.iter().position(|current| *current == value) {
        Some(index) => {
            values.remove(index);
        }
        None => {
            let position = order
                .iter()
                .position(|current| *current == value)
                .unwrap_or(order.len());
            let at = values
                .iter()
                .position(|current| {
                    order
                        .iter()
                        .position(|candidate| candidate == current)
                        .unwrap_or(order.len())
                        > position
                })
                .unwrap_or(values.len());
            values.insert(at, value);
        }
    }
}
