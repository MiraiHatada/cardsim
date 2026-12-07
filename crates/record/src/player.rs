//! 対局の設定に使う、席ごとのデッキとプレイヤーの情報。
//!
//! `.kamo` の記録はこの型を持たない。書き手が記録の見出しとデッキの区画を作るときに使う。

use alloc::string::String;

use cardsim_kamo::SeatClass;

/// 対局を始めるときの、席ごとのデッキと操作担当。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerRecord {
    /// デッキの名前。分からなければ `None`。
    pub deck: Option<DeckRecord>,
    /// 席のリーダーのクラス。観測の記録から始めた対局は `?`・`!` を持てる。
    pub class: SeatClass,
    /// 誰がプレイするか。
    pub agent: AgentRecord,
}

/// 利用者が付けたデッキの名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckRecord {
    /// デッキ名（カード名ではない）。
    pub name: Option<String>,
}

/// 操作を担当した人間または `Agent` の種類と設定。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentRecord {
    /// `human`・`random`・`greedy`・`mcts`・`az` など。`.kamo` の `seat` の `agent` に書く語。
    pub kind: String,
    /// 人が読む設定（`"mcts iters=200 candidates=8"`）。記録には書かない。
    pub label: Option<String>,
    /// `Agent` 自身の乱数の seed。記録には書かない。
    pub seed: Option<u64>,
}

impl PlayerRecord {
    pub fn new(deck: Option<DeckRecord>, class: SeatClass, agent: AgentRecord) -> Self {
        Self { deck, class, agent }
    }
}

impl AgentRecord {
    pub fn new(kind: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            label: None,
            seed: None,
        }
    }

    #[must_use]
    pub fn with_label(mut self, label: Option<String>) -> Self {
        self.label = label;
        self
    }

    #[must_use]
    pub fn with_seed(mut self, seed: u64) -> Self {
        self.seed = Some(seed);
        self
    }
}
