//! 視点のプレイヤーから見た対局記録を絞り込み、軸ごとに勝率を集計する。
//!
//! 読み込み済みの [`RecordSummary`] の並びを受け取り、DBには触れない。
//! 同じ対局は1件だけ数える。分岐の記録と視点の席が無い記録は数えない。
//! 結果は入力順に依存しない。

use std::collections::{BTreeMap, BTreeSet};

use cardsim_kamo::Hash;
use cardsim_store::{ArchetypeId, DeckId, DeckVersionId, MatchKind, PlayerId, RecordId, VariantId};

use crate::{
    Class, RecordFilter, RecordOutcome, RecordPlayer, RecordSummary, Seat, SeatArchetypeSource,
};

/// 勝率を集計する軸。同じ軸は重複して指定できない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WinRateAxis {
    /// 視点の席のデッキ。版は問わず、分からなければ「分からない」の行。
    SelfDeck,
    /// 視点の席のデッキの版。
    SelfDeckVersion,
    /// 視点の席のアーキタイプ。自動で付いただけのものは「分からない」の行。
    SelfArchetype,
    /// 視点の席の細分。アーキタイプが不明なら「分からない」の行。
    /// アーキタイプが判明していて細分が無ければ「細分なし」の行。
    SelfVariant,
    /// 相手プレイヤーのクラス。
    OpponentClass,
    /// 相手プレイヤーのアーキタイプ。
    OpponentArchetype,
    /// 相手プレイヤーの細分。
    OpponentVariant,
    /// 視点の席が先攻か後攻か。
    SeatOrder,
}

/// 集計と並べ替えに使うキー。値の種類と、その種類の中で値を識別する数値。
type AxisKey = (u8, i64);

/// 集計軸の値。デッキやアーキタイプなどは現在の名前を持つ。クラスと先攻・後攻の表示名は画面で付ける。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WinRateValue {
    /// 軸の値が分からない行。
    Unknown,
    /// 細分の無いアーキタイプの行。
    NoVariant,
    Deck {
        id: DeckId,
        name: String,
    },
    /// 同じデッキの版は名前が同じなので、版の番号で見分ける。
    DeckVersion {
        id: DeckVersionId,
        deck_name: String,
        number: u32,
    },
    Archetype {
        id: ArchetypeId,
        name: String,
    },
    Variant {
        id: VariantId,
        name: String,
    },
    Class(Class),
    Seat(Seat),
}

impl WinRateValue {
    /// 同じIDの値は名前にかかわらずまとめる。
    fn key(&self) -> AxisKey {
        match self {
            Self::Unknown => (0, 0),
            Self::NoVariant => (1, 0),
            Self::Deck { id, .. } => (2, id.raw()),
            Self::DeckVersion { id, .. } => (3, id.raw()),
            Self::Archetype { id, .. } => (4, id.raw()),
            Self::Variant { id, .. } => (5, id.raw()),
            Self::Class(class) => (
                6,
                match class {
                    Class::Neutral => 0,
                    Class::Forest => 1,
                    Class::Sword => 2,
                    Class::Rune => 3,
                    Class::Dragon => 4,
                    Class::Abyss => 5,
                    Class::Haven => 6,
                    Class::Portal => 7,
                },
            ),
            Self::Seat(seat) => (
                7,
                match seat {
                    Seat::First => 0,
                    Seat::Second => 1,
                },
            ),
        }
    }
}

/// 集計軸とその値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WinRateAxisValue {
    pub axis: WinRateAxis,
    pub value: WinRateValue,
}

/// 対局の結果ごとの件数。勝敗は視点のプレイヤーから見たもの。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WinRateCounts {
    pub wins: usize,
    pub losses: usize,
    pub draws: usize,
    pub unfinished: usize,
    pub unknown: usize,
}

impl WinRateCounts {
    /// 勝率の分母となる勝ち・負け・引き分けの合計。途中終了と結果不明は含めない。
    pub fn decided(self) -> usize {
        self.wins + self.losses + self.draws
    }
}

/// 絞り込みを通った後に除外した記録の件数。記録ごとに最初に当てはまる理由だけを数える。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WinRateExcluded {
    /// 視点の席が無い記録。
    pub no_viewpoint: usize,
    /// 期間の指定があるとき、対戦時刻が無い記録。
    pub no_played_at: usize,
    /// 分岐の記録。
    pub branch: usize,
    /// 同じ対局の2件目以降の記録。
    pub duplicate: usize,
}

/// 勝率の1行。
#[derive(Clone, Debug, PartialEq)]
pub struct WinRateRow {
    /// 束ねる軸の順に並べた値。
    pub values: Vec<WinRateAxisValue>,
    pub counts: WinRateCounts,
    /// 勝ち ÷（勝ち＋負け＋引き分け）。この合計が0なら `None`。
    pub win_rate: Option<f64>,
    /// ウィルソンの得点区間の下限。0以上。
    pub lower: Option<f64>,
    /// ウィルソンの得点区間の上限。1以下。
    pub upper: Option<f64>,
}

