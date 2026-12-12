//! 記録の一覧の絞り込み。
//!
//! 条件は [`RecordFilter`] が持ち、記録1件が適合するかは [`RecordFilter::matches`] が決める。
//! 画面は条件を集めて並べるだけで、適合するかの判定を持たない。
//! 選択肢は絞り込む前の全部の記録から作る。
//! 期間の基準の時刻は引数で受ける（この crate は時計を読まない）。

use cardsim_store::{DeckId, MatchKind, PlayerId};

use crate::{Class, Environment, PlayerName, RecordSummary};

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

    /// `summary` が全部の条件に適合するか。`now` は期間の基準の時刻（UNIXの秒）。
    pub fn matches(&self, summary: &RecordSummary, now: i64) -> bool {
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
            && !summary.self_seat.is_some_and(|seat| {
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
        if let Some(period) = self.period
            && now.saturating_sub(summary.time_seconds()) > period.seconds()
        {
            return false;
        }
        if !self.opponent_classes.is_empty() {
            let Some(seat) = summary.self_seat else {
                return false;
            };
            let opponent = summary.players[seat.other().index()].deck_class;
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
        for summary in records {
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
        Self {
            players,
            decks,
            environments,
            tags,
            untagged,
            needs_self,
        }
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
