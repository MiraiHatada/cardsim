//! 記録の絞り込みの条件と、絞り込みの欄の選択肢。

use cardsim_app::{
    Class, DeckId, DeckVersionId, DeckVersionLink, Environment, FilterPeriod, LocalTime, MatchKind,
    PlayerFilter, PlayerId, PlayerName, RecordFilter, RecordFilterChoices, RecordOutcome,
    RecordPlayer, RecordSummary, Seat, TagFilter,
};

/// 表示用の時刻。期間の絞り込みは秒の欄を参照し、この値は参照しない。
fn time(day: u32) -> LocalTime {
    LocalTime {
        year: 2026,
        month: 12,
        day,
        hour: 12,
        minute: 0,
    }
}

/// 席に当てたプレイヤーの情報。
fn seat(agent: &str, player: Option<PlayerId>, class: Option<Class>) -> RecordPlayer {
    RecordPlayer {
        deck_name: None,
        deck_class: class,
        name: player.map_or_else(
            || {
                if matches!(agent, "human" | "unknown") {
                    PlayerName::Blank
                } else {
                    PlayerName::Computer
                }
            },
            |id| match id {
                PlayerId::SELF => PlayerName::Own,
                PlayerId::UNKNOWN => PlayerName::Unknown,
                _ => PlayerName::Named(format!("player {id}")),
            },
        ),
        agent: agent.to_string(),
        player_id: player,
        deck_version: None,
        archetype: cardsim_app::SeatArchetypeView::unconfirmed(),
    }
}

/// 条件を当てる記録1件。ランクマッチで環境は10.0、対戦した時刻は `seconds`。
fn summary(id: i64, seconds: i64, first: RecordPlayer, second: RecordPlayer) -> RecordSummary {
    RecordSummary {
        id: cardsim_app::RecordId::new(id),
        hash: cardsim_app::Hash::new(u64::try_from(id).expect("an id fits in u64")),
        card_set: 10,
        revision: 0,
        match_kind: MatchKind::Ranked,
        played_at: Some(time(12)),
        played_at_seconds: Some(seconds),
        added_at: time(12),
        added_at_seconds: seconds,
        self_seat: match (first.player_id, second.player_id) {
            (Some(PlayerId::SELF), _) => Some(Seat::First),
            (_, Some(PlayerId::SELF)) => Some(Seat::Second),
            _ => None,
        },
        players: [first, second],
        outcome: RecordOutcome::FirstWins,
        steps: 10,
        turns: 5,
        name: None,
        tags: Vec::new(),
        memo: String::new(),
        branch: false,
    }
}

/// 期間の絞り込みの基準にする時刻（UNIXの秒）。
const NOW: i64 = 1_800_000_000;
const DAY: i64 = 24 * 60 * 60;

/// 自分が先攻で、相手がコンピュータの記録。
fn own_first(seconds: i64) -> RecordSummary {
    summary(
        1,
        seconds,
        seat("human", Some(PlayerId::SELF), Some(Class::Sword)),
        seat("random", None, Some(Class::Dragon)),
    )
}

// --- 「自分が未設定」 ---

/// (a) 人間の席にプレイヤーを当てていない記録は「自分が未設定」。
#[test]
fn a_human_seat_without_a_player_is_self_unset() {
    let record = summary(
        1,
        NOW,
        seat("human", None, Some(Class::Sword)),
        seat("random", None, Some(Class::Dragon)),
    );
    assert!(record.self_unset());
    assert_eq!(record.self_seat, None);
}

/// (b) どちらかの席を「自分」にした記録は当たらない。
#[test]
fn a_record_with_the_user_is_not_self_unset() {
    let record = own_first(NOW);
    assert!(!record.self_unset());
}

/// (c) 両方の席に「不明」か名前のあるプレイヤーを当てた記録は当たらない。
#[test]
fn a_record_whose_human_seats_are_named_is_not_self_unset() {
    let unknown = summary(
        2,
        NOW,
        seat("human", Some(PlayerId::UNKNOWN), Some(Class::Sword)),
        seat("human", Some(PlayerId::new(3)), Some(Class::Dragon)),
    );
    assert!(!unknown.self_unset());

    let named = summary(
        3,
        NOW,
        seat("human", Some(PlayerId::new(3)), Some(Class::Sword)),
        seat("human", Some(PlayerId::new(4)), Some(Class::Dragon)),
    );
    assert!(!named.self_unset());
}