/// 勝率を数えた結果。
#[derive(Clone, Debug, PartialEq)]
pub struct WinRateReport {
    pub rows: Vec<WinRateRow>,
    pub excluded: WinRateExcluded,
}

/// 勝率を数える条件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WinRateCondition {
    /// 視点のプレイヤー。既定は「自分」。
    pub viewpoint: PlayerId,
    /// 絞り込み。既定はコンピュータとの対戦を除く全部の種類。
    pub filter: RecordFilter,
    /// 束ねる軸。空なら全体で1行。同じ軸を2度入れてはならない。
    pub axes: Vec<WinRateAxis>,
}

impl Default for WinRateCondition {
    fn default() -> Self {
        Self {
            viewpoint: PlayerId::SELF,
            filter: RecordFilter {
                kinds: RecordFilter::KINDS
                    .into_iter()
                    .filter(|kind| *kind != MatchKind::Cpu)
                    .collect(),
                ..RecordFilter::default()
            },
            axes: Vec::new(),
        }
    }
}

/// 「このデッキ（全部の版）× 相手のクラス」の条件。
pub fn deck_win_rate_condition(deck: DeckId) -> WinRateCondition {
    let mut condition = WinRateCondition::default();
    condition.filter.deck = Some(deck);
    condition.axes = vec![WinRateAxis::SelfDeck, WinRateAxis::OpponentClass];
    condition
}

/// `records` を `condition` で絞り込み、指定した軸でまとめて勝率を求める。`now` は期間の基準時刻（UNIX時刻の秒数）。
pub fn count_win_rates(
    records: &[RecordSummary],
    condition: &WinRateCondition,
    now: i64,
) -> Result<WinRateReport, String> {
    let mut seen = BTreeSet::new();
    for axis in &condition.axes {
        if !seen.insert(*axis) {
            return Err(format!("the axis {axis:?} appears more than once"));
        }
    }
    let mut excluded = WinRateExcluded::default();
    let mut kept: Vec<Kept<'_>> = Vec::new();
    for summary in records {
        let viewpoint = viewpoint_seat(summary, condition.viewpoint);
        // 対戦時刻が無い記録は期間で絞り込まず、視点の席を判定した後に除外する。
        if !condition.filter.matches_at(summary, now, viewpoint, true) {
            continue;
        }
        let Some(seat) = viewpoint else {
            excluded.no_viewpoint += 1;
            continue;
        };
        if condition.filter.period.is_some() && summary.played_at_seconds.is_none() {
            excluded.no_played_at += 1;
            continue;
        }
        if summary.branch {
            excluded.branch += 1;
            continue;
        }
        kept.push(Kept {
            id: summary.id,
            hash: summary.hash,
            played_at: summary.played_at_seconds,
            seat,
            summary,
        });
    }
    let mut groups: BTreeMap<Hash, Vec<Kept<'_>>> = BTreeMap::new();
    for record in kept {
        groups.entry(record.hash).or_default().push(record);
    }
    let mut rows: BTreeMap<Vec<AxisKey>, (Vec<WinRateAxisValue>, WinRateCounts)> = BTreeMap::new();
    // 軸が無ければ、数える記録が1件も無くても全体の行を返す。
    if condition.axes.is_empty() {
        rows.insert(Vec::new(), (Vec::new(), WinRateCounts::default()));
    }
    for group in groups.into_values() {
        let mut group = group;
        group.sort_by_key(|record| (record.played_at.is_none(), record.id));
        let has_played_at = group.iter().any(|record| record.played_at.is_some());
        let mut times = BTreeSet::new();
        let mut kept_unplayed = false;
        for record in group {
            match record.played_at {
                Some(time) => {
                    if !times.insert(time) {
                        excluded.duplicate += 1;
                        continue;
                    }
                }
                None => {
                    if has_played_at || kept_unplayed {
                        excluded.duplicate += 1;
                        continue;
                    }
                    kept_unplayed = true;
                }
            }
            let values: Vec<WinRateAxisValue> = condition
                .axes
                .iter()
                .map(|axis| axis_value(*axis, record.summary, record.seat))
                .collect();
            let key = values.iter().map(|value| value.value.key()).collect();
            let (_, counts) = rows
                .entry(key)
                .or_insert_with(|| (values, WinRateCounts::default()));
            match record.summary.outcome {
                RecordOutcome::FirstWins => {
                    if record.seat == Seat::First {
                        counts.wins += 1;
                    } else {
                        counts.losses += 1;
                    }
                }
                RecordOutcome::SecondWins => {
                    if record.seat == Seat::Second {
                        counts.wins += 1;
                    } else {
                        counts.losses += 1;
                    }
                }
                RecordOutcome::Draw => counts.draws += 1,
                RecordOutcome::Unfinished => counts.unfinished += 1,
                RecordOutcome::Unknown => counts.unknown += 1,
            }
        }
    }
    let mut rows: Vec<WinRateRow> = rows
        .into_values()
        .map(|(values, counts)| {
            let decided = counts.decided();
            let (win_rate, lower, upper) = match wilson_interval(counts.wins, decided) {
                Some((rate, lower, upper)) => (Some(rate), Some(lower), Some(upper)),
                None => (None, None, None),
            };
            WinRateRow {
                values,
                counts,
                win_rate,
                lower,
                upper,
            }
        })
        .collect();
    // 安定ソートで、件数が同じ行は軸の値順を保つ。
    rows.sort_by_key(|row| std::cmp::Reverse(row.counts.decided()));
    Ok(WinRateReport { rows, excluded })
}

