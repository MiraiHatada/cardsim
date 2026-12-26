//! 調整が発表されてから取得したデータが変わるまでの間の、データとパッチの突き合わせ。
//!
//! 手で作ったパッチの表と目録で、データの値を「変更前」・途中の値・「変更後」・どれとも違う値に分類できることを確かめる。
//! 取得したデータと同じ時点のスクリプト（印のあるパッチを戻した版）も、印を立てた表で確かめる。
//! 取得したデータは読まない。

use cardsim_cards::{
    BeforeText, CardChange, DataStatus, EnvironmentError, GapMatch, NumberField, OpenText,
    PATCH_3_1, PATCHES, Patch, card_db, card_db_as_fetched, card_db_as_fetched_with, open_numbers,
    open_text,
};
use cardsim_core::{CardDb, CardDef, CardId, CardKind, Class, Keywords};
use cardsim_data::{CardCatalog, CardMeta, CardText};
use cardsim_loadout::Environment;

/// 目録の弾。
const SET: u32 = 10010;
/// 調整されるカード。
const CARD: CardId = CardId::new(10041110);
/// 調整に関わらないカード。
const OTHER: CardId = CardId::new(10041120);
/// 調整のパッチ。
const PATCH: Environment = Environment::new(10, 2);
/// 取得したデータにある「変更前」の文面のハッシュ。
const BEFORE_TEXT: u64 = 0x0123_4567_89ab_cdef;

static BEFORE_TEXTS: &[BeforeText] = &[BeforeText::new(CARD, BEFORE_TEXT)];

/// コスト2・2/2からコスト4・3/3へ、能力も変わる調整。
static CHANGES: &[CardChange] = &[CardChange::new(CARD)
    .cost(2, 4)
    .atk(2, 3)
    .life(2, 3)
    .script_changed()];

/// 取得したデータがまだ「変更前」のパッチ。
static OPEN: Patch = Patch {
    id: PATCH,
    applied_on: "2000-01-01",
    data: DataStatus::Pending {
        before_texts: BEFORE_TEXTS,
    },
    changes: CHANGES,
};

/// 取得したデータが「変更後」に届いているパッチ。
static CLOSED: Patch = Patch {
    id: PATCH,
    applied_on: "2000-01-01",
    data: DataStatus::Current,
    changes: CHANGES,
};

fn follower(id: CardId, cost: u8, atk: i32, life: i32) -> CardDef {
    CardDef {
        id,
        name: format!("test card {}", id.raw()),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost,
        atk,
        life,
        ..CardDef::default()
    }
}

fn catalog(def: &CardDef, text_fingerprint: u64) -> CardCatalog {
    CardCatalog::from_metas(
        SET,
        [CardMeta {
            def: def.clone(),
            tribes: Vec::new(),
            is_token: false,
            rotation: true,
            text: CardText::default(),
            evo_text: None,
            image_hash: String::new(),
            evo_image_hash: None,
            text_fingerprint,
            styles: Vec::new(),
            faith_text: None,
        }],
    )
    .expect("the card is valid")
}

/// 目録の値が印の間の「変更前」と一致するか。
#[test]
fn an_open_patch_compares_the_data_with_its_before_values() {
    // カードIDテーブルは「変更後」、目録は「変更前」。
    let table_def = follower(CARD, 4, 3, 3);
    let data_def = follower(CARD, 2, 2, 2);
    let data = catalog(&data_def, BEFORE_TEXT);
    let meta = data.get(CARD).expect("the card is in the data");
    let patches = [OPEN];

    let cost = open_numbers(&patches, CARD, NumberField::Cost).expect("the patch changes the cost");
    assert_eq!(cost.before, (PATCH, 2));
    assert_eq!(cost.after, (PATCH, 4));
    assert_eq!(
        cost.matches(i64::from(meta.def.cost)),
        GapMatch::Before,
        "the data holds the before value"
    );
    assert_eq!(
        cost.matches(i64::from(table_def.cost)),
        GapMatch::After,
        "the card ID table holds the after value"
    );
    assert_eq!(cost.matches(3), GapMatch::Other);
    let atk = open_numbers(&patches, CARD, NumberField::Atk).expect("the patch changes the attack");
    assert_eq!(atk.matches(i64::from(meta.def.atk)), GapMatch::Before);

    let text = open_text(&patches, CARD).expect("the patch changes the script");
    assert_eq!(
        text,
        OpenText::Before {
            patch: PATCH,
            fingerprint: BEFORE_TEXT,
        }
    );
    assert_eq!(
        meta.text_fingerprint, BEFORE_TEXT,
        "the data holds the before text"
    );
}

