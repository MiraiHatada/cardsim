//! 探索のルートの作り方。観測者の知識から作る候補をルートにする。
//!
//! 探索が相手の隠れた値を得る経路は、`PlayerKnowledge::observe` と [`DeckBelief`] だけ。

use std::sync::Arc;

use cardsim_belief::{DeckPrior, KnownList, PlayerKnowledge, generate, open_decklist};
use cardsim_core::{CardDb, Game, Seat};

/// 探索が相手のデッキをどう知るか。
#[derive(Clone, Default)]
pub enum DeckBelief {
    /// 初期リストが両者に公開された対局。真のリストを読むのは、この支流の1か所だけ。
    #[default]
    OpenList,
    /// 差し替えた事前分布。
    Prior(Arc<dyn DeckPrior + Send + Sync>),
}

impl std::fmt::Debug for DeckBelief {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DeckBelief::OpenList => write!(f, "OpenList"),
            DeckBelief::Prior(_) => write!(f, "Prior(..)"),
        }
    }
}

impl PartialEq for DeckBelief {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (DeckBelief::OpenList, DeckBelief::OpenList) => true,
            (DeckBelief::Prior(a), DeckBelief::Prior(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// 1手の間に使うルートの作り手。
pub(crate) struct Roots<'a> {
    db: &'a CardDb,
    knowledge: Box<PlayerKnowledge>,
    prior: Arc<dyn DeckPrior + Send + Sync>,
}

impl<'a> Roots<'a> {
    /// `game`（`viewer` の手番の決定点）からルートの作り手を作る。知識を作れない盤面は panic。
    pub(crate) fn new(db: &'a CardDb, game: &Game, viewer: Seat, belief: &DeckBelief) -> Self {
        let knowledge = PlayerKnowledge::observe(game, viewer)
            .unwrap_or_else(|e| panic!("the agent cannot observe its own decision point: {e}"));
        let prior: Arc<dyn DeckPrior + Send + Sync> = match belief {
            // 真のリストを読む唯一の場所。
            DeckBelief::OpenList => Arc::new(KnownList::new(
                open_decklist(game, viewer)
                    .expect("a sealed game has the open decklist of the opponent"),
            )),
            DeckBelief::Prior(prior) => Arc::clone(prior),
        };
        Self {
            db,
            knowledge: Box::new(knowledge),
            prior,
        }
    }

    /// `seed` からルートの盤面を1つ作る。
    pub(crate) fn root(&self, seed: u64) -> Game {
        generate(self.db, &self.knowledge, self.prior.as_ref(), seed)
            .unwrap_or_else(|e| panic!("cannot generate a candidate (seed {seed}): {e}"))
            .game
    }
}