/// (d) コンピュータの席は、プレイヤーを当てていなくても数えない。
#[test]
fn a_computer_seat_without_a_player_is_not_counted() {
    let record = summary(
        4,
        NOW,
        seat("human", Some(PlayerId::SELF), Some(Class::Sword)),
        seat("random", None, Some(Class::Dragon)),
    );
    assert!(!record.self_unset());

    // 両方ともコンピュータで、プレイヤーは当てていない。
    let computers = summary(
        5,
        NOW,
        seat("mcts", None, Some(Class::Sword)),
        seat("random", None, Some(Class::Dragon)),
    );
    assert!(!computers.self_unset());

    // 一方の人間の席に当てていなければ、コンピュータの席があっても当たる。
    let half = summary(
        6,
        NOW,
        seat("human", None, Some(Class::Sword)),
        seat("random", None, Some(Class::Dragon)),
    );
    assert!(
        half.self_unset(),
        "the computer seat is not counted, but the human one is"
    );
}

// --- 欄ごとの条件 ---

/// プレイヤーの欄は、どちらかの席に当てたプレイヤーで絞る。
#[test]
fn the_player_field_keeps_the_records_with_that_player_in_either_seat() {
    let mut filter = RecordFilter {
        player: Some(PlayerFilter::SelfSeat),
        ..RecordFilter::default()
    };
    assert!(filter.matches(&own_first(NOW), NOW));
    let second_self = summary(
        2,
        NOW,
        seat("random", None, Some(Class::Sword)),
        seat("human", Some(PlayerId::SELF), Some(Class::Dragon)),
    );
    assert!(filter.matches(&second_self, NOW));
    let unknown = summary(
        3,
        NOW,
        seat("human", Some(PlayerId::UNKNOWN), Some(Class::Sword)),
        seat("human", Some(PlayerId::new(5)), Some(Class::Dragon)),
    );
    assert!(!filter.matches(&unknown, NOW));

    filter.player = Some(PlayerFilter::Unknown);
    assert!(filter.matches(&unknown, NOW));
    assert!(!filter.matches(&own_first(NOW), NOW));

    filter.player = Some(PlayerFilter::Named(PlayerId::new(5)));
    assert!(filter.matches(&unknown, NOW));
    assert!(!filter.matches(&own_first(NOW), NOW));
}

/// 対戦の種類は、選んだどれかなら残す。何も選ばなければすべて。
#[test]
fn the_kind_field_keeps_any_of_the_selected_kinds() {
    let mut filter = RecordFilter::default();
    let mut cpu = own_first(NOW);
    cpu.match_kind = MatchKind::Cpu;
    assert!(filter.matches(&cpu, NOW), "no kind is every kind");

    filter.toggle_kind(MatchKind::Cpu);
    assert!(filter.matches(&cpu, NOW));
    assert!(
        !filter.matches(&own_first(NOW), NOW),
        "a ranked match is out"
    );

    filter.toggle_kind(MatchKind::Ranked);
    assert!(filter.matches(&own_first(NOW), NOW), "either kind is kept");
}

/// 自分のデッキの欄は、「自分」の席に結んだ版が属するデッキで絞る。
#[test]
fn the_deck_field_keeps_the_records_of_that_deck_in_the_user_seat() {
    let deck = DeckId::new(7);
    let filter = RecordFilter {
        deck: Some(deck),
        ..RecordFilter::default()
    };
    let mut linked = own_first(NOW);
    linked.players[0].deck_version = Some(DeckVersionLink {
        version_id: DeckVersionId::new(11),
        deck_id: deck,
        deck_name: "ランプ".to_string(),
        deck_class: Class::Dragon,
        number: 3,
        deleted: false,
        archetype: None,
    });
    assert!(filter.matches(&linked, NOW));
    assert!(
        !filter.matches(&own_first(NOW), NOW),
        "an unlinked seat is out"
    );

    // 相手の席に結んだデッキでは当たらない。
    let mut opponent = own_first(NOW);
    opponent.players[1].deck_version = Some(DeckVersionLink {
        version_id: DeckVersionId::new(12),
        deck_id: deck,
        deck_name: "ランプ".to_string(),
        deck_class: Class::Dragon,
        number: 3,
        deleted: false,
        archetype: None,
    });
    assert!(!filter.matches(&opponent, NOW));
}

/// 環境の欄は、その環境の記録だけを残す。
#[test]
fn the_environment_field_keeps_that_environment() {
    let filter = RecordFilter {
        environment: Some(Environment::new(10, 0)),
        ..RecordFilter::default()
    };
    assert!(filter.matches(&own_first(NOW), NOW));
    let mut older = own_first(NOW);
    older.revision = 1;
    assert!(!filter.matches(&older, NOW), "another revision is out");
}

