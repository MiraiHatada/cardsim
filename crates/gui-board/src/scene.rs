//! 画面から盤面へ渡す表示データ。gpuiを使わない。

use std::rc::Rc;

use cardsim_app::{
    ActionCue, BoardView, Class, DiscName, EndReason, HandView, Outcome, Seat, Zone,
};
use cardsim_gui_parts::art::{ArtSize, card_art_size};
use cardsim_gui_parts::widgets::CardFrame;

/// 盤面の表示データ。画面側で作り、[`Board::show`](crate::Board::show) に渡す。
#[derive(Clone, Debug)]
pub struct BoardScene {
    /// 描く盤面。最新の盤面とは限らない。
    pub board: Rc<BoardView>,
    /// 下に置く席。
    pub bottom: Seat,
    /// 席の名前（先攻・後攻の順）。
    pub players: [String; 2],
    /// 席のクラス（先攻・後攻の順）。知らなければ `None`。
    pub classes: [Option<Class>; 2],
    /// 終局の勝敗と理由。終局していなければ `None`。
    pub result: Option<ResultView>,
    /// 右の丸の姿。
    pub disc: DiscName,
    /// ほかに指せる手が無いか。「ターン終了」の縁を緑にする。
    pub only_end_turn_left: bool,
    /// 対局の操作を受けてよいか。偽でも印は描き、カードの詳細は返す。
    pub operable: bool,
    pub marks: Marks,
}

/// 終局の勝敗と理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResultView {
    pub outcome: Outcome,
    pub reason: Option<EndReason>,
}

/// 盤面の場所に付ける印。
#[derive(Clone, Debug, Default)]
pub struct Marks {
    /// クリックで選んだ起点のカード。
    pub selected: Option<Zone>,
    /// 行動の起点になるカード。操作を受けるときはドラッグできる。
    pub sources: Vec<Zone>,
    /// カードごとに取れる行動。枠の色を決める。
    pub cues: Vec<(Zone, ActionCue)>,
    /// 点滅させる行き先か対象。
    pub targets: Vec<Zone>,
    /// 行動一覧でカーソルを合わせた項目が指す場所。
    pub hovered: Vec<Zone>,
    /// マリガンで交換に指定した手札。
    pub swaps: Vec<Zone>,
    /// 各落とし先と、そこへ落とせるカード。
    pub drops: Vec<(Zone, Vec<Zone>)>,
}

impl Marks {
    /// 盤面の場所 `zone` の強調。
    pub(crate) fn at(&self, zone: Zone) -> Mark {
        Mark {
            selected: self.selected == Some(zone),
            source: self.sources.contains(&zone),
            cue: self
                .cues
                .iter()
                .find(|(known, _)| *known == zone)
                .map(|&(_, cue)| cue),
            target: self.targets.contains(&zone),
            hovered: self.hovered.contains(&zone),
            swap: self.swaps.contains(&zone),
        }
    }

    /// `onto` へ落とせるカード。
    pub(crate) fn droppers(&self, onto: Zone) -> &[Zone] {
        self.drops
            .iter()
            .find(|(zone, _)| *zone == onto)
            .map_or(&[], |(_, froms)| froms)
    }
}

/// 盤面の場所の強調。枠の色を決める（[`Marks::at`]）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Mark {
    /// クリックで選んだ起点のカード。
    pub selected: bool,
    /// 押して行動の起点にできる。枠の色には反映しない。
    pub source: bool,
    /// カードが取れる行動の印。
    pub cue: Option<ActionCue>,
    /// 点滅させる行き先か対象。
    pub target: bool,
    /// 行動一覧でカーソルを合わせた項目がこの場所を指すか。
    pub hovered: bool,
    /// マリガンで交換に指定した手札。
    pub swap: bool,
}

impl Mark {
    /// 札の枠。取れる行動と選べる対象の色は実機に合わせる [fact:screen.card-frames]。
    /// 印が重なれば、選択中・マリガン・対象・取れる行動の順に優先する。
    pub(crate) fn frame(self) -> CardFrame {
        if self.selected {
            CardFrame::Picked
        } else if self.swap {
            CardFrame::Swap
        } else if self.hovered || self.target {
            CardFrame::Target
        } else {
            match self.cue {
                Some(ActionCue::Play | ActionCue::AttackLeader) => CardFrame::Ready,
                Some(ActionCue::PlayAltForm) => CardFrame::AltForm,
                Some(
                    ActionCue::PlayMeetsCondition | ActionCue::AttackFollowers | ActionCue::Engage,
                ) => CardFrame::Limited,
                None => CardFrame::Plain,
            }
        }
    }
}

/// `board` を描くのに要るカード画像のキーと段。場は超進化だけ `Wide`、手札は `Card`、クレストと信仰は `Face`。
/// 画像の読み込みは盤面を描く前に画面側から `ArtStore` に依頼する。
pub fn art_keys(board: &BoardView) -> Vec<(String, ArtSize)> {
    let mut keys = Vec::new();
    for view in &board.seats {
        keys.extend(view.board.iter().filter_map(|card| {
            card.image_key
                .clone()
                .map(|key| (key, card_art_size(card.evolution)))
        }));
        keys.extend(view.hand.iter().filter_map(|card| match card {
            HandView::FaceUp(card) => card.image_key.clone().map(|key| (key, ArtSize::Card)),
            HandView::Hidden => None,
        }));
        keys.extend(crate::crests::faces(view));
    }
    keys
}

#[cfg(test)]
mod tests {
    use cardsim_app::Theme;
    use cardsim_gui_parts::palette::Palette;
    use gpui_kit::Rgba;

    use super::*;

    /// 期待する色は実機の枠の色 [fact:screen.card-frames]。
    #[test]
    fn a_frame_has_the_colour_of_what_the_card_can_do() {
        let cue = |cue| Mark {
            cue: Some(cue),
            ..Mark::default()
        };
        let target = Mark {
            target: true,
            ..cue(ActionCue::AttackLeader)
        };
        for theme in Theme::ALL {
            let palette = Palette::of(theme);
            for (mark, expected) in [
                (cue(ActionCue::Play), "green"),
                (cue(ActionCue::PlayMeetsCondition), "yellow"),
                (cue(ActionCue::PlayAltForm), "blue"),
                (cue(ActionCue::AttackLeader), "green"),
                (cue(ActionCue::AttackFollowers), "yellow"),
                (cue(ActionCue::Engage), "yellow"),
                (target, "orange"),
            ] {
                let color = mark.frame().color(palette);
                assert_eq!(hue(color), expected, "{}: {mark:?}", theme.name());
            }
        }
    }

    /// 色相から色名を判定する。
    fn hue(color: Rgba) -> &'static str {
        match (gpui_kit::Hsla::from(color).h * 360.) as u32 {
            15..=34 => "orange",
            35..=60 => "yellow",
            100..=150 => "green",
            200..=230 => "blue",
            _ => "another colour",
        }
    }
}
