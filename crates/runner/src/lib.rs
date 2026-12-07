//! 端末のCLI（`cardsim-cli`）の窓口。
//!
//! 引数の値を下の crate の呼び出しに写し、記録をファイルに書く。
//! 対局を回す力は [`cardsim_arena`] に、記録とデッキのファイルの読み書きは [`cardsim_files`] にある。
//! この crate は画面の crate を読まず、`CardDb` は下の部品（`files::open_catalog`・`cards::card_db_at`・`CardCatalog::overlay`）を組んで作る。
//! `--env` と `--format` の綴りの解釈と、2つのデッキから対局する形式を選ぶ所も持つ。

mod run;

use cardsim_cards::{CardIdTable, DbError, card_db_at, last_serial};
use cardsim_core::{CardDb, CardSet};
use cardsim_data::CardCatalog;
use cardsim_deckcheck::FormatWordMismatch;

pub use cardsim_arena::AgentKind;
pub use cardsim_eumenides::Rollout;
pub use cardsim_loadout::{Environment, Format, FormatKind, FormatWord};
pub use run::{Failure, Report, Request, run};

/// 2つのデッキの `format` の行から、対局する形式を選ぶ [arch:revision.entry]。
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

/// カードIDテーブルから、`environment` の `CardDb` を作り、目録の名前を重ねる。
/// `environment` が `None` なら最新の版。
///
/// 版を戻せないときは、目録に名前があればその名前を添える。
pub fn card_db(
    catalog: &CardCatalog,
    table: &CardIdTable,
    environment: Option<Environment>,
) -> Result<CardDb, String> {
    let newest = newest_environment(table);
    let environment = environment.unwrap_or(newest);
    let mut db = card_db_at((environment != newest).then_some(environment), table)
        .map_err(|error| with_card_name(&error, catalog))?;
    catalog.overlay(&mut db);
    Ok(db)
}

/// カードIDテーブルの最新の弾と、その弾の最大のリビジョン。
fn newest_environment(table: &CardIdTable) -> Environment {
    let number = table.latest_card_set();
    Environment::new(number, last_serial(CardSet::new(number)))
}

/// 版を戻せない理由に、目録から引いたカード名を添える。
fn with_card_name(error: &DbError, catalog: &CardCatalog) -> String {
    let name = match error {
        DbError::Environment(environment) => environment
            .card()
            .and_then(|id| catalog.get(id))
            .map(|meta| meta.def.name.clone()),
        DbError::NoSuchEnvironment(_) | DbError::UnknownLimits { .. } => None,
    };
    match name {
        Some(name) => format!("{error} ({name})"),
        None => error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cardsim_kamo::parse_deck;

    fn deck(text: &str) -> cardsim_kamo::DeckFile {
        parse_deck(text).expect("the deck parses")
    }

    /// カードIDテーブルに無いリビジョンは、対局を始める前に断る。
    #[test]
    fn a_revision_outside_the_card_id_table_is_refused_before_a_game() {
        let error = card_db(
            &CardCatalog::default(),
            &cardsim_cards::card_id_table(),
            Some(Environment::new(6, 3)),
        )
        .expect_err("no revision 3");
        assert!(error.contains("no revision 3"), "{error}");
    }

    /// 環境の外のデッキは、止めずに、使えない理由をすべて英語で並べる。
    #[test]
    fn a_deck_outside_the_environment_lists_every_problem() {
        let table = cardsim_cards::card_id_table();
        let db = card_db(&CardCatalog::default(), &table, None).expect("the newest environment");
        let format = cardsim_cards::newest_format(FormatWord::Rotation, &table);
        let deck = deck("damo 1\ndeck-name \"old\"\nclass dragon\ncard 10141310 count:40\n");
        let problems = run::deck_problems(&deck, &db, &table, format);
        let text = problems.join("\n");
        // (card:10141310) は第1弾のカードで、ローテーションの外。
        assert!(text.contains("not usable"), "{text}");
        assert!(text.contains("10141310"), "{text}");
        assert!(text.contains("40 cards share the name"), "{text}");
    }

    /// `--env` が無ければ、前の環境で組んだデッキを形式の語の最新で対局する。
    #[test]
    fn the_newest_form_of_the_word_is_played_without_an_environment() {
        let table = cardsim_cards::card_id_table();
        let old = Format::rotation(Environment::new(9, 1));
        let first =
            deck("damo 1\nformat rotation environment:9.1\nclass sword\ncard 10111110 count:40\n");
        let second =
            deck("damo 1\nformat rotation environment:9.1\nclass dragon\ncard 10112110 count:40\n");
        let chosen = choose_game_format(None, None, [&first, &second], &table)
            .expect("the format words agree");
        assert_eq!(
            chosen,
            cardsim_cards::newest_format(FormatWord::Rotation, &table)
        );
        assert_ne!(chosen, old);
    }

    /// `--env` があれば、その環境で対局する。
    #[test]
    fn the_environment_flag_chooses_the_environment() {
        let table = cardsim_cards::card_id_table();
        let old = Format::rotation(Environment::new(9, 1));
        let first =
            deck("damo 1\nformat rotation environment:9.1\nclass sword\ncard 10111110 count:40\n");
        let second =
            deck("damo 1\nformat rotation environment:9.1\nclass dragon\ncard 10112110 count:40\n");
        let chosen = choose_game_format(
            Some(Environment::new(9, 1)),
            None,
            [&first, &second],
            &table,
        )
        .expect("the format words agree");
        assert_eq!(chosen, old);
    }
}
