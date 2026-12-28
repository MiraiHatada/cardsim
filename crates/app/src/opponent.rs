//! 人間と対局するCPU。描画を止めずに手を選べるよう、別のスレッドで実行できる形にする。
//!
//! [`Match::start_agent`](crate::Match::start_agent) が最新の盤面を複製して [`AgentTurn`] を仕事に渡す。
//! 別のスレッドで [`AgentJob::think`](crate::AgentJob::think) が手を確定するまで選択を続ける。
//! [`Match::receive_agent`](crate::Match::receive_agent) が結果を受け取って保持する。
//! [`Match::commit_agent`](crate::Match::commit_agent) が持っている手を履歴に追加する。

use cardsim_core::{Action, Game};
use cardsim_eumenides::{Agent, GreedyAgent, RandomAgent};

use crate::cards::Cards;
use crate::session::{ThinkRecord, think_record};

/// 画面から選べるCPUの種類。重い探索（MCTS）は含めない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AgentKind {
    Greedy,
    Random,
}

impl AgentKind {
    pub const ALL: [AgentKind; 2] = [AgentKind::Greedy, AgentKind::Random];

    /// 記録の見出しの `agent.kind` に書く名前。
    pub fn name(self) -> &'static str {
        match self {
            AgentKind::Greedy => "greedy",
            AgentKind::Random => "random",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

/// 対局相手のCPU。対局中は乱数の状態を保持する。
pub(crate) struct Opponent {
    agent: Box<dyn Agent + Send>,
}

impl Opponent {
    pub(crate) fn new(kind: AgentKind, seed: u64) -> Self {
        let agent: Box<dyn Agent + Send> = match kind {
            AgentKind::Greedy => Box::new(GreedyAgent::new(seed)),
            AgentKind::Random => Box::new(RandomAgent::new(seed)),
        };
        Self { agent }
    }

    /// `game` で手を選び、探索結果も返す。どのスレッドで呼んでもよい。
    pub(crate) fn think(&mut self, cards: &Cards, game: &Game) -> (Action, Option<ThinkRecord>) {
        let action = self.agent.act(cards.db(), game);
        (action, think_record(self.agent.as_ref()))
    }
}

/// CPUが手を選ぶために複製した盤面と、複製したときの履歴の版。
#[derive(Clone, Debug)]
pub(crate) struct AgentTurn {
    pub(crate) game: Game,
    pub(crate) version: u64,
}
