//! 記録の形式に合うカードIDテーブルを選び、その表で記録を開く。
//!
//! 記録の `format` の語・環境・一覧の連番を遊ぶ形式として選ぶ。
//! 前の環境の記録もその環境の数値で開く。
//! カードIDテーブルのBより新しい記録、カードIDテーブルに無い環境、`PATCHES` に無いリビジョン、`LIMITS` に無い一覧の連番は止める [arch:record.environment]。
//! 取得したデータは読まない。

use cardsim_app::{
    Action, AgentRecord, CardId, Cards, Environment, Format, FormatKind, FormatWord, GameSetup,
    LimitId, PlayerRecord, RecordDataError, Seat, Session, Visibility,
};
use cardsim_cards::newest_format;
use cardsim_data::CardCatalog;

mod common;

/// (card:10921110)。9.0では2/1、9.1では2/2（`PATCH(9,1)` が体力を1から2へ変えた）。
const SCOUT: CardId = CardId::new(10921110);
/// (card:10973310)。
/// 9.0では4コスト、9.1では3コスト。
/// `PATCH(9,1)` がコストを4から3へ変えた。
const SPELL: CardId = CardId::new(10973310);

fn players() -> [PlayerRecord; 2] {
    let player = || {
        PlayerRecord::new(
            None,
            cardsim_app::SeatClass::Class(cardsim_app::Class::Sword),
            AgentRecord::new("random"),
        )
    };
    [player(), player()]
}

fn a_deck() -> Vec<CardId> {
    let mut deck = vec![SCOUT; 20];
    deck.extend([SPELL; 20]);
    deck
}

/// `cards` の環境で、(card:10921110) を1体出した対局の記録。
///
/// `SCOUT` と `SPELL` を最初の手札に持つ seed を選ぶ。
fn a_record(cards: &Cards) -> cardsim_kamo::Record {
    let mut found = None;
    for seed in 0..100 {
        let setup = GameSetup::new(seed, [a_deck(), a_deck()], players());
        let started = Session::start(cards, setup).expect("the deck is valid");
        let hand = &started.game().player(Seat::First).hand;
        if hand.iter().any(|card| card.card == SCOUT) && hand.iter().any(|card| card.card == SPELL)
        {
            found = Some(started);
            break;
        }
    }
    let mut session = found.expect("a seed with both cards in the opening hand");
    assert!(session.apply(cards, Action::Mulligan { swap: 0 }));
    assert!(session.apply(cards, Action::Mulligan { swap: 0 }));
    let mut played = false;
    for _ in 0..20 {
        if session.is_over() {
            break;
        }
        if session.game().deciding_seat() == Some(Seat::First) {
            let hand = session
                .game()
                .player(Seat::First)
                .hand
                .iter()
                .position(|card| card.card == SCOUT);
            let legal = session.game().legal_actions(cards.db());
            if let Some(hand) = hand
                && legal.contains(&Action::Play { hand })
            {
                assert!(session.apply(cards, Action::Play { hand }));
                played = true;
                break;
            }
        }
        assert!(session.apply(cards, Action::EndTurn));
    }
    assert!(played, "the scout is played before the turn limit");
    session.to_record(cards).expect("the record is written")
}

/// `cards` の環境で、`card` 40枚どうしの対局の記録。
fn a_record_with_deck(cards: &Cards, card: CardId) -> cardsim_kamo::Record {
    let setup = GameSetup::new(7, [vec![card; 40], vec![card; 40]], players());
    let mut session = Session::start(cards, setup).expect("the deck is valid");
    assert!(session.apply(cards, Action::Mulligan { swap: 0 }));
    assert!(session.apply(cards, Action::Mulligan { swap: 0 }));
    session.to_record(cards).expect("the record is written")
}

/// 記録の `format` の環境だけを書き換えた写し。
fn at(record: &cardsim_kamo::Record, card_set: u8, revision: u8) -> cardsim_kamo::Record {
    let mut record = record.clone();
    record.format.value.environment = Environment::new(card_set, revision);
    record
}

