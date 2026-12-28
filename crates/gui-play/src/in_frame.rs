//! タブの並びを通して枠に渡すもの：フォーカス、メニューの項目、ステータスバーの状態。
//!
//! 枠に渡すのはタブの並び（[`PlayTabs`](crate::PlayTabs)）で、この画面はその中のタブ1つ。
//! メニューとステータスバーは、前にあるタブのものをタブの並びが取り次ぐ。

use cardsim_app::MenuName;
use cardsim_gui_frame::{MenuItem, ScreenMenus};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, FocusHandle, Focusable};

use crate::panels::{Pane, status_style};
use crate::view::PlayView;
use crate::{CancelSelection, EndTurn, NewGame, ResumeFromHere, SaveRecord, ToggleHidden};

impl Focusable for PlayView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl PlayView {
    /// メニューバーに足す項目。
    pub(super) fn menus(&self) -> ScreenMenus {
        let labels = self.labels;
        // 表示している盤面から続けられるか。最新の盤面と、読むだけの対局では続けられない。
        let branchable = self.game.as_ref().is_some_and(|game| {
            let session = game.session();
            !session.at_latest() && !session.is_read_only()
        });
        ScreenMenus {
            file: vec![
                MenuItem::action(labels.new_game(), NewGame),
                MenuItem::action(labels.save_record(), SaveRecord),
            ],
            own: Some((
                MenuName::Game,
                vec![
                    MenuItem::enabled_if(
                        branchable,
                        labels.menu_resume_from_here(),
                        ResumeFromHere,
                    ),
                    MenuItem::Separator,
                    MenuItem::action(labels.end_turn(), EndTurn),
                    MenuItem::action(labels.menu_cancel_selection(), CancelSelection),
                ],
            )),
            view: vec![if self.can_toggle_hidden() {
                MenuItem::check(self.show_hidden, labels.show_hidden(), ToggleHidden)
            } else {
                MenuItem::enabled_if(false, labels.show_hidden(), ToggleHidden)
            }],
            ..ScreenMenus::default()
        }
    }

    /// ステータスバーの左に出す、この画面の状態。
    pub(super) fn status(&self, _cx: &App) -> Option<AnyElement> {
        // 枠はこの画面の `render` より先に聞くので、表示データではなく対局の有無で決める。
        self.game.as_ref()?;
        let panel = self.panels.get(Pane::Status).clone();
        Some(panel.cached(status_style()).into_any_element())
    }
}