/// 重複を取り除く前の集計候補。
struct Kept<'a> {
    id: RecordId,
    hash: Hash,
    played_at: Option<i64>,
    seat: Seat,
    summary: &'a RecordSummary,
}

/// 視点のプレイヤーに結び付いた席。両席に結び付いているか、どちらにも結び付いていなければ `None`。
fn viewpoint_seat(summary: &RecordSummary, player: PlayerId) -> Option<Seat> {
    let first = summary.players[0].player_id == Some(player);
    let second = summary.players[1].player_id == Some(player);
    match (first, second) {
        (true, false) => Some(Seat::First),
        (false, true) => Some(Seat::Second),
        _ => None,
    }
}

/// 指定した軸の値を記録から取り出す。
fn axis_value(axis: WinRateAxis, summary: &RecordSummary, seat: Seat) -> WinRateAxisValue {
    let player = &summary.players[seat.index()];
    let value = match axis {
        WinRateAxis::SelfDeck => match &player.deck_version {
            Some(link) => WinRateValue::Deck {
                id: link.deck_id,
                name: link.deck_name.clone(),
            },
            None => WinRateValue::Unknown,
        },
        WinRateAxis::SelfDeckVersion => match &player.deck_version {
            Some(link) => WinRateValue::DeckVersion {
                id: link.version_id,
                deck_name: link.deck_name.clone(),
                number: link.number,
            },
            None => WinRateValue::Unknown,
        },
        WinRateAxis::SelfArchetype => archetype_value(player, false),
        WinRateAxis::SelfVariant => archetype_value(player, true),
        WinRateAxis::OpponentClass => {
            let opponent: &RecordPlayer = &summary.players[seat.other().index()];
            match opponent.seat_class() {
                Some(class) => WinRateValue::Class(class),
                None => WinRateValue::Unknown,
            }
        }
        WinRateAxis::OpponentArchetype => {
            archetype_value(&summary.players[seat.other().index()], false)
        }
        WinRateAxis::OpponentVariant => {
            archetype_value(&summary.players[seat.other().index()], true)
        }
        WinRateAxis::SeatOrder => WinRateValue::Seat(seat),
    };
    WinRateAxisValue { axis, value }
}

/// アーキタイプまたは細分の値。自動で付いただけのアーキタイプは不明として扱う。
fn archetype_value(player: &RecordPlayer, variant: bool) -> WinRateValue {
    let tag = if player.archetype.source == SeatArchetypeSource::Auto {
        None
    } else {
        player.archetype.archetype.as_ref()
    };
    let Some(tag) = tag else {
        return WinRateValue::Unknown;
    };
    if variant {
        match &player.archetype.variant {
            Some(variant) => WinRateValue::Variant {
                id: variant.id,
                name: variant.name.clone(),
            },
            None => WinRateValue::NoVariant,
        }
    } else {
        WinRateValue::Archetype {
            id: tag.id,
            name: tag.name.clone(),
        }
    }
}

/// ウィルソンの得点区間（連続性の補正なし）。`decided` 戦のうち `wins` 戦に勝ったときの区間。
fn wilson_interval(wins: usize, decided: usize) -> Option<(f64, f64, f64)> {
    if decided == 0 {
        return None;
    }
    const Z: f64 = 1.959963984540054;
    let n = decided as f64;
    let p = wins as f64 / n;
    let z2 = Z * Z;
    let denominator = 1.0 + z2 / n;
    let center = (p + z2 / (2.0 * n)) / denominator;
    let margin = Z * (p * (1.0 - p) / n + z2 / (4.0 * n * n)).sqrt() / denominator;
    Some((p, (center - margin).max(0.0), (center + margin).min(1.0)))
}
