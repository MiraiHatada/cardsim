//! 絞り込みの欄の表示データ。
//!
//! 条件と選択肢から欄を組み立てる。押したときに当てる条件は、選択肢ごとに [`FilterValue`] で持つ。
//! 条件そのものは `cardsim-app` の [`cardsim_app::RecordFilter`] が持つ。

use cardsim_app::{
    DeckId, Environment, FilterPeriod, Labels, MatchKind, PlayerFilter, RecordFilter,
    RecordFilterChoices, TagFilter,
};

/// 絞り込みの欄の選択肢1つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterItem {
    pub label: String,
    pub selected: bool,
    /// 押したときに当てる条件。
    pub value: FilterValue,
}

/// 絞り込みの欄に並ぶ欄1つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterField {
    pub heading: String,
    /// どの欄か。要素のIDを決めるのに使う。
    pub slot: FilterSlot,
    pub kind: FilterKind,
}

/// 絞り込みの欄の中の、どの欄か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterSlot {
    Player,
    Kind,
    Deck,
    Environment,
    Period,
    OpponentClass,
    Tag,
    NeedsSelf,
}

/// 絞り込みの欄の形。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterKind {
    /// 1つを選ぶドロップダウン。`value` は現在の値。
    Select {
        value: String,
        items: Vec<FilterItem>,
    },
    /// いくつでも選べる丸い札。
    Chips(Vec<FilterItem>),
    /// フォルダのような一覧。押すと選び、もう一度押すと外れる。
    Rows(Vec<FilterItem>),
    /// 押すと入る・外れる1行。
    Toggle(FilterItem),
}

/// 絞り込みの欄を押したときに当てる条件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterValue {
    /// プレイヤー。`None` は「すべて」。
    Player(Option<PlayerFilter>),
    /// 対戦の種類。
    Kind(MatchKind),
    /// 自分のデッキ。`None` は「すべて」。
    Deck(Option<DeckId>),
    /// 環境。`None` は「すべて」。
    Environment(Option<Environment>),
    /// 期間。`None` は「すべて」。
    Period(Option<FilterPeriod>),
    /// 相手のクラス。
    OpponentClass(cardsim_app::Class),
    /// タグ。`None` は「すべて」。
    Tag(Option<TagFilter>),
    /// 「自分が未設定」。
    NeedsSelf,
}

/// 絞り込みの欄。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterPanel {
    pub open: bool,
    pub heading: String,
    /// 畳むボタンの記号。
    pub fold: String,
    /// 畳んだ帯を開く記号。
    pub unfold: String,
    /// 畳んだ帯の読み上げ。
    pub strip: String,
    /// 効いている条件の数。
    pub active: usize,
    /// 「すべて外す」の文。条件が効いていなければ `None`。
    pub clear: Option<String>,
    pub fields: Vec<FilterField>,
}