/// 第9弾までの印刷だけを持つカードIDテーブル。
/// 最新の弾を第9弾にして、同じ弾のリビジョンの選択を確かめるために使う。
fn table_through_nine() -> cardsim_cards::CardIdTable {
    let table = cardsim_cards::card_id_table();
    cardsim_cards::CardIdTable::from_parts(
        table.iter().map(|card| cardsim_cards::TableCard {
            def: card.def.clone(),
            is_token: table.is_token(card.def.id).expect("the card is there"),
        }),
        table
            .printings()
            .filter(|printing| (printing.card_set_id % 100) as u8 <= 9)
            .map(|printing| cardsim_cards::TablePrinting {
                id: printing.id,
                card: printing.card,
                card_set_id: printing.card_set_id,
            }),
    )
    .expect("the card ID table through the ninth card set is valid")
}

#[test]
fn the_record_selects_the_data_of_its_format() {
    let today = common::table_cards(None);
    assert_eq!(today.data_environment(), Environment::new(10, 1));
    let record = a_record(&today);
    assert_eq!(record.format.value.environment, Environment::new(10, 1));

    // カードIDテーブルの最新と同じリビジョン。巻き戻さないデータをそのまま使う。
    let newest = today
        .clone()
        .for_record(&record)
        .expect("the newest revision");
    assert_eq!(newest.data_environment(), Environment::new(10, 1));
    assert_eq!(newest.format(), Format::rotation(Environment::new(10, 1)));
    assert_eq!(newest.db().get(SCOUT).life, 2);
    assert_eq!(newest.db().get(SPELL).cost, 3);

    // 前の環境の記録も、その環境の数値まで巻き戻して開く。
    let old = today
        .clone()
        .for_record(&at(&record, 9, 0))
        .expect("the record of an older environment");
    assert_eq!(old.data_environment(), Environment::new(9, 0));
    assert_eq!(old.format(), Format::rotation(Environment::new(9, 0)));
    assert_eq!(old.db().get(SCOUT).life, 1);
    assert_eq!(old.db().get(SPELL).cost, 4);

    // カードIDテーブルの最新より新しい。
    let error = today
        .clone()
        .for_record(&at(&record, 11, 0))
        .expect_err("a newer environment");
    assert!(matches!(&error, RecordDataError::Newer { .. }), "{error}");
    assert!(
        error.to_string().contains("newer than the card data"),
        "{error}"
    );

    // カードIDテーブルに無い環境（第0弾環境）。
    let error = today
        .clone()
        .for_record(&at(&record, 0, 0))
        .expect_err("an environment not in the card ID table");
    assert!(
        matches!(&error, RecordDataError::UnknownEnvironment { .. }),
        "{error}"
    );
    assert!(
        error.to_string().contains("has card sets 1..=10"),
        "{error}"
    );

    // カードIDテーブルに無いリビジョン。
    let error = today
        .clone()
        .for_record(&at(&record, 10, 2))
        .expect_err("an unknown revision");
    assert!(
        matches!(&error, RecordDataError::UnknownRevision { .. }),
        "{error}"
    );
    assert_eq!(
        error.to_string(),
        "the record was played in environment 10.2 but card set 10 of the card data has revisions 0..=1"
    );

    // 前の環境に無いリビジョンの記録。上限はその弾の最大のリビジョン（第4弾は2）。
    let error = today
        .clone()
        .for_record(&at(&record, 4, 3))
        .expect_err("an unknown revision of an older environment");
    assert_eq!(
        error.to_string(),
        "the record was played in environment 4.3 but card set 4 of the card data has revisions 0..=2"
    );

    // `LIMITS` に無い一覧の連番。
    let mut unlimited = record.clone();
    unlimited.format.value = Format::new(
        FormatKind::Unlimited {
            limits: LimitId::new(200),
        },
        Environment::new(10, 1),
    );
    let error = today
        .clone()
        .for_record(&unlimited)
        .expect_err("a limits list that is too new");
    assert!(
        matches!(&error, RecordDataError::UnknownLimits { .. }),
        "{error}"
    );
    assert!(error.to_string().contains("lists 0..="), "{error}");
}

