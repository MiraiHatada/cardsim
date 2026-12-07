//! デッキから決まる遊ぶ形式と、2つのデッキの形式の選び方。

use cardsim_cards::{CardIdTable, newest_format, newest_format_at};
use cardsim_loadout::{Environment, Format, FormatKind, FormatWord};

/// デッキの目当ての形式の語の最新の形式 [arch:revision.play-format]。
///
/// `format` はデッキの `format` の行の形式。その語（環境と一覧の連番は無視する）の最新を返し、行が無ければアンリミテッドの最新を返す。
/// 遊ぶ形式の既定で、デッキを組んだ環境は対局の形式を決めない。
pub fn play_format_of(format: Option<Format>, table: &CardIdTable) -> Format {
    let word = format.map_or(FormatWord::Unlimited, |format| format.kind.word());
    newest_format(word, table)
}

/// 2つのデッキが指す形式の語が違うこと。どちらを使うか決められない。
///
/// 英語の文は呼び手が作る。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormatWordMismatch {
    /// 1つ目のデッキの遊ぶ形式。
    pub first: FormatKind,
    /// 2つ目のデッキの遊ぶ形式。
    pub second: FormatKind,
}

/// 対局する形式を選ぶ [arch:revision.entry]。
///
/// 環境は `requested_env`（`--env`）があればそれ、無ければ形式の語の最新（[`cardsim_cards::newest_format`]）。
/// 形式の語は `requested_word`（`--format`）があればそれ、無ければ2つのデッキの `format` の行の語（[`play_format_of`]）。
/// `format` の行の無いデッキの語はアンリミテッド。
/// デッキの環境は対局の形式を決めない。
///
/// 2つのデッキの語が違えば、どちらを使うか決められないのでエラーにする。
/// `--format` の `unlimited` は一覧の連番を持たない語なので、`--env` の有無にかかわらずビルドの最新の一覧の連番を入れる。
pub fn choose_format(
    requested_env: Option<Environment>,
    requested_word: Option<FormatWord>,
    decks: [Option<Format>; 2],
    table: &CardIdTable,
) -> Result<Format, FormatWordMismatch> {
    let word = match requested_word {
        Some(word) => word,
        None => deck_word(decks, table)?,
    };
    Ok(match requested_env {
        Some(environment) => newest_format_at(word, environment),
        None => newest_format(word, table),
    })
}

/// 2つのデッキの遊ぶ形式の語。語が違えばエラーにする。
fn deck_word(
    decks: [Option<Format>; 2],
    table: &CardIdTable,
) -> Result<FormatWord, FormatWordMismatch> {
    let first = play_format_of(decks[0], table);
    let second = play_format_of(decks[1], table);
    if first.kind.word() != second.kind.word() {
        return Err(FormatWordMismatch {
            first: first.kind,
            second: second.kind,
        });
    }
    Ok(first.kind.word())
}