/// 印を外し忘れたパッチは、データが「変更後」と一致することで見分ける。
#[test]
fn a_patch_left_open_after_the_data_arrived_matches_the_after_values() {
    let data_def = follower(CARD, 4, 3, 3);
    let data = catalog(&data_def, 0x1111_2222_3333_4444);
    let meta = data.get(CARD).expect("the card is in the data");
    let patches = [OPEN];

    let cost = open_numbers(&patches, CARD, NumberField::Cost).expect("the patch changes the cost");
    assert_eq!(cost.matches(i64::from(meta.def.cost)), GapMatch::After);
    assert_eq!(
        open_text(&patches, CARD),
        Some(OpenText::Before {
            patch: PATCH,
            fingerprint: BEFORE_TEXT,
        }),
        "the text differs from the before hash"
    );
}

/// 印の無いパッチのカードは、普通に「変更後」と比べる。
#[test]
fn a_closed_patch_is_not_compared_with_before_values() {
    let patches = [CLOSED];
    assert_eq!(open_numbers(&patches, CARD, NumberField::Cost), None);
    assert_eq!(open_text(&patches, CARD), None);
    assert_eq!(open_text(&patches, OTHER), None);
}

/// 印のあるパッチが「変更前」のハッシュを書いていないことを見分ける。
#[test]
fn an_open_patch_without_the_before_text_is_reported() {
    static UNSET: Patch = Patch {
        id: PATCH,
        applied_on: "2000-01-01",
        data: DataStatus::Pending { before_texts: &[] },
        changes: CHANGES,
    };
    assert_eq!(
        open_text(&[UNSET], CARD),
        Some(OpenText::Unset { patch: PATCH })
    );
    assert_eq!(
        OpenText::Unset { patch: PATCH }.matches(BEFORE_TEXT),
        None,
        "a missing before hash cannot be compared"
    );
}

/// 文面は「変更前」のハッシュと同じならデータが古く、違えばデータが届いた（印を外す）。
#[test]
fn the_data_text_matches_the_before_hash_only_while_the_data_is_old() {
    let text = open_text(&[OPEN], CARD).expect("the card is in an open patch");
    assert_eq!(text.matches(BEFORE_TEXT), Some(GapMatch::Before));
    assert_eq!(
        text.matches(0xfedc_ba98_7654_3210),
        Some(GapMatch::After),
        "another hash means the new text has arrived"
    );
}

/// 同じ欄を2つの印のあるパッチが変えるとき、データは古い方の「変更前」、表は新しい方の「変更後」を持つ。
#[test]
fn several_open_patches_use_the_oldest_before_and_the_newest_after() {
    static OLDER: Environment = Environment::new(10, 2);
    static NEWER: Environment = Environment::new(10, 3);
    static OLDER_CHANGES: &[CardChange] = &[CardChange::new(CARD).cost(2, 3)];
    static NEWER_CHANGES: &[CardChange] = &[CardChange::new(CARD).cost(3, 4)];
    static OLDER_PATCH: Patch = Patch {
        id: OLDER,
        applied_on: "2000-01-01",
        data: DataStatus::Pending { before_texts: &[] },
        changes: OLDER_CHANGES,
    };
    static NEWER_PATCH: Patch = Patch {
        id: NEWER,
        applied_on: "2000-02-01",
        data: DataStatus::Pending { before_texts: &[] },
        changes: NEWER_CHANGES,
    };

    let cost = open_numbers(&[OLDER_PATCH, NEWER_PATCH], CARD, NumberField::Cost)
        .expect("the patches change the cost");
    assert_eq!(cost.before, (OLDER, 2));
    assert_eq!(cost.after, (NEWER, 4));
    assert_eq!(cost.matches(2), GapMatch::Before);
    assert_eq!(cost.matches(4), GapMatch::After);
}

/// `changes` を変更内容とする印つきのパッチ。
const fn open_patch(id: Environment, changes: &'static [CardChange]) -> Patch {
    Patch {
        id,
        applied_on: "2000-01-01",
        data: DataStatus::Pending { before_texts: &[] },
        changes,
    }
}

const FIRST: Environment = Environment::new(10, 2);
const SECOND: Environment = Environment::new(10, 3);
const THIRD: Environment = Environment::new(10, 4);
const FOURTH: Environment = Environment::new(10, 5);

