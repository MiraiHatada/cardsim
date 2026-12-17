//! 視点と集計軸、除外の順序、重複の扱い、既定の条件、勝率の区間を確かめる。

use std::path::{Path, PathBuf};

use cardsim_app::{
    ArchetypeId, ArchetypeTag, ArchetypeVariant, BuiltinArchetypes, Class, DeckId, DeckVersionId,
    DeckVersionLink, FilterPeriod, Hash, LocalTime, MatchKind, PlayerId, PlayerName, RecordId,
    RecordLibrary, RecordOutcome, RecordPlayer, RecordSummary, Seat, SeatArchetypeSource,
    SeatArchetypeView, TagFilter, UserStore, VariantId, WinRateAxis, WinRateCondition,
    WinRateCounts, WinRateExcluded, WinRateReport, WinRateValue, count_win_rates,
    deck_win_rate_condition,
};

const NOW: i64 = 1_800_000_000;
const DAY: i64 = 24 * 60 * 60;

fn time() -> LocalTime {
    LocalTime {
        year: 2026,
        month: 12,
        day: 12,
        hour: 12,
        minute: 0,
    }
}

fn seat(player_id: Option<PlayerId>, class: Option<Class>) -> RecordPlayer {
    let name = match player_id {
        Some(PlayerId::SELF) => PlayerName::Own,
        Some(PlayerId::UNKNOWN) => PlayerName::Unknown,
        Some(id) => PlayerName::Named(format!("player {}", id.raw())),
        None => PlayerName::Blank,
    };
    RecordPlayer {
        deck_name: None,
        deck_class: class,
        name,
        agent: "human".to_string(),
        player_id,
        deck_version: None,
        archetype: SeatArchetypeView::unconfirmed(),
    }
}

fn with_deck(
    mut player: RecordPlayer,
    deck: DeckId,
    version: DeckVersionId,
    name: &str,
    number: u32,
    class: Class,
) -> RecordPlayer {
    player.deck_version = Some(DeckVersionLink {
        version_id: version,
        deck_id: deck,
        deck_name: name.to_string(),
        deck_class: class,
        number,
        deleted: false,
        archetype: None,
    });
    player
}

fn with_type(
    mut player: RecordPlayer,
    source: SeatArchetypeSource,
    id: i64,
    name: &str,
    variant: Option<(i64, &str)>,
) -> RecordPlayer {
    player.archetype = SeatArchetypeView {
        source,
        archetype: Some(ArchetypeTag {
            id: ArchetypeId::new(id),
            name: name.to_string(),
            class: Class::Sword,
            attributes: Vec::new(),
            builtin: false,
        }),
        variant: variant.map(|(id, name)| ArchetypeVariant {
            id: VariantId::new(id),
            name: name.to_string(),
        }),
    };
    player
}

fn record(id: i64, hash: u64, first: RecordPlayer, second: RecordPlayer) -> RecordSummary {
    let self_seat = match (first.player_id, second.player_id) {
        (Some(PlayerId::SELF), Some(PlayerId::SELF)) => None,
        (Some(PlayerId::SELF), _) => Some(Seat::First),
        (_, Some(PlayerId::SELF)) => Some(Seat::Second),
        _ => None,
    };
    RecordSummary {
        id: RecordId::new(id),
        hash: Hash::new(hash),
        card_set: 10,
        revision: 0,
        match_kind: MatchKind::Ranked,
        played_at: Some(time()),
        played_at_seconds: Some(NOW),
        added_at: time(),
        added_at_seconds: NOW,
        self_seat,
        players: [first, second],
        outcome: RecordOutcome::FirstWins,
        steps: 1,
        turns: 1,
        name: None,
        tags: Vec::new(),
        memo: String::new(),
        branch: false,
    }
}

fn set_played_at(summary: &mut RecordSummary, time: Option<i64>) {
    summary.played_at_seconds = time;
    summary.played_at = time.map(|_| self::time());
}

fn own_first(id: i64, hash: u64, outcome: RecordOutcome) -> RecordSummary {
    let mut summary = record(
        id,
        hash,
        seat(Some(PlayerId::SELF), Some(Class::Sword)),
        seat(None, Some(Class::Dragon)),
    );
    summary.outcome = outcome;
    summary
}

