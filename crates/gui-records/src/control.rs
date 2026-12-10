//! `gui-ctl` に渡す記録の画面の状態。

use cardsim_gui_frame::control::Controlled;
use gpui_kit::App;
use serde_json::{Value, json};

use crate::RecordsView;

impl Controlled for RecordsView {
    fn state(&self, _cx: &App) -> Value {
        let screen = self.screen();
        json!({
            "count": self.count(),
            "selected": self.selected().map(cardsim_app::RecordId::raw),
            "texts": screen.texts(),
            "band": screen.band.as_ref().map(|band| band.lines.clone()),
            "read_error": screen.read_error,
            "import": screen.import_result,
        })
    }
}
