use cardsim_app::{
    Action, ActionCue, ActionEntry, BoardView, Button as GameButton, Cards, HandView, Labels,
    ModePrompt, Notice, OPENING_HAND, PhaseView, Place, Seat, Session, TimelineView, Zone,
};

use cardsim_gui_parts::art::{ArtSize, card_art_size};
use cardsim_gui_parts::widgets::CardFrame;

use super::view::SelectionState;

/// 盤面に対応する表示データ。`cardsim-app` のビューから構築する。
#[derive(Clone, Debug)]
pub struct PlayScreen {
    pub board: BoardView,
    pub timeline: TimelineView,
    pub players: [String; 2],
    pub notice: Option<Notice>,
    /// 画面の下側に表示する席。人間が操作する席を置き、両方を操作する場合は先攻。
    pub bottom: Seat,
    pub operable: bool,
    /// 相手（CPU）の席が1つでもあるか。ステータスバーの「相手：…」を出すか。
    pub has_opponent: bool,
    /// 開いた記録を読むだけの対局か。
    pub read_only: bool,
    pub over: bool,
    pub thinking: bool,
    pub show_hidden: bool,
    pub buttons: Vec<(GameButton, Option<Action>)>,
    pub mode: Option<ModePrompt>,
    /// 合法手のすべてと説明。カードを選んでいないときに下の「指せる手」に並べる。
    pub actions: Vec<ActionEntry>,
    /// 表示位置までに各席がプレイしたカード（先攻・後攻の順）。
    pub plays: [Vec<cardsim_app::PlayedCardView>; 2],
    /// 表示位置までに各席の墓場へ行ったカード（先攻・後攻の順）。
    pub cemetery: [Vec<cardsim_app::ListedCardView>; 2],
    /// 今見ている盤面の乱数の元。
    /// 分岐の前は元の seed、分岐の後は分岐の seed。
    /// 記録から開いただけの盤面は `None`。
    pub seed: Option<u64>,
    /// マリガン中の席と各手札の交換指定。
    pub mulligan: Option<(Seat, [bool; OPENING_HAND])>,
    /// クリックで選んだ起点のカード。
    pub selected: Option<Zone>,
    /// 選んだカードを起点とする行動。
    pub selected_actions: Vec<ActionEntry>,
    /// 押して行動の起点にできるカード。
    pub sources: Vec<Zone>,
    /// 手番プレイヤーのカードが取れる行動の印。再生中やCPUの手番でも表示する。
    pub cues: Vec<(Zone, ActionCue)>,
    /// 点滅させる場所。選択中・ドラッグ中のカードの落とし先、または選択可能な対象。
    pub targets: Vec<Zone>,
    /// 行動一覧のホバー中の項目に対応する強調対象（`Interaction::highlight`）。
    pub hovered: Vec<Zone>,
    /// 各落とし先にドラッグできるカードの位置。ドラッグ中の強調表示と `can_drop` に使う。
    pub drops: Vec<(Zone, Vec<Zone>)>,
    /// 画面の文言の言語。
    pub labels: Labels,
}

/// 盤面の場所の強調。枠の色を決める（[`PlayScreen::mark`]）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Mark {
    /// クリックで選んだ起点のカード。
    pub selected: bool,
    /// 押して行動の起点にできる。枠の色には反映しない。
    pub source: bool,
    /// カードが取れる行動の印。
    pub cue: Option<ActionCue>,
    /// 点滅させる行き先か対象。
    pub target: bool,
    /// 行動一覧のホバー中の項目が指す。
    pub hovered: bool,
    /// マリガンで交換に指定した手札。
    pub swap: bool,
}

impl Mark {
    /// 札の枠。取れる行動と選べる対象の色は実機に合わせる [fact:screen.card-frames]。
    /// 印が重なれば、選択中・マリガン・対象・取れる行動の順に優先する。
    pub(super) fn frame(self) -> CardFrame {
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
                Some(ActionCue::AttackFollowers | ActionCue::Engage) => CardFrame::Limited,
                None => CardFrame::Plain,
            }
        }
    }
}

