//! 読み手の結果を、`cardsim-nerve` の「見えたもの」に写す。
//!
//! 目は意味づけをしない。
//! ターンボタンは緑の輪が見えたかだけを出し、盤面の球と縁の光はそれぞれ測った色を別の欄へ出す。

use cardsim_nerve::{
    AbilityBadge, Board, BoardCard, BoardKind, Colour, Crests, Hand, HandCard, Hud, Reading, Side,
    TurnButton,
};

use crate::board;
use crate::board_read::SeenCard;
use crate::hand;
use crate::hud::{GREEN_RING_MIN, TurnRing};
use crate::overlay;

/// 1枚から読めたもの。`cardsim-nerve` の [`Reading`] に写す前の、読み手の結果。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeenFrame {
    pub hud: Hud,
    /// 手札の並びを認識できたときだけ `Some`。
    pub hand: Option<hand::Hand>,
    /// 盤面を読んだときだけ `Some`。
    pub board: Option<SeenBoard>,
    /// クレストと信仰を読んだときだけ `Some`。
    pub crests: Option<Crests>,
    pub ring: TurnRing,
}

/// 盤面の並びと各カードの認識結果。
#[derive(Clone, Debug, PartialEq)]
pub struct SeenBoard {
    pub my_count: Option<u8>,
    pub enemy_count: Option<u8>,
    pub cards: Vec<SeenBoardCard>,
}

/// 場のカードの認識結果と同定結果。
#[derive(Clone, Debug, PartialEq)]
pub struct SeenBoardCard {
    pub seen: SeenCard,
    /// 見本が無くて同定しないときは `None`。
    pub identity: Option<board::Identity>,
    /// カードのフレームや光などの認識結果。超進化とアミュレットは読まないので `None`。
    pub overlay: Option<overlay::SlotOverlay>,
}

impl SeenFrame {
    /// `cardsim-nerve` の1件に写す。
    pub fn to_reading(&self) -> Reading {
        Reading {
            hud: self.hud.clone(),
            hand: self.hand.as_ref().map(nerve_hand),
            board: self.board.as_ref().map(nerve_board),
            crests: self.crests,
            turn_button: TurnButton {
                // 緑の輪は「ターン終了以外の合法手が無い」を意味するが、目は輪が見えたかだけを出す。
                green_ring: self.ring.green >= GREEN_RING_MIN,
            },
        }
    }
}

fn nerve_hand(hand: &hand::Hand) -> Hand {
    Hand {
        layout: hand.layout,
        cards: hand
            .cards
            .iter()
            .map(|card| HandCard {
                index: card.index as u32,
                seen: card.seen,
                cost_badge_x: card.cost_badge_x,
                card: card.identity.and_then(|identity| identity.card.ok()),
                inliers: card.identity.map(|identity| identity.inliers),
                unidentified: card.identity.and_then(|identity| identity.card.err()),
            })
            .collect(),
    }
}

fn nerve_board(board: &SeenBoard) -> Board {
    Board {
        my_count: board.my_count,
        enemy_count: board.enemy_count,
        cards: board.cards.iter().map(nerve_card).collect(),
    }
}

