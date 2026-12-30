//! 記録の画面の「まとめて直す」欄：2件以上で替わり、種類・自分のデッキ・タグをまとめて書く。

use std::path::PathBuf;
use std::sync::Arc;

use cardsim_app::{
    DeckId, DeckVersionId, MatchKind, RecordEdit, RecordId, Seat, SeatPlayer, UserStore,
    edit_record,
};
use cardsim_gui_records::{RecordsView, ids};
use cardsim_kamo::write_record;
use gpui_kit::AppContext as _;
use gpui_kit::{Modifiers, TestAppContext};

mod common;

use common::deck_versions;

/// 自作のカードで数手進めた記録の原文を作る。
fn record_text(cards: &cardsim_app::Cards) -> String {
    write_record(&common::record(cards, 7, 5))
}

/// 3件の記録を入れたDBで、記録の画面を前に出して開く。
///
/// `self_seats` が真なら、先頭と2番目の記録は先攻が「自分」。ほかの席には誰も当てていない。
/// ロイヤルのデッキを1つ入れ、版を2つ持たせる。
fn opened(
    cx: &mut TestAppContext,
    name: &str,
    self_seats: bool,
) -> (
    common::OpenedRecords,
    PathBuf,
    Vec<RecordId>,
    DeckId,
    [DeckVersionId; 2],
) {
    opened_with_count(cx, name, 3, self_seats)
}

/// `count` 件の記録を入れたDBで、記録の画面を前に出して開く。
fn opened_with_count(
    cx: &mut TestAppContext,
    name: &str,
    count: usize,
    self_seats: bool,
) -> (
    common::OpenedRecords,
    PathBuf,
    Vec<RecordId>,
    DeckId,
    [DeckVersionId; 2],
) {
    let cards = common::test_cards();
    let root = common::temp_root(name);
    let mut store = common::store(&root);
    let text = record_text(&cards);
    let ids: Vec<RecordId> = (0..count)
        .map(|_| common::insert(&mut store, &text))
        .collect();
    let db = root.join("user").join("cardsim.db");
    if self_seats {
        for id in ids.iter().rev().take(2) {
            edit_record(
                &db,
                &cardsim_app::builtin_archetypes(),
                *id,
                &cardsim_app::RecordEdit::Player {
                    seat: Seat::First,
                    player: SeatPlayer::SelfSeat,
                },
            )
            .expect("the first seat is the user");
        }
    }
    let (deck, versions) = common::add_deck_with_two_versions(&mut store, "ランプ");
    drop(store);
    let opened = common::open_records(cx, Arc::new(cards), db);
    (opened, root, ids, deck, versions)
}

/// 画面の表示データ。
fn screen(
    opened: &common::OpenedRecords,
    cx: &TestAppContext,
) -> cardsim_gui_records::RecordsScreen {
    cx.update(|cx| opened.view.read(cx).screen(cx))
}

fn shift() -> Modifiers {
    Modifiers {
        shift: true,
        ..Default::default()
    }
}

fn ctrl() -> Modifiers {
    Modifiers {
        control: true,
        ..Default::default()
    }
}

