//! 対局する形式の選び方 [arch:revision.entry]。
//!
//! `--env` が無ければ、2つのデッキの形式の語の最新で対局する。
//! デッキの `format` の行の環境は組んだときの環境で、対局の形式を決めない。

use cardsim_cards::{CardIdTable, newest_format};
use cardsim_deckcheck::{FormatWordMismatch, choose_format};
use cardsim_loadout::{Environment, Format, FormatKind, FormatWord, LimitId};

fn table() -> CardIdTable {
    cardsim_cards::card_id_table()
}

/// カードIDテーブルの最新の環境で、ビルドの最新の一覧を持つアンリミテッド。
fn latest_unlimited() -> Format {
    newest_format(FormatWord::Unlimited, &table())
}

/// ローテーションの形式の行。
fn rotation(environment: Environment) -> Option<Format> {
    Some(Format::rotation(environment))
}

#[test]
fn the_flag_chooses_the_environment_before_the_decks() {
    let requested = Environment::new(10, 0);
    let first = rotation(Environment::new(4, 2));
    let second = rotation(Environment::new(6, 0));
    assert_eq!(
        choose_format(
            Some(requested),
            Some(FormatWord::Rotation),
            [first, second],
            &table()
        ),
        Ok(Format::rotation(Environment::new(10, 0)))
    );
}

/// `--env` が無ければ、デッキの `format` の行が同じ語でも環境は使わず、その語の最新で対局する。
#[test]
fn without_the_flag_the_newest_form_of_the_decks_word_is_played() {
    let first = rotation(Environment::new(4, 2));
    let second = rotation(Environment::new(9, 1));
    let format = choose_format(None, None, [first, second], &table())
        .expect("the decks name the same format word");
    assert_eq!(format, newest_format(FormatWord::Rotation, &table()));
    assert_eq!(format.environment, Environment::new(10, 1));
}

/// 形式の語が違えば、どちらを使うか決められない。`--format` を足せば通る。
#[test]
fn different_format_words_are_refused_without_the_flag() {
    let first = rotation(Environment::new(4, 2));
    let second = Some(Format::new(FormatKind::Infinity, Environment::new(10, 1)));
    let error = choose_format(None, None, [first, second], &table())
        .expect_err("the format words are ambiguous");
    assert_eq!(
        error,
        FormatWordMismatch {
            first: FormatKind::Rotation,
            second: FormatKind::Infinity,
        }
    );
    assert_eq!(error.first.word(), FormatWord::Rotation);
    assert_eq!(error.second.word(), FormatWord::Infinity);
    assert_eq!(
        choose_format(None, Some(FormatWord::Rotation), [first, second], &table()),
        Ok(newest_format(FormatWord::Rotation, &table()))
    );
}

/// `--env` だけでは、2つのデッキの語の食い違いを越えない。
#[test]
fn different_format_words_are_refused_with_only_the_env_flag() {
    let first = rotation(Environment::new(4, 2));
    let second = Some(Format::new(FormatKind::Infinity, Environment::new(10, 1)));
    let error = choose_format(
        Some(Environment::new(10, 1)),
        None,
        [first, second],
        &table(),
    )
    .expect_err("the format words are ambiguous");
    assert_eq!(error.first.word(), FormatWord::Rotation);
    assert_eq!(error.second.word(), FormatWord::Infinity);
}

/// `format` の行の無いデッキの語はアンリミテッド。
#[test]
fn decks_without_a_format_row_use_the_newest_unlimited() {
    assert_eq!(
        choose_format(None, None, [None, None], &table()),
        Ok(latest_unlimited())
    );
    // 行の無いデッキとローテーションのデッキは語が違う。
    let rotation = rotation(Environment::new(4, 2));
    assert!(choose_format(None, None, [None, rotation], &table()).is_err());
}

#[test]
fn the_format_word_comes_from_the_decks_without_the_flag() {
    let infinity = Some(Format::new(FormatKind::Infinity, Environment::new(9, 0)));
    // 環境は語の最新（カードIDテーブルの最新の弾とその最大のリビジョン）。
    assert_eq!(
        choose_format(None, None, [infinity, infinity], &table()),
        Ok(newest_format(FormatWord::Infinity, &table()))
    );
    // `--env` だけを渡すと、環境は `--env`、語はデッキが決める。
    assert_eq!(
        choose_format(
            Some(Environment::new(10, 0)),
            None,
            [infinity, infinity],
            &table()
        ),
        Ok(Format::new(FormatKind::Infinity, Environment::new(10, 0)))
    );
}

#[test]
fn the_environment_flag_alone_needs_only_the_format_words_to_agree() {
    let first = rotation(Environment::new(4, 2));
    let second = rotation(Environment::new(6, 0));
    assert_eq!(
        choose_format(
            Some(Environment::new(10, 0)),
            None,
            [first, second],
            &table()
        ),
        Ok(Format::rotation(Environment::new(10, 0)))
    );
}

/// `--format unlimited` は一覧の連番を持たない語なので、対局の形式はビルドの最新の連番を持つ。
#[test]
fn the_format_word_comes_from_the_flag() {
    let first = rotation(Environment::new(4, 2));
    let second = rotation(Environment::new(4, 2));
    let word = FormatWord::Unlimited;
    let format =
        choose_format(None, Some(word), [first, second], &table()).expect("the decks agree");
    assert_eq!(format, latest_unlimited());
    assert_eq!(
        format.limits(),
        Some(cardsim_cards::newest_serial(cardsim_cards::LIMITS))
    );
}

#[test]
fn unlimited_takes_the_newest_limits_list() {
    let format = choose_format(None, Some(FormatWord::Unlimited), [None, None], &table())
        .expect("the decks agree");
    assert_eq!(
        format.limits(),
        Some(cardsim_cards::newest_serial(cardsim_cards::LIMITS))
    );
    // `--env` があっても、一覧の連番はビルドの最新。
    let format = choose_format(
        Some(Environment::new(6, 2)),
        Some(FormatWord::Unlimited),
        [None, None],
        &table(),
    )
    .expect("the flag decides");
    assert_eq!(
        format,
        Format::new(
            FormatKind::Unlimited {
                limits: cardsim_cards::newest_serial(cardsim_cards::LIMITS)
            },
            Environment::new(6, 2)
        )
    );
}

/// デッキの `format` の行の一覧の連番は、対局の形式を決めない。語が同じなら通る。
#[test]
fn the_limits_serial_of_a_deck_row_does_not_decide_the_game() {
    let first = Some(Format::new(
        FormatKind::Unlimited {
            limits: LimitId::new(0),
        },
        Environment::new(10, 1),
    ));
    let second = Some(Format::new(
        FormatKind::Unlimited {
            limits: LimitId::new(1),
        },
        Environment::new(10, 1),
    ));
    assert_eq!(
        choose_format(None, None, [first, second], &table()),
        Ok(latest_unlimited())
    );
}