/// 期間の欄は、対戦した時刻（無ければDBに入れた時刻）が基準からその日数の内なら残す。
/// ちょうど7日前は含み、それより1秒古い記録は含まない。
#[test]
fn the_period_field_includes_the_boundary() {
    let filter = RecordFilter {
        period: Some(FilterPeriod::Week),
        ..RecordFilter::default()
    };
    // 手で数えた値：7日は604800秒。
    const WEEK: i64 = 604_800;
    assert!(filter.matches(&own_first(NOW), NOW), "now");
    assert!(
        filter.matches(&own_first(NOW - WEEK), NOW),
        "exactly 7 days ago is inside"
    );
    assert!(
        !filter.matches(&own_first(NOW - WEEK - 1), NOW),
        "one second older is outside"
    );

    // 対戦した時刻が無ければ、DBに入れた時刻を使う。
    let mut added = own_first(NOW);
    added.played_at = None;
    added.played_at_seconds = None;
    assert!(filter.matches(&added, NOW), "the added time is inside");
    added.added_at_seconds = NOW - 30 * DAY;
    assert!(
        !filter.matches(&added, NOW),
        "the added time is outside the week"
    );
}

/// 相手のクラスの欄は、「自分」の席がある記録の、もう一方の席のクラスで絞る。
#[test]
fn the_opponent_class_field_needs_the_user_seat() {
    let mut filter = RecordFilter::default();
    filter.toggle_opponent_class(Class::Dragon);
    assert!(
        filter.matches(&own_first(NOW), NOW),
        "the opponent is a dragon"
    );

    // 「自分」の席のクラスでは当たらない。自分はロイヤルで、相手はドラゴン。
    filter.toggle_opponent_class(Class::Dragon);
    filter.toggle_opponent_class(Class::Sword);
    assert!(!filter.matches(&own_first(NOW), NOW));

    // 「自分」の席が無い記録は当たらない。
    filter.toggle_opponent_class(Class::Sword);
    filter.toggle_opponent_class(Class::Dragon);
    let no_self = summary(
        2,
        NOW,
        seat("human", Some(PlayerId::UNKNOWN), Some(Class::Sword)),
        seat("human", Some(PlayerId::new(3)), Some(Class::Dragon)),
    );
    assert!(!filter.matches(&no_self, NOW));

    // 相手が別のクラスなら当たらない。
    let mut other = own_first(NOW);
    other.players[1].deck_class = Some(Class::Haven);
    assert!(!filter.matches(&other, NOW));
}

/// 原文の相手クラスが `?` または `!` なら、結び付けたデッキのクラスで絞り込む。
#[test]
fn the_opponent_class_uses_the_linked_deck_class_when_the_seat_class_is_unreadable() {
    let mut linked = own_first(NOW);
    linked.players[1].deck_class = None;
    linked.players[1].deck_version = Some(DeckVersionLink {
        version_id: DeckVersionId::new(13),
        deck_id: DeckId::new(8),
        deck_name: "テストデッキ".to_string(),
        deck_class: Class::Dragon,
        number: 1,
        deleted: false,
        archetype: None,
    });
    let mut filter = RecordFilter::default();
    filter.toggle_opponent_class(Class::Dragon);
    assert!(filter.matches(&linked, NOW));
    filter.toggle_opponent_class(Class::Dragon);
    filter.toggle_opponent_class(Class::Sword);
    assert!(!filter.matches(&linked, NOW));
}

/// タグの欄は、そのタグを持つ記録か、タグを1つも持たない記録を残す。
#[test]
fn the_tag_field_keeps_the_tagged_or_the_untagged() {
    let mut tagged = own_first(NOW);
    tagged.tags = vec!["大会前".to_string()];
    let untagged = own_first(NOW);

    let mut filter = RecordFilter {
        tag: Some(TagFilter::Tag("大会前".to_string())),
        ..RecordFilter::default()
    };
    assert!(filter.matches(&tagged, NOW));
    assert!(!filter.matches(&untagged, NOW));

    filter.tag = Some(TagFilter::None);
    assert!(!filter.matches(&tagged, NOW));
    assert!(filter.matches(&untagged, NOW));
}

/// 「手が要るもの」の欄は、「自分が未設定」の記録だけを残す。
#[test]
fn the_needs_self_field_keeps_the_unset_records() {
    let filter = RecordFilter {
        needs_self: true,
        ..RecordFilter::default()
    };
    let unset = summary(
        2,
        NOW,
        seat("human", None, Some(Class::Sword)),
        seat("random", None, Some(Class::Dragon)),
    );
    assert!(filter.matches(&unset, NOW));
    assert!(!filter.matches(&own_first(NOW), NOW));
}

