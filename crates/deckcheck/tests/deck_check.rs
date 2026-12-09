//! デッキの検査：枚数・同じ名前の枚数・クラス・環境で使えるカード [rule:deck.size] [rule:deck.rotation]。
//!
//! ルールのテストは自作のカードの小さなカードIDテーブルで書く。
//! カードIDテーブルそのもの（再録・印刷ID・追跡するデッキ・過去の環境）は本物のカードで確かめる。

use cardsim_cards::{CardIdTable, TableCard, TablePrinting};
use cardsim_core::{CardDb, CardDef, CardId, CardKind, CardSet, Class};
use cardsim_deckcheck::{
    DECK_SIZE, DeckProblem, card_definition_ids, check_deck, is_only_incomplete, unscripted_cards,
};
use cardsim_loadout::{DeckList, Format};

mod common;

/// ルールのテストに使う自作のカード。枚数・同名・クラス・印刷の弾・トークンを確かめる。
const RULE_SWORD: [u32; 7] = [101, 102, 103, 104, 105, 106, 107];
const RULE_NEUTRAL: [u32; 6] = [301, 302, 303, 304, 401, 402];
/// 40枚にするための1枚（3枚ずつ入れるカードとは別の名前）。
const RULE_SPELL: u32 = 403;
/// 2つ目のクラスにするドラゴンのカード。
const RULE_DRAGON: u32 = 201;
/// 最新のローテーションの弾に印刷が無いカード。
const RULE_ROTATED: u32 = 510;
/// 環境で使えないトークン。
const RULE_TOKEN: u32 = cardsim_testcards::TOKEN.raw();

/// 第10弾環境で使えるロイヤルのカード。再録のテストの埋め草に使う。
const SWORD: [u32; 13] = [
    10021110, 10022110, 10722110, 10621110, 10721120, 10622110, 10821130, 10921120, 10021120,
    10722120, 10922120, 10521110, 10821110,
];
/// (card:10131320) と、その再録の印刷ID。
const REPRINTED: u32 = 10131320;
const REPRINT: u32 = 10831310;

/// 名前が同じで定義が違う2枚。それぞれ定義のIDと印刷IDを1枚ずつ持つ。
const SAME_NAME: [u32; 2] = [601, 602];
const SAME_NAME_PRINTS: [u32; 2] = [611, 612];

/// ルールのテストに使う自作のカードの `CardDb` とカードIDテーブル。
/// 古い弾にだけあるカードを足した小さなカードIDテーブルを持つ。
struct RuleCards {
    db: CardDb,
    table: CardIdTable,
    card_set: CardSet,
}

fn rule_cards() -> RuleCards {
    let mut db = cardsim_testcards::db();
    db.insert(CardDef {
        id: CardId::new(RULE_ROTATED),
        name: "試験の外れ者".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        ..Default::default()
    });
    let table = CardIdTable::from_parts(
        db.iter().map(|def| TableCard {
            def: def.clone(),
            is_token: def.id == cardsim_testcards::TOKEN || def.id == cardsim_testcards::CREST,
        }),
        db.iter().map(|def| TablePrinting {
            id: def.id.raw(),
            card: def.id,
            card_set_id: if def.id == CardId::new(RULE_ROTATED) {
                10004
            } else {
                10010
            },
        }),
    )
    .expect("the test cards have distinct ids");
    let card_set = CardSet::new(table.latest_card_set());
    RuleCards {
        db,
        table,
        card_set,
    }
}