fn nerve_card(card: &SeenBoardCard) -> BoardCard {
    let SeenBoardCard {
        seen,
        identity,
        overlay,
    } = card;
    let overlay = overlay.as_ref();
    let (kind, evolved) = board::kind_and_evolved(*identity, seen.kind, seen.super_evolved);
    // アミュレットのフレームと光の認識結果は出力しない。能力バッジはアミュレットにも付くので残す。
    let frame = overlay.filter(|_| kind != Some(BoardKind::Amulet));
    BoardCard {
        side: nerve_side(seen.side),
        index: seen.index,
        x0: seen.rect.x0,
        y0: seen.rect.y0,
        x1: seen.rect.x1,
        y1: seen.rect.y1,
        kind,
        super_evolved: seen.super_evolved,
        evolved,
        attack: seen.numbers.attack.map(|(value, _)| value),
        attack_tone: seen.numbers.attack.and_then(|(_, tone)| tone),
        health: seen.numbers.health.map(|(value, _)| value),
        health_tone: seen.numbers.health.and_then(|(_, tone)| tone),
        countdown: seen.numbers.countdown,
        stack: seen.numbers.stack,
        card: identity.and_then(|identity| identity.card.ok().map(|answered| answered.id)),
        inliers: identity.map(|identity| identity.inliers),
        unidentified: identity.and_then(|identity| identity.card.err()),
        rarity: frame.and_then(|overlay| overlay.rarity),
        // 球は `read_sphere` が報告する色（青・紫・マゼンタ）だけを出す。
        // 緑などは形から縁の光と区別できず、読みを確かめていないので出さない。
        // `SlotOverlay::light` は球があれば球の色を返すので使わない。
        sphere: frame.and_then(|overlay| overlay.sphere.and_then(nerve_colour)),
        light: frame.and_then(|overlay| {
            overlay
                .halo
                .edge_light()
                .and_then(|(colour, _)| nerve_colour(colour))
        }),
        ability_badges: overlay
            .and_then(|overlay| overlay.ability_badge)
            .map(|badge| vec![nerve_badge(badge)])
            .unwrap_or_default(),
    }
}

fn nerve_side(side: board::Side) -> Side {
    match side {
        board::Side::Me => Side::Me,
        board::Side::Enemy => Side::Enemy,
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
    use crate::board_read::Numbers;
    use crate::overlay::{BandColour, Halo, SideLight, SlotOverlay};
    use cardsim_core::{CardId, Rarity};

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

    fn card(overlay: SlotOverlay) -> SeenBoardCard {
        SeenBoardCard {
            seen: SeenCard {
                side: BoardSide::Me,
                index: Some(0),
                rect: Rect {
                    x0: 1.0,
                    y0: 2.0,
                    x1: 3.0,
                    y1: 4.0,
                },
                super_evolved: false,
                kind: None,
                numbers: Numbers::default(),
            },
            identity: None,
            overlay: Some(overlay),
        }
    }

    /// 球の色は `sphere` に、縁の光の色は `light` に書き込む。`light` に球の色を混ぜない。
    #[test]
    fn the_ball_and_the_edge_light_go_to_separate_fields() {
        // 球：左右と上部の3つの帯が同じ色で明るい。縁の光としては判定しない。
        let ball = halo(210.0, 212.0, 211.0, 1.0);
        assert!(ball.ball().is_some());
        assert!(ball.edge_light().is_none());
        let sphere = nerve_card(&card(SlotOverlay {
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
        let light = nerve_card(&card(SlotOverlay {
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
        let sphere = nerve_card(&card(SlotOverlay {
            halo: green,
            sphere: overlay::read_sphere(&green, BoardSide::Me, None),
            ..SlotOverlay::default()
        }));
        assert_eq!(sphere.sphere, None);
        assert_eq!(sphere.light, None);
    }

    /// 同定結果がアミュレットなら、フレームと光を報告せず能力バッジは報告する。
    #[test]
    fn an_answered_amulet_reports_the_badge_but_not_the_frame_or_the_light() {
        let mut seen = card(SlotOverlay {
            halo: halo(30.0, 31.0, 0.0, 0.0),
            rarity: Some(Rarity::Gold),
            ability_badge: Some(overlay::AbilityBadge::Engage),
            ..SlotOverlay::default()
        });
        seen.identity = Some(board::Identity {
            card: Ok(board::Answered {
                id: CardId::new(1),
                kind: BoardKind::Amulet,
                evolved: None,
            }),
            inliers: 100,
        });
        let amulet = nerve_card(&seen);
        assert_eq!(amulet.rarity, None);
        assert_eq!(amulet.light, None);
        assert_eq!(amulet.ability_badges, [AbilityBadge::Engage]);
    }

    /// 緑の輪は見えたかだけを出し、「合法手が無い」の欄は持たない。
    #[test]
    fn the_green_ring_is_reported_without_its_meaning() {
        let mut seen = SeenFrame {
            ring: TurnRing { green: 1.0 },
            ..SeenFrame::default()
        };
        let reading = seen.to_reading();
        assert!(reading.turn_button.green_ring);
        seen.ring.green = 0.0;
        assert!(!seen.to_reading().turn_button.green_ring);
    }
}
