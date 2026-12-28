use std::rc::Rc;

use cardsim_app::{
    Action, ActionCue, ActionEntry, BoardCardView, BoardView, Button as GameButton, CardAction,
    Cards, ChoiceView, Class, CrestKey, DeckRow, DiscName, EndReason, FusionPrompt, HandView,
    InstanceId, Labels, ModePrompt, MulliganView, Notice, PhaseView, Place, PlayingCard, Seat,
    Session, TimelineView, Zone, end_reason,
};

use cardsim_gui_board::{BoardScene, Marks, MulliganScene, ResultView, art_keys};
use cardsim_gui_parts::art::ArtSize;

use super::selection::{Reading, SelectionState};

/// まとめ役が決める、操作の可否。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Controls {
    /// 対局を動かす操作を受けてよいか。
    pub operable: bool,
    /// 前の手へ戻れるか。
    pub can_back: bool,
    /// 次の手へ進めるか。
    pub can_forward: bool,
}

/// 盤面に対応する表示データ。`cardsim-app` のビューから構築する。
#[derive(Clone, Debug)]
pub struct PlayScreen {
    pub board: Rc<BoardView>,
    pub timeline: TimelineView,
    pub players: [String; 2],
    pub notice: Option<Notice>,
    /// 画面の下側に表示する席。人間が操作する席を置き、両方を操作する場合は先攻。
    pub bottom: Seat,
    /// 対局を動かす操作を受けてよいか。
    pub operable: bool,
    /// 前の手へ戻れるか。
    pub can_back: bool,
    /// 次の手へ進めるか。
    pub can_forward: bool,
    /// 相手（CPU）の席が1つでもあるか。ステータスバーの「相手：…」を出すか。
    pub has_opponent: bool,
    /// 開いた記録を読むだけの対局か。
    pub read_only: bool,
    pub over: bool,
    /// 表示中の盤面で対局が終わった理由。終局していなければ `None`。
    pub end_reason: Option<EndReason>,
    /// 履歴の末尾を表示しているか。
    pub at_latest: bool,
    /// 席のクラス（先攻・後攻の順）。
    pub classes: [Option<Class>; 2],
    pub thinking: bool,
    pub show_hidden: bool,
    pub buttons: Vec<(GameButton, Option<Action>)>,
    pub mode: Option<ModePrompt>,
    /// 【融合】の素材の候補。選択状況は画面側の操作を反映する。
    pub fusion: Option<FusionPrompt>,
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
    /// マリガンの場面。両者が決めるまで表示する。
    pub mulligan: Option<MulliganScene>,
    /// マリガンで選んでいる側のデッキの残り。手札が見えていて、デッキが分かるときだけ。
    pub deck: Option<Vec<DeckRow>>,
    /// クリックで選んだ起点のカード。
    pub selected: Option<Zone>,
    /// 選んだカードでできる【アクト】か【融合】。
    pub card_action: Option<CardAction>,
    /// カード情報に出している盤面のカード。つかんでいる間と、対象などを選んでいる途中は `None`。
    pub reading: Option<Zone>,
    /// 付与元をカード情報に表示しているクレストか信仰。印を隠す条件は `reading` と同じ。
    pub reading_crest: Option<CrestKey>,
    /// プレイしてから対象などを選び終えるまでのカード。手札を伏せた席では `None`。
    pub playing: Option<PlayingCard>,
    /// 選択中に拡大表示する場のカード。
    pub acting: Option<BoardCardView>,
    /// 攻撃先を選ぶためにつかんだ場のカード。
    pub attacker: Option<Zone>,
    /// 選んだカードを起点とする行動。
    pub selected_actions: Vec<ActionEntry>,
    /// 押して行動の起点にできるカード。
    pub sources: Vec<Zone>,
    /// 手番プレイヤーのカードが取れる行動の印。再生中やCPUの手番でも表示する。
    pub cues: Vec<(Zone, ActionCue)>,
    /// 点滅させる場所。ドラッグ中のカードの落とし先、または選択可能な対象。
    pub targets: Vec<Zone>,
    /// 行動一覧のホバー中の項目に対応する強調対象（`Interaction::highlight`）。
    pub hovered: Vec<Zone>,
    /// 各落とし先にドラッグできるカードの位置。ドラッグ中の強調表示と `can_drop` に使う。
    pub drops: Vec<(Zone, Vec<Zone>)>,
    /// 画面の文言の言語。
    pub labels: Labels,
}

