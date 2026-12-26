//! `gui-ctl` に渡す対戦画面の状態。

use cardsim_gui_board::ids as board_ids;
use cardsim_gui_frame::control::Controlled;
use cardsim_gui_parts::art::{ArtSize, ArtStore, Drawn, card_art_size};
use gpui_kit::App;
use serde_json::{Value, json};

use crate::{Panel, PlayScreen, PlayView, ids};

/// 画面のカードの位置・絵のキーと、`ArtStore::drawn` が決めた描画の種類。
/// テストは `tree` の範囲から画素を切り出し、描画の種類と比べる。
fn art_state(art: &ArtStore, screen: &PlayScreen) -> Value {
    let mut cards = Vec::new();
    for seat in [cardsim_app::Seat::First, cardsim_app::Seat::Second] {
        let board = screen.board.seat(seat);
        for card in &board.board {
            let key = card.image_key.as_deref();
            cards.push(json!({
                "id": board_ids::board(seat, card.slot).to_string(),
                "key": key,
                "drawn": drawn_name(&art.drawn(key, card_art_size(card.evolution))),
            }));
        }
        for (slot, card) in board.hand.iter().enumerate() {
            if let cardsim_app::HandView::FaceUp(card) = card {
                let key = card.image_key.as_deref();
                cards.push(json!({
                    "id": board_ids::hand(seat, slot).to_string(),
                    "key": key,
                    "drawn": drawn_name(&art.drawn(key, ArtSize::Card)),
                }));
            }
        }
    }
    json!(cards)
}

fn drawn_name(drawn: &Drawn) -> &'static str {
    match drawn {
        Drawn::Picture(_) => "picture",
        Drawn::Emblem => "emblem",
        Drawn::Blank => "blank",
    }
}

impl Controlled for PlayView {
    fn state(&self, cx: &App) -> Value {
        let metrics = self.metrics();
        let responses: Vec<Value> = metrics
            .responses
            .iter()
            .map(|response| {
                json!({
                    "kind": response.kind,
                    "via": response.via,
                    "to_render_ms": response.to_render_ms,
                    "to_next_frame_ms": response.to_next_frame_ms,
                })
            })
            .collect();
        let mut panel_renders = serde_json::Map::new();
        for panel in Panel::ALL {
            panel_renders.insert(
                panel.name().to_string(),
                json!(metrics.panel_renders(panel)),
            );
        }
        let metrics = json!({
            "responses": responses,
            "drags": metrics.drags,
            "agent_ms": metrics.agent_ms,
            "render_ms": metrics.render_ms,
            "render_at": metrics.render_at,
            "screen_builds": metrics.screen_builds,
            "panel_renders": panel_renders,
        });
        let id = |zone| board_ids::zone(zone).to_string();
        match self.screen() {
            None => json!({
                "screen": "setup",
                "metrics": metrics,
            }),
            Some(screen) => json!({
                "sources": screen.sources.iter().map(|&zone| id(zone)).collect::<Vec<_>>(),
                "cues": screen.cues.iter().map(|&(zone, cue)| (id(zone), json!(format!("{cue:?}")))).collect::<serde_json::Map<_, _>>(),
                "targets": screen.targets.iter().map(|&zone| id(zone)).collect::<Vec<_>>(),
                "drops": screen.drops.iter().map(|(onto, froms)| json!({
                    "onto": id(*onto),
                    "from": froms.iter().map(|&zone| id(zone)).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
                "buttons": screen.buttons.iter().map(|(button, _)| ids::play_button(*button).to_string()).collect::<Vec<_>>(),
                "acting": screen.board.phase.acting().map(board_ids::seat),
                "screen": "game",
                "phase": screen.phase(),
                "status": screen.status(),
                "operable": screen.operable,
                "read_only": screen.read_only,
                "position": screen.position(),
                "current": screen.timeline.current,
                "last": screen.last_step(),
                "current_move": screen.timeline.current_move,
                "moves": screen.timeline.moves,
                "notice": screen.notice.as_ref().map(|notice| screen.labels.notice(notice)),
                "thinking": screen.thinking,
                "over": screen.over,
                "hovered_action": self.hovered_action(),
                "steps": screen.timeline.total,
                "show_hidden": screen.show_hidden,
                // 撮影の画素と比べるための、カードの位置と描画の種類。
                "art": art_state(self.art().read(cx), &screen),
                "texts": screen.texts(),
                "metrics": metrics,
            }),
        }
    }

    fn set_drag_frames(&mut self, on: bool, _cx: &mut gpui_kit::Context<Self>) {
        PlayView::set_drag_frames(self, on);
    }
}
