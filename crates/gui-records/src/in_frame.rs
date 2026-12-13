//! 枠に渡すもの：メニューとステータスバーの状態。

use cardsim_app::{MenuName, ScreenName};
use cardsim_gui_frame::{MenuItem, Screen, ScreenMenus};
use gpui_kit::{AnyElement, App, FocusHandle, Focusable};

use crate::view::RecordsView;
use crate::{
    ExportRecords, ImportKamo, OpenRecord, OpenTrash, RecordsUi, ResetColumnWidths, ToggleFilter,
    TrashRecords, UndoTrash,
};

impl Focusable for RecordsView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        // ごみ箱のダイアログを開いている間は、ダイアログがキーとメニューの宛先になる。
        if self.trash_open {
            self.trash_focus.clone()
        } else {
            self.table_focus(cx)
        }
    }
}

impl Screen for RecordsView {
    const NAME: ScreenName = ScreenName::Records;

    fn menus(&self, cx: &App) -> ScreenMenus {
        let labels = self.labels();
        // ごみ箱のダイアログを開いている間は、後ろの一覧を変える項目を選べない。
        let blocked = self.trash_open;
        ScreenMenus {
            file: vec![
                MenuItem::enabled_if(!blocked, labels.import_kamo(), ImportKamo),
                MenuItem::enabled_if(
                    !blocked && self.selection_len() > 0,
                    labels.export_kamo(),
                    ExportRecords,
                ),
            ],
            edit: vec![MenuItem::enabled_if(
                !blocked && self.can_undo(),
                labels.trash_undo(),
                UndoTrash,
            )],
            own: Some((
                MenuName::Records,
                vec![
                    MenuItem::enabled_if(
                        !blocked && self.selected().is_some(),
                        labels.open_record(),
                        OpenRecord,
                    ),
                    MenuItem::enabled_if(
                        !blocked && self.selection_len() > 0,
                        labels.trash_records(),
                        TrashRecords,
                    ),
                    MenuItem::Separator,
                    MenuItem::enabled_if(!blocked, labels.trash_open(), OpenTrash),
                    MenuItem::Separator,
                    MenuItem::enabled_if(!blocked, labels.reset_column_widths(), ResetColumnWidths),
                ],
            )),
            // 「表示」の絞り込みの欄は印を付ける項目で、薄くするAPIが無い。
            // ダイアログを開いている間は、印の無い、選べない項目にする。
            view: vec![if blocked {
                MenuItem::enabled_if(false, labels.record_filter_toggle(), ToggleFilter)
            } else {
                MenuItem::check(
                    self.filter_open(cx),
                    labels.record_filter_toggle(),
                    ToggleFilter,
                )
            }],
        }
    }

    fn status(&self, cx: &App) -> Option<AnyElement> {
        let ui = RecordsUi {
            palette: cardsim_gui_parts::palette::current(cx),
            labels: self.labels(),
        };
        Some(crate::toolbar::status(
            ui,
            self.labels().record_count(self.count()),
            self.screen_data()
                .and_then(|screen| screen.filtered_count.clone()),
            self.screen_data()
                .and_then(|screen| screen.selection_count.clone()),
            self.import_result(),
            self.trash_result(),
            self.export_result(),
        ))
    }
}