static TWO_TO_THREE: &[CardChange] = &[CardChange::new(CARD).cost(2, 3)];
static THREE_TO_FOUR: &[CardChange] = &[CardChange::new(CARD).cost(3, 4)];
static FOUR_TO_FIVE: &[CardChange] = &[CardChange::new(CARD).cost(4, 5)];
static FOUR_TO_THREE: &[CardChange] = &[CardChange::new(CARD).cost(4, 3)];
static THREE_TO_TWO: &[CardChange] = &[CardChange::new(CARD).cost(3, 2)];
static THREE_TO_FIVE: &[CardChange] = &[CardChange::new(CARD).cost(3, 5)];

/// 2→3→4と変わるとき、データが3なら最初のパッチだけが反映済み。
#[test]
fn a_value_between_the_ends_names_the_patch_the_data_has_reached() {
    let table = [
        open_patch(FIRST, TWO_TO_THREE),
        open_patch(SECOND, THREE_TO_FOUR),
    ];
    let cost = open_numbers(&table, CARD, NumberField::Cost).expect("the patches change the cost");
    assert_eq!(cost.between, vec![(FIRST, 3)]);
    assert_eq!(cost.matches(2), GapMatch::Before);
    assert_eq!(cost.matches(3), GapMatch::Partway(FIRST));
    assert_eq!(cost.matches(4), GapMatch::After);
    assert_eq!(cost.matches(5), GapMatch::Other);
    assert_eq!(cost.arrived(2), vec![]);
    assert_eq!(cost.arrived(3), vec![FIRST]);
    assert_eq!(cost.arrived(4), vec![FIRST, SECOND]);
    assert_eq!(cost.arrived(5), vec![]);
}

/// 3つのパッチが続くときは、途中の値に変えたパッチまでを古い順に返す。
#[test]
fn a_longer_chain_lists_every_patch_up_to_the_value_of_the_data() {
    let table = [
        open_patch(FIRST, TWO_TO_THREE),
        open_patch(SECOND, THREE_TO_FOUR),
        open_patch(THIRD, FOUR_TO_FIVE),
    ];
    let cost = open_numbers(&table, CARD, NumberField::Cost).expect("the patches change the cost");
    assert_eq!(cost.matches(3), GapMatch::Partway(FIRST));
    assert_eq!(cost.matches(4), GapMatch::Partway(SECOND));
    assert_eq!(cost.arrived(4), vec![FIRST, SECOND]);
    assert_eq!(cost.arrived(5), vec![FIRST, SECOND, THIRD]);
}

/// 値が元に戻る場合は「変更前」と判定する。
/// 途中の値が2回現れるときは、その値にした最も新しいパッチを答える。
#[test]
fn a_value_seen_twice_is_the_before_value_or_the_newest_patch_that_set_it() {
    let back = [
        open_patch(FIRST, TWO_TO_THREE),
        open_patch(SECOND, THREE_TO_TWO),
    ];
    let cost = open_numbers(&back, CARD, NumberField::Cost).expect("the patches change the cost");
    assert_eq!(cost.matches(2), GapMatch::Before);
    assert_eq!(cost.matches(3), GapMatch::Partway(FIRST));
    assert_eq!(cost.arrived(2), vec![]);

    // 2→3→4→3→5。
    let twice = [
        open_patch(FIRST, TWO_TO_THREE),
        open_patch(SECOND, THREE_TO_FOUR),
        open_patch(THIRD, FOUR_TO_THREE),
        open_patch(FOURTH, THREE_TO_FIVE),
    ];
    let cost = open_numbers(&twice, CARD, NumberField::Cost).expect("the patches change the cost");
    assert_eq!(cost.matches(3), GapMatch::Partway(THIRD));
    assert_eq!(cost.arrived(3), vec![FIRST, SECOND, THIRD]);
}

/// `PATCHES` の写し。`pending` に含まれるパッチだけに印を立てる。
fn real_patches_with_marks(pending: &[Environment]) -> Vec<Patch> {
    PATCHES
        .iter()
        .map(|patch| Patch {
            data: if pending.contains(&patch.id) {
                DataStatus::Pending { before_texts: &[] }
            } else {
                DataStatus::Current
            },
            ..*patch
        })
        .collect()
}

fn assert_same_cards(actual: &CardDb, expected: &CardDb, except: &[u32]) {
    assert_eq!(actual.len(), expected.len());
    for def in expected.iter() {
        if !except.contains(&def.id.raw()) {
            assert_eq!(actual.get(def.id), def, "card {}", def.id);
        }
    }
}

/// 印が無ければ、取得したデータと同じ時点の版は今の版。
#[test]
fn without_marks_the_scripts_as_of_the_fetched_data_are_todays() {
    let fetched = card_db_as_fetched_with(&real_patches_with_marks(&[])).expect("nothing to undo");
    assert_same_cards(&fetched, &card_db(), &[]);
    // 引数を取らない関数の結果は `PATCHES` を直接渡した結果と一致する。
    assert_same_cards(
        &card_db_as_fetched().expect("the patch table is consistent"),
        &card_db_as_fetched_with(PATCHES).expect("the patch table is consistent"),
        &[],
    );
}

