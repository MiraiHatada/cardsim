//! 対局を測る・覗く開発の道具。
//!
//! 段の外（道具）に置き、製品の crate はこれを通常の依存で読まない。
//! ルールの fuzz は、ランダムなデッキとエージェントで対局を回し、毎手の後にエンジンの不変条件を確かめる。
//! 短い版は `tests/`、長い版は `examples/fuzz`。ほかの例は対局の強さ・候補・計画・ネットの重みを測る。
//! example `match` の依頼と実行（[`Request`]・[`run`]）、端末の引数の値の読み（[`parse_environment`] など）、
//! カードデータの組み立て（[`card_db`]）も持つ。[`play_ages`] は手札からプレイしたカードを引いた時期別に数える。

mod card_data;
mod dealing;
mod draw_age;
mod options;
mod run;

pub mod fuzz;
pub mod hidden;
pub mod positions;

pub use card_data::card_db;
pub use cardsim_arena::AgentKind;
pub use cardsim_eumenides::Rollout;
pub use cardsim_loadout::{Environment, Format, FormatKind, FormatWord};
pub use draw_age::{PlayAges, play_ages};
pub use options::{
    choose_game_format, describe_format, describe_format_mismatch, parse_agent_kind,
    parse_environment, parse_format, parse_rollout,
};
pub use run::{Failure, Report, Request, run};

/// 第10弾環境のデッキを収めたディレクトリ。リポジトリのルートからの相対パス。
pub const NEWEST_DECKS: &str = "fixtures/decks/env10/r1";
/// デッキを問わないツールとテスト用の見本（ロイヤルとドラゴン）。
pub const SWORD_DECK: &str = "fixtures/decks/env10/r1/sword_rally.damo";
pub const DRAGON_DECK: &str = "fixtures/decks/env10/r1/dragon_ramp.damo";
/// 見本のデッキを組んだ環境。見本と同じ環境で対局するときに指定する。
pub const DECKS_ENVIRONMENT: Environment = Environment::new(10, 1);

/// `index` 番の対局の異なる2つのデッキ。組をすべて回し、周ごとに先後を入れ替える。
pub fn pair_of(index: u64, decks: usize) -> [usize; 2] {
    let pairs: Vec<[usize; 2]> = (0..decks)
        .flat_map(|a| (a + 1..decks).map(move |b| [a, b]))
        .collect();
    let round = index / pairs.len() as u64;
    let [a, b] = pairs[(index % pairs.len() as u64) as usize];
    if round.is_multiple_of(2) {
        [a, b]
    } else {
        [b, a]
    }
}
