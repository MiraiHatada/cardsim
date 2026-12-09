//! 端末の引数（`--env`・`--format`・`--a` など）の綴りを読み、2つのデッキから対局する形式を選ぶ。

use cardsim_arena::AgentKind;
use cardsim_cards::{CardIdTable, last_serial};
use cardsim_core::CardSet;
use cardsim_deckcheck::FormatWordMismatch;
use cardsim_eumenides::Rollout;
use cardsim_loadout::{Environment, Format, FormatKind, FormatWord};

/// 2つのデッキの `format` の行から、対局する形式を選ぶ。
///
/// 環境は `requested_env`（`--env`）があればそれ、無ければ形式の語の最新（[`cardsim_cards::newest_format`]）。
/// 形式の語は `requested_word`（`--format`）があればそれ、無ければ2つのデッキの `format` の行の語。
/// `format` の行の無いデッキの語はアンリミテッド。
/// デッキの環境は対局の形式を決めない。
///
/// 2つのデッキの語が違えば、どちらを使うか決められないのでエラーにする。
/// `--format` の `unlimited` は一覧の連番を持たない語なので、`--env` の有無にかかわらずビルドの最新の一覧の連番を入れる。
pub fn choose_game_format(
    requested_env: Option<Environment>,
    requested_word: Option<FormatWord>,
    decks: [&cardsim_kamo::DeckFile; 2],
    table: &CardIdTable,
) -> Result<Format, FormatWordMismatch> {
    cardsim_deckcheck::choose_format(
        requested_env,
        requested_word,
        [decks[0].format(), decks[1].format()],
        table,
    )
}

/// 2つのデッキの形式の語が違うことを、英語の1行にする。
pub fn describe_format_mismatch(error: FormatWordMismatch) -> String {
    format!(
        "the decks name different format words ({}, {}); pass --format to choose the format",
        describe_kind(error.first),
        describe_kind(error.second)
    )
}

/// `--rollout` の値（`random`・`greedy`）をロールアウトにする。
pub fn parse_rollout(text: &str) -> Result<Rollout, String> {
    match text {
        "random" => Ok(Rollout::Random),
        "greedy" => Ok(Rollout::Greedy),
        _ => Err("needs random or greedy".to_string()),
    }
}

/// `--a`・`--b` の値（`random`・`greedy`・`mcts`・`az`）を相手の種類にする。
pub fn parse_agent_kind(text: &str) -> Result<AgentKind, String> {
    match text {
        "random" => Ok(AgentKind::Random),
        "greedy" => Ok(AgentKind::Greedy),
        "mcts" => Ok(AgentKind::Mcts),
        "az" => Ok(AgentKind::Az),
        _ => Err("needs random, greedy, mcts or az".to_string()),
    }
}

/// `--format` の語を形式の語にする。一覧の連番は持たない（`choose_format` がビルドの最新にする）。
pub fn parse_format(text: &str) -> Result<FormatWord, String> {
    match text {
        "rotation" => Ok(FormatWord::Rotation),
        "unlimited" => Ok(FormatWord::Unlimited),
        "infinity" => Ok(FormatWord::Infinity),
        _ => Err(format!(
            "--format expects rotation, unlimited or infinity, not {text:?}"
        )),
    }
}

/// 形式の語。アンリミテッドなら一覧の連番を添える。
fn describe_kind(kind: FormatKind) -> String {
    match kind.limits() {
        Some(limits) => format!("{} limits {limits}", kind.as_str()),
        None => kind.as_str().to_string(),
    }
}

/// 形式の1行（`format rotation environment 6.2`）。アンリミテッドなら一覧の連番を持つ。
pub fn describe_format(format: Format) -> String {
    let mut text = format!(
        "format {} environment {}.{}",
        format.kind.as_str(),
        format.environment.card_set.number(),
        format.environment.revision
    );
    if let Some(limits) = format.limits() {
        text.push_str(&format!(" limits {limits}"));
    }
    text
}

/// `--env` の値（`N` または `N.R`）を環境にする。
///
/// `N` だけならその弾の最大のリビジョン。弾がカードIDテーブルに、リビジョンが `PATCHES` にあるかは `check_environment` が確かめる。
pub fn parse_environment(text: &str) -> Result<Environment, String> {
    let (card_set, revision) = match text.split_once('.') {
        Some((card_set, revision)) => (card_set, Some(revision)),
        None => (text, None),
    };
    let number = card_set
        .parse::<u8>()
        .map_err(|_| format!("--env expects <N> or <N>.<R>, not {text:?}"))?;
    let card_set = CardSet::try_new(number)
        .ok_or_else(|| format!("--env expects <N> or <N>.<R>, not {text:?}"))?;
    let serial = match revision {
        Some(revision) => revision
            .parse::<u8>()
            .map_err(|_| format!("--env expects <N> or <N>.<R>, not {text:?}"))?,
        None => last_serial(card_set),
    };
    Ok(Environment::new(card_set.number(), serial))
}