/// 印を立てたパッチのカードだけが、「変更前」の性質と数値になる。
#[test]
fn a_marked_patch_brings_back_the_printed_properties_and_numbers_of_its_cards() {
    let fetched =
        card_db_as_fetched_with(&real_patches_with_marks(&[PATCH_3_1])).expect("3.1 can be undone");
    // (card:10271120)：調整前は【突進】の無いコスト2の2/2。
    let cat = fetched.get(CardId::new(10271120));
    assert_eq!(cat.keywords, Keywords::NONE);
    assert!(!cat.has_spellboost);
    assert_eq!((cat.cost, cat.atk, cat.life), (2, 2, 2));
    assert_eq!(
        card_db().get(CardId::new(10271120)).keywords,
        Keywords::RUSH,
        "today's script has Rush"
    );
    // パッチに無いカードは今のまま。
    assert_same_cards(
        &fetched,
        &card_db(),
        &[10143120, 10173130, 10271120, 10274110],
    );
}

/// 後から印の無いパッチが同じカードを変えても、別の欄なら印のあるパッチだけを戻せる。同じ欄ならエラー。
#[test]
fn a_newer_unmarked_change_of_the_same_card_is_refused_only_for_the_same_field() {
    const CAT: CardId = CardId::new(10271120);
    // (card:10271120) の現在の数値を「変更後」の値とする。
    let today = card_db();
    let cat = today.get(CAT);
    let (cost, atk, life) = (cat.cost, cat.atk, cat.life);
    let changes = [
        ("cost", CardChange::new(CAT).cost(cost + 1, cost)),
        ("atk", CardChange::new(CAT).atk(atk + 1, atk)),
        ("life", CardChange::new(CAT).life(life + 1, life)),
    ];
    for (pending_field, pending) in &changes {
        for (newer_field, newer) in &changes {
            let table = [
                open_patch(FIRST, Box::leak(Box::new([*pending]))),
                Patch {
                    data: DataStatus::Current,
                    ..open_patch(SECOND, Box::leak(Box::new([*newer])))
                },
            ];
            let result = card_db_as_fetched_with(&table);
            if pending_field == newer_field {
                assert_eq!(
                    result.expect_err("the newer change would be lost"),
                    EnvironmentError::Overlap {
                        patch: FIRST,
                        newer: SECOND,
                        id: CAT,
                        field: pending_field,
                    }
                );
                continue;
            }
            let db = result.expect("the fields do not overlap");
            let def = db.get(CAT);
            let raised = |field: &str| i32::from(field == *pending_field);
            assert_eq!(
                (i32::from(def.cost), def.atk, def.life),
                (
                    i32::from(cost) + raised("cost"),
                    atk + raised("atk"),
                    life + raised("life")
                ),
                "{pending_field} is pending and {newer_field} is newer"
            );
        }
    }
}

/// 印のあるパッチに旧版が無ければ、今のスクリプトで代用せず、エラーにパッチとカードを示す。
#[test]
fn a_marked_patch_without_the_old_script_is_refused() {
    static NO_OLD_SCRIPT: &[CardChange] =
        &[CardChange::new(CardId::new(10271120)).script_changed()];
    let error = card_db_as_fetched_with(&[open_patch(PATCH, NO_OLD_SCRIPT)])
        .expect_err("there is no old version for this patch");
    assert_eq!(
        error,
        EnvironmentError::MissingEnvironment {
            patch: PATCH,
            id: CardId::new(10271120),
        }
    );
    let message = error.to_string();
    assert!(
        message.contains(&PATCH.patch_name().to_string()),
        "{message}"
    );
    assert!(message.contains("10271120"), "{message}");
}

/// 後から印の無いパッチが同じカードの能力を変えた場合は、印のあるパッチだけを戻せない。
#[test]
fn a_newer_unmarked_change_of_the_same_script_is_refused() {
    static CHANGE: &[CardChange] = &[CardChange::new(CardId::new(10271120)).script_changed()];
    let table = [
        open_patch(FIRST, CHANGE),
        Patch {
            data: DataStatus::Current,
            ..open_patch(SECOND, CHANGE)
        },
    ];
    assert_eq!(
        card_db_as_fetched_with(&table).expect_err("the newer change would be lost"),
        EnvironmentError::Overlap {
            patch: FIRST,
            newer: SECOND,
            id: CardId::new(10271120),
            field: "script",
        }
    );
}
