//! 問い：局面と、中身の見えないカードの集まりと、目標。

use alloc::vec::Vec;

use cardsim_core::{Game, HiddenGame, HideError, InstanceId, Seat, UnordSet};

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
/// [`HiddenCards::own`]・[`HiddenCards::hand_only`] のほか、任意のIDからも作れる。
/// 問いに指定できるのは、この2つの立場に対応する集まりだけ。
#[derive(Clone, Debug, Default)]
pub struct HiddenCards {
    ids: UnordSet<InstanceId>,
}

impl HiddenCards {
    /// 本人の立場：相手の手札と山札の全部。
    ///
    /// 自分の手札と山札は見え、相手の手札と山札は見えない。
    pub fn own(game: &Game, seat: Seat) -> Self {
        Self::from_ids(own_ids(game, seat))
    }

    /// 「手札だけの本人」から見えないカード。自分の山札と相手の手札・山札のすべて。
    pub fn hand_only(game: &Game, seat: Seat) -> Self {
        Self::from_ids(hand_only_ids(game, seat))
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

    /// `seat` を「本人」か「手札だけの本人」としたときの見えないカードの集まりと一致するか。
    fn is_supported(&self, game: &Game, seat: Seat) -> bool {
        self.is_exactly(own_ids(game, seat)) || self.is_exactly(hand_only_ids(game, seat))
    }

    /// この集まりの要素が `ids` とちょうど同じか。`ids` に重複は無い。
    fn is_exactly(&self, ids: impl Iterator<Item = InstanceId>) -> bool {
        let mut count = 0;
        for id in ids {
            if !self.ids.contains(&id) {
                return false;
            }
            count += 1;
        }
        count == self.ids.len()
    }
}

fn own_ids(game: &Game, seat: Seat) -> impl Iterator<Item = InstanceId> {
    let opponent = game.player(seat.other());
    opponent
        .hand
        .iter()
        .chain(opponent.deck.iter())
        .map(|card| card.id)
}

fn hand_only_ids(game: &Game, seat: Seat) -> impl Iterator<Item = InstanceId> {
    let deck = game.player(seat).deck.iter().map(|card| card.id);
    deck.chain(own_ids(game, seat))
}

/// 問い：局面と、中身の見えないカードの集まりと、目標。
///
/// 解けない局面やカードの集まりは、問いを作るときに断る。
#[derive(Clone, Debug)]
pub struct Question {
    game: Game,
    hidden: HiddenCards,
    goal: Goal,
}

impl Question {
    /// 本人の立場の問い。解くのは手番のプレイヤーで、目標はリーサル。
    ///
    /// # Errors
    ///
    /// [`Question::with_hidden`] と同じ。
    pub fn own(game: Game) -> Result<Self, SolveError> {
        let seat = seat_of(&game).ok_or(SolveError::NotATurn)?;
        let hidden = HiddenCards::own(&game, seat);
        Self::with_hidden(game, hidden)
    }

    /// 「手札だけの本人」の立場の問い。解くのは手番のプレイヤーで、目標はリーサル。
    ///
    /// # Errors
    ///
    /// [`Question::with_hidden`] と同じ。
    pub fn hand_only(game: Game) -> Result<Self, SolveError> {
        let seat = seat_of(&game).ok_or(SolveError::NotATurn)?;
        let hidden = HiddenCards::hand_only(&game, seat);
        Self::with_hidden(game, hidden)
    }

    /// 中身の見えないカードを指定した問い。「本人」か「手札だけの本人」と同じ集まりだけを受ける。目標はリーサル。
    ///
    /// # Errors
    ///
    /// マリガン中や終局後、対応しない集まりを指定したとき、札の中身を抜けないときは [`SolveError`] を返す。
    pub fn with_hidden(game: Game, hidden: HiddenCards) -> Result<Self, SolveError> {
        let seat = seat_of(&game).ok_or(SolveError::NotATurn)?;
        if !hidden.is_supported(&game, seat) {
            return Err(SolveError::UnsupportedHiddenCards);
        }
        let question = Self {
            game,
            hidden,
            goal: Goal::Lethal,
        };
        question.hide().map_err(SolveError::Unhideable)?;
        Ok(question)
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

    /// 見えないカードの中身を抜いた盤面。探索はこれだけを見る。
    pub(crate) fn hide(&self) -> Result<HiddenGame, HideError> {
        // `UnordSet` は走査できないので、盤面の順にIDを集める。
        let ids: Vec<InstanceId> = self
            .game
            .players
            .iter()
            .flat_map(|player| player.hand.iter().chain(player.deck.iter()))
            .map(|card| card.id)
            .filter(|&id| self.hidden.contains(id))
            .collect();
        self.game.hide(&ids)
    }
}
