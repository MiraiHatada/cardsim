//! 人間と対局するCPU。描画を止めずに手を選べるよう、別スレッドで実行できる形にする。
//!
//! [`Session::agent_turn`](crate::Session::agent_turn) が最新の盤面を複製して [`AgentTurn`] を作る。
//! 別のスレッドで [`Opponent::think`] が [`AgentMove`] を返し、[`Session::apply_agent_move`](crate::Session::apply_agent_move) が選んだ手を履歴に追加する。
//! 計算開始時と履歴の長さが異なる場合は、手を適用せず `false` を返す。

use std::time::{Duration, Instant};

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
pub struct Opponent {
    kind: AgentKind,
    agent: Box<dyn Agent + Send>,
}

impl Opponent {
    pub fn new(kind: AgentKind, seed: u64) -> Self {
        let agent: Box<dyn Agent + Send> = match kind {
            AgentKind::Greedy => Box::new(GreedyAgent::new(seed)),
            AgentKind::Random => Box::new(RandomAgent::new(seed)),
        };
        Self { kind, agent }
    }

    pub fn kind(&self) -> AgentKind {
        self.kind
    }

    /// `turn` の盤面で手を選ぶ。どのスレッドで呼んでもよい。
    pub fn think(&mut self, cards: &Cards, turn: &AgentTurn) -> AgentMove {
        let started = Instant::now();
        let action = self.agent.act(cards.db(), &turn.game);
        AgentMove {
            base: turn.base,
            action,
            thought: think_record(self.agent.as_ref()),
            elapsed: started.elapsed(),
        }
    }
}

/// CPUが手を選ぶために複製した最新の盤面。
#[derive(Clone, Debug)]
pub struct AgentTurn {
    pub(crate) game: Game,
    /// 盤面を複製した時点の履歴の長さ。
    pub(crate) base: usize,
}

impl AgentTurn {
    /// 複製した盤面。
    pub fn game(&self) -> &Game {
        &self.game
    }
}

/// CPUが選んだ手。
#[derive(Clone, Debug)]
pub struct AgentMove {
    pub(crate) base: usize,
    pub(crate) action: Action,
    pub(crate) thought: Option<ThinkRecord>,
    /// 手を選ぶのにかかった時間。
    pub elapsed: Duration,
}

impl AgentMove {
    pub fn action(&self) -> Action {
        self.action
    }
}