/// 名前が同じで定義が違う2枚のカードと、その印刷。名前で束ねると4枚、定義で束ねると2枚ずつになる。
fn cards_with_the_same_name() -> RuleCards {
    let mut db = CardDb::new();
    for id in SAME_NAME {
        db.insert(CardDef {
            id: CardId::new(id),
            name: "同名のカード".to_string(),
            class: Class::Sword,
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            ..Default::default()
        });
    }
    let printings: Vec<TablePrinting> = SAME_NAME
        .iter()
        .zip(SAME_NAME_PRINTS)
        .flat_map(|(&card, printing)| {
            [card, printing].map(|id| TablePrinting {
                id,
                card: CardId::new(card),
                card_set_id: 10010,
            })
        })
        .collect();
    let table = CardIdTable::from_parts(
        SAME_NAME.iter().map(|&id| TableCard {
            def: db.get(CardId::new(id)).clone(),
            is_token: false,
        }),
        printings,
    )
    .expect("the test cards have distinct ids");
    let card_set = CardSet::new(table.latest_card_set());
    RuleCards {
        db,
        table,
        card_set,
    }
}

/// `entries` の `DeckList`。クラスはロイヤル。
fn deck(entries: Vec<(u32, usize)>) -> DeckList {
    DeckList::from_entries(
        Class::Sword,
        entries.into_iter().map(|(id, count)| {
            (
                CardId::new(id),
                u32::try_from(count).expect("a deck has at most 40 cards"),
            )
        }),
    )
}

/// 40枚のロイヤルのデッキ。自作のカードを13種3枚ずつと、別のカードを1枚。
fn full_entries() -> Vec<(u32, usize)> {
    let mut entries: Vec<(u32, usize)> = RULE_SWORD
        .iter()
        .chain(&RULE_NEUTRAL)
        .map(|&id| (id, 3))
        .collect();
    entries.push((RULE_SPELL, 1));
    entries
}

/// `entries` の検査の問題。
fn problems(cards: &RuleCards, entries: Vec<(u32, usize)>) -> Vec<DeckProblem> {
    check_deck(
        &deck(entries),
        None,
        &cards.db,
        &cards.table,
        cards.card_set,
    )
    .expect_err("the deck should be refused")
}

/// カードIDテーブルの最新の環境のローテーションを指す `format` の行で検査したときの問題。
fn rotation_problems(cards: &RuleCards, entries: Vec<(u32, usize)>) -> Vec<DeckProblem> {
    let format = Format::rotation(cardsim_cards::newest_environment(&cards.table));
    check_deck(
        &deck(entries),
        Some(format),
        &cards.db,
        &cards.table,
        cards.card_set,
    )
    .expect_err("the deck should be refused")
}

#[test]
fn a_full_deck_is_accepted() {
    let cards = rule_cards();
    assert_eq!(
        check_deck(
            &deck(full_entries()),
            None,
            &cards.db,
            &cards.table,
            cards.card_set
        ),
        Ok(())
    );
}

#[test]
fn a_deck_short_of_forty_cards_is_incomplete() {
    let cards = rule_cards();
    let mut short = full_entries();
    short.pop();
    assert_eq!(
        problems(&cards, short),
        vec![DeckProblem::Incomplete { cards: 39 }]
    );
    assert_eq!(
        problems(&cards, Vec::new()),
        vec![DeckProblem::Incomplete { cards: 0 }]
    );
}

#[test]
fn a_deck_over_forty_cards_is_too_many() {
    let cards = rule_cards();
    let mut long = full_entries();
    long.push((RULE_SPELL, 1));
    assert_eq!(
        problems(&cards, long),
        vec![DeckProblem::TooManyCards { cards: 41 }]
    );
}

/// 途中だけが問題のデッキと、ほかの問題も持つデッキを分ける。
#[test]
fn only_a_short_deck_is_incomplete() {
    let cards = rule_cards();
    let mut short = full_entries();
    short.pop();
    let only = problems(&cards, short);
    assert!(is_only_incomplete(&only), "{only:?}");
    assert!(
        !is_only_incomplete(&[]),
        "no problems means the deck is complete"
    );

    // 39枚で、クラスの違うカードを1枚入れる。
    let mut mixed = full_entries();
    mixed.pop();
    mixed[0] = (RULE_DRAGON, 3);
    let found = problems(&cards, mixed);
    assert_eq!(
        found,
        vec![
            DeckProblem::Incomplete { cards: 39 },
            DeckProblem::WrongClass {
                class: Class::Sword,
                cards: vec![CardId::new(RULE_DRAGON)],
            },
        ]
    );
    assert!(!is_only_incomplete(&found), "{found:?}");

    let mut long = full_entries();
    long.push((RULE_SPELL, 1));
    let found = problems(&cards, long);
    assert!(!is_only_incomplete(&found), "{found:?}");
}