#[test]
fn a_record_of_the_older_revision_rewinds_the_same_card_set() {
    let nine_zero = common::table_cards(Some(Environment::new(9, 0)));
    let old_record = a_record(&nine_zero);
    assert_eq!(old_record.format.value.environment, Environment::new(9, 0));

    // 最新の弾を第9弾にしたデータ。9.1の記録は巻き戻さず、9.0の記録だけを巻き戻す。
    let nine_one = Cards::from_parts(
        common::table_cards(Some(Environment::new(9, 1)))
            .db()
            .clone(),
        CardCatalog::default(),
        table_through_nine(),
    );
    assert_eq!(nine_one.data_environment(), Environment::new(9, 1));
    let new_record = a_record(&nine_one);
    assert_eq!(new_record.format.value.environment, Environment::new(9, 1));

    // 9.0の記録は、パッチの前の値まで巻き戻したデータで開く。
    let old = nine_one
        .clone()
        .for_record(&old_record)
        .expect("the older revision of the same card set");
    assert_eq!(old.format(), Format::rotation(Environment::new(9, 0)));
    assert_eq!(old.data_environment(), Environment::new(9, 0));
    assert_eq!(old.db().get(SCOUT).life, 1);
    assert_eq!(old.db().get(SPELL).cost, 4);

    let mut session = Session::default();
    session
        .open(&old, &old_record, "test.kamo")
        .expect("the old record replays with the rewound data");
    session.goto_latest();
    let board = session_board(&old, &session);
    let first = board.seat(Seat::First);
    let unit = first
        .board
        .iter()
        .find(|card| card.id == SCOUT)
        .expect("the scout is on the board");
    assert_eq!(
        (unit.stats.atk, unit.stats.life, unit.stats.max_life),
        (2, 1, 1)
    );
    let info = unit.info.as_ref().expect("the card is in the data");
    assert_eq!((info.atk, info.life), (2, 1));
    let spell = (0..first.hand_len)
        .filter_map(|slot| first.hand_card(slot))
        .find(|card| card.id == SPELL)
        .expect("the spell is in the hand");
    let stats = spell.stats.expect("the card is in the data");
    assert_eq!((stats.cost, stats.printed_cost), (4, 4));

    // 9.1の記録は巻き戻さない。
    let new = nine_one
        .clone()
        .for_record(&new_record)
        .expect("the newest revision of the same card set");
    assert_eq!(new.format(), Format::rotation(Environment::new(9, 1)));
    assert_eq!(new.data_environment(), Environment::new(9, 1));
    assert_eq!(new.db().get(SCOUT).life, 2);
    assert_eq!(new.db().get(SPELL).cost, 3);

    let mut session = Session::default();
    session
        .open(&new, &new_record, "test.kamo")
        .expect("the new record replays without a rollback");
    session.goto_latest();
    let board = session_board(&new, &session);
    let first = board.seat(Seat::First);
    let unit = first
        .board
        .iter()
        .find(|card| card.id == SCOUT)
        .expect("the scout is on the board");
    assert_eq!(
        (unit.stats.atk, unit.stats.life, unit.stats.max_life),
        (2, 2, 2)
    );
    let info = unit.info.as_ref().expect("the card is in the data");
    assert_eq!((info.atk, info.life), (2, 2));
    let spell = (0..first.hand_len)
        .filter_map(|slot| first.hand_card(slot))
        .find(|card| card.id == SPELL)
        .expect("the spell is in the hand");
    let stats = spell.stats.expect("the card is in the data");
    assert_eq!((stats.cost, stats.printed_cost), (3, 3));

    // 巻き戻さない9.1のデータでは、9.0の記録を開かない。
    let error = Session::default()
        .open(&nine_one, &old_record, "test.kamo")
        .expect_err("the record's 9.0 data is not the 9.1 data");
    assert!(error.contains("9.0"), "{error}");
    assert!(error.contains("9.1"), "{error}");
}

/// `opening`・`end`・`result` の `hash` をすべて消した記録。
fn without_hashes(record: &cardsim_kamo::Record) -> cardsim_kamo::Record {
    let mut record = record.clone();
    for line in &mut record.body {
        match &mut line.row {
            cardsim_kamo::Row::Opening(opening) => opening.hash = None,
            cardsim_kamo::Row::End(end) => end.hash = None,
            _ => {}
        }
    }
    record.result.value.hash = None;
    record
}

