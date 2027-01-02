//! `solve`（[`crate::search`]）と `find`（[`crate::finder`]）で共有する行動の実行と目標の達成判定。
//! どちらも本人に見えない情報に基づく手順を返さないように、探索を打ち切る条件をここにまとめる。
//! 行動の実行回数と、問いのターン中に見えない情報のために除外した分岐の数は [`crate::runner`] が数える。

use alloc::boxed::Box;
use alloc::vec::Vec;

use cardsim_core::{
    Action, CardDb, HiddenGame, Outcome, Phase, RandomClass, RandomValue, Seat, StepError,
    Unanswered, Values, ValuesFailure,
};

use crate::Goal;

/// 行動を1回実行した結果。
pub(crate) enum Stepped {
    /// 行動を実行し終えた局面。
    Reached(HiddenGame),
    /// 乱数の値が尽きた。`choices` は再実行時に追加する値の候補（重複を除く）か、値を試さずに探索を打ち切る理由。
    Asked {
        request: Box<Unanswered>,
        choices: Result<Vec<RandomValue>, Refusal>,
    },
    /// 見えない札の中身が必要になり、行動の実行が止まった。
    Refused(Refusal),
}

/// 行動の探索を打ち切る理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// 相手のターンに入ってから止まった。見えないカードの分岐には数えない。
    AfterTurn,
    /// 問いのターン中に、見えない札の中身か相手だけが知る乱数の結果が必要になった。
    Hidden,
}

/// 行動の実行と目標の達成判定に使う、問いごとの情報。
pub(crate) struct Rules<'a> {
    pub(crate) db: &'a CardDb,
    pub(crate) seat: Seat,
    /// 問いの局面のターン番号。相手のターンに入った後かを判定する。
    turn: u32,
    pub(crate) goal: Goal,
}

impl<'a> Rules<'a> {
    pub(crate) fn new(db: &'a CardDb, seat: Seat, turn: u32, goal: Goal) -> Self {
        Self {
            db,
            seat,
            turn,
            goal,
        }
    }

    /// 問いを解くプレイヤーが勝ったか。
    ///
    /// 探索は相手の最初の入力待ちで止まるので、ここで判定する決着はすべて問いの範囲内にある。
    /// 相手の山札切れなど、相手のターン開始時の処理で決まる勝ちも数える。
    fn is_win(&self, game: &HiddenGame) -> bool {
        matches!(game.phase(), Phase::Over(Outcome::Win(seat)) if seat == self.seat)
    }

    /// この局面で問いの目標を達成したか。
    pub(crate) fn reaches_goal(&self, game: &HiddenGame) -> bool {
        if self.is_win(game) {
            // 勝てば相手の場にフォロワーが残っていても、一掃の目標を達成したとみなす。
            return true;
        }
        match self.goal {
            Goal::Lethal => false,
            Goal::ClearBoard => self.is_own_input_wait(game) && self.enemy_board_is_clear(game),
        }
    }

    /// ターン終了を選ぶ前の自分の入力待ちか。行動の処理中に選択を待つ `Phase::Choosing` は含めない。
    /// 相手の最初の入力待ちで探索が止まるため、自分の `Phase::Main` は問いのターン内に限られる。
    fn is_own_input_wait(&self, game: &HiddenGame) -> bool {
        matches!(game.phase(), Phase::Main(seat) if seat == self.seat)
    }

    /// 相手の場にフォロワーが1体もいないか。アミュレットは数えない。
    fn enemy_board_is_clear(&self, game: &HiddenGame) -> bool {
        game.side(self.seat.other())
            .board
            .iter()
            .all(|unit| !unit.is_follower() || unit.is_dead())
    }

