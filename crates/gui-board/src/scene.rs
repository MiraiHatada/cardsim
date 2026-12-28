//! 画面から盤面へ渡す表示データ。gpuiを使わない。

use std::rc::Rc;

use cardsim_app::{
    ActionCue, BoardCardView, BoardView, CardAction, Class, CrestKey, DiscName, EndReason,
    FusionPrompt, HandView, ModePrompt, Outcome, Place, PlayingCard, Seat, Zone,
};
use cardsim_gui_parts::art::{ArtSize, card_art_size};
use cardsim_gui_parts::widgets::CardFrame;

use crate::mulligan::MulliganScene;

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
    /// 選んだカードでできる【アクト】か【融合】。あれば持ち主の側のボタンを押せる。
    pub card_action: Option<CardAction>,
    /// プレイしてから対象などを選び終えるまでのカード。盤面の手札にはもう無い。
    pub playing: Option<PlayingCard>,
    /// 【モード】の選択中に拡大表示する場のカード。場には宣言前の姿で残る。
    pub acting: Option<BoardCardView>,
    /// 利用者が選んでいる【モード】。
    pub mode: Option<ModePrompt>,
    /// 利用者が選んでいる【融合】の素材。融合するカードと素材は、手札から抜いて盤面の上に並べる。
    pub fusion: Option<FusionPrompt>,
    /// マリガンの場面。あれば盤面を暗くして重ねる。
    pub mulligan: Option<MulliganScene>,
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
    /// クリックで選んだ起点のカード。見た目は変えず、支援技術にだけ伝える。
    pub selected: Option<Zone>,
    /// 対象などを選んでいる途中の、効果を使っているカード。
    pub using: Option<Zone>,
    /// カード情報に出しているカード。
    pub reading: Option<Zone>,
    /// 付与元のカードをカード情報に出しているクレストか信仰。
    pub reading_crest: Option<CrestKey>,
    /// 攻撃先を選ぶためにつかんだカード。
    pub attacker: Option<Zone>,
    /// 行動の起点になるカード。操作を受けるときはドラッグできる。
    pub sources: Vec<Zone>,
    /// カードごとに取れる行動。枠の色を決める。
    pub cues: Vec<(Zone, ActionCue)>,
    /// 点滅させる行き先か対象。
    pub targets: Vec<Zone>,
    /// 複数の対象を選ぶ途中で、すでに選んだ場所。
    pub picked: Vec<Zone>,
    /// 選んでいる途中で盤面を暗くするとき、明るく残すカード。`None` なら暗くしない。
    pub bright: Option<Vec<Zone>>,
    /// 行動一覧でカーソルを合わせた項目が指す場所。
    pub hovered: Vec<Zone>,
    /// 各落とし先と、そこへ落とせるカード。
    pub drops: Vec<(Zone, Vec<Zone>)>,
}

impl Marks {
    /// 盤面の場所 `zone` の強調。
    pub(crate) fn at(&self, zone: Zone) -> Mark {
        Mark {
            selected: self.selected == Some(zone),
            using: self.using == Some(zone),
            reading: self.reading == Some(zone),
            attacker: self.attacker == Some(zone),
            source: self.sources.contains(&zone),
            cue: self
                .cues
                .iter()
                .find(|(known, _)| *known == zone)
                .map(|&(_, cue)| cue),
            target: self.targets.contains(&zone),
            attacked: self.attacker.is_some() && self.targets.contains(&zone),
            picked: self.picked.contains(&zone),
            dark: self
                .bright
                .as_ref()
                .is_some_and(|bright| !bright.contains(&zone)),
            hovered: self.hovered.contains(&zone),
        }
    }

    /// 対象の選択中に盤面を暗くしているか。【モード】と【融合】は専用の幕を使うので含めない。
    pub(crate) fn dimmed(&self) -> bool {
        self.bright.is_some()
    }

    /// `seat` の手札に、選べるカードがあるか。
    pub(crate) fn picks_from_hand(&self, seat: Seat) -> bool {
        self.targets
            .iter()
            .any(|zone| zone.seat == seat && matches!(zone.place, Place::Hand(_)))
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
    /// クリックで選んだ起点のカード。浮かせず、枠の色にも反映しない。
    pub selected: bool,
    /// 効果を使っているカード。浮かせるだけで、枠の色には反映しない。
    pub using: bool,
    /// カード情報に出しているカード。枠の内側に線を引く。
    pub reading: bool,
    /// 攻撃の相手を選んでいるカード。
    pub attacker: bool,
    /// 押して行動の起点にできる。枠の色には反映しない。
    pub source: bool,
    /// カードが取れる行動の印。
    pub cue: Option<ActionCue>,
    /// 点滅させる行き先か対象。
    pub target: bool,
    /// 攻撃の相手に選べる `target`。
    pub attacked: bool,
    /// 選び終えた対象。点滅させず、浮かせない。
    pub picked: bool,
    /// 暗くするカード。
    pub dark: bool,
    /// 行動一覧でカーソルを合わせた項目がこの場所を指すか。
    pub hovered: bool,
}

impl Mark {
    /// 札を浮かせるか。攻撃の相手は、狙っている間だけ浮かせるので含めない [fact:screen.attack-lift]。
    pub(crate) fn lifted(self) -> bool {
        self.using || self.attacker || self.target && !self.attacked
    }

    /// 枠の外に橙の輪を付けるか。
    pub(crate) fn ringed(self) -> bool {
        self.target || self.attacker
    }

    /// 札の枠。取れる行動と選べる対象の色は実機に合わせる [fact:screen.card-frames]。
    /// 印が重なれば、対象・取れる行動の順に優先する。
    pub(crate) fn frame(self) -> CardFrame {
        if self.attacker || self.hovered || self.target || self.picked {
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
        let selected = Mark {
            selected: true,
            ..cue(ActionCue::AttackLeader)
        };
        let target = Mark {
            target: true,
            ..cue(ActionCue::AttackLeader)
        };
        let attacker = Mark {
            attacker: true,
            ..selected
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
                (selected, "green"),
                (target, "orange"),
                (attacker, "orange"),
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