fn round5(value: f64) -> f64 {
    (value * 100_000.0).round() / 100_000.0
}

fn assert_interval(
    rows: &[cardsim_app::WinRateRow],
    wins: usize,
    losses: usize,
    lower: f64,
    upper: f64,
) {
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.counts.wins + row.counts.losses, wins + losses);
    assert_eq!(row.counts.wins, wins);
    assert_eq!(row.counts.losses, losses);
    let rate = row.win_rate.expect("a decided row has a rate");
    assert_eq!(round5(rate), round5(wins as f64 / (wins + losses) as f64));
    assert_eq!(round5(row.lower.expect("a lower bound")), lower);
    assert_eq!(round5(row.upper.expect("an upper bound")), upper);
}

#[test]
fn wilson_intervals_match_the_hand_computed_values() {
    let condition = WinRateCondition::default();
    let cases: [(usize, usize, f64, f64); 4] = [
        (2, 1, 0.20766, 0.93851),
        (100, 50, 0.58790, 0.73711),
        (0, 10, 0.0, 0.27753),
        (10, 0, 0.72247, 1.0),
    ];
    let mut id = 0;
    for (wins, losses, lower, upper) in cases {
        let mut records = Vec::new();
        for _ in 0..wins {
            id += 1;
            records.push(own_first(id, id as u64, RecordOutcome::FirstWins));
        }
        for _ in 0..losses {
            id += 1;
            records.push(own_first(id, id as u64, RecordOutcome::SecondWins));
        }
        let report = count_win_rates(&records, &condition, NOW).expect("no repeated axis");
        assert_interval(&report.rows, wins, losses, lower, upper);
    }

    // 勝ち・負け・引き分けの合計が0なら、勝率と区間は無い。
    let unfinished = own_first(900, 900, RecordOutcome::Unfinished);
    let unknown = own_first(901, 901, RecordOutcome::Unknown);
    let report =
        count_win_rates(&[unfinished, unknown], &condition, NOW).expect("no repeated axis");
    assert_eq!(report.rows.len(), 1);
    let row = &report.rows[0];
    assert_eq!(row.counts.unfinished, 1);
    assert_eq!(row.counts.unknown, 1);
    assert_eq!(row.win_rate, None);
    assert_eq!(row.lower, None);
    assert_eq!(row.upper, None);
}

#[test]
fn records_take_the_first_reason_that_excludes_them() {
    let mut condition = WinRateCondition::default();
    condition.filter.period = Some(FilterPeriod::Week);

    let mut cpu = own_first(1, 1, RecordOutcome::FirstWins);
    cpu.match_kind = MatchKind::Cpu;

    // 視点の席が無い記録が2件。対戦時刻も無い2件目は「視点の席なし」だけに数える。
    let no_viewpoint = record(
        2,
        2,
        seat(Some(PlayerId::UNKNOWN), Some(Class::Sword)),
        seat(None, Some(Class::Dragon)),
    );
    let mut no_viewpoint_no_time = record(
        3,
        3,
        seat(Some(PlayerId::UNKNOWN), Some(Class::Sword)),
        seat(None, Some(Class::Dragon)),
    );
    set_played_at(&mut no_viewpoint_no_time, None);

    // 期間の指定があるときに対戦時刻が無い記録。
    let mut no_time = own_first(4, 4, RecordOutcome::FirstWins);
    set_played_at(&mut no_time, None);

    // 途中で終わった分岐の記録。「分岐」で除外し、途中終了には数えない。
    let mut branch = own_first(5, 5, RecordOutcome::Unfinished);
    branch.branch = true;

    // 同じ対局の2件。IDの小さい方を残す。
    let first_copy = own_first(6, 100, RecordOutcome::FirstWins);
    let second_copy = own_first(7, 100, RecordOutcome::SecondWins);

    // ハッシュと対戦時刻が同じでも、分岐で除外した記録は重複判定の対象にしない。
    let mut branch_copy = own_first(8, 101, RecordOutcome::FirstWins);
    branch_copy.branch = true;
    let kept_after_branch = own_first(9, 101, RecordOutcome::SecondWins);

    let draw = own_first(10, 102, RecordOutcome::Draw);
    let unfinished = own_first(11, 103, RecordOutcome::Unfinished);
    let unknown = own_first(12, 104, RecordOutcome::Unknown);

    let records = [
        cpu,
        no_viewpoint,
        no_viewpoint_no_time,
        no_time,
        branch,
        first_copy,
        second_copy,
        branch_copy,
        kept_after_branch,
        draw,
        unfinished,
        unknown,
    ];
    let report = count_win_rates(&records, &condition, NOW).expect("no repeated axis");
    let row = &report.rows[0];
    // 数えた記録：ID6（勝ち）、ID9（負け）、ID10（引き分け）、ID11（途中）、ID12（不明）。
    assert_eq!(row.counts.wins, 1);
    assert_eq!(row.counts.losses, 1);
    assert_eq!(row.counts.draws, 1);
    assert_eq!(row.counts.unfinished, 1);
    assert_eq!(row.counts.unknown, 1);
    assert_eq!(
        report.excluded.no_viewpoint, 2,
        "the missing time does not change the reason for a record without a viewpoint seat"
    );
    assert_eq!(report.excluded.no_played_at, 1);
    assert_eq!(report.excluded.branch, 2);
    assert_eq!(report.excluded.duplicate, 1);

    // 視点の席が必要な条件では、席の無い記録は絞り込みで落ち、除外件数には入らない。
    let mut with_class = condition.clone();
    with_class.filter.opponent_classes = vec![Class::Dragon];
    let no_seat = record(
        20,
        20,
        seat(Some(PlayerId::UNKNOWN), Some(Class::Sword)),
        seat(None, Some(Class::Dragon)),
    );
    let report = count_win_rates(&[no_seat], &with_class, NOW).expect("no repeated axis");
    assert_eq!(report.rows[0].counts, WinRateCounts::default());
    assert_eq!(report.excluded, WinRateExcluded::default());
}

