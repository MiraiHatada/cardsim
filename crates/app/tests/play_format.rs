//! 遊ぶ形式の既定と、形式に合わせた `Cards` の選び直し [arch:revision.play-format]。
//!
//! 遊ぶ形式の既定は、目当ての形式の語の最新。
//! カードIDテーブルの最新の弾・その最大のリビジョン・アンリミテッドなら最新の一覧の連番を使う。
//! 取得したデータは読まない。

mod common;

use cardsim_app::{CardSet, Cards, Environment, Format, FormatKind, FormatWord, LimitId};
use cardsim_cards::{last_serial, legal_cards_in, newest_format};

#[test]
fn the_newest_format_is_the_table_card_set_its_newest_revision_and_the_newest_limits() {
    let table = cardsim_cards::card_id_table();
    let latest = table.latest_card_set();
    let revision = last_serial(CardSet::new(latest));
    let limits = cardsim_cards::newest_serial(cardsim_cards::LIMITS);
    assert_eq!(
        newest_format(FormatWord::Rotation, &table),
        Format::rotation(Environment::new(latest, revision))
    );
    assert_eq!(
        newest_format(FormatWord::Infinity, &table),
        Format::new(FormatKind::Infinity, Environment::new(latest, revision))
    );
    assert_eq!(
        newest_format(FormatWord::Unlimited, &table),
        Format::new(
            FormatKind::Unlimited { limits },
            Environment::new(latest, revision)
        )
    );
}

/// 第9弾環境で組んだデッキ。第4弾のカードを含むので、最新のローテーションでは使えない。
fn a_deck_of_an_older_environment() -> cardsim_app::DeckFile {
    common::require_deck("env09/r1/dragon_aoe")
}

#[test]
fn the_play_format_selects_the_data_and_checks_the_deck_in_it() {
    let file = a_deck_of_an_older_environment();
    let created = Environment::new(9, 1);
    let decks = [(&file, "old"), (&file, "second")];

    // 最新のローテーションでは、ローテーションの外のカードで断る。
    let newest = common::table_cards(None);
    assert_eq!(
        newest.game_format(),
        Format::rotation(Environment::new(10, 1))
    );
    assert!(
        !newest.deck_rejections(decks).is_empty(),
        "the deck is outside the newest rotation"
    );

    // 組んだときの環境のローテーションでは通る。
    let at_created = common::table_cards(Some(created));
    assert_eq!(
        at_created.game_format(),
        Format::rotation(Environment::new(9, 1))
    );
    assert_eq!(at_created.data_environment(), created);
    assert_eq!(at_created.deck_rejections(decks), Vec::new());

    // 最新のアンリミテッドでも通る。
    let unlimited_format = newest_format(FormatWord::Unlimited, newest.table());
    let unlimited = newest
        .clone()
        .for_format(unlimited_format)
        .expect("the newest unlimited");
    assert_eq!(unlimited.game_format(), unlimited_format);
    assert_eq!(unlimited.data_environment(), Environment::new(10, 1));
    assert_eq!(unlimited.deck_rejections(decks), Vec::new());
}

/// 同じ環境の形式を選ぶと、`CardDb` はそのままで、形式と合法の集合だけが変わる。
#[test]
fn selecting_a_format_of_the_same_environment_keeps_the_database() {
    let cards = common::table_cards(None);
    let before: Vec<String> = cards.db().iter().map(|def| def.name.clone()).collect();
    let format = newest_format(FormatWord::Unlimited, cards.table());
    let unlimited = cards.for_format(format).expect("the same environment");
    assert_eq!(unlimited.format(), format);
    assert_eq!(unlimited.data_environment(), Environment::new(10, 1));
    let after: Vec<String> = unlimited.db().iter().map(|def| def.name.clone()).collect();
    assert_eq!(after, before);
    // 合法の集合は形式から作る。アンリミテッドはローテーションの外のカードも入る。
    assert!(
        unlimited.legal_cards().len() > legal_cards_in(CardSet::new(10), unlimited.table()).len()
    );
}

/// カードIDテーブルに無い環境、`PATCHES` に無いリビジョン、新しすぎる一覧の連番は、近い版に丸めずに断る。
#[test]
fn a_format_that_the_card_id_table_cannot_build_is_refused() {
    let cards = common::table_cards(None);
    let rejected = [
        Format::rotation(Environment::new(11, 0)),
        Format::rotation(Environment::new(0, 0)),
        Format::rotation(Environment::new(10, 2)),
        Format::new(
            FormatKind::Unlimited {
                limits: LimitId::new(200),
            },
            Environment::new(10, 1),
        ),
    ];
    for format in rejected {
        let error = cards
            .clone()
            .for_format(format)
            .expect_err("the format cannot be built");
        assert!(!error.to_string().is_empty(), "{format:?}");
    }
    let error = cards
        .clone()
        .for_format(Format::rotation(Environment::new(10, 2)))
        .expect_err("no revision 2 in environment 10");
    assert!(error.to_string().contains("0..=1"), "{error}");
    let error = cards
        .clone()
        .for_format(Format::rotation(Environment::new(11, 0)))
        .expect_err("environment 11 is not in the table");
    assert!(error.to_string().contains("environment 11"), "{error}");
}

/// `from_catalog`・`from_table` の `None` は、カードIDテーブルの最新のローテーションを遊ぶ形式にする。
#[test]
fn opening_without_an_environment_plays_the_newest_rotation() {
    let newest = newest_format(FormatWord::Rotation, &cardsim_cards::card_id_table());
    let cards: Cards = common::table_cards(None);
    assert_eq!(cards.format(), newest);
    assert_eq!(cards.game_format(), newest);
}
