//! 調整が発表されてから取得したデータが変わるまでの間の、データとパッチの突き合わせ。
//!
//! 手で作ったパッチの表と目録で、印の間の「変更前」と一致するか・「変更後」に届いているか・どちらとも違うかを確かめる。
//! 取得したデータは読まない。

use cardsim_cards::{
    BeforeText, CardChange, DataStatus, GapMatch, NumberField, OpenText, Patch, open_numbers,
    open_text,
};
use cardsim_core::{CardDef, CardId, CardKind, Class};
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
