//! 新しい対局の始め方。
//!
//! 対局前に選ぶ設定（[`NewGame`]）と左右の席の割り当て、選べる環境と形式。

use std::sync::Arc;

use cardsim_cards::{last_serial, newest_format_at};
use cardsim_core::{CardSet, Rng, Seat};
use cardsim_loadout::{Environment, FormatWord};
use cardsim_store::{DeckId, StoredDeck};

use crate::cards::{Cards, CardsError};
use crate::opponent::AgentKind;

/// 手番を決めるときに `seed` に混ぜる値。対局用ともCPU用とも異なる乱数列を使う。
const TURN_ORDER_SEED_SALT: u64 = 0x5EED_70A5;

/// 新しい対局の始め方。シードと環境は、次に開いたときに引き継がないので持たない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewGame {
    /// 左と右のデッキ。CPUと対戦するときは自分と相手、ほかの形では先攻と後攻。
    pub decks: [Option<DeckId>; 2],
    pub form: GameForm,
    /// CPUと対戦するときの自分の手番。別の対局形式に切り替えても、CPUとの対戦に戻したときのために残す。
    pub turn_order: TurnOrder,
    pub agent: AgentKind,
    pub format: FormatWord,
}

impl Default for NewGame {
    fn default() -> Self {
        Self {
            decks: [None; 2],
            form: GameForm::AgainstAgent,
            turn_order: TurnOrder::Random,
            agent: AgentKind::Greedy,
            format: FormatWord::Rotation,
        }
    }
}

/// 対局の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameForm {
    /// CPUと対戦する。
    AgainstAgent,
    /// 両方の席を人が操作する。
    Manual,
    /// CPU同士。
    Agents,
}

impl GameForm {
    pub const ALL: [GameForm; 3] = [GameForm::AgainstAgent, GameForm::Manual, GameForm::Agents];

    /// 設定のファイルに書く語。
    pub fn name(self) -> &'static str {
        match self {
            GameForm::AgainstAgent => "against_agent",
            GameForm::Manual => "manual",
            GameForm::Agents => "agents",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|form| form.name() == name)
    }
}

/// CPUと対戦するときの自分の手番。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnOrder {
    /// `seed` で決める。
    Random,
    First,
    Second,
}

impl TurnOrder {
    pub const ALL: [TurnOrder; 3] = [TurnOrder::Random, TurnOrder::First, TurnOrder::Second];

    /// 設定のファイルに書く語。
    pub fn name(self) -> &'static str {
        match self {
            TurnOrder::Random => "random",
            TurnOrder::First => "first",
            TurnOrder::Second => "second",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|order| order.name() == name)
    }
}

/// 画面の左右の列と先攻・後攻の対応。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seating {
    /// 左の列に対応する席。右の列はもう一方。
    pub left: Seat,
    /// 人が操作する席（先攻・後攻の順）。
    pub humans: [bool; 2],
}

impl Seating {
    /// 左・右の順の値を、先攻・後攻の順に並べ直す。
    pub fn arrange<T>(&self, sides: [T; 2]) -> [T; 2] {
        let [left, right] = sides;
        match self.left {
            Seat::First => [left, right],
            Seat::Second => [right, left],
        }
    }
}

impl NewGame {
    /// 左右の列に対応する席と人が操作する席を決める。
    /// 同じ `seed` なら同じ手番になる。
    pub fn seating(&self, seed: u64) -> Seating {
        let left = match (self.form, self.turn_order) {
            (GameForm::Manual | GameForm::Agents, _)
            | (GameForm::AgainstAgent, TurnOrder::First) => Seat::First,
            (GameForm::AgainstAgent, TurnOrder::Second) => Seat::Second,
            (GameForm::AgainstAgent, TurnOrder::Random) => {
                match Rng::new(seed ^ TURN_ORDER_SEED_SALT).below(2) {
                    0 => Seat::First,
                    _ => Seat::Second,
                }
            }
        };
        let humans = match self.form {
            GameForm::AgainstAgent => [left == Seat::First, left == Seat::Second],
            GameForm::Manual => [true; 2],
            GameForm::Agents => [false; 2],
        };
        Seating { left, humans }
    }

    /// `decks` に無いデッキのIDを「デッキなし」にする。
    pub fn forget_missing_decks(&mut self, decks: &[StoredDeck]) {
        for deck in &mut self.decks {
            *deck = deck.filter(|id| decks.iter().any(|stored| stored.id == *id));
        }
    }
}

impl Cards {
    /// 選べる環境。弾の新しい順、弾の中はリビジョンの新しい順で、先頭が最新の環境。
    pub fn environments(&self) -> Vec<Environment> {
        let table = self.table();
        (1..=table.latest_card_set())
            .rev()
            .filter(|&number| !table.card_set(number).is_empty())
            .flat_map(|number| {
                (0..=last_serial(CardSet::new(number)))
                    .rev()
                    .map(move |revision| Environment::new(number, revision))
            })
            .collect()
    }

    /// `word` と `environment` で指定した形式のカードデータを返す。
    /// 今の形式と同じなら同じ `Arc` を返し、データを複製しない。
    pub fn in_format(
        self: &Arc<Self>,
        word: FormatWord,
        environment: Environment,
    ) -> Result<Arc<Self>, CardsError> {
        let format = newest_format_at(word, environment);
        if format == self.format() {
            return Ok(self.clone());
        }
        Ok(Arc::new(Cards::clone(self).for_format(format)?))
    }
}