#[test]
fn same_hash_records_merge_only_when_their_played_times_do_not_disagree() {
    let condition = WinRateCondition::default();

    // 同じ時刻の2件は1件。IDの小さい方を残す。
    let first = own_first(1, 7, RecordOutcome::FirstWins);
    let mut second = own_first(2, 7, RecordOutcome::SecondWins);
    second.tags = vec!["後".to_string()];
    let report = count_win_rates(&[second.clone(), first.clone()], &condition, NOW)
        .expect("no repeated axis");
    assert_eq!(report.rows[0].counts.wins, 1);
    assert_eq!(report.rows[0].counts.losses, 0);
    assert_eq!(report.excluded.duplicate, 1);

    // 対戦時刻が違えば、別の対局として2件とも数える。
    let mut early = own_first(3, 8, RecordOutcome::FirstWins);
    set_played_at(&mut early, Some(NOW - 100));
    let late = own_first(4, 8, RecordOutcome::SecondWins);
    let report = count_win_rates(&[late, early], &condition, NOW).expect("no repeated axis");
    assert_eq!(report.rows[0].counts.wins, 1);
    assert_eq!(report.rows[0].counts.losses, 1);
    assert_eq!(report.excluded.duplicate, 0);

    // 時刻のある1件と無い1件は1件。時刻のある方を残す。
    let mut untimed = own_first(5, 9, RecordOutcome::SecondWins);
    set_played_at(&mut untimed, None);
    let timed = own_first(6, 9, RecordOutcome::FirstWins);
    let report = count_win_rates(&[untimed, timed], &condition, NOW).expect("no repeated axis");
    assert_eq!(report.rows[0].counts.wins, 1);
    assert_eq!(report.rows[0].counts.losses, 0);
    assert_eq!(report.excluded.duplicate, 1);

    // どれも時刻が無ければ1件。IDの小さい方を残す。
    let mut first_untimed = own_first(7, 10, RecordOutcome::FirstWins);
    set_played_at(&mut first_untimed, None);
    let mut second_untimed = own_first(8, 10, RecordOutcome::SecondWins);
    set_played_at(&mut second_untimed, None);
    let report = count_win_rates(&[second_untimed, first_untimed], &condition, NOW)
        .expect("no repeated axis");
    assert_eq!(report.rows[0].counts.wins, 1);
    assert_eq!(report.rows[0].counts.losses, 0);
    assert_eq!(report.excluded.duplicate, 1);

    // 片方だけに付いたタグで絞ると、残った1件が数えられる。
    let mut untagged = own_first(9, 11, RecordOutcome::SecondWins);
    untagged.tags.clear();
    let mut tagged = own_first(10, 11, RecordOutcome::FirstWins);
    tagged.tags = vec!["印".to_string()];
    let mut only_tagged = condition.clone();
    only_tagged.filter.tag = Some(TagFilter::Tag("印".to_string()));
    let report = count_win_rates(&[untagged, tagged], &only_tagged, NOW).expect("no repeated axis");
    assert_eq!(report.rows[0].counts.wins, 1);
    assert_eq!(report.rows[0].counts.losses, 0);
    assert_eq!(report.excluded.duplicate, 0);
}