#[test]
fn four_cards_of_the_same_name_are_refused() {
    let cards = rule_cards();
    // 12種類を3枚ずつと、1種類を4枚。
    let mut entries: Vec<(u32, usize)> = RULE_SWORD[1..]
        .iter()
        .chain(&RULE_NEUTRAL)
        .map(|&id| (id, 3))
        .collect();
    entries.push((RULE_SWORD[0], 4));
    assert_eq!(deck(entries.clone()).entries().count(), 13);
    let found = problems(&cards, entries);
    assert_eq!(
        found,
        vec![DeckProblem::TooManyCopies {
            card: CardId::new(RULE_SWORD[0]),
            cards: vec![CardId::new(RULE_SWORD[0])],
            count: 4,
            limit: 3,
        }]
    );
}

#[test]
fn a_reprint_counts_with_its_original_card() {
    let table = common::table();
    let db = common::db_at(None, &table);
    // 原書の定義2枚と再録の印刷ID2枚は、同じ(card:10131320) で4枚。
    let mut entries: Vec<(u32, usize)> = SWORD[1..].iter().map(|&id| (id, 3)).collect();
    entries.push((REPRINTED, 2));
    entries.push((REPRINT, 2));
    let found = check_deck(
        &deck(entries),
        None,
        &db,
        &table,
        CardSet::new(table.latest_card_set()),
    )
    .expect_err("the deck should be refused");
    let copies = found
        .iter()
        .find_map(|problem| match problem {
            DeckProblem::TooManyCopies {
                card, cards, count, ..
            } => Some((card, cards, count)),
            _ => None,
        })
        .expect("the printing and the definition are the same card");
    assert_eq!(copies.0, &CardId::new(REPRINTED));
    assert_eq!(copies.2, &4);
    assert_eq!(
        copies.1,
        &vec![CardId::new(REPRINTED), CardId::new(REPRINT)]
    );
}

/// 名前が同じでも定義が違えば別のカードとして数える。名前で束ねると、4枚がまとめて問題になる。
#[test]
fn cards_with_the_same_name_are_counted_by_their_definitions() {
    let cards = cards_with_the_same_name();
    let entries = SAME_NAME
        .iter()
        .zip(SAME_NAME_PRINTS)
        .flat_map(|(&card, printing)| [(card, 1), (printing, 1)])
        .collect();
    assert_eq!(
        problems(&cards, entries),
        vec![DeckProblem::Incomplete { cards: 4 }]
    );
}

#[test]
fn a_card_outside_the_deck_class_is_refused() {
    let cards = rule_cards();
    let mut mixed = full_entries();
    mixed[11] = (RULE_DRAGON, 3);
    assert_eq!(
        problems(&cards, mixed),
        vec![DeckProblem::WrongClass {
            class: Class::Sword,
            cards: vec![CardId::new(RULE_DRAGON)],
        }]
    );
}

/// ニュートラルだけのデッキは、カードからクラスを決められないが、クラスを与えれば通る。
#[test]
fn a_neutral_only_deck_passes_with_a_class() {
    let table = common::table();
    let db = common::db_at(None, &table);
    let newest = Format::rotation(cardsim_cards::newest_environment(&table));
    let neutral: Vec<u32> = cardsim_cards::legal_cards(newest, &table)
        .iter()
        .filter(|&&id| db.get(id).class == Class::Neutral)
        .take(14)
        .map(|id| id.raw())
        .collect();
    assert_eq!(neutral.len(), 14, "the rotation has 14 neutral cards");
    let mut entries: Vec<(u32, usize)> = neutral[..13].iter().map(|&id| (id, 3)).collect();
    entries.push((neutral[13], 1));
    assert_eq!(
        check_deck(
            &deck(entries),
            None,
            &db,
            &table,
            CardSet::new(table.latest_card_set())
        ),
        Ok(())
    );
}