/// 同じ弾の古いリビジョンで書いた記録も、そのリビジョンまで巻き戻したデータで流し直して書き直せる。
#[test]
fn an_older_revision_record_can_be_rehashed() {
    let record = a_record(&common::table_cards(Some(Environment::new(9, 0))));
    let missing = without_hashes(&record);
    let ends = record
        .body
        .iter()
        .filter(|line| matches!(line.row, cardsim_kamo::Row::End(_)))
        .count();
    let nine_one = Cards::from_parts(
        common::table_cards(Some(Environment::new(9, 1)))
            .db()
            .clone(),
        CardCatalog::default(),
        table_through_nine(),
    );

    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("record-revision-rehash");
    std::fs::create_dir_all(&dir).expect("a temporary directory");
    let path = dir.join("game.kamo");
    cardsim_app::write_file(&path, &missing).expect("the record is written");

    // 9.1のデータで開いても、記録の9.0まで巻き戻してから流し直す。
    let rehashed =
        cardsim_app::rehash_record_file(nine_one, &path).expect("the old revision rehashes");
    assert_eq!(rehashed.record, record);
    assert_eq!(rehashed.changed, 0);
    assert_eq!(rehashed.added, ends + 2);
    assert_eq!(rehashed.unchanged, 0);
    assert_eq!(cardsim_app::read_file(&path).expect("read"), record);
}

/// 前の環境の記録は、カードIDテーブルの最新のデータからその環境まで巻き戻して開ける。
#[test]
fn an_old_environment_record_opens_with_the_card_id_table_of_that_environment() {
    let nine = common::table_cards(Some(Environment::new(9, 0)));
    assert_eq!(nine.data_environment(), Environment::new(9, 0));
    let record = a_record(&nine);
    assert_eq!(record.format.value.environment, Environment::new(9, 0));

    // 最新のカードIDテーブルから、記録の9.0まで巻き戻したデータを選ぶ。
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("record-revision");
    std::fs::create_dir_all(&dir).expect("a temporary directory");
    let path = dir.join("game.kamo");
    cardsim_app::write_file(&path, &record).expect("the record is written");
    let opened = common::table_cards(None)
        .for_record_file(&path)
        .expect("the card ID table selects the old environment");
    assert_eq!(opened.cards.data_environment(), Environment::new(9, 0));
    assert_eq!(opened.rolled_back, Some(Environment::new(9, 0)));
    assert_eq!(opened.cards.db().get(SCOUT).life, 1);
    assert_eq!(opened.cards.db().get(SPELL).cost, 4);

    let mut session = Session::default();
    session
        .open(&nine, &record, "test.kamo")
        .expect("the record replays with the data of its environment");
    session.goto_latest();
    let board = session_board(&nine, &session);
    let first = board.seat(Seat::First);
    let unit = first
        .board
        .iter()
        .find(|card| card.id == SCOUT)
        .expect("the scout is on the board");
    // 9.0の2/1（カードIDテーブルの最新は2/2）。手で書いた期待値。
    assert_eq!(
        (unit.stats.atk, unit.stats.life, unit.stats.max_life),
        (2, 1, 1)
    );
    assert_eq!(
        (unit.stats.printed_atk, unit.stats.printed_life),
        (2, 1),
        "the printed numbers come from the data of the record"
    );
    let info = unit.info.as_ref().expect("the card is in the data");
    assert_eq!((info.atk, info.life), (2, 1));

    // 手札のコストもそのリビジョンの `CardDb`（カードIDテーブルと巻き戻したパッチ）から出す。`SPELL` は9.0で4コスト（最新は3コスト）。
    let spell = (0..first.hand_len)
        .filter_map(|slot| first.hand_card(slot))
        .find(|card| card.id == SPELL)
        .expect("the spell is in the hand");
    let stats = spell.stats.expect("the card is in the data");
    assert_eq!(
        (stats.cost, stats.printed_cost),
        (4, 4),
        "the cost comes from the data of the record"
    );
    assert_eq!(
        spell.info.as_ref().expect("the card is in the data").cost,
        4
    );
}

/// 画面が描く盤面。両方の手札を表にする。
fn session_board(cards: &Cards, session: &Session) -> cardsim_app::BoardView {
    cards.board(session, Visibility::for_seats([true, true], false))
}