#[test]
fn outcomes_follow_the_viewpoint_seat_and_swap_the_two_sides() {
    let condition = WinRateCondition {
        axes: vec![WinRateAxis::SeatOrder],
        ..WinRateCondition::default()
    };

    // 先攻の自分が勝つ記録と、後攻の自分が先攻の相手に負ける記録。
    let self_first_win = own_first(1, 1, RecordOutcome::FirstWins);
    let mut self_second_loss = record(
        2,
        2,
        seat(None, Some(Class::Dragon)),
        seat(Some(PlayerId::SELF), Some(Class::Sword)),
    );
    self_second_loss.outcome = RecordOutcome::FirstWins;
    let report = count_win_rates(&[self_second_loss, self_first_win], &condition, NOW)
        .expect("no repeated axis");
    let first_row = report
        .rows
        .iter()
        .find(|row| row.values[0].value == WinRateValue::Seat(Seat::First))
        .expect("the first-seat row");
    assert_eq!(first_row.counts.wins, 1);
    assert_eq!(first_row.counts.losses, 0);
    let second_row = report
        .rows
        .iter()
        .find(|row| row.values[0].value == WinRateValue::Seat(Seat::Second))
        .expect("the second-seat row");
    assert_eq!(second_row.counts.wins, 0);
    assert_eq!(second_row.counts.losses, 1);

    // 相手プレイヤーを視点にすると、絞り込みと集計でも両者のデッキの扱いが入れ替わる。
    let other = PlayerId::new(5);
    let own_deck = DeckId::new(10);
    let other_deck = DeckId::new(20);
    let own_version = DeckVersionId::new(100);
    let other_version = DeckVersionId::new(200);
    let first = with_deck(
        seat(Some(PlayerId::SELF), Some(Class::Sword)),
        own_deck,
        own_version,
        "自分のデッキ",
        1,
        Class::Sword,
    );
    let second = with_deck(
        seat(Some(other), Some(Class::Dragon)),
        other_deck,
        other_version,
        "相手のデッキ",
        1,
        Class::Dragon,
    );
    let mut summary = record(10, 10, first, second);
    summary.outcome = RecordOutcome::SecondWins;

    let mut as_other = WinRateCondition {
        viewpoint: other,
        ..WinRateCondition::default()
    };
    as_other.filter.deck = Some(other_deck);
    as_other.filter.opponent_classes = vec![Class::Sword];
    as_other.axes = vec![
        WinRateAxis::SelfDeck,
        WinRateAxis::OpponentClass,
        WinRateAxis::SeatOrder,
    ];
    let report =
        count_win_rates(std::slice::from_ref(&summary), &as_other, NOW).expect("no repeated axis");
    let row = &report.rows[0];
    assert_eq!(
        row.values[0].value,
        WinRateValue::Deck {
            id: other_deck,
            name: "相手のデッキ".to_string(),
        }
    );
    assert_eq!(row.values[1].value, WinRateValue::Class(Class::Sword));
    assert_eq!(row.counts.wins, 1);

    let mut as_self = WinRateCondition::default();
    as_self.filter.deck = Some(own_deck);
    as_self.filter.opponent_classes = vec![Class::Dragon];
    as_self.axes = vec![WinRateAxis::SelfDeck, WinRateAxis::OpponentClass];
    let report =
        count_win_rates(std::slice::from_ref(&summary), &as_self, NOW).expect("no repeated axis");
    let row = &report.rows[0];
    assert_eq!(
        row.values[0].value,
        WinRateValue::Deck {
            id: own_deck,
            name: "自分のデッキ".to_string(),
        }
    );
    assert_eq!(row.values[1].value, WinRateValue::Class(Class::Dragon));
    assert_eq!(row.counts.losses, 1);

    // 両席とも自分の記録は「視点の席なし」として除外する。
    let both = record(
        11,
        11,
        seat(Some(PlayerId::SELF), Some(Class::Sword)),
        seat(Some(PlayerId::SELF), Some(Class::Dragon)),
    );
    let report = count_win_rates(
        std::slice::from_ref(&both),
        &WinRateCondition::default(),
        NOW,
    )
    .expect("no repeated axis");
    // 軸が無ければ、数える記録が無くても全体の行が1つ出る。勝率は無い。
    assert_eq!(report.rows.len(), 1);
    assert_eq!(report.rows[0].values, []);
    assert_eq!(report.rows[0].counts, WinRateCounts::default());
    assert_eq!(report.rows[0].win_rate, None);
    assert_eq!(report.excluded.no_viewpoint, 1);
    // 視点の席が必要な条件では、この記録は絞り込みを通らない。
    let report =
        count_win_rates(std::slice::from_ref(&both), &as_self, NOW).expect("no repeated axis");
    assert!(report.rows.is_empty());
    assert_eq!(report.excluded, WinRateExcluded::default());
}

