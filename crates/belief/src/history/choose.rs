//! 隠れた値の選び方。重み付きの抽選と、渡された経歴に従う方法（[`super::follow`]）がある。
//!
//! どちらにも同じ手順で選択肢と重みを渡す。抽選側が持つのは乱数生成器だけで、本当の経歴は参照できない。

use alloc::vec::Vec;

use cardsim_core::{CardId, Event, InstanceId, ReserveMutation, Rng};

use super::demand::Demand;
use super::origin::Origin;
use super::select::{Dead, Estimate, FLOOR, weighted};
use crate::{ApproxKind, Replay};

/// 経歴をたどるときに選ぶ値の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ChoiceKind {
    /// 引く札と、燃える札。
    Draw,
    /// 見えずに手札かデッキから出る札。
    Leave,
    /// 名前を結ぶ個体。
    Name,
    /// コピーの元。
    CopySource,
    /// 見えない選択で選ぶ個体。
    Pick,
    /// 初期の手札の配り。
    InitialHand,
    /// 需要の出どころ。
    Origin,
    /// 見えない所で作る札の種類。
    HiddenKind,
    /// 結果を隠す選択肢。
    HiddenOption,
}

/// 個体を選ぶ箇所と、同じ出来事の中で何番目の選択か。
#[derive(Clone, Copy, Debug)]
pub(super) enum Site {
    Draw(usize),
    Burned,
    Leave(usize),
    /// 名前に初めて個体を結ぶ。
    Name(InstanceId),
    CopySource(usize),
    Pick(usize),
}

impl Site {
    pub(super) fn kind(self) -> ChoiceKind {
        match self {
            Site::Draw(_) | Site::Burned => ChoiceKind::Draw,
            Site::Leave(_) => ChoiceKind::Leave,
            Site::Name(_) => ChoiceKind::Name,
            Site::CopySource(_) => ChoiceKind::CopySource,
            Site::Pick(_) => ChoiceKind::Pick,
        }
    }
}

/// 進め直しが隠れた所を決めるたびに呼ぶ。
pub(super) trait Chooser {
    /// 知識の `at` 番の出来事を進め始める。
    fn begin(&mut self, _at: usize) {}

    /// 候補の個体から1つ選ぶ。`odds` が無ければ一様。`candidates` は空でない。
    fn individual(
        &mut self,
        site: Site,
        candidates: &[InstanceId],
        odds: Option<&Estimate>,
    ) -> Result<usize, Dead>;

    /// 初期の手札の `index` 番の枠に配る種類を、残りから選ぶ。
    fn initial_card(
        &mut self,
        index: usize,
        rest: &[CardId],
        odds: &Estimate,
    ) -> Result<usize, Dead>;

    /// 配った残りを、初期のデッキに置く順に並べる。
    fn initial_deck(&mut self, rest: &mut [CardId]);

    /// 需要の出どころを1つ選ぶ。`options` の組は出どころの番号と中身。
    fn origin(&mut self, demand: &Demand, options: &[(usize, Origin)], weights: &[f64]) -> usize;

    /// 失う札の種類を選ぶ。`None` なら需要を足さない。与えられた経歴をたどるときは常に `None`。
    fn lost(&mut self, _kinds: &[Option<CardId>], _weights: &[f64]) -> Option<CardId> {
        None
    }

    /// 出どころを決めても種類が定まらなかった非公開の札の種類を選ぶ。
    fn unplanned_kind(&mut self, approx: ApproxKind, deck_kinds: &[CardId])
    -> Result<CardId, Dead>;

    /// 結果を隠す選択肢から `n` 個の番号を選び、昇順で返す。`unaffected` は当て先の個体が無いこと。
    fn hidden_options(
        &mut self,
        changes: &[Vec<ReserveMutation>],
        n: usize,
        unaffected: bool,
    ) -> Result<Vec<usize>, Dead>;

    /// 見えない「それ」のまとまり。`guess` は進め直しの推測。
    fn gathered(&mut self, guess: Vec<InstanceId>) -> Vec<InstanceId> {
        guess
    }

    /// 融合の素材の種類。`guess` は進め直しの推測。
    fn materials(&mut self, guess: Vec<CardId>) -> Vec<CardId> {
        guess
    }

    /// 順位が同じ項目の順を決めるために、`items` を並べ替える。渡された経歴に従う側は並べ替えない。
    fn shuffle(&mut self, _items: &mut [usize]) {}

    /// ランダムに選んだ札が直後に移動しない場合の選択枚数。`guess` は進め直しでの推定値。
    fn count(&mut self, guess: usize) -> usize {
        guess
    }

    /// 進め直しが出来事を積む直前に呼ぶ。`replay` は積む前の状態。
    fn observe(&mut self, _event: &Event, _replay: &Replay<'_>) -> Result<(), Dead> {
        Ok(())
    }
}

/// 重みと乱数で選ぶ。
pub(super) struct Sampling<'r>(pub &'r mut Rng);

impl Sampling<'_> {
    /// [`FLOOR`] の確率で真。
    pub(super) fn rarely(&mut self) -> bool {
        weighted(self.0, &[FLOOR, 1.0 - FLOOR]) == 0
    }

    fn draw(&mut self, len: usize, odds: Option<&Estimate>) -> usize {
        match odds {
            Some(odds) => weighted(self.0, &odds.weights),
            None => self.0.below(len),
        }
    }
}

impl Chooser for Sampling<'_> {
    fn shuffle(&mut self, items: &mut [usize]) {
        self.0.shuffle(items);
    }

    fn individual(
        &mut self,
        _site: Site,
        candidates: &[InstanceId],
        odds: Option<&Estimate>,
    ) -> Result<usize, Dead> {
        Ok(self.draw(candidates.len(), odds))
    }

    fn initial_card(
        &mut self,
        _index: usize,
        rest: &[CardId],
        odds: &Estimate,
    ) -> Result<usize, Dead> {
        Ok(self.draw(rest.len(), Some(odds)))
    }

    fn initial_deck(&mut self, rest: &mut [CardId]) {
        self.0.shuffle(rest);
    }

    fn origin(&mut self, _demand: &Demand, _options: &[(usize, Origin)], weights: &[f64]) -> usize {
        weighted(self.0, weights)
    }

    fn lost(&mut self, kinds: &[Option<CardId>], weights: &[f64]) -> Option<CardId> {
        kinds[weighted(self.0, weights)]
    }

    fn unplanned_kind(
        &mut self,
        _approx: ApproxKind,
        deck_kinds: &[CardId],
    ) -> Result<CardId, Dead> {
        if deck_kinds.is_empty() {
            return Err(Dead::Other);
        }
        Ok(deck_kinds[self.0.below(deck_kinds.len())])
    }

    fn hidden_options(
        &mut self,
        changes: &[Vec<ReserveMutation>],
        n: usize,
        _unaffected: bool,
    ) -> Result<Vec<usize>, Dead> {
        let mut pool: Vec<usize> = (0..changes.len()).collect();
        let mut picked = Vec::new();
        while picked.len() < n && !pool.is_empty() {
            let index = self.0.below(pool.len());
            picked.push(pool.remove(index));
        }
        picked.sort_unstable();
        Ok(picked)
    }
}
