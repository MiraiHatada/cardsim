//! デッキを画面に出す形：判定、コストの段ごとの枚数、行、目印の画像。

use cardsim_app::{
    Annotated, Annotations, CardEntry, Cards, Class, DeckBody, DeckFile, DeckId, DeckJudgment,
    DeckReason, DeckUsed, DeckVersionId, LocalTime, StoredDeck, deck_used,
};
use cardsim_core::{CardDef, CardId, CardKind};

/// コスト曲線のテストに使うカードIDとコストの組。
const COSTS: [(u32, u8); 5] = [(8000, 0), (8001, 1), (8003, 3), (8010, 10), (8012, 12)];

/// 自作のカードに [`COSTS`] のロイヤル・フォロワーを加えた `Cards`。
fn cards() -> Cards {
    let mut db = cardsim_testcards::db();
    for (id, cost) in COSTS {
        db.insert(CardDef {
            id: CardId::new(id),
            name: format!("cost {cost}"),
            class: Class::Sword,
            kind: CardKind::Follower,
            cost,
            atk: 1,
            life: 1,
            ..CardDef::default()
        });
    }
    let catalog = cardsim_testcards::catalog_of(&db);
    let table = cardsim_testcards::table_of(&db);
    Cards::from_parts(db, catalog, table)
}

fn deck(entries: &[(u32, u32)]) -> StoredDeck {
    StoredDeck {
        id: DeckId::new(1),
        file: DeckFile {
            header: Annotations::default(),
            format: None,
            class: Annotated::new(Class::Sword),
            deck: DeckBody {
                name: Some(Annotated::new("hand made".to_string())),
                cards: entries
                    .iter()
                    .map(|&(id, count)| {
                        Annotated::new(CardEntry {
                            id: CardId::new(id),
                            count,
                        })
                    })
                    .collect(),
            },
        },
        version_id: DeckVersionId::new(1),
        version_number: 1,
        saved_at: 0,
        tags: Vec::new(),
        memo: String::new(),
        archetype: None,
    }
}

/// 試験用のロイヤルのデッキ（40枚）の行。
fn sword_entries() -> Vec<(u32, u32)> {
    cardsim_testcards::decks()[0]
        .cards
        .iter()
        .map(|&(id, count)| (id.raw(), u32::try_from(count).expect("a small count")))
        .collect()
}

/// コスト順の行にまとめ、0と1は1段目、10以上は最後の段に数える。
#[test]
fn the_rows_are_ordered_by_cost_and_the_curve_has_ten_steps() {
    let view = cards().deck_view(&deck(&[
        (8012, 1),
        (8000, 3),
        (8010, 1),
        (8003, 2),
        (8001, 3),
    ]));
    assert_eq!(view.name, "hand made");
    assert_eq!(view.class, Class::Sword);
    assert_eq!(view.cards, 10);
    assert_eq!(view.curve, [6, 0, 2, 0, 0, 0, 0, 0, 0, 2]);
    let rows: Vec<(u8, usize)> = view.rows.iter().map(|row| (row.cost, row.copies)).collect();
    assert_eq!(rows, [(0, 3), (1, 3), (3, 2), (10, 1), (12, 1)]);
    assert_eq!(view.judgment, DeckJudgment::Short { missing: 30 });
    // 4枚まで。レアリティが無ければ、枚数の多い順、同じならコストの高い順。
    let faces: Vec<Option<String>> = [8001, 8000, 8003, 8012]
        .into_iter()
        .map(|id| {
            cards()
                .catalog()
                .get(CardId::new(id))
                .map(|meta| meta.image_hash.clone())
        })
        .collect();
    assert_eq!(view.faces.into_iter().map(Some).collect::<Vec<_>>(), faces);
}

#[test]
fn a_full_deck_is_usable() {
    let view = cards().deck_view(&deck(&sword_entries()));
    assert_eq!(view.cards, 40);
    assert_eq!(view.judgment, DeckJudgment::Usable);
}

/// 使えないカードがあるデッキは、枚数が足りなくても「使用不可」が先。
#[test]
fn an_unusable_card_wins_over_missing_cards() {
    let token = cardsim_testcards::TOKEN.raw();
    let view = cards().deck_view(&deck(&[(8000, 3), (token, 2)]));
    let DeckJudgment::Unusable { reasons, missing } = &view.judgment else {
        panic!("the token cannot be in a deck: {:?}", view.judgment);
    };
    assert_eq!(*missing, 35);
    assert_eq!(
        reasons.first(),
        Some(&DeckReason::Unavailable { copies: 2 })
    );
    assert!(!view.judgment.only_unavailable(), "cards are also missing");
    assert!(
        view.rows.iter().any(|row| row.unusable && row.copies == 2),
        "{:?}",
        view.rows
    );
}

/// 41枚は枚数不足ではなく「使用不可」。
#[test]
fn a_deck_over_the_size_is_unusable() {
    let mut entries = sword_entries();
    entries.push((8000, 1));
    let view = cards().deck_view(&deck(&entries));
    assert!(
        matches!(view.judgment, DeckJudgment::Unusable { missing: 0, .. }),
        "{:?}",
        view.judgment
    );
}

fn time(year: i32, month: u32, day: u32) -> LocalTime {
    LocalTime {
        year,
        month,
        day,
        hour: 9,
        minute: 5,
    }
}

/// 今日と昨日は時刻、それより前は日付で表示する。元日から見た大みそかも昨日に含める。
#[test]
fn the_last_use_is_told_from_today() {
    let now = time(2027, 1, 1);
    assert_eq!(
        deck_used(&time(2027, 1, 1), &now),
        DeckUsed::Today { hour: 9, minute: 5 }
    );
    assert_eq!(
        deck_used(&time(2026, 12, 31), &now),
        DeckUsed::Yesterday { hour: 9, minute: 5 }
    );
    assert_eq!(
        deck_used(&time(2026, 12, 30), &now),
        DeckUsed::Earlier {
            year: Some(2026),
            month: 12,
            day: 30
        }
    );
    // うるう年の3月1日から見た2月29日。
    assert_eq!(
        deck_used(&time(2028, 2, 29), &time(2028, 3, 1)),
        DeckUsed::Yesterday { hour: 9, minute: 5 }
    );
    assert_eq!(
        deck_used(&time(2027, 1, 1), &time(2027, 3, 1)),
        DeckUsed::Earlier {
            year: None,
            month: 1,
            day: 1
        }
    );
}