impl PlayScreen {
    pub fn build(
        cards: &Cards,
        session: &Session,
        state: &SelectionState,
        thinking: bool,
        show_hidden: bool,
        labels: Labels,
    ) -> Self {
        let visibility = session.visibility(show_hidden);
        let board = cards.board(session, visibility);
        let interaction = cards.interaction(session);
        let humans = session.human_seats();
        let bottom = if humans == [false, true] {
            Seat::Second
        } else {
            Seat::First
        };
        let players = [Seat::First, Seat::Second].map(|seat| {
            session.setup().map_or_else(String::new, |setup| {
                let player = &setup.players[seat.index()];
                let name = labels.agent_name(&player.agent.kind);
                labels.player(
                    &name,
                    player.deck.as_ref().and_then(|deck| deck.name.as_deref()),
                )
            })
        });
        let sources = interaction.sources();
        let selected = state.selected.filter(|zone| sources.contains(zone));
        let selected_actions =
            selected.map_or_else(Vec::new, |zone| interaction.actions_from(zone, labels));
        let mut targets = Vec::new();
        if let Some(from) = state.dragging.or(selected) {
            targets.extend(interaction.drop_targets(from));
        }
        if matches!(board.phase, PhaseView::Choosing { .. }) {
            for zone in all_zones(&board) {
                if !interaction.clicks(zone).is_empty() {
                    targets.push(zone);
                }
            }
        }
        let hovered = state
            .hovered
            .map_or_else(Vec::new, |action| interaction.highlight(action));
        let mut drops: Vec<(Zone, Vec<Zone>)> = Vec::new();
        for &from in &sources {
            for onto in interaction.drop_targets(from) {
                match drops.iter_mut().find(|(zone, _)| *zone == onto) {
                    Some((_, froms)) => froms.push(from),
                    None => drops.push((onto, vec![from])),
                }
            }
        }
        let mulligan = interaction
            .mulligan_seat()
            .map(|seat| (seat, interaction.mulligan_swaps()));
        Self {
            timeline: cards.timeline(session, visibility, labels),
            players,
            notice: session.notice().cloned(),
            bottom,
            operable: interaction.operable(),
            has_opponent: humans.contains(&false),
            read_only: session.is_read_only(),
            over: session.is_over(),
            thinking,
            show_hidden,
            buttons: interaction.buttons(),
            mode: interaction.mode_prompt(),
            actions: if interaction.operable() {
                interaction.actions(labels)
            } else {
                Vec::new()
            },
            plays: cards.plays(session, visibility),
            cemetery: cards.cemetery(session, visibility),
            seed: session.seed(),
            mulligan,
            selected,
            selected_actions,
            cues: cards.action_cues(session, visibility),
            sources,
            targets,
            hovered,
            drops,
            board,
            labels,
        }
    }

    pub fn phase(&self) -> String {
        self.labels.phase(&self.board.phase, self.board.turn)
    }