/// 記録を開くと、データの遊ぶ形式は記録の形式になる。開いた記録から保存し直すと、同じ形式が書かれる。
#[test]
fn an_opened_unlimited_record_saves_its_unlimited_format() {
    let newest = common::table_cards(None);
    let unlimited_format = newest_format(FormatWord::Unlimited, newest.table());
    let unlimited = newest
        .clone()
        .for_format(unlimited_format)
        .expect("the newest unlimited");
    let record = a_record(&unlimited);
    assert_eq!(record.format.value, unlimited_format);

    let opened = newest
        .for_record(&record)
        .expect("the record of the unlimited format");
    assert_eq!(opened.format(), unlimited_format);

    let mut session = Session::default();
    session
        .open(&opened, &record, "test.kamo")
        .expect("the record opens");
    let saved = session.to_record(&opened).expect("the record is written");
    assert_eq!(saved.format.value, unlimited_format);
}

/// カードIDテーブルに無い公式IDは、再生の前の記録の検査で断る。
#[test]
fn an_official_card_missing_from_the_card_id_table_is_refused_before_replay() {
    let full = common::table_cards(None);
    let card = CardId::new(10423110);
    let record = a_record_with_deck(&full, card);

    let table = cardsim_cards::card_id_table();
    let table_without = cardsim_cards::CardIdTable::from_parts(
        table
            .iter()
            .filter(|card_row| card_row.def.id != card)
            .map(|card_row| cardsim_cards::TableCard {
                def: card_row.def.clone(),
                is_token: table.is_token(card_row.def.id).expect("the card is there"),
            }),
        table
            .printings()
            .filter(|printing| printing.card != card)
            .map(|printing| cardsim_cards::TablePrinting {
                id: printing.id,
                card: printing.card,
                card_set_id: printing.card_set_id,
            }),
    )
    .expect("the card ID table without the card is valid");
    let mut db = cardsim_core::CardDb::new();
    for def in cardsim_cards::card_db().iter() {
        if def.id != card {
            db.insert(def.clone());
        }
    }
    let cards = Cards::from_parts(db, CardCatalog::default(), table_without);

    let mut session = Session::default();
    let error = session
        .open(&cards, &record, "test.kamo")
        .expect_err("an official card outside the card ID table is refused");
    assert!(error.contains("record deck"), "{error}");
    assert!(error.contains("not in the card ID table"), "{error}");
}

/// 目録に試験用のカード名を持ち、`PATCH(6,1)` の巻き戻しが壊れたデータ。
///
/// `PATCH(6,1)` は(card:10533310) のコストを5から7へ変える。表の値を6にずらすと、6.0へ巻き戻せない。
fn cards_with_a_broken_patch() -> Cards {
    let id = CardId::new(10533310);
    let table = cardsim_cards::card_id_table();
    let mut cards: Vec<cardsim_cards::TableCard> = table.iter().cloned().collect();
    let printings: Vec<cardsim_cards::TablePrinting> = table.printings().copied().collect();
    let mut def = None;
    for card in &mut cards {
        if card.def.id == id {
            card.def.cost = 6;
            def = Some(card.def.clone());
        }
    }
    let def = def.expect("the card is in the table");
    let table =
        cardsim_cards::CardIdTable::from_parts(cards, printings).expect("the table is valid");
    let catalog = CardCatalog::from_metas(
        10010,
        [cardsim_testcards::meta(&cardsim_core::CardDef {
            name: "試験のカード".to_string(),
            ..def
        })],
    )
    .expect("one card");
    Cards::from_parts(table.to_card_db(), catalog, table)
}

/// 版を戻す誤りの表示は目録の名前を添え、`CardDb` の仮名 `card-<id>` を出さない。
#[test]
fn a_format_error_names_the_card_from_the_catalog() {
    let error = cards_with_a_broken_patch()
        .for_format(Format::rotation(Environment::new(6, 0)))
        .expect_err("the patch chain is broken");
    let displayed = error.to_string();
    assert!(displayed.contains("試験のカード"), "{displayed}");
    assert!(!displayed.contains("card-10533310"), "{displayed}");
}

/// 記録の版まで戻せない誤りも、理由に目録の名前を添える。
#[test]
fn a_rollback_error_of_a_record_names_the_card_from_the_catalog() {
    let record = a_record(&common::table_cards(None));
    let error = cards_with_a_broken_patch()
        .for_record(&at(&record, 6, 0))
        .expect_err("the patch chain is broken");
    assert!(
        matches!(&error, RecordDataError::Rollback { .. }),
        "{error}"
    );
    let displayed = error.to_string();
    assert!(displayed.contains("試験のカード"), "{displayed}");
    assert!(!displayed.contains("card-10533310"), "{displayed}");
}
