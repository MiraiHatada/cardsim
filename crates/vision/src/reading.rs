//! 読み手の結果を、`cardsim-nerve` の「見えたもの」に写す。
//!
//! 目は意味づけをしない。
//! ターンボタンは緑の輪が見えたかだけを出し、盤面の球と縁の光はそれぞれ測った色を別の欄へ出す。

use cardsim_core::CardId;
use cardsim_nerve::{
    AbilityBadge, Board, BoardAmulet, BoardSlot, Colour, Decision, Hand, HandCard, Hud as NerveHud,
    Reading, Scene, Side, TurnButton,
};

use crate::board::{self, Amulet};
use crate::decide::CardOutcome;
use crate::hand;
use crate::hud::{self, GREEN_RING_MIN, Hud, TurnRing};
use crate::overlay;

/// 1枚から読めたもの。`cardsim-nerve` の [`Reading`] に写す前の、読み手の結果。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeenFrame {
    pub hud: Hud,
    /// 手札を読んだときだけ `Some`。空の手札と、読んでいない手札を区別する。
    pub hand: Option<hand::Hand>,
    /// 盤面を読んだときだけ `Some`。
    pub board: Option<SeenBoard>,
    pub ring: TurnRing,
}

/// 盤面の読み。検出した枠とアミュレットと、カードIDを出すマージンの下限。
#[derive(Clone, Debug, PartialEq)]
pub struct SeenBoard {
    pub slots: Vec<board::BoardSlotReading>,
    pub amulets: Vec<Amulet>,
    pub gate: f32,
}

impl SeenFrame {
    /// 対戦中の画面とみなせるか。
    ///
    /// HUDの値が1つも読めず、盤面の枠も無い画面（デッキ編成など）を待機とする。
    pub fn is_battle(&self) -> bool {
        self.hud.has_battle_info()
            || self
                .board
                .as_ref()
                .is_some_and(|board| !board.slots.is_empty() || !board.amulets.is_empty())
    }

    /// `cardsim-nerve` の1件に写す。
    pub fn to_reading(&self) -> Reading {
        Reading {
            scene: if self.is_battle() {
                Scene::Battle
            } else {
                Scene::Idle
            },
            hud: nerve_hud(&self.hud),
            hand: self.hand.as_ref().map(nerve_hand),
            board: self.board.as_ref().map(nerve_board),
            turn_button: TurnButton {
                side: self.hud.turn.map(nerve_turn),
                // 緑の輪は「ターン終了以外の合法手が無い」を意味するが、目は輪が見えたかだけを出す。
                green_ring: self.ring.green >= GREEN_RING_MIN,
            },
        }
    }
}

fn nerve_hud(hud: &Hud) -> NerveHud {
    NerveHud {
        enemy_hand: hud.enemy_hand,
        enemy_deck: hud.enemy_deck,
        enemy_grave: hud.enemy_grave,
        enemy_pp: hud.enemy_pp,
        enemy_pp_max: hud.enemy_pp_max,
        turn: hud.turn.map(nerve_turn),
        my_pp: hud.my_pp,
        my_pp_max: hud.my_pp_max,
        combo: hud.combo,
        my_hand: hud.my_hand,
        my_deck: hud.my_deck,
        my_grave: hud.my_grave,
        enemy_life: hud.enemy_life,
        my_life: hud.my_life,
        enemy_ep: hud.enemy_ep,
        enemy_sep: hud.enemy_sep,
        my_ep: hud.my_ep,
        my_sep: hud.my_sep,
        extra_pp_cooldown: hud.extra_pp_cooldown,
        extra_pp_side: hud.extra_pp_side.map(|side| match side {
            hud::Side::Me => Side::Me,
            hud::Side::Enemy => Side::Enemy,
        }),
    }
}

fn nerve_turn(turn: hud::Turn) -> Side {
    match turn {
        hud::Turn::Me => Side::Me,
        hud::Turn::Enemy => Side::Enemy,
    }
}

fn nerve_hand(hand: &hand::Hand) -> Hand {
    Hand {
        cards: hand
            .cards
            .iter()
            .map(|card| HandCard {
                index: card.index as u32,
                card: card.card_id.map(CardId::new),
                name: card.name.clone(),
                ocr: card.ocr.clone(),
                cost_badge_x: card.cost_badge_x,
                art: card.art_id.map(CardId::new),
                art_conf: card.art_conf,
                name_rate: card.name_rate,
                name_margin: card.name_margin,
            })
            .collect(),
    }
}