/// 欄どうしは「かつ」、同じ欄の中で選んだものは「または」。
#[test]
fn the_fields_are_combined_with_and() {
    let mut filter = RecordFilter {
        player: Some(PlayerFilter::SelfSeat),
        ..RecordFilter::default()
    };
    filter.toggle_kind(MatchKind::Cpu);
    assert!(!filter.matches(&own_first(NOW), NOW), "the kind is ranked");

    let mut cpu = own_first(NOW);
    cpu.match_kind = MatchKind::Cpu;
    assert!(filter.matches(&cpu, NOW));
    cpu.tags = vec!["配信".to_string()];
    filter.tag = Some(TagFilter::Tag("大会前".to_string()));
    assert!(!filter.matches(&cpu, NOW), "the tag does not match");
}

// --- 効いている条件の数 ---

/// 効いている条件の数は「すべて」でない欄の数で、複数選べる欄は1つと数える。
#[test]
fn the_active_count_counts_each_field_once() {
    let mut filter = RecordFilter::default();
    assert_eq!(filter.active_count(), 0);
    assert!(filter.is_empty());

    filter.toggle_kind(MatchKind::Cpu);
    filter.toggle_kind(MatchKind::Ranked);
    assert_eq!(filter.active_count(), 1, "the kinds are one field");

    filter.toggle_opponent_class(Class::Forest);
    filter.toggle_opponent_class(Class::Sword);
    assert_eq!(filter.active_count(), 2, "the classes are one field");

    filter.player = Some(PlayerFilter::Unknown);
    filter.deck = Some(DeckId::new(1));
    filter.environment = Some(Environment::new(10, 0));
    filter.period = Some(FilterPeriod::Month);
    filter.tag = Some(TagFilter::None);
    filter.needs_self = true;
    assert_eq!(filter.active_count(), 8);

    filter.clear();
    assert!(filter.is_empty());
}

// --- 選択肢 ---

/// 選択肢は全部の記録から作り、並びと件数が決まっている。
#[test]
fn the_choices_are_made_from_every_record() {
    let deck = DeckId::new(7);
    let mut first = own_first(NOW);
    first.players[0].deck_version = Some(DeckVersionLink {
        version_id: DeckVersionId::new(11),
        deck_id: deck,
        deck_name: "ランプ".to_string(),
        deck_class: Class::Dragon,
        number: 3,
        deleted: false,
        archetype: None,
    });
    first.tags = vec!["配信".to_string(), "大会前".to_string()];
    let mut second = own_first(NOW);
    second.players[0].player_id = Some(PlayerId::new(8));
    second.players[0].name = PlayerName::Named("Alice".to_string());
    second.players[0].deck_version = Some(DeckVersionLink {
        version_id: DeckVersionId::new(12),
        deck_id: deck,
        deck_name: "ランプ".to_string(),
        deck_class: Class::Dragon,
        number: 4,
        deleted: false,
        archetype: None,
    });
    second.tags = vec!["配信".to_string()];
    second.match_kind = MatchKind::Cpu;
    let mut third = own_first(NOW);
    third.revision = 1;
    third.players[0].player_id = Some(PlayerId::new(9));
    third.players[0].name = PlayerName::Named("Bob".to_string());
    third.players[1].player_id = None;
    third.players[1].agent = "human".to_string();
    third.players[1].name = PlayerName::Blank;

    let choices = RecordFilterChoices::of(&[first, second, third]);
    assert_eq!(
        choices.players,
        [
            cardsim_app::FilterPlayer {
                id: PlayerId::new(8),
                name: "Alice".to_string()
            },
            cardsim_app::FilterPlayer {
                id: PlayerId::new(9),
                name: "Bob".to_string()
            }
        ],
        "named players are sorted by name"
    );
    assert_eq!(
        choices.decks,
        [cardsim_app::FilterDeck {
            id: deck,
            name: "ランプ".to_string()
        }]
    );
    assert_eq!(
        choices.environments,
        [Environment::new(10, 1), Environment::new(10, 0)],
        "the newest environment first"
    );
    assert_eq!(
        choices.tags,
        [
            cardsim_app::FilterTag {
                name: "配信".to_string(),
                count: 2
            },
            cardsim_app::FilterTag {
                name: "大会前".to_string(),
                count: 1
            }
        ],
        "more records first, then by name"
    );
    assert_eq!(choices.untagged, 1);
    assert_eq!(
        choices.needs_self, 1,
        "the third record has an unset human seat"
    );
}