#[test]
fn a_token_is_outside_the_environment() {
    let cards = rule_cards();
    let mut token = full_entries();
    token[13] = (RULE_TOKEN, 1);
    assert_eq!(
        problems(&cards, token),
        vec![DeckProblem::Unavailable {
            cards: vec![CardId::new(RULE_TOKEN)],
        }]
    );
}

#[test]
fn a_card_rotated_out_is_outside_the_rotation() {
    let cards = rule_cards();
    let mut old = full_entries();
    old[13] = (RULE_ROTATED, 1);
    assert_eq!(
        rotation_problems(&cards, old),
        vec![DeckProblem::Unavailable {
            cards: vec![CardId::new(RULE_ROTATED)],
        }]
    );
}

#[test]
fn a_card_missing_from_the_card_id_table_is_outside_the_environment() {
    let cards = rule_cards();
    let mut unknown = full_entries();
    unknown[13] = (1, 1);
    assert_eq!(
        problems(&cards, unknown),
        vec![DeckProblem::Unavailable {
            cards: vec![CardId::new(1)],
        }]
    );
}

#[test]
fn every_problem_is_reported_at_once() {
    let cards = rule_cards();
    // 39枚で、同名4枚と2つのクラスがあり、環境の外のカードも入っている。
    let mut entries: Vec<(u32, usize)> = RULE_SWORD[1..]
        .iter()
        .chain(&RULE_NEUTRAL[..5])
        .map(|&id| (id, 3))
        .collect();
    entries.push((RULE_SWORD[0], 4));
    entries.push((RULE_DRAGON, 1));
    entries.push((RULE_ROTATED, 1));
    let found = rotation_problems(&cards, entries);
    assert_eq!(found.len(), 4, "{found:?}");
    assert!(
        found.contains(&DeckProblem::Incomplete { cards: 39 }),
        "{found:?}"
    );
    let filler = CardId::new(RULE_SWORD[0]);
    assert!(
        found.iter().any(|problem| matches!(
            problem,
            DeckProblem::TooManyCopies { card, count: 4, .. } if card == &filler
        )),
        "{found:?}"
    );
    assert!(
        found.contains(&DeckProblem::WrongClass {
            class: Class::Sword,
            cards: vec![CardId::new(RULE_DRAGON)],
        }),
        "{found:?}"
    );
    assert!(
        found.contains(&DeckProblem::Unavailable {
            cards: vec![CardId::new(RULE_ROTATED)],
        }),
        "{found:?}"
    );
}

/// 検査の結果は `.damo` にカードを書いた順によらない。組んだデッキの値は行の並びを持たない。
#[test]
fn the_problems_do_not_depend_on_the_order_of_the_card_lines() {
    let cards = rule_cards();
    // 同名4枚が2種、環境の外のカードが2枚。どの問題も2つ以上のカードを並べる。
    let mut entries: Vec<(u32, usize)> = RULE_SWORD[2..]
        .iter()
        .chain(&RULE_NEUTRAL[..3])
        .map(|&id| (id, 3))
        .collect();
    entries.push((RULE_SWORD[0], 4));
    entries.push((RULE_SWORD[1], 4));
    entries.push((RULE_DRAGON, 1));
    entries.push((RULE_ROTATED, 1));
    entries.push((RULE_TOKEN, 1));
    let forward = rotation_problems(&cards, entries.clone());
    entries.reverse();
    let reversed = rotation_problems(&cards, entries);
    assert_eq!(forward, reversed);
    assert_eq!(
        forward
            .iter()
            .filter(|problem| matches!(problem, DeckProblem::TooManyCopies { .. }))
            .count(),
        2,
        "{forward:?}"
    );
    assert!(
        forward.iter().any(|problem| matches!(
            problem,
            DeckProblem::Unavailable { cards } if cards.len() == 2
        )),
        "{forward:?}"
    );
}