impl PlayScreen {
    pub fn build(
        cards: &Cards,
        session: &Session,
        state: &SelectionState,
        controls: Controls,
        thinking: bool,
        show_hidden: bool,
        mulligan: Option<MulliganView>,
        labels: Labels,
    ) -> Self {
        let Controls {
            operable,
            can_back,
            can_forward,
        } = controls;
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
        if let Some(from) = state.dragging {
            targets.extend(interaction.drop_targets(from));
        }
        // 場のカードの行き先は、攻撃の相手だけ。
        let attacker = state
            .dragging
            .filter(|from| matches!(from.place, Place::Board(_)) && !targets.is_empty());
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
        let read_only = session.is_read_only();
        let mulligan = mulligan.and_then(|view| {
            // 人が1人なら記録の再生でも席を「自分」「相手」と呼ぶ。
            let own = (humans[0] != humans[1]).then_some(bottom);
            MulliganScene::new(&view, bottom, own, labels)
        });
        let deck = mulligan
            .as_ref()
            .and_then(MulliganScene::choosing)
            .and_then(|seat| cards.remaining_deck(session, seat, visibility));
        // マリガンの操作は盤面の枠だけで受け付ける。
        // 伏せた相手の決定で、指せる手やボタンが変わらないようにする。
        let playing = mulligan.is_none();
        let fusion = state.fusion_prompt(cards, session);
        let mut buttons = if playing {
            interaction.buttons()
        } else {
            Vec::new()
        };
        if let Some(prompt) = &fusion {
            buttons.retain(|(button, _)| *button != GameButton::FuseDone);
            if !prompt.picked().is_empty() {
                buttons.push((GameButton::FuseDone, None));
            }
        }
        let still = state.dragging.is_none() && !matches!(board.phase, PhaseView::Choosing { .. });
        let (reading, reading_crest) = match state.reading.filter(|_| still) {
            Some(Reading::Card(card)) => (zone_of(&board, card), None),
            Some(Reading::Crest(key)) => (None, Some(key)),
            None => (None, None),
        };
        Self {
            timeline: cards.timeline(session, visibility, bottom, labels),
            players,
            notice: session.notice().cloned(),
            bottom,
            operable,
            can_back,
            can_forward,
            has_opponent: humans.contains(&false),
            read_only,
            over: session.is_over(),
            end_reason: session.step(session.current()).and_then(end_reason),
            at_latest: session.at_latest(),
            classes: session.seat_classes(),
            thinking,
            show_hidden,
            buttons,
            mode: interaction.mode_prompt(),
            fusion,
            actions: if operable && playing {
                interaction.actions(labels)
            } else {
                Vec::new()
            },
            plays: cards.plays(session, visibility),
            cemetery: cards.cemetery(session, visibility),
            seed: session.seed(),
            mulligan,
            deck,
            selected,
            card_action: selected.and_then(|zone| cards.card_action(session, zone)),
            reading,
            reading_crest,
            playing: cards.playing(session, visibility),
            acting: cards.acting_card(session, visibility),
            attacker,
            selected_actions,
            cues: cards.action_cues(session, visibility),
            sources,
            targets,
            hovered,
            drops,
            board: Rc::new(board),
            labels,
        }
    }

    pub fn phase(&self) -> String {
        match self.mulligan.as_ref().and_then(MulliganScene::choosing) {
            Some(seat) => self.labels.mulligan_phase(seat),
            None => self.labels.phase(&self.board.phase, self.board.turn),
        }
    }

    /// ステータスバーを「考え中」の色にするか。
    /// マリガンの間は、CPUが考えているかを文字にも色にも出さない。伏せた相手の決定が分かるため。
    pub fn shows_thinking(&self) -> bool {
        self.thinking && self.mulligan.is_none()
    }