fn nerve_board(board: &SeenBoard) -> Board {
    Board {
        slots: board.slots.iter().map(nerve_slot).collect(),
        amulets: board.amulets.iter().map(nerve_amulet).collect(),
        gate: board.gate,
    }
}

fn nerve_slot(slot: &board::BoardSlotReading) -> BoardSlot {
    BoardSlot {
        side: nerve_side(slot.side),
        index: slot.index as u32,
        x0: slot.rect.x0,
        y0: slot.rect.y0,
        x1: slot.rect.x1,
        y1: slot.rect.y1,
        card: slot.decision.card_id.map(CardId::new),
        margin: slot.decision.margin,
        judged: slot.decision.outcome == CardOutcome::Ncc,
        decision: nerve_decision(slot.decision.outcome),
        ncc: slot.decision.ncc.as_ref().map(|evidence| evidence.ncc),
        rarity: slot.overlay.rarity,
        // 球は `read_sphere` が報告する色（青・紫・マゼンタ）だけを出す。
        // 緑などは形から縁の光と区別できず、読みを確かめていないので出さない。
        // `SlotOverlay::light` は球があれば球の色を返すので使わない。
        sphere: slot.overlay.sphere.and_then(nerve_colour),
        light: slot
            .overlay
            .halo
            .edge_light()
            .and_then(|(colour, _)| nerve_colour(colour)),
        ability_badges: slot
            .overlay
            .ability_badge
            .map(|badge| vec![nerve_badge(badge)])
            .unwrap_or_default(),
    }
}

fn nerve_amulet(amulet: &Amulet) -> BoardAmulet {
    BoardAmulet {
        side: nerve_side(amulet.side),
        index: amulet.index as u32,
        x0: amulet.rect.x0,
        y0: amulet.rect.y0,
        x1: amulet.rect.x1,
        y1: amulet.rect.y1,
        // アミュレットのカードIDは読んでいない。
        card: None,
    }
}

fn nerve_side(side: board::Side) -> Side {
    match side {
        board::Side::Me => Side::Me,
        board::Side::Enemy => Side::Enemy,
    }
}

fn nerve_decision(outcome: CardOutcome) -> Decision {
    match outcome {
        CardOutcome::Index => Decision::Index,
        CardOutcome::Ncc => Decision::Ncc,
        CardOutcome::NoCandidates => Decision::NoCandidates,
        CardOutcome::LowMargin => Decision::LowMargin,
        CardOutcome::NccRefused => Decision::NccRefused,
    }
}

fn nerve_badge(badge: overlay::AbilityBadge) -> AbilityBadge {
    match badge {
        overlay::AbilityBadge::LastWords => AbilityBadge::LastWords,
        overlay::AbilityBadge::TurnFlag => AbilityBadge::TurnFlag,
        overlay::AbilityBadge::Bane => AbilityBadge::Bane,
        overlay::AbilityBadge::Drain => AbilityBadge::Drain,
        overlay::AbilityBadge::Engage => AbilityBadge::Engage,
    }
}

