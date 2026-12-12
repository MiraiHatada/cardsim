//! 枠に渡すもの：メニューとステータスバーの状態。

use cardsim_app::{MenuName, ScreenName};
use cardsim_gui_frame::{MenuItem, Screen, ScreenMenus};
use gpui_kit::{AnyElement, App, FocusHandle, Focusable};

use crate::view::RecordsView;
use crate::{ImportKamo, OpenRecord, RecordsUi, ResetColumnWidths, ToggleFilter};

impl Focusable for RecordsView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.table_focus(cx)
    }
}

impl Screen for RecordsView {
    const NAME: ScreenName = ScreenName::Records;

    fn menus(&self, cx: &App) -> ScreenMenus {
        let labels = self.labels();
        ScreenMenus {
            file: vec![MenuItem::action(labels.import_kamo(), ImportKamo)],
            own: Some((
                MenuName::Records,
                vec![
                    MenuItem::enabled_if(
                        self.selected().is_some(),
                        labels.open_record(),
                        OpenRecord,
                    ),
                    MenuItem::Separator,
                    MenuItem::action(labels.reset_column_widths(), ResetColumnWidths),
                ],
            )),
            view: vec![MenuItem::check(
                self.filter_open(cx),
                labels.record_filter_toggle(),
                ToggleFilter,
            )],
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
            self.import_result(),
        ))
    }
}