#[test]
fn axes_group_two_values_unknown_rows_no_variant_and_the_same_name() {
    let deck_one = DeckId::new(1);
    let deck_two = DeckId::new(2);
    let version_one = DeckVersionId::new(11);
    let version_two = DeckVersionId::new(12);
    let other_deck_version = DeckVersionId::new(13);
    let opponent_dragon = seat(None, Some(Class::Dragon));

    let decked = |name: &str, deck: DeckId, version: DeckVersionId| {
        let number = if version == version_two { 2 } else { 1 };
        with_deck(
            seat(Some(PlayerId::SELF), Some(Class::Sword)),
            deck,
            version,
            name,
            number,
            Class::Sword,
        )
    };
    let mut first = record(
        1,
        1,
        with_type(
            decked("同名デッキ", deck_one, version_one),
            SeatArchetypeSource::Human,
            10,
            "型甲",
            Some((100, "細分甲")),
        ),
        with_type(
            opponent_dragon.clone(),
            SeatArchetypeSource::Human,
            20,
            "型乙",
            None,
        ),
    );
    first.outcome = RecordOutcome::FirstWins;

    let mut second = record(
        2,
        2,
        with_type(
            decked("同名デッキ", deck_two, other_deck_version),
            SeatArchetypeSource::Human,
            10,
            "型甲",
            Some((100, "細分甲")),
        ),
        with_type(
            opponent_dragon.clone(),
            SeatArchetypeSource::Human,
            20,
            "型乙",
            None,
        ),
    );
    second.outcome = RecordOutcome::SecondWins;

    let mut unknown_opponent = record(
        3,
        3,
        with_type(
            decked("同名デッキ", deck_one, version_two),
            SeatArchetypeSource::Auto,
            10,
            "型甲",
            Some((100, "細分甲")),
        ),
        seat(None, None),
    );
    unknown_opponent.outcome = RecordOutcome::Draw;

    let mut no_variant = record(
        4,
        4,
        with_type(
            seat(Some(PlayerId::SELF), Some(Class::Sword)),
            SeatArchetypeSource::Human,
            10,
            "型甲",
            None,
        ),
        opponent_dragon.clone(),
    );
    no_variant.outcome = RecordOutcome::Unfinished;

    let mut other_type = record(
        5,
        5,
        with_type(
            decked("同名デッキ", deck_one, version_one),
            SeatArchetypeSource::Human,
            11,
            "型丙",
            None,
        ),
        opponent_dragon.clone(),
    );
    other_type.outcome = RecordOutcome::Unknown;

    let records = vec![
        first.clone(),
        second.clone(),
        unknown_opponent.clone(),
        no_variant.clone(),
        other_type.clone(),
    ];

    // デッキと相手クラスで集計する。同名でもIDが異なるデッキは別の行に分かれる。
    let two_axes = WinRateCondition {
        axes: vec![WinRateAxis::SelfDeck, WinRateAxis::OpponentClass],
        ..WinRateCondition::default()
    };
    let report = count_win_rates(&records, &two_axes, NOW).expect("no repeated axis");
    let deck_row = |deck: DeckId| {
        report
            .rows
            .iter()
            .find(|row| {
                row.values[0].value
                    == WinRateValue::Deck {
                        id: deck,
                        name: "同名デッキ".to_string(),
                    }
                    && row.values[1].value == WinRateValue::Class(Class::Dragon)
            })
            .expect("the deck row")
    };
    assert_eq!(deck_row(deck_one).counts.wins, 1);
    assert_eq!(deck_row(deck_two).counts.losses, 1);
    assert_eq!(
        report
            .rows
            .iter()
            .filter(|row| {
                matches!(row.values[0].value, WinRateValue::Deck { .. })
                    && matches!(row.values[1].value, WinRateValue::Class(_))
            })
            .count(),
        2,
        "two decks with the same name stay apart"
    );
    let unknown_deck_row = report
        .rows
        .iter()
        .find(|row| row.values[0].value == WinRateValue::Unknown)
        .expect("the unknown deck row");
    assert_eq!(unknown_deck_row.counts.unfinished, 1);
    let unknown_class_row = report
        .rows
        .iter()
        .find(|row| row.values[1].value == WinRateValue::Unknown)
        .expect("the unknown class row");
    assert_eq!(unknown_class_row.counts.draws, 1);

    // 軸なしは全体で1行。
    let report =
        count_win_rates(&records, &WinRateCondition::default(), NOW).expect("no repeated axis");
    assert_eq!(report.rows.len(), 1);
    assert_eq!(report.rows[0].counts.wins, 1);
    assert_eq!(report.rows[0].counts.losses, 1);
    assert_eq!(report.rows[0].counts.draws, 1);
    assert_eq!(report.rows[0].counts.unfinished, 1);
    assert_eq!(report.rows[0].counts.unknown, 1);

    // 自動で付いただけのアーキタイプは「分からない」、細分の無いアーキタイプは「細分なし」。
    let type_and_variant = WinRateCondition {
        axes: vec![WinRateAxis::SelfArchetype, WinRateAxis::SelfVariant],
        ..WinRateCondition::default()
    };
    let report = count_win_rates(&records, &type_and_variant, NOW).expect("no repeated axis");
    let find = |archetype: &WinRateValue, variant: &WinRateValue| {
        report
            .rows
            .iter()
            .find(|row| &row.values[0].value == archetype && &row.values[1].value == variant)
            .expect("the type and variant row")
    };
    let type_a = WinRateValue::Archetype {
        id: ArchetypeId::new(10),
        name: "型甲".to_string(),
    };
    let variant_a = WinRateValue::Variant {
        id: VariantId::new(100),
        name: "細分甲".to_string(),
    };
    let variant_row = find(&type_a, &variant_a);
    assert_eq!(variant_row.counts.wins, 1);
    assert_eq!(variant_row.counts.losses, 1);
    let no_variant_row = find(&type_a, &WinRateValue::NoVariant);
    assert_eq!(no_variant_row.counts.unfinished, 1);
    let auto_row = find(&WinRateValue::Unknown, &WinRateValue::Unknown);
    assert_eq!(auto_row.counts.draws, 1);
    let other_row = find(
        &WinRateValue::Archetype {
            id: ArchetypeId::new(11),
            name: "型丙".to_string(),
        },
        &WinRateValue::NoVariant,
    );
    assert_eq!(other_row.counts.unknown, 1);

    // アーキタイプだけで集計すると、細分の有無にかかわらず同じ行に入る。
    let archetype_only = WinRateCondition {
        axes: vec![WinRateAxis::SelfArchetype],
        ..WinRateCondition::default()
    };
    let report = count_win_rates(&records, &archetype_only, NOW).expect("no repeated axis");
    let type_a_row = report
        .rows
        .iter()
        .find(|row| row.values[0].value == type_a)
        .expect("the type row");
    assert_eq!(type_a_row.counts.wins, 1);
    assert_eq!(type_a_row.counts.losses, 1);
    assert_eq!(type_a_row.counts.unfinished, 1);

    // 版ごとに集計しても、デッキごとに集計しても結果ごとの合計は同じ。
    let by_version = WinRateCondition {
        axes: vec![WinRateAxis::SelfDeckVersion],
        ..WinRateCondition::default()
    };
    let by_version_report = count_win_rates(&records, &by_version, NOW).expect("no repeated axis");
    let by_deck = WinRateCondition {
        axes: vec![WinRateAxis::SelfDeck],
        ..WinRateCondition::default()
    };
    let by_deck_report = count_win_rates(&records, &by_deck, NOW).expect("no repeated axis");
    let sum = |report: &WinRateReport| {
        report
            .rows
            .iter()
            .fold(WinRateCounts::default(), |mut total, row| {
                total.wins += row.counts.wins;
                total.losses += row.counts.losses;
                total.draws += row.counts.draws;
                total.unfinished += row.counts.unfinished;
                total.unknown += row.counts.unknown;
                total
            })
    };
    assert_eq!(sum(&by_version_report), sum(&by_deck_report));
    // 名前が同じでも、版ごとに別の行になる。同じデッキの版は番号で見分けられる。
    let version_row = |id: DeckVersionId, number: u32| {
        let value = WinRateValue::DeckVersion {
            id,
            deck_name: "同名デッキ".to_string(),
            number,
        };
        by_version_report
            .rows
            .iter()
            .find(|row| row.values[0].value == value)
            .expect("the version row")
            .counts
    };
    assert_eq!(
        version_row(version_one, 1),
        WinRateCounts {
            wins: 1,
            unknown: 1,
            ..WinRateCounts::default()
        }
    );
    assert_eq!(
        version_row(version_two, 2),
        WinRateCounts {
            draws: 1,
            ..WinRateCounts::default()
        }
    );
    assert_eq!(
        version_row(other_deck_version, 1),
        WinRateCounts {
            losses: 1,
            ..WinRateCounts::default()
        }
    );
    assert_eq!(
        by_version_report.rows.len(),
        4,
        "the three versions and the unknown version"
    );

    // 入力順を逆にしても結果は変わらない。
    let mut reversed = records.clone();
    reversed.reverse();
    let report_a = count_win_rates(&records, &type_and_variant, NOW).expect("no repeated axis");
    let report_b = count_win_rates(&reversed, &type_and_variant, NOW).expect("no repeated axis");
    assert_eq!(report_a, report_b);
    let totals: Vec<usize> = report_a
        .rows
        .iter()
        .map(|row| row.counts.decided())
        .collect();
    assert!(totals.windows(2).all(|pair| pair[0] >= pair[1]));
}