/// 何も選んでいないところからCtrl＋Aで選んでも、まとめて直す欄の選択肢がそろう。
#[gpui_kit::test]
fn ctrl_a_from_no_selection_shows_the_bulk_deck_choices(cx: &mut TestAppContext) {
    let (opened, root, _ids, _deck, _versions) = opened(cx, "select-all-bulk", true);
    opened.press(cx, "ctrl-a");
    let bulk = screen(&opened, cx).bulk.expect("the bulk pane");
    assert_eq!(bulk.count, 3);
    assert_eq!(bulk.self_seats, 2);
    assert_eq!(
        bulk.decks.len(),
        1,
        "the choices are read before the pane is drawn"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 2件でまとめて直す欄に替わり、1件に戻すと詳細に戻る。
#[gpui_kit::test]
fn two_selected_records_show_the_bulk_pane_and_one_shows_the_detail(cx: &mut TestAppContext) {
    let (opened, root, _ids, _deck, _versions) = opened(cx, "pane", true);
    opened.click(cx, ids::row(0));
    assert!(
        screen(&opened, cx).detail.is_some(),
        "one record has a detail"
    );
    assert!(screen(&opened, cx).bulk.is_none());
    assert!(!opened.exists(cx, ids::RECORDS_BULK_KIND));

    opened.modifier_click(cx, ids::row(1), shift());
    let view = screen(&opened, cx);
    assert!(view.detail.is_none(), "two records have no detail");
    let bulk = view.bulk.as_ref().expect("two records show the bulk pane");
    assert_eq!(bulk.count, 2);
    assert_eq!(bulk.self_seats, 2);
    assert!(
        view.texts().iter().any(|text| text == "2件をまとめて直す"),
        "the pane says how many records it edits"
    );
    assert!(opened.exists(cx, ids::RECORDS_BULK_KIND));
    assert!(opened.exists(cx, ids::RECORDS_BULK_DECK));
    assert!(
        opened.exists(cx, ids::RECORDS_BULK_VERSION),
        "the version field is shown before a deck is chosen"
    );
    assert!(opened.exists(cx, ids::RECORDS_BULK_TAG_INPUT));

    opened.modifier_click(cx, ids::row(1), ctrl());
    assert!(
        screen(&opened, cx).detail.is_some(),
        "one record shows the detail again"
    );
    assert!(screen(&opened, cx).bulk.is_none());
    assert!(!opened.exists(cx, ids::RECORDS_BULK_KIND));
    let _ = std::fs::remove_dir_all(root);
}

/// 種類とタグは、選んだ記録すべてに当たる。タグは重ならない。
#[gpui_kit::test]
fn the_bulk_kind_and_tags_reach_every_selected_record(cx: &mut TestAppContext) {
    let (opened, root, ids, _deck, _versions) = opened(cx, "kind-tags", false);
    let db = root.join("user").join("cardsim.db");
    opened.click(cx, ids::row(0));
    opened.modifier_click(cx, ids::row(2), shift());
    assert_eq!(screen(&opened, cx).bulk.expect("the bulk pane").count, 3);

    cx.update(|cx| {
        opened.view.update(cx, |view, cx| {
            view.select_bulk_kind(MatchKind::Tournament, cx);
        });
    });
    for id in &ids {
        let entry = UserStore::open(&db)
            .expect("the store opens")
            .record(*id)
            .expect("the record reads")
            .expect("the record is stored")
            .entry;
        assert_eq!(entry.match_kind, MatchKind::Tournament);
    }

    for _ in 0..2 {
        let added = cx
            .update_window(opened.handle, |_, window, cx| {
                opened
                    .view
                    .update(cx, |view, cx| view.add_bulk_tag("大会前", window, cx))
            })
            .expect("the window is open");
        assert!(added, "the tag is added");
    }
    for id in &ids {
        let entry = UserStore::open(&db)
            .expect("the store opens")
            .record(*id)
            .expect("the record reads")
            .expect("the record is stored")
            .entry;
        assert_eq!(entry.tags, ["大会前"], "the tag is not added twice");
    }
    let bulk = screen(&opened, cx).bulk.expect("the bulk pane");
    assert_eq!(
        bulk.tags
            .iter()
            .map(|tag| (tag.tag.as_str(), tag.records))
            .collect::<Vec<_>>(),
        [("大会前", 3)],
        "the tag is counted on every selected record"
    );

    cx.update(|cx| {
        opened
            .view
            .update(cx, |view, cx| view.remove_bulk_tag("大会前", cx));
    });
    for id in &ids {
        assert!(
            UserStore::open(&db)
                .expect("the store opens")
                .record(*id)
                .expect("the record reads")
                .expect("the record is stored")
                .entry
                .tags
                .is_empty()
        );
    }
    let _ = std::fs::remove_dir_all(root);
}

/// 自分のデッキは、自分の席がある記録だけに書く。版はあとから選び直せる。
#[gpui_kit::test]
fn the_bulk_self_deck_is_written_only_to_the_records_with_a_self_seat(cx: &mut TestAppContext) {
    let (opened, root, ids, deck, versions) = opened(cx, "self-deck", true);
    let db = root.join("user").join("cardsim.db");
    opened.click(cx, ids::row(0));
    opened.modifier_click(cx, ids::row(2), shift());
    // 選択肢は描いたときに読む。
    opened.render(cx);
    let bulk = screen(&opened, cx).bulk.expect("the bulk pane");
    assert_eq!(bulk.self_seats, 2);
    assert_eq!(bulk.decks.len(), 1, "the sword deck fits both self seats");

    cx.update(|cx| {
        opened
            .view
            .update(cx, |view, cx| view.select_bulk_deck(deck, cx));
    });
    assert_eq!(
        deck_versions(&db, ids[2]),
        [Some(versions[1]), None],
        "the newest version goes to the self seat"
    );
    assert_eq!(deck_versions(&db, ids[1]), [Some(versions[1]), None]);
    assert_eq!(
        deck_versions(&db, ids[0]),
        [None, None],
        "a record without a self seat is untouched"
    );

    cx.update(|cx| {
        opened
            .view
            .update(cx, |view, cx| view.select_bulk_version(versions[0], cx));
    });
    for id in [ids[2], ids[1]] {
        assert_eq!(
            deck_versions(&db, id),
            [Some(versions[0]), None],
            "the chosen version goes to the self seat"
        );
    }
    let bulk = screen(&opened, cx).bulk.expect("the bulk pane");
    assert_eq!(bulk.deck, Some(deck));
    assert_eq!(bulk.version, Some(versions[0]));
    let _ = std::fs::remove_dir_all(root);
}

/// 自分のデッキを選ぶまでは、版の欄は押せず、空のメニューを開かない。デッキを選ぶと版を選べる。
#[gpui_kit::test]
fn the_bulk_version_field_opens_no_choices_before_a_deck_is_chosen(cx: &mut TestAppContext) {
    let (opened, root, _ids, deck, _versions) = opened(cx, "version-before-deck", true);
    opened.click(cx, ids::row(0));
    opened.modifier_click(cx, ids::row(2), shift());
    assert!(
        opened.exists(cx, ids::RECORDS_BULK_VERSION),
        "the version field is shown before a deck is chosen"
    );
    opened.click(cx, ids::RECORDS_BULK_VERSION);
    assert!(
        !opened.exists(cx, cardsim_gui_parts::id("popup-menu")),
        "the version field opens no choices before a deck is chosen"
    );

    cx.update(|cx| {
        opened
            .view
            .update(cx, |view, cx| view.select_bulk_deck(deck, cx));
    });
    opened.click(cx, ids::RECORDS_BULK_VERSION);
    assert!(
        opened.exists(cx, cardsim_gui_parts::id("popup-menu")),
        "a chosen deck brings its versions"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 「記録」の行は、6件以上なら先頭の5件のIDの後に残りの数だけ言う。
#[gpui_kit::test]
fn the_bulk_pane_lists_five_ids_and_counts_the_rest(cx: &mut TestAppContext) {
    let (five, five_root, five_ids, _deck, _versions) =
        opened_with_count(cx, "id-row-five", 5, false);
    five.press(cx, "ctrl-a");
    let bulk = screen(&five, cx).bulk.expect("the bulk pane");
    assert_eq!(
        bulk.facts[0].1,
        format!(
            "#{}・#{}・#{}・#{}・#{}",
            five_ids[4], five_ids[3], five_ids[2], five_ids[1], five_ids[0]
        ),
        "five ids are all shown, without a remainder"
    );
    let _ = std::fs::remove_dir_all(five_root);

    let (six, six_root, six_ids, _deck, _versions) = opened_with_count(cx, "id-row-six", 6, false);
    six.press(cx, "ctrl-a");
    let bulk = screen(&six, cx).bulk.expect("the bulk pane");
    assert_eq!(
        bulk.facts[0].1,
        format!(
            "#{}・#{}・#{}・#{}・#{} ほか 1件",
            six_ids[5], six_ids[4], six_ids[3], six_ids[2], six_ids[1]
        ),
        "the sixth id is only counted"
    );
    let _ = std::fs::remove_dir_all(six_root);
}

/// 種類の欄は選んだ記録の今の値を映す。揃わなければ「複数の値」で、選ぶとその値になる。
#[gpui_kit::test]
fn the_bulk_kind_field_shows_the_kind_of_the_chosen_records(cx: &mut TestAppContext) {
    let (opened, root, _ids, _deck, _versions) = opened(cx, "kind-field", false);
    opened.click(cx, ids::row(0));
    cx.update(|cx| {
        opened.view.update(cx, |view, cx| {
            view.select_kind(MatchKind::Tournament, cx);
        });
    });
    opened.press(cx, "ctrl-a");
    let view = screen(&opened, cx);
    let bulk = view
        .bulk
        .as_ref()
        .expect("three records show the bulk pane");
    assert_eq!(bulk.count, 3);
    assert_eq!(bulk.kind, None, "one record has another kind");
    assert!(
        view.texts().iter().all(|text| text != "変えない"),
        "the pane no longer offers to keep the value"
    );
    assert_eq!(
        opened.label(cx, ids::RECORDS_BULK_KIND).as_deref(),
        Some("複数の値"),
        "the kind field says the kinds differ"
    );

    cx.update(|cx| {
        opened.view.update(cx, |view, cx| {
            view.select_bulk_kind(MatchKind::Ranked, cx);
        });
    });
    let view = screen(&opened, cx);
    assert_eq!(
        view.bulk.as_ref().expect("the bulk pane").kind,
        Some(MatchKind::Ranked)
    );
    opened.render(cx);
    assert_eq!(
        opened.label(cx, ids::RECORDS_BULK_KIND).as_deref(),
        Some("ランクマッチ"),
        "the kind field shows the kind that was just written"
    );
    assert!(
        view.texts().iter().any(|text| text == "ランクマッチ"),
        "the pane says the written kind"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// まとめて直す欄で今と同じ値を選んでも、DBへ書きに行かない。
///
/// 別の書き手が取引を握った間に選び、取引を開きに行けば誤りの帯が出る形で確かめる。
#[gpui_kit::test]
fn choosing_the_value_the_bulk_pane_already_shows_writes_nothing(cx: &mut TestAppContext) {
    let (opened, root, _ids, deck, versions) = opened(cx, "same-value", true);
    opened.click(cx, ids::row(0));
    opened.modifier_click(cx, ids::row(1), shift());
    cx.update(|cx| {
        opened.view.update(cx, |view, cx| {
            view.select_bulk_kind(MatchKind::Ranked, cx);
            view.select_bulk_deck(deck, cx);
        });
    });
    let bulk = screen(&opened, cx).bulk.expect("the bulk pane");
    assert_eq!(bulk.kind, Some(MatchKind::Ranked));
    assert_eq!(
        bulk.version,
        Some(versions[1]),
        "a deck takes its latest version"
    );

    let mut other = common::store(&root);
    let held = other.write().expect("another writer holds the database");
    cx.update(|cx| {
        opened.view.update(cx, |view, cx| {
            view.select_bulk_kind(MatchKind::Ranked, cx);
            view.select_bulk_deck(deck, cx);
            view.select_bulk_version(versions[1], cx);
        });
    });
    let band = cx.update(|cx| opened.view.read(cx).screen(cx).band);
    assert!(band.is_none(), "the same values open no write");
    drop(held);
    drop(other);
    let _ = std::fs::remove_dir_all(root);
}

/// 自分のデッキの欄は、揃ったデッキの名前と版を出す。版だけが揃わなければ版の欄が「複数の値」で、版を選んで揃えられる。
#[gpui_kit::test]
fn the_bulk_self_deck_field_shows_the_deck_and_version_of_the_chosen_records(
    cx: &mut TestAppContext,
) {
    let (opened, root, ids, deck, versions) = opened(cx, "deck-field", true);
    let db = root.join("user").join("cardsim.db");
    // 表の並びはIDの大きい順。先頭の2件が自分の席を持つ。
    opened.click(cx, ids::row(0));
    opened.modifier_click(cx, ids::row(1), shift());
    assert_eq!(
        screen(&opened, cx).bulk.expect("the bulk pane").self_seats,
        2
    );
    for id in [ids[2], ids[1]] {
        edit_record(
            &db,
            &cardsim_app::builtin_archetypes(),
            id,
            &RecordEdit::DeckVersion {
                seat: Seat::First,
                version: Some(versions[0]),
            },
        )
        .expect("the same version goes to both self seats");
    }
    cx.update(|cx| opened.view.update(cx, RecordsView::refresh));
    opened.render(cx);
    let view = screen(&opened, cx);
    let bulk = view.bulk.as_ref().expect("the bulk pane");
    assert_eq!(bulk.deck, Some(deck));
    assert_eq!(bulk.version, Some(versions[0]));
    assert_eq!(
        opened.label(cx, ids::RECORDS_BULK_DECK).as_deref(),
        Some("ランプ")
    );
    assert_eq!(
        opened.label(cx, ids::RECORDS_BULK_VERSION).as_deref(),
        Some("v1"),
        "the version field shows the shared version"
    );

    edit_record(
        &db,
        &cardsim_app::builtin_archetypes(),
        ids[1],
        &RecordEdit::DeckVersion {
            seat: Seat::First,
            version: Some(versions[1]),
        },
    )
    .expect("the other self seat takes another version");
    cx.update(|cx| opened.view.update(cx, RecordsView::refresh));
    opened.render(cx);
    let view = screen(&opened, cx);
    let bulk = view.bulk.as_ref().expect("the bulk pane");
    assert_eq!(bulk.deck, Some(deck), "the deck still agrees");
    assert_eq!(bulk.version, None, "two versions do not agree");
    assert_eq!(
        bulk.versions.len(),
        2,
        "the versions of the deck can be chosen"
    );
    assert_eq!(
        opened.label(cx, ids::RECORDS_BULK_DECK).as_deref(),
        Some("ランプ")
    );
    assert_eq!(
        opened.label(cx, ids::RECORDS_BULK_VERSION).as_deref(),
        Some("複数の値"),
        "the version field says the versions differ"
    );

    cx.update(|cx| {
        opened
            .view
            .update(cx, |view, cx| view.select_bulk_version(versions[0], cx));
    });
    opened.render(cx);
    assert_eq!(
        deck_versions(&db, ids[1])[0],
        Some(versions[0]),
        "choosing a version brings the other record in line"
    );
    assert_eq!(
        opened.label(cx, ids::RECORDS_BULK_VERSION).as_deref(),
        Some("v1")
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 自分の席がある記録が選ばれていなければ、自分のデッキの欄は薄くしてその旨を出す。
#[gpui_kit::test]
fn the_self_deck_row_says_when_no_record_has_a_self_seat(cx: &mut TestAppContext) {
    let (opened, root, _ids, _deck, _versions) = opened(cx, "no-self", false);
    opened.click(cx, ids::row(0));
    opened.modifier_click(cx, ids::row(1), shift());
    let view = screen(&opened, cx);
    let bulk = view.bulk.as_ref().expect("the bulk pane");
    assert_eq!(bulk.self_seats, 0);
    assert!(bulk.decks.is_empty());
    assert!(
        view.texts()
            .iter()
            .any(|text| text == "自分の席がある記録はありません")
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 一覧の先頭2件で「自分」の席にデッキの版を割り当て、まとめて直す欄を開く。版IDは記録IDの降順に渡す。
fn show_bulk_with_versions(
    cx: &mut TestAppContext,
    opened: &common::OpenedRecords,
    db: &std::path::Path,
    ids: &[RecordId],
    versions: [DeckVersionId; 2],
) {
    for (id, version) in [ids[2], ids[1]].into_iter().zip(versions) {
        edit_record(
            db,
            &cardsim_app::builtin_archetypes(),
            id,
            &RecordEdit::DeckVersion {
                seat: Seat::First,
                version: Some(version),
            },
        )
        .expect("the self seat takes the version");
    }
    cx.update(|cx| opened.view.update(cx, RecordsView::refresh));
    opened.click(cx, ids::row(0));
    opened.modifier_click(cx, ids::row(1), shift());
}

/// まとめて直す欄でデッキの選択肢を開く。
fn open_bulk_deck_field(cx: &mut TestAppContext, opened: &common::OpenedRecords) {
    opened.click(cx, ids::RECORDS_BULK_DECK);
    assert!(
        opened.exists(cx, cardsim_gui_parts::id("popup-menu")),
        "the deck field opens its choices"
    );
}

/// まとめて直す欄でデッキの選択肢を開き、`deck` をクリックする。
fn click_bulk_deck(cx: &mut TestAppContext, opened: &common::OpenedRecords, deck: DeckId) {
    open_bulk_deck_field(cx, opened);
    opened.click(
        cx,
        ids::select_item(ids::RECORDS_BULK_DECK, &deck.raw().to_string()),
    );
    assert!(!opened.exists(cx, cardsim_gui_parts::id("popup-menu")));
}

#[gpui_kit::test]
fn enter_on_a_just_opened_bulk_deck_field_keeps_the_old_versions(cx: &mut TestAppContext) {
    let (opened, root, ids, _deck, versions) = opened(cx, "bulk-enter", true);
    let db = root.join("user").join("cardsim.db");
    show_bulk_with_versions(cx, &opened, &db, &ids, [versions[0], versions[0]]);

    open_bulk_deck_field(cx, &opened);
    opened.press(cx, "enter");
    assert!(
        !opened.exists(cx, cardsim_gui_parts::id("popup-menu")),
        "the enter reaches the checked item"
    );
    for id in [ids[2], ids[1]] {
        assert_eq!(deck_versions(&db, id), [Some(versions[0]), None]);
    }
    let _ = std::fs::remove_dir_all(root);
}

#[gpui_kit::test]
fn clicking_the_shared_deck_again_keeps_the_old_versions(cx: &mut TestAppContext) {
    let (opened, root, ids, deck, versions) = opened(cx, "bulk-same-deck", true);
    let db = root.join("user").join("cardsim.db");
    show_bulk_with_versions(cx, &opened, &db, &ids, [versions[0], versions[0]]);

    click_bulk_deck(cx, &opened, deck);
    for id in [ids[2], ids[1]] {
        assert_eq!(deck_versions(&db, id), [Some(versions[0]), None]);
    }
    let _ = std::fs::remove_dir_all(root);
}

/// 同じデッキを選び直しても、記録ごとに異なる版を維持する。
#[gpui_kit::test]
fn clicking_the_shared_deck_keeps_versions_that_differ(cx: &mut TestAppContext) {
    let (opened, root, ids, deck, versions) = opened(cx, "bulk-mixed-versions", true);
    let db = root.join("user").join("cardsim.db");
    show_bulk_with_versions(cx, &opened, &db, &ids, versions);

    click_bulk_deck(cx, &opened, deck);
    assert_eq!(deck_versions(&db, ids[2]), [Some(versions[0]), None]);
    assert_eq!(deck_versions(&db, ids[1]), [Some(versions[1]), None]);
    let _ = std::fs::remove_dir_all(root);
}

/// 共通のデッキを別のデッキに替える場合も、異なるデッキを揃える場合も、選んだデッキの最新版になる。
#[gpui_kit::test]
fn choosing_another_deck_in_the_bulk_pane_writes_its_latest_version(cx: &mut TestAppContext) {
    let (opened, root, ids, deck, versions) = opened(cx, "bulk-other-deck", true);
    let db = root.join("user").join("cardsim.db");
    let (other, other_versions) =
        common::add_deck_with_two_versions(&mut common::store(&root), "進化");
    show_bulk_with_versions(cx, &opened, &db, &ids, [versions[0], versions[0]]);

    click_bulk_deck(cx, &opened, other);
    for id in [ids[2], ids[1]] {
        assert_eq!(deck_versions(&db, id), [Some(other_versions[1]), None]);
    }

    edit_record(
        &db,
        &cardsim_app::builtin_archetypes(),
        ids[1],
        &RecordEdit::DeckVersion {
            seat: Seat::First,
            version: Some(versions[0]),
        },
    )
    .expect("the decks differ");
    cx.update(|cx| opened.view.update(cx, RecordsView::refresh));
    click_bulk_deck(cx, &opened, deck);
    for id in [ids[2], ids[1]] {
        assert_eq!(deck_versions(&db, id), [Some(versions[1]), None]);
    }
    let _ = std::fs::remove_dir_all(root);
}
