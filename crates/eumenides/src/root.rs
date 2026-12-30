//! 探索のルートの作り方。観測者の知識から作る候補をルートにする。
//!
//! 探索が相手の隠れた値を得る経路は、`PlayerKnowledge::observe` と [`DeckBelief`] だけ。

use std::sync::Arc;

use cardsim_belief::{
    ATTEMPT_LIMIT, DeckPrior, Generator, KnownList, PlayerKnowledge, open_decklist,
};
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
    generator: Generator<'a>,
    prior: Arc<dyn DeckPrior + Send + Sync>,
    /// この手で経歴をたどれる残り回数。すべての候補で分け合う。
    pub(crate) attempts: usize,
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
            generator: Generator::new_owned(db, knowledge),
            prior,
            attempts: ATTEMPT_LIMIT,
        }
    }

    /// `seed` からルートの盤面を1つ作る。候補を作れなければ `None`。残りの回数を使い切った後は作らない。
    /// エラーの種類は区別しない。候補生成の内部の誤りはルールの fuzz で候補を直接作って検出する。
    pub(crate) fn root(&mut self, seed: u64) -> Option<Game> {
        self.generator
            .generate_within(self.prior.as_ref(), seed, &mut self.attempts)
            .ok()
            .map(|candidate| candidate.game)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use cardsim_belief::{CardCounts, DeckPrior};
    use cardsim_core::{Action, CardDb, CardDef, CardId, CardKind, Game, Phase, Rng, Seat};

    use super::DeckBelief;

    /// どの種でも候補が作れない事前分布。
    struct NoPrior;

    impl DeckPrior for NoPrior {
        fn sample(&self, _: &CardCounts, _: &mut Rng) -> Option<Vec<CardId>> {
            None
        }
    }

    /// 候補を作れない事前分布を指定した `DeckBelief`。
    pub(crate) fn no_candidates() -> DeckBelief {
        DeckBelief::Prior(Arc::new(NoPrior))
    }

    /// [`db`] のカードだけのデッキ。
    pub(crate) fn deck() -> Vec<CardId> {
        (0..30).map(|i| CardId::new(i % 3 + 1)).collect()
    }

    /// 能力の無いフォロワー3種だけを登録した `CardDb`。
    pub(crate) fn db() -> CardDb {
        let mut db = CardDb::new();
        for (id, cost) in [(1, 1), (2, 2), (3, 3)] {
            db.insert(CardDef {
                id: CardId::new(id),
                name: format!("test follower {id}"),
                kind: CardKind::Follower,
                cost,
                atk: i32::from(cost),
                life: i32::from(cost),
                ..Default::default()
            });
        }
        db
    }

    /// 封をした対局で合法手が4つ以上ある決定点の盤面と手番の席。
    pub(crate) fn decision(db: &CardDb) -> (Game, Seat) {
        let mut game = Game::new(db, [deck(), deck()], 7).expect("valid decks");
        let mut rng = Rng::new(11);
        loop {
            let actions = game.legal_actions(db);
            if let Phase::Main(seat) = game.phase
                && game.turn >= 5
                && actions.len() >= 4
            {
                return (game, seat);
            }
            // ほかに合法手があればターン終了は選ばない。
            let playing: Vec<Action> = actions
                .iter()
                .copied()
                .filter(|&a| a != Action::EndTurn)
                .collect();
            let pool = if playing.is_empty() {
                &actions
            } else {
                &playing
            };
            let action = pool[rng.below(pool.len())];
            game.step(db, action).expect("legal action");
        }
    }
}