#[test]
fn the_default_deck_condition_excludes_computer_matches_and_keeps_unknown_kinds() {
    let deck = DeckId::new(1);
    let version = DeckVersionId::new(11);
    let own = with_deck(
        seat(Some(PlayerId::SELF), Some(Class::Sword)),
        deck,
        version,
        "テストデッキ",
        1,
        Class::Sword,
    );
    let opponent = seat(None, Some(Class::Dragon));
    let cpu = {
        let mut summary = record(1, 1, own.clone(), opponent.clone());
        summary.match_kind = MatchKind::Cpu;
        summary.outcome = RecordOutcome::FirstWins;
        summary
    };
    let unknown_kind = {
        let mut summary = record(2, 2, own.clone(), opponent.clone());
        summary.match_kind = MatchKind::Unknown;
        summary.outcome = RecordOutcome::FirstWins;
        summary
    };
    let ranked = {
        let mut summary = record(3, 3, own.clone(), opponent.clone());
        summary.match_kind = MatchKind::Ranked;
        summary.outcome = RecordOutcome::SecondWins;
        summary
    };
    let another_deck = {
        let other = with_deck(
            seat(Some(PlayerId::SELF), Some(Class::Sword)),
            DeckId::new(2),
            DeckVersionId::new(21),
            "別のデッキ",
            1,
            Class::Sword,
        );
        record(4, 4, other, opponent.clone())
    };
    let condition = deck_win_rate_condition(deck);
    assert_eq!(
        condition.axes,
        [WinRateAxis::SelfDeck, WinRateAxis::OpponentClass]
    );
    let report = count_win_rates(&[cpu, unknown_kind, ranked, another_deck], &condition, NOW)
        .expect("no repeated axis");
    assert_eq!(report.rows.len(), 1);
    let row = &report.rows[0];
    assert_eq!(row.counts.wins, 1);
    assert_eq!(row.counts.losses, 1);
    assert_eq!(report.excluded, WinRateExcluded::default());
}