    pub fn status(&self) -> &'static str {
        if self.mulligan.is_some() && !self.read_only {
            return self.labels.mulligan_status();
        }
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
        if let Some(mulligan) = &self.mulligan {
            texts.extend(mulligan.texts(labels));
        }
        for seat in [Seat::Second, Seat::First] {
            let view = self.board.seat(seat);
            // マリガンの間は、体力と手札の段を描かない。
            if self.mulligan.is_none() {
                texts.extend(labels.leader(view, &self.players[seat.index()]));
                for card in &view.hand {
                    texts.extend(labels.hand_card(card));
                    if let HandView::FaceUp(card) = card {
                        texts.extend(card.info.as_ref().map(|info| labels.card_tooltip(info)));
                    }
                }
            }
            for card in &view.board {
                texts.extend(labels.board_card(card));
                texts.extend(card.info.as_ref().map(|info| labels.card_tooltip(info)));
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
        match self.choosing_deck() {
            Some((title, deck)) => {
                texts.push(labels.mulligan_deck(title));
                texts.extend(deck.iter().map(|row| row.name.clone()));
            }
            None => texts.extend(
                self.timeline
                    .entries
                    .iter()
                    .map(|entry| labels.log_row(entry)),
            ),
        }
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

    /// 戻すカードを選んでいる側の席の名前とデッキの残り。席の名前はマリガンの枠の見出しに合わせる。
    pub(crate) fn choosing_deck(&self) -> Option<(&str, &[DeckRow])> {
        let frame = self
            .mulligan
            .as_ref()?
            .frames
            .iter()
            .find(|frame| frame.active)?;
        Some((&frame.title, self.deck.as_ref()?))
    }

    /// 指せる手がターン終了だけか。
    pub fn only_end_turn_left(&self) -> bool {
        matches!(self.actions.as_slice(), [entry] if entry.action == Action::EndTurn)
    }

    /// 盤面の右の丸の姿。
    fn disc(&self) -> DiscName {
        if self.mulligan.is_some() {
            DiscName::Mulligan
        } else if self.over {
            DiscName::Over
        } else if self.read_only {
            DiscName::Record
        } else if !self.at_latest {
            DiscName::Latest
        } else if matches!(self.board.phase, PhaseView::Mulligan { .. }) {
            DiscName::Mulligan
        } else if self.operable {
            DiscName::EndTurn
        } else {
            DiscName::Waiting
        }
    }

    /// 利用者が選んでいる途中なら、その内容。
    fn choice(&self) -> Option<&ChoiceView> {
        match &self.board.phase {
            PhaseView::Choosing { choice, .. } if self.operable => Some(choice),
            _ => None,
        }
    }

    /// 盤面の `zone` に見えているカードの個体。
    pub(crate) fn instance_at(&self, zone: Zone) -> Option<InstanceId> {
        let seat = self.board.seat(zone.seat);
        match zone.place {
            Place::Board(slot) => seat.board_card(slot).map(|card| card.instance),
            Place::Hand(slot) => seat.hand_card(slot).map(|card| card.instance),
            Place::Leader | Place::Field => None,
        }
    }

    /// 盤面のビューへ渡すもの。指せないときは、行動の起点の印を渡さない。
    pub fn scene(&self) -> BoardScene {
        let operable = self.operable && self.mulligan.is_none();
        let choice = self.choice();
        let picked = choice.map_or_else(Vec::new, |choice| choice.picked.clone());
        let source = choice.and_then(|choice| choice.source);
        // 【モード】と【融合】では、盤面の全体をそれぞれの幕が暗くする。
        let covered = self.mode.is_some() || self.fusion.is_some();
        let bright = choice.filter(|_| !covered).map(|_| {
            let shown = self.targets.iter().chain(&picked).copied();
            shown.chain(source).collect()
        });
        BoardScene {
            board: self.board.clone(),
            bottom: self.bottom,
            players: self.players.clone(),
            classes: self.classes,
            result: match self.board.phase {
                PhaseView::Over { outcome } => Some(ResultView {
                    outcome,
                    reason: self.end_reason,
                }),
                _ => None,
            },
            disc: self.disc(),
            only_end_turn_left: self.only_end_turn_left(),
            operable,
            marks: Marks {
                selected: self.selected,
                using: source,
                reading: self.reading,
                reading_crest: self.reading_crest,
                attacker: self.attacker,
                sources: if operable {
                    self.sources.clone()
                } else {
                    Vec::new()
                },
                cues: if operable {
                    self.cues.clone()
                } else {
                    Vec::new()
                },
                targets: self.targets.clone(),
                picked,
                bright,
                hovered: self.hovered.clone(),
                drops: self.drops.clone(),
            },
            card_action: self.card_action,
            playing: choice.and(self.playing.clone()),
            acting: choice.and(self.acting.clone()),
            mode: choice.and(self.mode.clone()),
            fusion: choice.and(self.fusion.clone()),
            mulligan: self.mulligan.clone(),
        }
    }

    /// 選択中に拡大表示する札の画像キー。
    fn used_art(&self) -> Option<&str> {
        if let Some(playing) = &self.playing {
            return playing.card.image_key.as_deref();
        }
        self.acting.as_ref()?.image_key.as_deref()
    }

    /// 画面に必要なカード画像のキーとサイズ。盤面の画像に加え、カード情報の欄のカード（`info`）には `Detail` を使う。
    pub fn art_keys(&self, info: Option<&str>) -> Vec<(String, ArtSize)> {
        let mut keys = art_keys(&self.board);
        keys.extend(self.mulligan.iter().flat_map(MulliganScene::art_keys));
        keys.extend(self.used_art().map(|key| (key.to_string(), ArtSize::Card)));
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

/// 見えているカード `card` の場所。伏せた手札にあるなら `None`。
fn zone_of(board: &BoardView, card: InstanceId) -> Option<Zone> {
    [Seat::First, Seat::Second].into_iter().find_map(|seat| {
        let view = board.seat(seat);
        let on_board = view.board.iter().find(|shown| shown.instance == card);
        on_board
            .map(|shown| Zone::board(seat, shown.slot))
            .or_else(|| {
                let held = |hand: &HandView| match hand {
                    HandView::FaceUp(shown) => shown.instance == card,
                    HandView::Hidden => false,
                };
                view.hand
                    .iter()
                    .position(held)
                    .map(|slot| Zone::hand(seat, slot))
            })
    })
}
