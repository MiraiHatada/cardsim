//! 隠れた値の抽選と、食い違いに応じた重みの調整。
//!
//! 食い違いは重みにだけ反映し、選択肢は消さない。

use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

use cardsim_core::{CardId, Rng};

/// 重みの下限。最大の重みとの比。0と見積もった選択も残す。
pub(super) const FLOOR: f64 = 1e-3;

/// 進め直しが食い違った所。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Dead {
    /// 要る種類の個体が、要る領域に無い。どれか1つがあれば足りる。
    Missing { kinds: Vec<CardId> },
    /// 種類の合う個体はあるが、公開の値が合わない。組は個体の種類と、手札に来た出来事。
    Mismatch { cards: Vec<(CardId, usize)> },
    /// それ以外の食い違い。
    Other,
}

/// 1回の呼び出しの中で覚える、食い違った時期。
#[derive(Debug, Default)]
pub(super) struct Memory {
    /// この種類を、この出来事で引くと合わなかった。
    draw: BTreeMap<(CardId, usize), u32>,
    /// この種類を、この出来事の隠れた選択で使うと足りなくなった。
    consume: BTreeMap<(CardId, usize), u32>,
    /// この出来事の隠れた選択で、この種類を選ぶと値が合いやすい。
    favor: BTreeMap<(usize, CardId), u32>,
    /// この需要を、この出どころにすると合わなかった。
    origin: BTreeMap<(usize, usize), u32>,
}

/// 1回の進め直しで選んだこと。食い違ったときに、どこを覚えるかを決める。
#[derive(Debug, Default)]
pub(super) struct Trail {
    /// 隠れた選択で使った個体の種類と出来事。
    pub consumed: Vec<(CardId, usize)>,
    /// 隠れた選択の出来事。
    pub picks: Vec<usize>,
    /// 需要と選んだ出どころ。需要の種類つき。
    pub origins: Vec<(usize, usize, CardId)>,
}

impl Memory {
    pub(super) fn learn(&mut self, dead: &Dead, trail: &Trail) {
        match dead {
            Dead::Missing { kinds } => {
                for &(consumed, at) in &trail.consumed {
                    if kinds.contains(&consumed) {
                        bump(&mut self.consume, (consumed, at));
                    }
                }
                for &(demand, origin, wanted) in &trail.origins {
                    if kinds.contains(&wanted) {
                        bump(&mut self.origin, (demand, origin));
                    }
                }
            }
            Dead::Mismatch { cards } => {
                for &(kind, arrived) in cards {
                    bump(&mut self.draw, (kind, arrived));
                    for &at in trail.picks.iter().filter(|&&at| at > arrived) {
                        // 選ばれて値が変わったせいなら避け、選ばれなかったせいなら選びやすくする。
                        if trail.consumed.contains(&(kind, at)) {
                            bump(&mut self.consume, (kind, at));
                        } else {
                            bump(&mut self.favor, (at, kind));
                        }
                    }
                }
            }
            Dead::Other => {}
        }
    }

    pub(super) fn draw_weight(&self, kind: CardId, at: usize) -> f64 {
        1.0 / f64::from(1 + get(&self.draw, &(kind, at)))
    }

    pub(super) fn pick_weight(&self, kind: CardId, at: usize) -> f64 {
        f64::from(1 + get(&self.favor, &(at, kind)))
            / f64::from(1 + get(&self.consume, &(kind, at)))
    }

    pub(super) fn origin_weight(&self, demand: usize, origin: usize) -> f64 {
        1.0 / f64::from(1 + get(&self.origin, &(demand, origin)))
    }
}

fn bump<K: Ord>(map: &mut BTreeMap<K, u32>, key: K) {
    let n = map.entry(key).or_default();
    *n = n.saturating_add(1);
}

fn get<K: Ord>(map: &BTreeMap<K, u32>, key: &K) -> u32 {
    map.get(key).copied().unwrap_or(0)
}

/// 重みに比例して添え字を1つ選ぶ。重みがすべて0以下なら一様。`weights` は空でないこと。
pub(super) fn weighted(rng: &mut Rng, weights: &[f64]) -> usize {
    let total: f64 = weights.iter().filter(|w| **w > 0.0).sum();
    if total.is_nan() || total <= 0.0 {
        return rng.below(weights.len());
    }
    // 上位53ビットで [0, 1) の値を作る。
    let unit = (rng.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64);
    let mut rest = unit * total;
    for (i, &w) in weights.iter().enumerate() {
        if w <= 0.0 {
            continue;
        }
        if rest < w {
            return i;
        }
        rest -= w;
    }
    weights
        .iter()
        .rposition(|&w| w > 0.0)
        .expect("the total is positive")
}

/// [`weighted`] が `i` 番を選びうるか。
pub(super) fn pickable(weights: &[f64], i: usize) -> bool {
    let total: f64 = weights.iter().filter(|w| **w > 0.0).sum();
    total.is_nan() || total <= 0.0 || weights[i] > 0.0
}

/// 選択肢ごとの重みと、下限まで上げた印。
#[derive(Clone, Debug)]
pub(super) struct Estimate {
    pub weights: Vec<f64>,
    /// 下限まで上げた選択肢。後から掛ける重みでは見分けられないので、上げた時に付ける。
    pub raised: Vec<bool>,
    /// 推測だけを外しても、どの選択肢でも需要と区分の決まりを同時に満たせなかった。
    pub unplaceable: bool,
}

impl Estimate {
    /// 下限を適用していない重み。
    pub(super) fn plain(weights: Vec<f64>) -> Self {
        let raised = vec![false; weights.len()];
        Self {
            weights,
            raised,
            unplaceable: false,
        }
    }
}

/// 見積もりの並びに下限を付ける。
pub(super) fn floored(mut weights: Vec<f64>) -> Estimate {
    let max = weights.iter().copied().fold(0.0, f64::max);
    let mut raised = vec![true; weights.len()];
    if max <= 0.0 {
        weights.fill(1.0);
    } else {
        let floor = max * FLOOR;
        for (w, raised) in weights.iter_mut().zip(&mut raised) {
            *raised = w.is_nan() || *w < floor;
            *w = w.max(floor);
        }
    }
    Estimate {
        weights,
        raised,
        unplaceable: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mismatched_card_is_kept_from_a_choice_that_took_it() {
        let (taken, missed) = (CardId::new(1), CardId::new(2));
        let trail = Trail {
            consumed: vec![(taken, 10)],
            picks: vec![10],
            ..Trail::default()
        };
        let mut memory = Memory::default();
        memory.learn(
            &Dead::Mismatch {
                cards: vec![(taken, 5), (missed, 5)],
            },
            &trail,
        );
        // 選ばれて値が変わった種類は避け、選ばれずに値が変わらなかった種類は選びやすくする。
        assert!(memory.pick_weight(taken, 10) < 1.0);
        assert!(memory.pick_weight(missed, 10) > 1.0);
    }
}
