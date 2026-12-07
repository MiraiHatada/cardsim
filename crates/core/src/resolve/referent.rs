//! 「それ」のまとまり [rule:referent.same-sentence]。
//!
//! 効果の文の段が出したユニットと、手札に加えた・引いたカードを、段のまとまりごとに持つ。
//! まとまりの区切りは `push` と `read` の順序だけで決まるので、欄は非公開にし、メソッドを通して操作する。

use alloc::vec::Vec;

use core::cell::Cell;

use crate::state::{InstanceId, Seat};
use crate::trace::SeatSet;

/// 「それ」のまとまり。`Ctx` が解決の途中で持つ。
#[derive(Clone, Debug, Default)]
pub(crate) struct ReferentGroups {
    /// 今の段のまとまりが場に出したユニット（`Target::Summoned`）。
    summoned: Vec<InstanceId>,
    /// 段が `summoned` を読んだか。読んだ後に出すユニットは新しいまとまりに入る。
    summoned_read: Cell<bool>,
    /// 今の段のまとまりが加えた・引いた手札のカード（`Target::Added`）。
    added: Vec<InstanceId>,
    /// `added` の個体を誰が知るか（同じ添え字）。まとまりの見え方を、加えたときの見え方に合わせる。
    added_known_to: Vec<SeatSet>,
    /// 段が `added` を読んだか。読んだ後に加えるカードは新しいまとまりに入る。
    added_read: Cell<bool>,
    /// 能力が加えた・引いたすべての手札のカード。`Value::AddedCost` は「それ」のまとまりと違い、能力全体を合計する。
    added_all: Vec<InstanceId>,
}

impl ReferentGroups {
    /// 生む段が場に出したユニットを、今の「それ」のまとまりに足す（`Target::Summoned`）。
    /// 段がもう読んだまとまりは終わっているので、次に生むものは新しいまとまりを始める。読む前に生んだものは一緒のまま。
    pub(super) fn push_summoned(&mut self, id: InstanceId) {
        if self.summoned_read.replace(false) {
            self.summoned.clear();
        }
        self.summoned.push(id);
    }

    /// `push_summoned` の、手札に加えたカードの版（`Target::Added`）。カードは `added_all` にも入り、`Value::AddedCost` は能力全体でそれを合計する。
    /// 加えたカードのまとまりは、最初に `Target::Added` を使うときに、その時点の加えたカード全部で作る。
    /// `known_to` は加えた個体を知るプレイヤー [arch:trace.known-to]。
    pub(super) fn push_added(&mut self, id: InstanceId, known_to: SeatSet) {
        self.added_all.push(id);
        if self.added_read.replace(false) {
            self.added.clear();
            self.added_known_to.clear();
        }
        self.added.push(id);
        self.added_known_to.push(known_to);
    }

    /// 今の「それ」のまとまり：最後に読んだ後に出したユニット。読んでもまとまりは終わらないので、同じ文の段がいくつあっても同じまとまりを読む。
    pub(super) fn read_summoned(&self) -> Vec<InstanceId> {
        self.summoned_read.set(true);
        self.summoned.clone()
    }

    /// 今の「それ」のまとまり：最後に読んだ後に加えた・引いた手札のカード。
    pub(super) fn read_added(&self) -> Vec<InstanceId> {
        self.added_read.set(true);
        self.added.clone()
    }

    /// 今の「それ」のまとまりが加えた・引いた手札のカード。読んだことを記録しない。
    pub(super) fn added(&self) -> &[InstanceId] {
        &self.added
    }

    /// 今の「それ」のまとまりのすべての個体を知るプレイヤー。両者がすべて知るなら `SeatSet::ALL`（空のまとまりも `ALL`）。
    pub(super) fn added_known_to(&self) -> SeatSet {
        let mut known = SeatSet::NONE;
        for seat in [Seat::First, Seat::Second] {
            if self.added_known_to.iter().all(|at| at.contains(seat)) {
                known = known.union(SeatSet::of(seat));
            }
        }
        known
    }

    /// 能力が加えた・引いたすべての手札のカード（`Value::AddedCost`）。
    pub(super) fn added_all(&self) -> &[InstanceId] {
        &self.added_all
    }

    /// `old` を指している「それ」を `new` に付け替える。カードが手札から場へ出て新しいIDを得たときに呼ぶ [arch:reserve-state.instance-id]。
    pub(super) fn reassign(&mut self, old: InstanceId, new: InstanceId) {
        for id in self
            .summoned
            .iter_mut()
            .chain(&mut self.added)
            .chain(&mut self.added_all)
        {
            if *id == old {
                *id = new;
            }
        }
    }
}