/// 枚数0のエントリーはデッキに無い。別のクラスや環境の外のカードを0枚で書き足しても通る。
#[test]
fn a_card_with_no_copies_is_not_in_the_deck() {
    let cards = rule_cards();
    let mut entries = full_entries();
    entries.push((RULE_DRAGON, 0));
    entries.push((RULE_ROTATED, 0));
    entries.push((RULE_TOKEN, 0));
    // データに無いIDも、枚数0なら対局に渡すデッキに入らない。
    entries.push((1, 0));
    let deck = deck(entries);
    assert_eq!(
        check_deck(&deck, None, &cards.db, &cards.table, cards.card_set),
        Ok(())
    );
    let ids =
        card_definition_ids(&deck, &cards.table).expect("a card with no copies is not looked up");
    assert_eq!(ids.len(), DECK_SIZE);
}

/// 追跡しているデッキはすべて、最新の環境の規則を満たす [rule:deck.size] [rule:deck.rotation]。
#[test]
fn every_tracked_deck_passes_the_check() {
    let table = common::table();
    let db = common::db_at(None, &table);
    let card_set = CardSet::new(table.latest_card_set());
    let decks = common::decks_in(&common::root().join("fixtures/decks"));
    assert!(decks.len() >= 2, "the repository has decks");
    for (path, deck) in &decks {
        assert_eq!(
            check_deck(&deck.deck_list(), deck.format(), &db, &table, card_set),
            Ok(()),
            "{}",
            path.display()
        );
    }
}

/// `fixtures/decks/env<弾>/r<リビジョン>/` のデッキは、その環境の規則を満たし、すべてのカードにその版のスクリプトがある [rule:deck.size] [rule:deck.rotation]。
///
/// 環境はディレクトリ名ではなく `format` の行から読む。
/// ディレクトリ名と食い違うデッキが無いことも確かめる。
#[test]
fn every_deck_of_a_past_environment_passes_the_check_of_its_environment() {
    let table = common::table();
    let root = common::root().join("fixtures/decks");
    let mut checked = 0;
    for env_dir in common::child_dirs(&root) {
        let Some(number) = common::number_after(&env_dir, "env") else {
            continue;
        };
        for rev_dir in common::child_dirs(&env_dir) {
            let serial = common::number_after(&rev_dir, "r")
                .unwrap_or_else(|| panic!("{}: expected r<revision>", rev_dir.display()));
            for (path, deck) in common::decks_in(&rev_dir) {
                let format = deck
                    .format()
                    .unwrap_or_else(|| panic!("{}: expected a format row", path.display()));
                assert_eq!(
                    format.environment.card_set.number(),
                    number,
                    "{}: the card set of the format row",
                    path.display()
                );
                assert_eq!(
                    format.environment.revision,
                    serial,
                    "{}: the revision of the format row",
                    path.display()
                );
                let db = common::db_at(Some(format.environment), &table);
                assert_eq!(
                    check_deck(
                        &deck.deck_list(),
                        Some(format),
                        &db,
                        &table,
                        CardSet::new(number)
                    ),
                    Ok(()),
                    "{}",
                    path.display()
                );
                card_definition_ids(&deck.deck_list(), &table)
                    .expect("tracked decks use card definition ids");
                assert_eq!(
                    unscripted_cards(&deck.deck_list()),
                    Vec::<u32>::new(),
                    "{}",
                    path.display()
                );
                checked += 1;
            }
        }
    }
    assert!(checked >= 16, "decks of past environments: {checked}");
}