#[test]
fn a_period_compares_only_played_times_in_the_win_rates() {
    let mut condition = WinRateCondition::default();
    condition.filter.period = Some(FilterPeriod::Week);

    let inside = own_first(1, 1, RecordOutcome::FirstWins);
    let mut boundary = own_first(2, 2, RecordOutcome::FirstWins);
    set_played_at(&mut boundary, Some(NOW - 7 * DAY));
    let mut too_old = own_first(3, 3, RecordOutcome::FirstWins);
    set_played_at(&mut too_old, Some(NOW - 7 * DAY - 1));
    let mut no_played_time = own_first(4, 4, RecordOutcome::FirstWins);
    set_played_at(&mut no_played_time, None);

    let report = count_win_rates(
        &[inside, boundary, too_old, no_played_time],
        &condition,
        NOW,
    )
    .expect("no repeated axis");
    assert_eq!(report.rows.len(), 1);
    assert_eq!(report.rows[0].counts.wins, 2);
    assert_eq!(report.excluded.no_played_at, 1);
}

#[test]
fn a_repeated_axis_is_refused() {
    let condition = WinRateCondition {
        axes: vec![WinRateAxis::SelfDeck, WinRateAxis::SelfDeck],
        ..WinRateCondition::default()
    };
    assert!(count_win_rates(&[], &condition, NOW).is_err());
}

