//! 記録の画面の絞り込み：条件で一覧を絞る、外す、畳む、設定に残す。

use std::path::PathBuf;
use std::sync::Arc;

use cardsim_app::{MatchKind, PlayerId, RecordId, ScreenName, Settings};
use cardsim_gui_frame::ids as frame_ids;
use cardsim_gui_frame::{MenuItem, Screen};
use cardsim_gui_records::ids;
use cardsim_kamo::write_record;
use gpui_kit::{AppContext as _, TestAppContext};

mod common;

/// 3つの記録を入れたDB。
///
/// 一覧は新しいIDから並ぶので、`ids[2]` が先頭。
/// - `ids[2]`（先頭）：ランクマッチ、先攻が「自分」、タグ「大会前」。
/// - `ids[1]`：CPU、両方の席が「不明」。
/// - `ids[0]`（末尾）：対戦の種類は不明、プレイヤーは当てていない（人間の席が未設定）。
fn opened(cx: &mut TestAppContext, name: &str) -> (common::OpenedRecords, PathBuf, Vec<RecordId>) {
    let cards = common::test_cards();
    let root = common::temp_root(name);
    let mut store = common::store(&root);
    let text = write_record(&common::record(&cards, 7, 5));
    let ids: Vec<RecordId> = (0..3).map(|_| common::insert(&mut store, &text)).collect();
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_match_kind(ids[2], MatchKind::Ranked)
            .expect("the kind is written");
        write
            .set_record_player(ids[2], cardsim_app::Seat::First, Some(PlayerId::SELF))
            .expect("the user is bound");
        write
            .set_record_tags(ids[2], &["大会前".to_string()])
            .expect("the tag is written");
        write
            .set_record_match_kind(ids[1], MatchKind::Cpu)
            .expect("the kind is written");
        for seat in [cardsim_app::Seat::First, cardsim_app::Seat::Second] {
            write
                .set_record_player(ids[1], seat, Some(PlayerId::UNKNOWN))
                .expect("the unnamed player is bound");
        }
        write.commit().expect("the write commits");
    }
    drop(store);
    let db = root.join("user").join("cardsim.db");
    let opened = common::open_records(cx, Arc::new(cards), db);
    (opened, root, ids)
}

/// 画面の表示データ。
fn screen(
    opened: &common::OpenedRecords,
    cx: &TestAppContext,
) -> cardsim_gui_records::RecordsScreen {
    cx.update(|cx| opened.view.read(cx).screen(cx))
}

/// 一覧の行のID。
fn row_ids(opened: &common::OpenedRecords, cx: &TestAppContext) -> Vec<RecordId> {
    screen(opened, cx).rows.iter().map(|row| row.id).collect()
}

/// 対戦の種類の札の `index`（`RecordFilter::KINDS` の並び）。
fn kind_index(kind: MatchKind) -> usize {
    cardsim_app::RecordFilter::KINDS
        .iter()
        .position(|candidate| *candidate == kind)
        .expect("a known kind")
}

