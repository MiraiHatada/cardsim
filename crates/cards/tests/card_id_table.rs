//! カードIDテーブルそのものの検査：壊れた行を拒むこと、`PATCHES` の「変更後」と一致すること、親から作るカードの形が表から引けること。
//! 取得したデータは読まない。

use std::collections::BTreeSet;

use cardsim_cards::{
    CardChange, CardIdTable, DataStatus, PATCHES, Patch, TableCard, TablePrinting, card_db,
    card_id_table, class_from_number, class_number, kind_from_number, kind_number, tribe_bits,
    tribes_from_bits,
};
use cardsim_core::{CardDef, CardId, CardKind, Class};
use cardsim_loadout::Environment;

/// 1枚のカード定義の行。
fn card_row(
    id: u32,
    token: u32,
    class: u8,
    kind: u8,
    cost: u8,
    atk: i32,
    life: i32,
    tribes: u32,
    faith: u32,
) -> String {
    format!("{id} {token} {class} {kind} {cost} {atk} {life} {tribes} {faith}")
}

/// 9列の正しいカード1枚と、その印刷1つ。
fn one_card_texts() -> (String, String) {
    (
        format!("{}\n", card_row(10021110, 0, 2, 0, 1, 1, 1, 0, 0)),
        "10021110 10021110 10001\n".to_string(),
    )
}

#[test]
fn broken_rows_are_rejected_with_the_line_number() {
    let (good_cards, good_printings) = one_card_texts();

    let missing_column = "10021110 0 2 0 1 1 1 0\n".to_string();
    let unknown_class = format!("{}\n", card_row(10021110, 0, 99, 0, 1, 1, 1, 0, 0));
    let descending = format!(
        "{}\n{}\n",
        card_row(10021111, 0, 2, 0, 1, 1, 1, 0, 0),
        card_row(10021110, 0, 2, 0, 1, 1, 1, 0, 0)
    );
    let duplicate = format!(
        "{}\n{}\n",
        card_row(10021110, 0, 2, 0, 1, 1, 1, 0, 0),
        card_row(10021110, 0, 2, 0, 1, 1, 1, 0, 0)
    );
    let cases = [
        ("a column is missing", missing_column, "line 1"),
        ("the class is unknown", unknown_class, "unknown class 99"),
        ("the ids are not ascending", descending, "line 2"),
        ("the same id appears twice", duplicate, "appears twice"),
    ];
    for (what, cards, expected) in cases {
        let error = CardIdTable::parse(&cards, &good_printings)
            .expect_err("a broken card ID table must be rejected");
        assert!(
            error.contains(expected),
            "{what}: the error does not contain {expected:?}: {error}"
        );
        assert!(
            error.contains("line"),
            "{what}: the error does not name the line: {error}"
        );
    }

    let bad_printings = "10021110 10021110\n";
    let error = CardIdTable::parse(&good_cards, bad_printings)
        .expect_err("a printing without a set must be rejected");
    assert!(error.contains("line 1"), "{error}");
}

/// `table` に対して、`patches` の各変更の「変更後」が合わないものを集める。
fn after_mismatches(table: &CardIdTable, patches: &[Patch]) -> Vec<String> {
    let mut mismatches = Vec::new();
    for patch in patches {
        for change in patch.changes {
            let Some(def) = table.get(change.id) else {
                mismatches.push(format!(
                    "{}: card {} is not in the table",
                    patch.id, change.id
                ));
                continue;
            };
            if let Some((_, after)) = change.cost
                && def.cost != after
            {
                mismatches.push(format!(
                    "{}: card {} cost is {}, the patch expects {after}",
                    patch.id, change.id, def.cost
                ));
            }
            if let Some((_, after)) = change.atk
                && def.atk != after
            {
                mismatches.push(format!(
                    "{}: card {} atk is {}, the patch expects {after}",
                    patch.id, change.id, def.atk
                ));
            }
            if let Some((_, after)) = change.life
                && def.life != after
            {
                mismatches.push(format!(
                    "{}: card {} life is {}, the patch expects {after}",
                    patch.id, change.id, def.life
                ));
            }
        }
    }
    mismatches
}

