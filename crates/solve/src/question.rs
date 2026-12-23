//! 問い：局面と、中身の見えないカードの集まりと、目標。

use cardsim_core::{Game, InstanceId, Seat, UnordSet};

use crate::{SolveError, seat_of};

/// 問いの目標。達成を判定する範囲も目標ごとに決まる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    /// 相手の最初の入力待ちか決着までに勝つ。相手のターン開始時の処理で決まる勝ちも数える。
    Lethal,
    /// ターン終了を選ぶ前の自分の入力待ちで、相手の場にフォロワーがいなければ達成。
    ///
    /// アミュレットは数えない。[`Goal::Lethal`] と同じ範囲で勝った場合も達成と数える。
    ClearBoard,
}

/// 中身の見えないカードの集まり。個体のIDで持つ。
///
/// 立場の名前の付いた関数（今は [`HiddenCards::own`] だけ）で作り、任意のIDからも作れる。
/// 今の探索が解けるのは「本人」の集まりだけ。
#[derive(Clone, Debug, Default)]
pub struct HiddenCards {
    ids: UnordSet<InstanceId>,
}

impl HiddenCards {
    /// 本人の立場：相手の手札と山札の全部。
    ///
    /// 自分の手札と山札は見え、相手の手札と山札は見えない。
    pub fn own(game: &Game, seat: Seat) -> Self {
        let opponent = game.player(seat.other());
        let mut ids = UnordSet::with_capacity(opponent.hand.len() + opponent.deck.len());
        for card in &opponent.hand {
            ids.insert(card.id);
        }
        for card in &opponent.deck {
            ids.insert(card.id);
        }
        Self { ids }
    }

    /// 任意の個体から作る。仮定のカードを相手の手札に置く使い方のために公開する。
    pub fn from_ids(ids: impl IntoIterator<Item = InstanceId>) -> Self {
        Self {
            ids: ids.into_iter().collect(),
        }
    }

    pub fn contains(&self, id: InstanceId) -> bool {
        self.ids.contains(&id)
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// この集まりが、`seat` から見た「本人」の集まり（相手の手札と山札の全部）とちょうど同じか。
    ///
    /// 要素の数が同じで、相手の手札・山札のIDがすべて入っていれば同じ（集合なので余分なIDは無い）。
    pub(crate) fn matches_own(&self, game: &Game, seat: Seat) -> bool {
        let opponent = game.player(seat.other());
        if self.ids.len() != opponent.hand.len() + opponent.deck.len() {
            return false;
        }
        opponent
            .hand
            .iter()
            .map(|card| card.id)
            .chain(opponent.deck.iter().map(|card| card.id))
            .all(|id| self.ids.contains(&id))
    }
}

/// 問い：局面と、中身の見えないカードの集まりと、目標。
#[derive(Clone, Debug)]
pub struct Question {
    game: Game,
    hidden: HiddenCards,
    goal: Goal,
}

impl Question {
    /// 本人の立場の問い。解くのは手番のプレイヤーで、目標はリーサル。
    pub fn own(game: Game) -> Result<Self, SolveError> {
        let seat = seat_of(&game).ok_or(SolveError::NotATurn)?;
        let hidden = HiddenCards::own(&game, seat);
        Ok(Self {
            game,
            hidden,
            goal: Goal::Lethal,
        })
    }

    /// 中身の見えないカードを指定した問い。今は「本人」と同じ集まりだけを解ける。目標はリーサル。
    pub fn with_hidden(game: Game, hidden: HiddenCards) -> Self {
        Self {
            game,
            hidden,
            goal: Goal::Lethal,
        }
    }

    /// 目標を替える。
    #[must_use]
    pub fn with_goal(mut self, goal: Goal) -> Self {
        self.goal = goal;
        self
    }

    pub fn game(&self) -> &Game {
        &self.game
    }

    pub fn hidden(&self) -> &HiddenCards {
        &self.hidden
    }

    pub fn goal(&self) -> Goal {
        self.goal
    }
}