fn nerve_colour(colour: &str) -> Option<Colour> {
    match colour {
        overlay::RED => Some(Colour::Red),
        overlay::ORANGE => Some(Colour::Orange),
        overlay::YELLOW => Some(Colour::Yellow),
        overlay::LIME => Some(Colour::Lime),
        overlay::GREEN => Some(Colour::Green),
        overlay::CYAN => Some(Colour::Cyan),
        overlay::BLUE => Some(Colour::Blue),
        overlay::VIOLET => Some(Colour::Violet),
        overlay::MAGENTA => Some(Colour::Magenta),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Rect, Side as BoardSide};
    use crate::decide::{CardDecision, CardOutcome};
    use crate::overlay::{BandColour, Halo, SideLight, SlotOverlay};

    fn halo(left_hue: f32, right_hue: f32, top_hue: f32, top_lit: f32) -> Halo {
        let lit = BandColour {
            lit: 1.0,
            hue: left_hue,
        };
        Halo {
            left: SideLight {
                near: lit,
                far: BandColour::default(),
            },
            right: SideLight {
                near: BandColour {
                    lit: 1.0,
                    hue: right_hue,
                },
                far: BandColour::default(),
            },
            top: BandColour {
                lit: top_lit,
                hue: top_hue,
            },
        }
    }

    fn slot(overlay: SlotOverlay) -> crate::board::BoardSlotReading {
        crate::board::BoardSlotReading {
            side: BoardSide::Me,
            index: 0,
            rect: Rect {
                x0: 1.0,
                y0: 2.0,
                x1: 3.0,
                y1: 4.0,
            },
            decision: CardDecision {
                card_id: None,
                best: None,
                margin: 0.0,
                outcome: CardOutcome::NoCandidates,
                ncc: None,
            },
            overlay,
        }
    }

    /// 球の色は `sphere` に、縁の光の色は `light` に書き込む。`light` に球の色を混ぜない。
    #[test]
    fn the_ball_and_the_edge_light_go_to_separate_fields() {
        // 球：左右と上部の3つの帯が同じ色で明るい。縁の光としては判定しない。
        let ball = halo(210.0, 212.0, 211.0, 1.0);
        assert!(ball.ball().is_some());
        assert!(ball.edge_light().is_none());
        let sphere = nerve_slot(&slot(SlotOverlay {
            halo: ball,
            sphere: overlay::read_sphere(&ball, BoardSide::Me, None),
            ..SlotOverlay::default()
        }));
        assert_eq!(sphere.sphere, Some(Colour::Blue));
        assert_eq!(sphere.light, None);

        // 縁の光：左右だけが同じ色で明るく、上部へ広がらない。
        let edge = halo(30.0, 31.0, 0.0, 0.0);
        assert!(edge.ball().is_none());
        assert!(edge.edge_light().is_some());
        let light = nerve_slot(&slot(SlotOverlay {
            halo: edge,
            ..SlotOverlay::default()
        }));
        assert_eq!(light.sphere, None);
        assert_eq!(light.light, Some(Colour::Orange));
    }

    /// 緑の球は報告しない。形から縁の光と区別できず、球の色の読みを確かめていない。
    #[test]
    fn a_green_ball_is_not_reported_as_a_sphere() {
        let green = halo(120.0, 122.0, 121.0, 1.0);
        assert_eq!(green.ball().map(|(colour, _)| colour), Some(overlay::GREEN));
        assert_eq!(overlay::read_sphere(&green, BoardSide::Me, None), None);
        let sphere = nerve_slot(&slot(SlotOverlay {
            halo: green,
            sphere: overlay::read_sphere(&green, BoardSide::Me, None),
            ..SlotOverlay::default()
        }));
        assert_eq!(sphere.sphere, None);
        assert_eq!(sphere.light, None);
    }

    /// 緑の輪は見えたかだけを出し、「合法手が無い」の欄は持たない。
    #[test]
    fn the_green_ring_is_reported_without_its_meaning() {
        let mut seen = SeenFrame {
            hud: Hud {
                turn: Some(hud::Turn::Me),
                ..Hud::default()
            },
            ring: TurnRing { green: 1.0 },
            ..SeenFrame::default()
        };
        let reading = seen.to_reading();
        assert!(reading.turn_button.green_ring);
        assert_eq!(reading.turn_button.side, Some(Side::Me));
        seen.ring.green = 0.0;
        assert!(!seen.to_reading().turn_button.green_ring);
    }

    /// 対戦中の画面の判定は、HUDの値か盤面の枠から決める。
    #[test]
    fn a_screen_without_hud_values_or_cards_is_idle() {
        assert_eq!(SeenFrame::default().to_reading().scene, Scene::Idle);
        let battle = SeenFrame {
            hud: Hud {
                my_life: Some(20),
                ..Hud::default()
            },
            ..SeenFrame::default()
        };
        assert_eq!(battle.to_reading().scene, Scene::Battle);
        let cards = SeenFrame {
            board: Some(SeenBoard {
                slots: vec![slot(SlotOverlay::default())],
                amulets: Vec::new(),
                gate: 23.0,
            }),
            ..SeenFrame::default()
        };
        assert_eq!(cards.to_reading().scene, Scene::Battle);
    }
}