impl FilterPanel {
    /// 条件と選択肢から、欄の表示データを作る。
    pub(super) fn of(
        filter: &RecordFilter,
        choices: &RecordFilterChoices,
        open: bool,
        labels: Labels,
    ) -> Self {
        let all = labels.record_filter_all().to_string();
        let player_value = match filter.player {
            None => all.clone(),
            Some(PlayerFilter::SelfSeat) => labels.record_self().to_string(),
            Some(PlayerFilter::Unknown) => labels.record_player_unknown().to_string(),
            Some(PlayerFilter::Named(id)) => choices
                .players
                .iter()
                .find(|player| player.id == id)
                .map_or_else(
                    || labels.record_blank().to_string(),
                    |player| player.name.clone(),
                ),
        };
        let player_items = std::iter::once(FilterItem {
            label: all.clone(),
            selected: filter.player.is_none(),
            value: FilterValue::Player(None),
        })
        .chain([
            FilterItem {
                label: labels.record_self().to_string(),
                selected: filter.player == Some(PlayerFilter::SelfSeat),
                value: FilterValue::Player(Some(PlayerFilter::SelfSeat)),
            },
            FilterItem {
                label: labels.record_player_unknown().to_string(),
                selected: filter.player == Some(PlayerFilter::Unknown),
                value: FilterValue::Player(Some(PlayerFilter::Unknown)),
            },
        ])
        .chain(choices.players.iter().map(|player| FilterItem {
            label: player.name.clone(),
            selected: filter.player == Some(PlayerFilter::Named(player.id)),
            value: FilterValue::Player(Some(PlayerFilter::Named(player.id))),
        }))
        .collect();

        let kinds = RecordFilter::KINDS
            .iter()
            .map(|kind| FilterItem {
                label: labels.match_kind(*kind).to_string(),
                selected: filter.kinds.contains(kind),
                value: FilterValue::Kind(*kind),
            })
            .collect();

        let deck_value = filter
            .deck
            .map(|deck| {
                choices
                    .decks
                    .iter()
                    .find(|choice| choice.id == deck)
                    .map_or_else(
                        || labels.record_blank().to_string(),
                        |choice| choice.name.clone(),
                    )
            })
            .unwrap_or_else(|| all.clone());
        let deck_items = std::iter::once(FilterItem {
            label: all.clone(),
            selected: filter.deck.is_none(),
            value: FilterValue::Deck(None),
        })
        .chain(choices.decks.iter().map(|deck| FilterItem {
            label: deck.name.clone(),
            selected: filter.deck == Some(deck.id),
            value: FilterValue::Deck(Some(deck.id)),
        }))
        .collect();

        let environment_value = filter
            .environment
            .map(|environment| labels.environment(environment))
            .unwrap_or_else(|| all.clone());
        let environment_items = std::iter::once(FilterItem {
            label: all.clone(),
            selected: filter.environment.is_none(),
            value: FilterValue::Environment(None),
        })
        .chain(choices.environments.iter().map(|environment| FilterItem {
            label: labels.environment(*environment),
            selected: filter.environment == Some(*environment),
            value: FilterValue::Environment(Some(*environment)),
        }))
        .collect();

        let period_value = filter
            .period
            .map(|period| labels.record_filter_period_choice(period))
            .unwrap_or_else(|| all.clone());
        let period_items = std::iter::once(FilterItem {
            label: all.clone(),
            selected: filter.period.is_none(),
            value: FilterValue::Period(None),
        })
        .chain(FilterPeriod::ALL.into_iter().map(|period| FilterItem {
            label: labels.record_filter_period_choice(period),
            selected: filter.period == Some(period),
            value: FilterValue::Period(Some(period)),
        }))
        .collect();

        let classes = RecordFilter::OPPONENT_CLASSES
            .iter()
            .map(|class| FilterItem {
                label: labels.class_name(*class).to_string(),
                selected: filter.opponent_classes.contains(class),
                value: FilterValue::OpponentClass(*class),
            })
            .collect();

        let tags = choices
            .tags
            .iter()
            .map(|tag| FilterItem {
                label: labels.record_filter_tag_row(&tag.name, tag.count),
                selected: filter.tag == Some(TagFilter::Tag(tag.name.clone())),
                value: FilterValue::Tag(Some(TagFilter::Tag(tag.name.clone()))),
            })
            .chain(std::iter::once(FilterItem {
                label: labels.record_filter_untagged(choices.untagged),
                selected: filter.tag == Some(TagFilter::None),
                value: FilterValue::Tag(Some(TagFilter::None)),
            }))
            .collect();

        Self {
            open,
            heading: labels.record_filter_heading().to_string(),
            fold: labels.record_filter_fold().to_string(),
            unfold: labels.record_filter_unfold().to_string(),
            strip: labels.record_filter_strip(filter.active_count()),
            active: filter.active_count(),
            clear: (filter.active_count() > 0).then(|| labels.record_filter_clear().to_string()),
            fields: vec![
                FilterField {
                    heading: labels.record_filter_player().to_string(),
                    slot: FilterSlot::Player,
                    kind: FilterKind::Select {
                        value: player_value,
                        items: player_items,
                    },
                },
                FilterField {
                    heading: labels.record_filter_kind().to_string(),
                    slot: FilterSlot::Kind,
                    kind: FilterKind::Chips(kinds),
                },
                FilterField {
                    heading: labels.record_filter_deck().to_string(),
                    slot: FilterSlot::Deck,
                    kind: FilterKind::Select {
                        value: deck_value,
                        items: deck_items,
                    },
                },
                FilterField {
                    heading: labels.record_filter_environment().to_string(),
                    slot: FilterSlot::Environment,
                    kind: FilterKind::Select {
                        value: environment_value,
                        items: environment_items,
                    },
                },
                FilterField {
                    heading: labels.record_filter_period().to_string(),
                    slot: FilterSlot::Period,
                    kind: FilterKind::Select {
                        value: period_value,
                        items: period_items,
                    },
                },
                FilterField {
                    heading: labels.record_filter_opponent_class().to_string(),
                    slot: FilterSlot::OpponentClass,
                    kind: FilterKind::Chips(classes),
                },
                FilterField {
                    heading: labels.record_filter_tag().to_string(),
                    slot: FilterSlot::Tag,
                    kind: FilterKind::Rows(tags),
                },
                FilterField {
                    heading: String::new(),
                    slot: FilterSlot::NeedsSelf,
                    kind: FilterKind::Toggle(FilterItem {
                        label: labels.record_filter_needs_self(choices.needs_self),
                        selected: filter.needs_self,
                        value: FilterValue::NeedsSelf,
                    }),
                },
            ],
        }
    }
}

impl FilterPanel {
    /// 描く文字を全部返す。
    pub fn texts(&self) -> Vec<String> {
        let mut texts = vec![
            self.heading.clone(),
            self.fold.clone(),
            self.unfold.clone(),
            self.strip.clone(),
        ];
        texts.extend(self.clear.iter().cloned());
        for field in &self.fields {
            if !field.heading.is_empty() {
                texts.push(field.heading.clone());
            }
            match &field.kind {
                FilterKind::Select { value, items } => {
                    texts.push(value.clone());
                    texts.extend(items.iter().map(|item| item.label.clone()));
                }
                FilterKind::Chips(items) | FilterKind::Rows(items) => {
                    texts.extend(items.iter().map(|item| item.label.clone()));
                }
                FilterKind::Toggle(item) => texts.push(item.label.clone()),
            }
        }
        texts
    }
}
