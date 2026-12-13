//! 手順：自分の行動と、乱数の値ごとの続きの木構造。
//!
//! 同じ局面に戻る分岐は節を共有する。節は番号で指す。

use alloc::vec::Vec;

use cardsim_core::{Action, RandomValue, Seat};

/// 手順の節の番号。[`Plan::root`] から始まり、[`Next::Node`] で続く。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(u32);

impl NodeId {
    pub fn index(self) -> usize {
        self.0 as usize
    }

    pub(crate) fn new(index: usize) -> Self {
        Self(index as u32)
    }
}

/// 節から続く先。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    /// 次の節。
    Node(NodeId),
    /// この分岐で目標を達成する（リーサルの問いなら勝ち）。
    Win,
}

/// 分岐が求める乱数の値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BranchValue {
    /// 実際に選ばれた値。
    Value(RandomValue),
    /// 相手プレイヤーが自分の山札の全部から1枚引く乱数。そのプレイヤーの `DeckCard` ならどれでもよい。
    OpponentDraw(Seat),
}

impl BranchValue {
    /// 実際に選ばれた `value` がこの値に適合するか。
    pub fn matches(&self, value: &RandomValue) -> bool {
        match self {
            Self::Value(expected) => expected == value,
            Self::OpponentDraw(seat) => {
                matches!(value, RandomValue::DeckCard { seat: drawn, .. } if drawn == seat)
            }
        }
    }
}

/// 乱数の値の列と、その後の行き先。値の列は空でもよい（乱数を引かない行動）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branch {
    /// 乱数を引いた順の値の列。[`BranchValue::Value`] は `Game::give_values` にそのまま与えられる。
    pub values: Vec<BranchValue>,
    pub next: Next,
}

impl Branch {
    /// 実際に出た乱数の値の列が、この分岐に適合するか。
    pub fn matches(&self, recorded: &[RandomValue]) -> bool {
        self.values.len() == recorded.len()
            && self
                .values
                .iter()
                .zip(recorded)
                .all(|(expected, value)| expected.matches(value))
    }
}

/// 節：自分の行動と、乱数の値ごとの行き先。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub action: Action,
    pub branches: Vec<Branch>,
}

/// 見つかった手順。ルートから [`Next`] をたどる。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    nodes: Vec<Node>,
    root: NodeId,
    length: u32,
}

impl Plan {
    /// ルートの節。空の手順（最初から目標を達成している問い）ではパニックする。
    pub fn root(&self) -> NodeId {
        assert!(
            !self.nodes.is_empty(),
            "an empty plan has no node to start from"
        );
        self.root
    }

    /// 手順に行動が無いか。最初から目標を達成している問いでだけ真。
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// 節。`id` は [`Plan::root`] か [`Next::Node`] から得たもの。
    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.index()]
    }

    /// 最も長い分岐での自分の行動の数。`Action::Choose` は数えない。
    pub fn length(&self) -> u32 {
        self.length
    }

    /// 行動の無い手順。問いの局面が最初から目標を達成しているときの答え。
    pub(crate) fn empty() -> Self {
        Self {
            nodes: Vec::new(),
            root: NodeId::new(0),
            length: 0,
        }
    }

    /// ルートから届く節だけを残し、番号を振り直す。探索の途中で作った届かない節を落とす。
    pub(crate) fn finish(nodes: &[Node], root: NodeId, length: u32) -> Self {
        let mut remap: Vec<Option<NodeId>> = alloc::vec![None; nodes.len()];
        let mut kept = Vec::new();
        copy_reachable(root, nodes, &mut remap, &mut kept);
        let root = remap[root.index()].expect("the root is reachable from itself");
        Self {
            nodes: kept,
            root,
            length,
        }
    }
}

/// `id` の節と、そこから届く節を `kept` に写す。
fn copy_reachable(id: NodeId, nodes: &[Node], remap: &mut [Option<NodeId>], kept: &mut Vec<Node>) {
    let Some(mapped) = remap[id.index()] else {
        let new_id = NodeId::new(kept.len());
        remap[id.index()] = Some(new_id);
        // 先に自分の場所を確保し、子を写してから分岐を書き込む。
        kept.push(Node {
            action: nodes[id.index()].action,
            branches: Vec::new(),
        });
        let mut branches = Vec::with_capacity(nodes[id.index()].branches.len());
        for branch in &nodes[id.index()].branches {
            let next = match branch.next {
                Next::Node(child) => {
                    copy_reachable(child, nodes, remap, kept);
                    Next::Node(remap[child.index()].expect("the child was copied"))
                }
                Next::Win => Next::Win,
            };
            branches.push(Branch {
                values: branch.values.clone(),
                next,
            });
        }
        kept[new_id.index()].branches = branches;
        return;
    };
    // すでに写した節。分岐どうしは節の並びを共有するので、写し直さない。
    debug_assert_eq!(kept[mapped.index()].action, nodes[id.index()].action);
}