/// 条件を変えると、すぐに一覧が絞られる。
#[gpui_kit::test]
fn a_condition_narrows_the_list_at_once(cx: &mut TestAppContext) {
    let (opened, root, ids) = opened(cx, "narrow");
    assert_eq!(row_ids(&opened, cx), [ids[2], ids[1], ids[0]]);
    assert_eq!(screen(&opened, cx).count, "記録 3件");
    assert_eq!(screen(&opened, cx).list_count, "記録 3件");
    assert_eq!(screen(&opened, cx).filtered_count, None);

    opened.click(cx, ids::filter_kind(kind_index(MatchKind::Cpu)));
    assert_eq!(row_ids(&opened, cx), [ids[1]], "only the CPU match");
    assert_eq!(screen(&opened, cx).list_count, "記録 1件");
    assert_eq!(
        screen(&opened, cx).filtered_count.as_deref(),
        Some("絞り込み：1件")
    );
    assert_eq!(
        opened.label(cx, ids::RECORDS_COUNT).as_deref(),
        Some("記録 3件"),
        "the status bar keeps the whole count"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 「すべて外す」で全部の記録に戻る。
#[gpui_kit::test]
fn clearing_the_filter_returns_every_record(cx: &mut TestAppContext) {
    let (opened, root, ids) = opened(cx, "clear");
    opened.click(cx, ids::filter_kind(kind_index(MatchKind::Cpu)));
    assert_eq!(row_ids(&opened, cx), [ids[1]]);
    opened.click(cx, ids::RECORDS_FILTER_CLEAR);
    assert_eq!(row_ids(&opened, cx), [ids[2], ids[1], ids[0]]);
    assert_eq!(screen(&opened, cx).filtered_count, None);
    assert!(
        !opened.exists(cx, ids::RECORDS_FILTER_CLEAR),
        "nothing to clear"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// タグの行と「自分が未設定」の行も、押すと適合する記録だけになる。
#[gpui_kit::test]
fn the_tag_and_the_unset_rows_narrow_the_list(cx: &mut TestAppContext) {
    let (opened, root, ids) = opened(cx, "rows");
    // タグは1つだけなので、タグの一覧の0番目が「大会前」。
    opened.click(cx, ids::filter_tag(0));
    assert_eq!(row_ids(&opened, cx), [ids[2]], "the tagged record");
    opened.click(cx, ids::filter_tag(0));
    assert_eq!(
        row_ids(&opened, cx),
        [ids[2], ids[1], ids[0]],
        "pressing again clears it"
    );

    opened.click(cx, ids::RECORDS_FILTER_NEEDS_SELF);
    assert_eq!(
        row_ids(&opened, cx),
        [ids[0]],
        "the record with an unset human seat"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 選んでいた記録が条件から外れると、選択が外れて詳細が空になる。
#[gpui_kit::test]
fn a_selected_record_out_of_the_filter_is_cleared(cx: &mut TestAppContext) {
    let (opened, root, ids) = opened(cx, "selected");
    opened.click(cx, ids::row(0));
    assert_eq!(
        cx.update(|cx| opened.view.read(cx).selected()),
        Some(ids[2])
    );
    assert!(screen(&opened, cx).detail.is_some());

    opened.click(cx, ids::filter_kind(kind_index(MatchKind::Cpu)));
    assert_eq!(cx.update(|cx| opened.view.read(cx).selected()), None);
    assert!(screen(&opened, cx).detail.is_none());
    let _ = std::fs::remove_dir_all(root);
}

/// 適合する記録が無いときは、一覧に文言を出す。
#[gpui_kit::test]
fn no_match_shows_the_message(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "no-match");
    opened.click(cx, ids::filter_kind(kind_index(MatchKind::Room)));
    assert!(screen(&opened, cx).rows.is_empty());
    assert!(screen(&opened, cx).no_matches);
    assert!(opened.exists(cx, ids::RECORDS_NO_MATCHES));
    assert_eq!(
        opened.label(cx, ids::RECORDS_NO_MATCHES).as_deref(),
        Some("条件に合う記録はありません")
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 畳むと帯が出て、効いている条件の数の印が付く。帯を押すと開く。
#[gpui_kit::test]
fn folding_shows_the_strip_with_the_count(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "fold");
    opened.click(cx, ids::filter_kind(kind_index(MatchKind::Cpu)));
    assert!(opened.exists(cx, ids::RECORDS_FILTER));

    opened.click(cx, ids::RECORDS_FILTER_FOLD);
    assert!(
        !opened.exists(cx, ids::RECORDS_FILTER),
        "the pane is folded"
    );
    assert_eq!(
        opened.label(cx, ids::RECORDS_FILTER_STRIP).as_deref(),
        Some("絞り込み 1"),
        "the strip keeps the active count"
    );

    opened.click(cx, ids::RECORDS_FILTER_STRIP);
    assert!(
        opened.exists(cx, ids::RECORDS_FILTER),
        "the strip opens the pane"
    );
    assert_eq!(
        screen(&opened, cx).filtered_count.as_deref(),
        Some("絞り込み：1件"),
        "folding does not stop the filter"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 画面を移って戻っても、条件はそのまま。
#[gpui_kit::test]
fn the_filter_survives_moving_away_and_back(cx: &mut TestAppContext) {
    let (opened, root, ids) = opened(cx, "survive");
    opened.click(cx, ids::filter_kind(kind_index(MatchKind::Cpu)));
    opened.click(cx, frame_ids::nav(ScreenName::Play));
    assert_eq!(opened.front(cx), ScreenName::Play);
    opened.click(cx, frame_ids::nav(ScreenName::Records));
    assert_eq!(opened.front(cx), ScreenName::Records);
    assert_eq!(row_ids(&opened, cx), [ids[1]], "the condition stays");
    let _ = std::fs::remove_dir_all(root);
}

/// 「表示(V)」の「絞り込みの欄」は、開いているかをチェックで示し、帯と同じに開閉する。
#[gpui_kit::test]
fn the_view_menu_toggles_the_filter_pane(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "menu");
    let checked = |opened: &common::OpenedRecords, cx: &TestAppContext| {
        let menus = cx.update(|cx| opened.view.read(cx).menus(cx));
        match menus.view.as_slice() {
            [MenuItem::Check { label, checked, .. }] => {
                assert_eq!(label, "絞り込みの欄");
                *checked
            }
            other => panic!("expected the filter item in the view menu: {}", other.len()),
        }
    };
    assert!(checked(&opened, cx));

    cx.update_window(opened.handle, |_, window, cx| {
        window.dispatch_action(Box::new(cardsim_gui_records::ToggleFilter), cx);
    })
    .expect("the window is open");
    opened.render(cx);
    assert!(!checked(&opened, cx));
    assert!(!opened.exists(cx, ids::RECORDS_FILTER));
    assert!(opened.exists(cx, ids::RECORDS_FILTER_STRIP));

    cx.update_window(opened.handle, |_, window, cx| {
        window.dispatch_action(Box::new(cardsim_gui_records::ToggleFilter), cx);
    })
    .expect("the window is open");
    opened.render(cx);
    assert!(checked(&opened, cx));
    assert!(opened.exists(cx, ids::RECORDS_FILTER));
    let _ = std::fs::remove_dir_all(root);
}

/// 畳んだかどうかは設定のファイルに保存され、次の起動では畳んで出る。
#[gpui_kit::test]
fn the_folded_state_is_saved_and_reread(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let root = common::temp_root("fold-saved");
    let mut store = common::store(&root);
    let text = write_record(&common::record(&cards, 7, 5));
    common::insert(&mut store, &text);
    drop(store);
    let db = root.join("user").join("cardsim.db");
    let settings_path = root.join("settings.toml");

    let opened =
        common::open_records_with_settings(cx, Arc::new(cards.clone()), db.clone(), &settings_path);
    opened.click(cx, ids::RECORDS_FILTER_FOLD);
    let (settings, warnings) = Settings::load(&settings_path);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(!settings.record_filter_open, "the folded state is saved");

    // 次の起動：同じ設定のファイルを読むと、畳んだ帯で出る。
    let reopened = common::open_records_with_settings(cx, Arc::new(cards), db, &settings_path);
    assert!(!reopened.exists(cx, ids::RECORDS_FILTER));
    assert!(reopened.exists(cx, ids::RECORDS_FILTER_STRIP));
    let _ = std::fs::remove_dir_all(root);
}
