//! 盤面の枠のカードIDを決める判断。
//!
//! 段を上から順に並べ、決まった段で返す。段を足すときは [`CardOutcome`] の値と [`decide_card`] の段を1つずつ足す。

use crate::board::{BoardIndex, Rect, slot_feature};
use crate::ncc::NccJudge;
use image::RgbaImage;
use std::collections::{HashMap, HashSet};

/// 枠のカードIDがどの段で決まったか、決まらなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardOutcome {
    /// 索引のマージンが下限以上だった。
    Index,
    /// 索引のマージンが足りず、相関の判定で決まった。
    Ncc,
    /// 候補が1枚も無かった。
    NoCandidates,
    /// 索引のマージンが足りず、相関の判定が使えなかった。
    LowMargin,
    /// 索引のマージンが足りず、相関の判定が断った。
    NccRefused,
}

impl CardOutcome {
    /// JSONに出す語。
    pub fn name(&self) -> &'static str {
        match self {
            CardOutcome::Index => "index",
            CardOutcome::Ncc => "ncc",
            CardOutcome::NoCandidates => "no_candidates",
            CardOutcome::LowMargin => "low_margin",
            CardOutcome::NccRefused => "ncc_refused",
        }
    }
}

/// 相関の判定の根拠。
#[derive(Clone, Debug, PartialEq)]
pub struct NccEvidence {
    /// 最良の相関。
    pub ncc: f32,
    /// 切り出し位置（倍率・中心x・中心y）。
    pub spec: [f32; 3],
    /// 2番手のカードID。
    pub second: Option<u32>,
    /// 最良と2番手の相関の差。
    pub diff: f32,
    /// 最良の見た目の画像のハッシュ。
    pub hash: String,
}

/// 枠のカードIDの判断の結果。
#[derive(Clone, Debug, PartialEq)]
pub struct CardDecision {
    /// 出すカードID。`outcome` が [`CardOutcome::Index`] か [`CardOutcome::Ncc`] のときだけ `Some`。
    pub card_id: Option<u32>,
    /// 最良の候補。判定で決まれば判定の答え、ほかは索引の最良（下限に届かなくても持つ）。
    pub best: Option<u32>,
    /// 索引の次点距離と最良距離の差。候補が無ければ `0.0`。
    pub margin: f32,
    pub outcome: CardOutcome,
    /// 判定で決まったときの根拠。
    pub ncc: Option<NccEvidence>,
}

/// 枠 `rect` のカードIDを決める。
///
/// 1. 索引で候補を距離順に並べる。候補が無ければ [`CardOutcome::NoCandidates`]。
/// 2. 最良と次点の距離の差が `gate` 以上なら最良を出す。
/// 3. 足りなければ `judge` が上位の候補を相関で並べ直す。
///    `judge` が無ければ [`CardOutcome::LowMargin`]、断れば [`CardOutcome::NccRefused`]、通れば判定の答えを出す。
pub fn decide_card(
    frame: &RgbaImage,
    rect: &Rect,
    index: &BoardIndex,
    allowed: Option<&HashSet<u32>>,
    gate: f32,
    judge: Option<&NccJudge>,
) -> CardDecision {
    let feat = slot_feature(frame, rect, index.mask);
    let mut per_card: HashMap<u32, f32> = HashMap::new();
    for t in &index.templates {
        if allowed.is_some_and(|a| !a.contains(&t.card_id)) {
            continue;
        }
        let d = crate::art::distance_sq(&feat, &t.feat);
        let e = per_card.entry(t.card_id).or_insert(f32::INFINITY);
        if d < *e {
            *e = d;
        }
    }
    let mut ranked: Vec<(u32, f32)> = per_card.into_iter().collect();
    ranked.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));

    let Some(&(top, top_distance)) = ranked.first() else {
        return CardDecision {
            card_id: None,
            best: None,
            margin: 0.0,
            outcome: CardOutcome::NoCandidates,
            ncc: None,
        };
    };
    let second_distance = ranked.get(1).map_or(f32::INFINITY, |(_, d)| *d);
    let margin = second_distance - top_distance;
    let undecided = |outcome| CardDecision {
        card_id: None,
        best: Some(top),
        margin,
        outcome,
        ncc: None,
    };

    if margin >= gate {
        return CardDecision {
            card_id: Some(top),
            ..undecided(CardOutcome::Index)
        };
    }

    let Some(judge) = judge else {
        return undecided(CardOutcome::LowMargin);
    };
    let candidates: Vec<u32> = ranked
        .iter()
        .take(judge.candidates)
        .map(|(id, _)| *id)
        .collect();
    let Some(guess) = judge.judge(frame, rect, &candidates) else {
        return undecided(CardOutcome::NccRefused);
    };
    let (id, hit) = guess.best;
    CardDecision {
        card_id: Some(id),
        best: Some(id),
        margin,
        outcome: CardOutcome::Ncc,
        ncc: Some(NccEvidence {
            ncc: hit.ncc,
            spec: [hit.spec.scale, hit.spec.center.0, hit.spec.center.1],
            second: guess.second.map(|(id, _)| id),
            diff: guess.diff,
            hash: guess.best_hash,
        }),
    }
}