#[test]
fn the_patch_after_values_match_the_card_id_table() {
    let mismatches = after_mismatches(&card_id_table(), PATCHES);
    assert!(
        mismatches.is_empty(),
        "the card ID table is not the newest revision of the patches:\n{}",
        mismatches.join("\n")
    );
}

#[test]
fn both_ends_of_a_patch_are_checked() {
    let card = CardDef {
        id: CardId::new(1),
        cost: 5,
        atk: 5,
        life: 5,
        ..CardDef::default()
    };
    let table = CardIdTable::from_parts(
        [TableCard {
            def: card,
            is_token: false,
        }],
        [TablePrinting {
            id: 1,
            card: CardId::new(1),
            card_set_id: 10001,
        }],
    )
    .expect("the small table is valid");
    static CHANGES: &[CardChange] = &[CardChange::new(CardId::new(1))
        .cost(4, 5)
        .atk(4, 5)
        .life(4, 5)];
    let patch = Patch {
        id: Environment::new(1, 0),
        applied_on: "2000-01-01",
        data: DataStatus::Current,
        changes: CHANGES,
    };
    assert!(after_mismatches(&table, &[patch]).is_empty());

    // 「変更前」「変更後」を1つずつずらすと、変更後の検査が落ちる。
    static SHIFTED: &[CardChange] = &[CardChange::new(CardId::new(1))
        .cost(5, 6)
        .atk(5, 6)
        .life(5, 6)];
    let shifted = Patch {
        id: Environment::new(1, 0),
        applied_on: "2000-01-01",
        data: DataStatus::Current,
        changes: SHIFTED,
    };
    let mismatches = after_mismatches(&table, &[shifted]);
    assert_eq!(
        mismatches.len(),
        3,
        "a shifted change must be seen on every numeric field: {mismatches:?}"
    );
}

/// カードIDテーブルにあってスクリプトの無いカードID。表のカードIDの集合からスクリプトのカードIDの集合を引く。
fn cards_without_script(table: &CardIdTable, scripted: &[CardId]) -> Vec<CardId> {
    let scripted: BTreeSet<CardId> = scripted.iter().copied().collect();
    table
        .iter()
        .map(|card| card.def.id)
        .filter(|id| !scripted.contains(id))
        .collect()
}

/// カードIDテーブルにあってスクリプトの無いカードの一覧。
/// クラスごとにカードID順で1行に1件を書く。スクリプトを登録したら取り除く。
#[rustfmt::skip]
const UNWRITTEN: &[u32] = &[
];

#[test]
fn the_cards_without_a_script_are_exactly_the_unwritten_list() {
    let missing: BTreeSet<CardId> =
        cards_without_script(&card_id_table(), &cardsim_cards::scripted())
            .into_iter()
            .collect();
    let listed: BTreeSet<CardId> = UNWRITTEN.iter().copied().map(CardId::new).collect();
    assert_eq!(listed.len(), UNWRITTEN.len(), "an id is listed twice");
    let unlisted: Vec<_> = missing.difference(&listed).collect();
    assert!(
        unlisted.is_empty(),
        "cards without a script that are not listed: {unlisted:?}"
    );
    let written: Vec<_> = listed.difference(&missing).collect();
    assert!(
        written.is_empty(),
        "listed cards that have a script or are not in the table: {written:?}"
    );
}

#[test]
fn cards_without_a_script_are_reported_by_id() {
    let card = |id: u32, is_token: bool| TableCard {
        def: CardDef {
            id: CardId::new(id),
            ..CardDef::default()
        },
        is_token,
    };
    let table = CardIdTable::from_parts(
        [card(1, false), card(2, true), card(3, false)],
        (1..=3).map(|id| TablePrinting {
            id,
            card: CardId::new(id),
            card_set_id: 10001,
        }),
    )
    .expect("the small table is valid");
    let every = [CardId::new(1), CardId::new(2), CardId::new(3)];
    assert!(cards_without_script(&table, &every).is_empty());
    // トークンも表のカードとして数える。
    assert_eq!(
        cards_without_script(&table, &[CardId::new(1), CardId::new(3)]),
        vec![CardId::new(2)]
    );
}