    pub fn status(&self) -> &'static str {
        self.labels
            .status(self.thinking, self.over, self.operable, self.read_only)
    }

    /// 手の位置の文字。選択と、エクストラPPの有効化・解除を数えない手数で、開始時の盤面は0。
    pub fn position(&self) -> String {
        self.labels
            .position(self.timeline.current_move, self.timeline.moves)
    }

    /// 最後の表示の行（0は開始時の盤面）。`timeline.current` と同じ、表示の行の添え字。
    pub fn last_step(&self) -> usize {
        self.timeline.total.saturating_sub(1)
    }

    /// 開いた記録がずれているときの通知。ステータスバーに収めず全文を見せる。
    pub(super) fn record_problem(&self) -> Option<&Notice> {
        self.notice.as_ref().filter(|notice| {
            matches!(
                notice,
                Notice::RecordOpened {
                    problem: Some(_),
                    ..
                } | Notice::RecordResumed {
                    problem: Some(_),
                    ..
                }
            )
        })
    }

    /// 描画と同じ関数から表示文字列を取得し、テスト用に一覧化する。裏向きのカードは `SV:WB`。
    pub fn texts(&self) -> Vec<String> {
        let labels = self.labels;
        let mut texts = Vec::new();
        texts.extend(self.notice.as_ref().map(|notice| labels.notice(notice)));
        texts.push(self.phase());
        texts.push(self.status().to_string());
        for seat in [Seat::Second, Seat::First] {
            let view = self.board.seat(seat);
            texts.extend(labels.leader(view, &self.players[seat.index()]));
            for card in &view.board {
                texts.extend(labels.board_card(card));
                texts.extend(card.info.as_ref().map(|info| labels.card_tooltip(info)));
            }
            for card in &view.hand {
                texts.extend(labels.hand_card(card));
                if let HandView::FaceUp(card) = card {
                    texts.extend(card.info.as_ref().map(|info| labels.card_tooltip(info)));
                }
            }
            // 左の一覧。タブの選択によらず全部を出す。
            texts.extend(
                self.cemetery[seat.index()]
                    .iter()
                    .map(|card| card.name.clone()),
            );
            texts.extend(
                self.plays[seat.index()]
                    .iter()
                    .map(|played| played.card.name.clone()),
            );
        }
        texts.extend(self.selected_actions.iter().map(|e| e.description.clone()));
        for (button, _) in &self.buttons {
            texts.push(labels.button(*button, self.mode.as_ref()));
        }
        texts.extend(
            self.timeline
                .entries
                .iter()
                .map(|entry| labels.log_row(entry)),
        );
        if self.read_only {
            texts.push(labels.record_players(&self.players));
        }
        if let Some(thought) = &self.timeline.thought {
            texts.push(labels.thought_heading(Some(thought)));
            texts.extend(
                thought
                    .candidates
                    .iter()
                    .map(|candidate| labels.candidate(candidate)),
            );
        }
        texts
    }

    /// 指せる手がターン終了だけか。
    pub fn only_end_turn_left(&self) -> bool {
        matches!(self.actions.as_slice(), [entry] if entry.action == Action::EndTurn)
    }

    /// 盤面の場所 `zone` の強調。
    pub(super) fn mark(&self, zone: Zone) -> Mark {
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
            swap: match zone.place {
                Place::Hand(slot) => self
                    .mulligan
                    .filter(|(mulligan, _)| *mulligan == zone.seat)
                    .and_then(|(_, swaps)| swaps.get(slot).copied())
                    .unwrap_or(false),
                _ => false,
            },
        }
    }

    pub(super) fn droppers(&self, onto: Zone) -> Vec<Zone> {
        self.drops
            .iter()
            .find(|(zone, _)| *zone == onto)
            .map_or_else(Vec::new, |(_, froms)| froms.clone())
    }

    /// 今の画面に要るカード画像のキーと段。
    /// 場は超進化だけ `Wide`、手札は `Card`、右の欄に出すカード（`info`）は `Detail`。
    pub fn art_keys(&self, info: Option<&str>) -> Vec<(String, ArtSize)> {
        let mut keys = Vec::new();
        for view in &self.board.seats {
            keys.extend(view.board.iter().filter_map(|card| {
                card.image_key
                    .clone()
                    .map(|key| (key, card_art_size(card.evolution)))
            }));
            keys.extend(view.hand.iter().filter_map(|card| match card {
                HandView::FaceUp(card) => card.image_key.clone().map(|key| (key, ArtSize::Card)),
                HandView::Hidden => None,
            }));
        }
        if let Some(info) = info {
            keys.push((info.to_string(), ArtSize::Detail));
        }
        keys
    }
}

/// 盤面上の各領域（リーダー・場のカード・手札・場全体）。
fn all_zones(board: &BoardView) -> Vec<Zone> {
    let mut zones = Vec::new();
    for view in &board.seats {
        zones.push(Zone::leader(view.seat));
        zones.push(Zone::field(view.seat));
        zones.extend(
            view.board
                .iter()
                .map(|card| Zone::board(view.seat, card.slot)),
        );
        zones.extend((0..view.hand_len).map(|slot| Zone::hand(view.seat, slot)));
    }
    zones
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
