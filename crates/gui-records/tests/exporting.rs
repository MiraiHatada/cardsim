//! 記録の画面の書き出し：選んだ記録を1件ずつ書き、結果をステータスバーと帯に出す。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use cardsim_app::{RecordId, UserStore, export_file_name};
use cardsim_gui_records::ids;
use cardsim_kamo::write_record;
use gpui_kit::{Modifiers, TestAppContext};

mod common;

/// `count` 件の記録を入れたDBで、記録の画面を前に出して開く。
fn opened(
    cx: &mut TestAppContext,
    name: &str,
    count: usize,
) -> (common::OpenedRecords, PathBuf, Vec<RecordId>) {
    let cards = common::test_cards();
    let root = common::temp_root(name);
    let mut store = common::store(&root);
    let text = write_record(&common::record(&cards, 7, 5));
    let ids: Vec<RecordId> = (0..count)
        .map(|_| common::insert(&mut store, &text))
        .collect();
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

fn shift() -> Modifiers {
    Modifiers {
        shift: true,
        ..Default::default()
    }
}

/// ディレクトリのファイル名を並べる。
fn file_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("the directory is readable")
        .map(|entry| {
            entry
                .expect("the entry reads")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

/// 2件を選んで書き出すと、1件ずつファイルになり、結果をステータスバーに出す。
#[gpui_kit::test]
fn exporting_two_selected_records_writes_one_file_each(cx: &mut TestAppContext) {
    let (opened, root, ids) = opened(cx, "many", 3);
    let db = root.join("user").join("cardsim.db");
    let dir = root.join("exported");
    std::fs::create_dir(&dir).expect("the directory is made");
    opened.click(cx, ids::row(0));
    opened.modifier_click(cx, ids::row(1), shift());
    assert_eq!(screen(&opened, cx).selected_rows, [0, 1]);

    cx.update(|cx| {
        opened
            .view
            .update(cx, |view, cx| view.export_selected_to(&dir, cx));
    });
    let store = UserStore::open(&db).expect("the store opens");
    let mut expected: Vec<String> = [ids[2], ids[1]]
        .iter()
        .map(|id| export_file_name(&store, *id).expect("the name is made"))
        .collect();
    expected.sort();
    assert_eq!(file_names(&dir), expected, "each record has its own file");
    for id in [ids[2], ids[1]] {
        let name = export_file_name(&store, id).expect("the name is made");
        assert_eq!(
            std::fs::read_to_string(dir.join(name)).expect("the file is readable"),
            store
                .record(id)
                .expect("the record reads")
                .expect("the record is stored")
                .text,
            "the file is the stored text"
        );
    }
    assert_eq!(
        opened.label(cx, ids::RECORDS_EXPORTED).as_deref(),
        Some("2件を書き出しました")
    );
    assert!(
        screen(&opened, cx).band.is_none(),
        "nothing failed to write"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 同じ名前のファイルがあると、その記録は書かずに帯に出し、残りは書き出す。
#[gpui_kit::test]
fn a_taken_file_name_is_reported_without_overwriting(cx: &mut TestAppContext) {
    let (opened, root, ids) = opened(cx, "taken", 2);
    let db = root.join("user").join("cardsim.db");
    let dir = root.join("exported");
    std::fs::create_dir(&dir).expect("the directory is made");
    let store = UserStore::open(&db).expect("the store opens");
    let taken = export_file_name(&store, ids[1]).expect("the name is made");
    std::fs::write(dir.join(&taken), "keep").expect("the file is written");
    drop(store);

    opened.click(cx, ids::row(0));
    opened.modifier_click(cx, ids::row(1), shift());
    cx.update(|cx| {
        opened
            .view
            .update(cx, |view, cx| view.export_selected_to(&dir, cx));
    });
    assert_eq!(
        opened.label(cx, ids::RECORDS_EXPORTED).as_deref(),
        Some("1件を書き出しました"),
        "the record with the free name is written"
    );
    let view = screen(&opened, cx);
    let band = view.band.expect("the taken name is reported");
    assert!(
        band.lines[0].what.contains(&taken),
        "the band names the file: {:?}",
        band.lines
    );
    assert!(
        band.lines[0].what.contains("を書き出せませんでした"),
        "{:?}",
        band.lines
    );
    assert!(
        band.lines[0].why.contains("refusing to overwrite"),
        "{}",
        band.lines[0].why
    );
    assert!(opened.exists(cx, ids::RECORDS_BAND));
    assert_eq!(
        std::fs::read_to_string(dir.join(&taken)).expect("the file is readable"),
        "keep",
        "the existing file is not overwritten"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 1件の書き出しは、保存のダイアログで選んだパスへ `export_one_to` が書く。選んだ先にあれば置き換える。
#[gpui_kit::test]
fn exporting_one_record_to_a_chosen_path_reports_one_file(cx: &mut TestAppContext) {
    let (opened, root, ids) = opened(cx, "one", 2);
    let db = root.join("user").join("cardsim.db");
    let path = root.join("chosen.kamo");
    cx.update(|cx| {
        opened
            .view
            .update(cx, |view, cx| view.export_one_to(ids[1], &path, cx));
    });
    assert!(path.is_file(), "the chosen path is written");
    assert_eq!(
        opened.label(cx, ids::RECORDS_EXPORTED).as_deref(),
        Some("1件を書き出しました")
    );
    // 保存のダイアログは、OSが置き換えてよいかを利用者に聞いてから名前を返す。返った名前へそのまま書く。
    std::fs::write(&path, "before").expect("the file is written");
    cx.update(|cx| {
        opened
            .view
            .update(cx, |view, cx| view.export_one_to(ids[1], &path, cx));
    });
    let text = UserStore::open(&db)
        .expect("the store opens")
        .record(ids[1])
        .expect("the record reads")
        .expect("the record is stored")
        .text;
    assert_eq!(
        std::fs::read_to_string(&path).expect("the file is readable"),
        text,
        "the chosen file is replaced"
    );
    let view = screen(&opened, cx);
    assert_eq!(
        view.export_result.as_deref(),
        Some("1件を書き出しました"),
        "the replaced file is reported"
    );
    assert!(view.band.is_none(), "nothing failed to write");
    let _ = std::fs::remove_dir_all(root);
}

/// 書き出すと、直前に取り込んだ結果をステータスバーから消す。
#[gpui_kit::test]
fn exporting_clears_the_result_of_an_import(cx: &mut TestAppContext) {
    let (opened, root, ids) = opened(cx, "clear-import", 2);
    let path = root.join("chosen.kamo");
    cx.update(|cx| {
        opened
            .view
            .update(cx, |view, cx| view.export_one_to(ids[1], &path, cx));
    });
    // 書き出したファイルを取り込むと、同じ記録なので「もうありました」が残る。
    cx.update(|cx| {
        opened
            .view
            .update(cx, |view, cx| view.import_paths(&[path], cx));
    });
    assert!(
        screen(&opened, cx).import_result.is_some(),
        "the import result is shown"
    );

    let other = root.join("other.kamo");
    cx.update(|cx| {
        opened
            .view
            .update(cx, |view, cx| view.export_one_to(ids[1], &other, cx));
    });
    let view = screen(&opened, cx);
    assert_eq!(view.import_result, None, "the import result is cleared");
    assert_eq!(
        view.export_result.as_deref(),
        Some("1件を書き出しました"),
        "the export result takes its place"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 何も選んでいなければ、ツールバーの「書き出す」は押せない。2件以上では、まとめて直す欄にも書き出すボタンが出る。
#[gpui_kit::test]
fn the_export_button_is_thin_without_a_selection(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "thin", 2);
    assert!(
        !screen(&opened, cx).can_export,
        "nothing to export is not exportable"
    );
    opened.click(cx, ids::RECORDS_EXPORT);
    assert_eq!(screen(&opened, cx).export_result, None);
    assert!(screen(&opened, cx).band.is_none());

    opened.click(cx, ids::row(0));
    assert!(
        screen(&opened, cx).can_export,
        "one selected record is exportable"
    );
    opened.modifier_click(cx, ids::row(1), shift());
    assert!(
        opened.exists(cx, ids::RECORDS_BULK_EXPORT),
        "the bulk pane has its own export button"
    );
    let _ = std::fs::remove_dir_all(root);
}