#[test]
fn the_table_holds_every_scripted_card() {
    let db = card_db();
    let missing: Vec<CardId> = cardsim_cards::scripted()
        .into_iter()
        .filter(|&id| !db.contains(id))
        .collect();
    assert!(
        missing.is_empty(),
        "scripted cards missing from the card ID table: {missing:?}"
    );
}

/// データを読まずに作る `CardDb` は、名前を `card-<id>` にする。
#[test]
fn the_table_names_each_card_after_its_id() {
    let db = card_db();
    for (id, name) in [
        (10021110, "card-10021110"),
        (10131320, "card-10131320"),
        (90011110, "card-90011110"),
    ] {
        assert_eq!(db.get(CardId::new(id)).name, name);
    }
}

#[test]
fn alt_forms_are_in_the_table_and_are_cheaper_cards() {
    let table = card_id_table();
    let db = card_db();
    for card in table.iter() {
        for &alt in &card.def.alt_forms {
            assert!(
                db.contains(alt),
                "card {}: alt form {alt} is not in the card ID table",
                card.def.id
            );
            let form = db.get(alt);
            assert!(
                matches!(form.kind, CardKind::Amulet | CardKind::Spell),
                "card {}: alt form {alt} is {:?}, not an amulet or a spell",
                card.def.id,
                form.kind
            );
            assert!(
                form.cost <= card.def.cost,
                "card {}: alt form {alt} costs {} or more",
                card.def.id,
                form.cost
            );
        }
        if card.def.id.parent().is_some() {
            assert_ne!(
                card.def.kind,
                CardKind::Follower,
                "card {}: a card made from a parent is a follower",
                card.def.id
            );
        }
    }

    // 【結晶】の(card:10661110)、【アクセラレート】の(card:10671110)、クレストを親から作る(card:10114110) の形。
    for (parent, kind, cost) in [
        (10661110, CardKind::Amulet, 2),
        (10671110, CardKind::Spell, 2),
        (10114110, CardKind::Crest, 0),
    ] {
        let form = CardId::new(parent + 2);
        assert!(
            db.contains(form),
            "card {}: card {form} is missing",
            CardId::new(parent)
        );
        assert_eq!(db.get(form).kind, kind, "card {form}");
        assert_eq!(db.get(form).cost, cost, "card {form}");
    }
    assert!(
        db.get(CardId::new(10661110))
            .alt_forms
            .contains(&CardId::new(10661112))
    );
    assert!(
        db.get(CardId::new(10671110))
            .alt_forms
            .contains(&CardId::new(10671112))
    );
}

// クラスはエルフ、ロイヤル、ウィッチ、ドラゴン、ナイトメア、ビショップ、ネメシスの7つ [rule:deck.classes]。
// ニュートラルを除く7つを番号に変換して元に戻せることと、8番目のクラスが無いことを確かめる。
#[test]
fn the_class_kind_and_tribe_numbers_round_trip() {
    for class in [
        Class::Neutral,
        Class::Forest,
        Class::Sword,
        Class::Rune,
        Class::Dragon,
        Class::Abyss,
        Class::Haven,
        Class::Portal,
    ] {
        assert_eq!(class_from_number(class_number(class)), Some(class));
    }
    for kind in [
        CardKind::Follower,
        CardKind::Spell,
        CardKind::Amulet,
        CardKind::Crest,
    ] {
        assert_eq!(kind_from_number(kind_number(kind)), Some(kind));
    }
    for bits in [0, 1 << 2, (1 << 8) | (1 << 21), u32::MAX] {
        assert_eq!(tribe_bits(tribes_from_bits(bits)), bits);
    }
    assert_eq!(class_from_number(8), None);
    assert_eq!(kind_from_number(4), None);
}