/// テスト用のDBのパス。
fn temp_store(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "cardsim-app-win-rate-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("a temporary root");
    root.join("user").join("cardsim.db")
}

fn clean(path: &Path) {
    let root = path
        .parent()
        .and_then(Path::parent)
        .expect("the db is under the temporary root");
    let _ = std::fs::remove_dir_all(root);
}

const STORE_RECORD: &str = r#"kamo 1 record full
format rotation environment:10.0
seat first player:"Alice" agent:human class:sword
seat second player:"Bob" agent:human class:dragon
viewpoint none
hand first:visible second:hidden

deck first source:declared
card 101 count:1
end-deck

deck second source:declared
card 201 count:1
end-deck

opening
mulligan first return:-
mulligan second return:-
turn 1 first
end
result first-wins
"#;

/// ごみ箱の外の記録だけが入力になる。
#[test]
fn only_records_outside_the_trash_are_counted() {
    let path = temp_store("trash");
    let mut store = UserStore::open(&path).expect("the store opens");
    let trashed = {
        let mut write = store.write().expect("the write starts");
        let id = write
            .insert_record(STORE_RECORD)
            .expect("the winning record is inserted");
        write
            .set_record_player(id, Seat::First, Some(PlayerId::SELF))
            .expect("the first seat is the user");
        write.commit().expect("the write commits");
        id
    };
    let live = {
        let mut write = store.write().expect("the write starts");
        let id = write
            .insert_record(&STORE_RECORD.replace("result first-wins", "result second-wins"))
            .expect("the losing record is inserted");
        write
            .set_record_player(id, Seat::First, Some(PlayerId::SELF))
            .expect("the first seat is the user");
        write.commit().expect("the write commits");
        id
    };
    store.trash_record(trashed).expect("the record is trashed");
    let library = RecordLibrary::open(&store, &BuiltinArchetypes::default());
    assert_eq!(library.error, None);
    assert_eq!(
        library
            .records
            .iter()
            .map(|summary| summary.id)
            .collect::<Vec<_>>(),
        [live]
    );
    let report = count_win_rates(&library.records, &WinRateCondition::default(), NOW)
        .expect("no repeated axis");
    assert_eq!(report.rows.len(), 1);
    assert_eq!(report.rows[0].counts.wins, 0);
    assert_eq!(report.rows[0].counts.losses, 1);
    drop(store);
    clean(&path);
}