    /// これ以上進んでも目標を達成できない局面か。決着か、相手の入力待ち。
    pub(crate) fn is_terminal(&self, game: &HiddenGame) -> bool {
        match game.phase() {
            Phase::Over(_) | Phase::Mulligan(_) => true,
            Phase::Main(seat) => seat != self.seat,
            // 相手のターン開始時の処理で相手に選択を求めた場合も、そこで探索を止める。
            // 自分のターンの間に相手が選ぶ段階は、今のカードプールでは起きない。
            // 起きたら「相手が何を選んでも達成できる」を確かめる必要があるので、達成と数えない葉にする。
            Phase::Choosing(seat) => seat != self.seat,
        }
    }

    /// `values` を乱数の結果として `action` を実行し、次の局面、乱数の要求、打ち切りのいずれかを返す。
    pub(crate) fn step(
        &self,
        game: &HiddenGame,
        action: Action,
        values: &[RandomValue],
    ) -> Stepped {
        let (answers, next) = game
            .clone()
            .step_with(self.db, action, Values::new(values.to_vec()));
        match next {
            Ok(next) => Stepped::Reached(next),
            // 値を足して手をやり直せるのは、与えた値を使い切って次の値を求められたときだけ。
            Err(StepError::Stopped) => match answers.into_failure() {
                Some(ValuesFailure::Exhausted(request)) => {
                    let choices = self.choices(&request);
                    Stepped::Asked { request, choices }
                }
                Some(ValuesFailure::Mismatch | ValuesFailure::Leftover) => {
                    panic!("the given values do not follow the request of {action:?}")
                }
                None => unreachable!("values stop only for a reason"),
            },
            Err(StepError::Unseen { turn }) => Stepped::Refused(if turn == self.turn {
                Refusal::Hidden
            } else {
                // 相手のターンに入ってから札の中身が必要になった場合は、相手の開始時ドローと同様に `hidden_branches` に数えない。
                Refusal::AfterTurn
            }),
            Err(StepError::Illegal) => panic!("{action:?} was legal but rejected"),
            Err(StepError::OutOfRange) => unreachable!("values answer with a candidate"),
        }
    }

    /// 乱数の要求に対して試す値の候補か、探索を打ち切る理由。
    fn choices(&self, request: &Unanswered) -> Result<Vec<RandomValue>, Refusal> {
        let opponents_secret = self.is_opponents_secret(request);
        // 相手のターンに入ってから相手だけが知る乱数を要求されたら、値を試さずにその行動を探索から外す。
        // 例えば(card:10564122) は引いたカードのコストで効果が変わる。
        // ほとんどの「ターン終了」で相手の開始時ドローが起きるので、この打ち切りは `hidden_branches` に数えない。
        // 相手が何を引いてもその後の能力で勝てる手順も、ここで探索から外れる。
        if opponents_secret && request.turn != self.turn {
            return Err(Refusal::AfterTurn);
        }
        let mut distinct: Vec<RandomValue> = Vec::new();
        for candidate in &request.candidates {
            if !distinct.contains(candidate) {
                distinct.push(candidate.clone());
            }
        }
        // 相手だけが知る結果で手を選び分ける手順は、本人には指せない。
        // 中身の無い山札から引く場合など、値が1つにまとまるなら先へ進む。
        if opponents_secret && distinct.len() > 1 {
            return Err(Refusal::Hidden);
        }
        Ok(distinct)
    }

    /// 相手プレイヤーだけが結果を知る乱数か。
    /// 山札切れだけは除く（勝つか負けるかは公開の `deck_bottom` で決まる）。
    fn is_opponents_secret(&self, request: &Unanswered) -> bool {
        request.class != RandomClass::Public
            && request.seat != self.seat
            && !request
                .candidates
                .iter()
                .all(|candidate| matches!(candidate, RandomValue::DeckOut { .. }))
    }
}

/// 手順の長さに数える行動か。`Action::Choose` は対象を選ぶだけで、人の数え方ではその手の一部。
pub(crate) fn action_cost(action: Action) -> u32 {
    match action {
        Action::Choose(_) => 0,
        _ => 1,
    }
}
