//! `gui-ctl` に渡す記録の画面の状態。

use cardsim_app::PlayerId;
use cardsim_gui_frame::control::Controlled;
use gpui_kit::App;
use gpui_kit::component::input::AnyInputState;
use serde_json::{Value, json};

use crate::RecordsView;
use crate::ids;

impl Controlled for RecordsView {
    fn state(&self, cx: &App) -> Value {
        let screen = self.screen(cx);
        let columns: Vec<Value> = self
            .columns(cx)
            .into_iter()
            .map(|(key, width)| json!({ "key": key, "width": width }))
            .collect();
        let detail = screen.detail.as_ref().map(|detail| {
            let seats: Vec<Value> = detail
                .seats
                .iter()
                .map(|seat| {
                    let player = match seat.player_id {
                        Some(PlayerId::SELF) => json!("self"),
                        Some(player) => json!(player.raw()),
                        None => Value::Null,
                    };
                    json!({
                        "player": player,
                        "text": seat.player.text,
                        "deck_version": seat.version_id.map(cardsim_app::DeckVersionId::raw),
                        "version": seat.version_number,
                    })
                })
                .collect();
            json!({
                "name": detail.name,
                "kind": detail.kind.word(),
                "seats": seats,
                "tags": detail.tags,
                "memo": detail.memo,
            })
        });
        json!({
            "count": self.count(),
            "selected": self.selected.iter().map(|id| id.raw()).collect::<Vec<_>>(),
            "anchor": self.anchor.map(cardsim_app::RecordId::raw),
            "cursor": self.cursor.map(cardsim_app::RecordId::raw),
            "columns": columns,
            "texts": screen.texts(),
            "band": screen.band.as_ref().map(|band| band.texts(screen.labels)),
            "read_error": screen.read_error,
            "import": screen.import_result,
            "trash_result": screen.trash_result,
            "export": screen.export_result,
            "trash_open": self.trash_open,
            "trash": self
                .trash_library
                .records
                .iter()
                .map(|summary| summary.id.raw())
                .collect::<Vec<_>>(),
            "trash_selected": self.trash_selected.map(cardsim_app::RecordId::raw),
            "can_undo": self.can_undo(),
            "detail": detail,
        })
    }

    fn input(&self, id: &str, _cx: &App) -> Option<AnyInputState> {
        if id == ids::RECORDS_NAME_INPUT {
            return self
                .name_input()
                .map(|input| AnyInputState::Input(input.clone()));
        }
        if id == ids::RECORDS_TAG_INPUT {
            return self
                .tag_input()
                .map(|input| AnyInputState::Input(input.clone()));
        }
        if id == ids::RECORDS_BULK_TAG_INPUT {
            return self
                .bulk_tag_input()
                .map(|input| AnyInputState::Input(input.clone()));
        }
        if id == ids::RECORDS_MEMO_INPUT {
            return self
                .memo_input()
                .map(|input| AnyInputState::Textarea(input.clone()));
        }
        for seat in 0..2 {
            if id == ids::new_player_input(seat) {
                return self
                    .new_player_input(seat)
                    .map(|input| AnyInputState::Input(input.clone()));
            }
        }
        None
    }
}
