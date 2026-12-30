//! 盤面のカードを選ぶ・読む・つかむ操作と、対象・【モード】・【融合】の素材を選ぶ間の操作。

use std::time::Instant;

use cardsim_app::{
    Action, Button as GameButton, Cards, ChoiceView, CrestKey, FusionPrompt, InstanceId, Match,
    PhaseView, Place, Session, Zone,
};
use cardsim_gui_parts::widgets::InfoCard;
use gpui_kit::Context;

use super::view::PlayView;

/// カード情報の表示に合わせて盤面で印を付ける対象。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    /// 盤面のカード。場所ではなく個体で覚え、並びが詰まっても隣のカードへ移さない。
    Card(InstanceId),
    /// 付与元のカードを出しているクレストか信仰。
    Crest(CrestKey),
}

/// クリックで選んだもの・ドラッグ中のもの・マウスを置いた行動。
#[derive(Clone, Debug, Default)]
pub struct SelectionState {
    pub selected: Option<Zone>,
    pub dragging: Option<Zone>,
    pub hovered: Option<Action>,
    /// 一覧から出したカードのように、盤面に印を付けないなら `None`。
    pub reading: Option<Reading>,
    /// 【融合】の素材として選んだ手札の位置。素材を一度も押していなければ `None`。確定まで対局には渡さない。
    pub materials: Option<Vec<usize>>,
}

impl SelectionState {
    /// 手が進んだときに、操作の途中の状態を消す。読んでいる印は残す。
    pub(super) fn clear(&mut self) {
        *self = Self {
            reading: self.reading,
            ..Self::default()
        };
    }

    /// 【融合】の素材の候補に画面での選択を反映する。
    pub(super) fn fusion_prompt(&self, cards: &Cards, session: &Session) -> Option<FusionPrompt> {
        let mut prompt = cards.fusion_prompt(session)?;
        if let Some(picked) = &self.materials {
            for material in &mut prompt.materials {
                material.picked = picked.contains(&material.slot);
            }
        }
        Some(prompt)
    }
}

impl PlayView {
    /// `card` をカード情報に出し、盤面の印を `reading` に付け替える。
    pub(super) fn show_info(
        &mut self,
        card: &InfoCard,
        reading: Option<Reading>,
        cx: &mut Context<Self>,
    ) {
        self.info_card = Some(card.clone());
        self.info_seat = None;
        self.selection.reading = reading;
        self.changed_screen(cx);
    }

    /// 盤面のカードをクリックしたとき、カード情報に出して、そのカードに印を付ける。
    /// 選んでいる途中は、暗くした所のクリックが選択をやめる操作になるので、選べるカードと使うカードだけを読める。
    pub(super) fn read_card(&mut self, zone: Zone, card: &InfoCard, cx: &mut Context<Self>) {
        if let Some(choice) = self.choice() {
            let pickable = self
                .session()
                .is_some_and(|session| self.cards().interaction(session).click(zone).is_some())
                || self.fusion().is_some_and(|prompt| prompt.offers(zone));
            if !pickable && choice.source != Some(zone) {
                return;
            }
        }
        let instance = self
            .screen_data
            .as_ref()
            .and_then(|screen| screen.instance_at(zone));
        self.show_info(card, instance.map(Reading::Card), cx);
    }

    /// クレストか信仰の丸をクリックしたとき、付与元のカードをカード情報に出して、その丸に印を付ける。
    /// それまで表示していたカードの選択も解除する。
    pub(super) fn read_crest(&mut self, key: CrestKey, card: &InfoCard, cx: &mut Context<Self>) {
        self.selection.selected = None;
        self.show_info(card, Some(Reading::Crest(key)), cx);
    }

    /// 左の一覧のカードをカード情報に出す。盤面のカードの選択は外し、読んでいないカードの行動を残さない。
    pub(super) fn read_listed(&mut self, card: &InfoCard, cx: &mut Context<Self>) {
        self.selection.selected = None;
        self.show_info(card, None, cx);
    }

    /// 利用者が対象・【モード】・【融合】の素材を選んでいる途中なら、その内容。
    fn choice(&self) -> Option<ChoiceView> {
        if !self.operable() {
            return None;
        }
        let session = self.session()?;
        let visibility = session.visibility(self.show_hidden);
        match self.cards().board(session, visibility).phase {
            PhaseView::Choosing { choice, .. } => Some(choice),
            _ => None,
        }
    }

    /// 選択をやめ、読んでいる印も消す。カード情報は、最後に読んだカードのまま残す。
    /// 対象などを選んでいる途中なら、プレイ・進化・【アクト】・【融合】を始める前の盤面へ戻す。
    pub fn cancel_selection(&mut self, cx: &mut Context<Self>) {
        if self.choice().is_none() {
            self.selection = SelectionState::default();
            self.changed_screen(cx);
            return;
        }
        let cancelled = self.direct(cx, |director, game| {
            director.operate(game, Match::cancel_choice)
        });
        if cancelled == Some(true) {
            self.selection = SelectionState::default();
            self.input("cancel");
            self.changed(cx);
        }
    }

    /// 盤面のクリックを処理する。操作を受けない間は何もしない。
    /// 対象の選択とカードの選択を行う。プレイと攻撃はドラッグだけで受ける。マリガン中は何もしない。
    /// 対応する手が無いとき、選んでいる途中なら選択をやめる。明るく残したリーダー・使うカード・選び終えたカードでは何もしない。
    /// それ以外で選べないカードなら、選んでいたカードを外す。空いた所なら、読んでいる印も消す。リーダーでは変えない。
    pub fn press_zone(&mut self, zone: Zone, cx: &mut Context<Self>) {
        let started = Instant::now();
        if !self.operable() || self.toggle_material(zone, cx) {
            return;
        }
        let cards = self.cards_arc();
        let Some(game) = self.game.as_ref() else {
            return;
        };
        let interaction = cards.interaction(game.session());
        if interaction.mulligan_seat().is_some() {
            return;
        }
        if let Some(action) = interaction.click(zone) {
            self.apply(action, "click", started, cx);
            return;
        }
        if zone.place == Place::Field {
            // 場の列の空きも、盤面の余白と同じに扱う。
            self.cancel_selection(cx);
            return;
        }
        if let Some(choice) = self.choice() {
            let kept = matches!(zone.place, Place::Leader)
                || choice.source == Some(zone)
                || choice.picked.contains(&zone);
            if !kept {
                self.cancel_selection(cx);
            }
            return;
        }
        let selectable = interaction.sources().contains(&zone);
        if selectable {
            // 選択中のカードをもう一度クリックしても解除しない。
            self.selection.selected = Some(zone);
        } else if zone.place != Place::Leader {
            // 下のパネルに、読んでいないカードの行動を残さない。
            self.selection.selected = None;
        }
        self.pending_input = Some(("select", "click", started));
        self.changed_screen(cx);
    }

    /// 盤面の【モード】の選択肢を選ぶ。もう選んでいれば外す。
    pub(super) fn press_mode(&mut self, index: usize, cx: &mut Context<Self>) {
        let started = Instant::now();
        let unpicked = self.operable()
            && self.direct(cx, |director, game| {
                director.operate(game, |game| game.unpick_mode(index))
            }) == Some(true);
        if unpicked {
            self.pending_input = Some(("other", "click", started));
            self.changed(cx);
        } else {
            self.press_legal(|button| button == GameButton::Mode(index), cx);
        }
    }

    /// 選んでいる途中の【融合】の素材。
    fn fusion(&self) -> Option<FusionPrompt> {
        let session = self.session().filter(|_| self.operable())?;
        self.selection.fusion_prompt(self.cards(), session)
    }

    /// `zone` が【融合】の素材の候補なら、選ぶか、選んでいれば外す。候補でなければ `false`。
    fn toggle_material(&mut self, zone: Zone, cx: &mut Context<Self>) -> bool {
        let Some(prompt) = self.fusion().filter(|prompt| prompt.offers(zone)) else {
            return false;
        };
        let Place::Hand(slot) = zone.place else {
            return false;
        };
        let mut picked = prompt.picked();
        match picked.iter().position(|&known| known == slot) {
            Some(at) => {
                picked.remove(at);
            }
            None => picked.push(slot),
        }
        self.selection.materials = Some(picked);
        self.input("select");
        self.changed_screen(cx);
        true
    }

    /// 選んだ素材で【融合】を決める。1枚も選んでいなければ何もしない。
    pub(super) fn decide_fusion(&mut self, cx: &mut Context<Self>) {
        let started = Instant::now();
        let Some(prompt) = self.fusion() else {
            return;
        };
        let picked = prompt.picked();
        let fused = self.direct(cx, |director, game| {
            director.operate(game, |game| game.fuse(&picked))
        });
        if fused == Some(true) {
            self.selection.clear();
            self.pending_input = Some(("other", "click", started));
            self.changed(cx);
        }
    }

    /// 選択したカードの行動一覧から指定された行動を適用する。
    pub fn press_action(&mut self, action: Action, cx: &mut Context<Self>) {
        if !self.operable() {
            return;
        }
        if let Some(prompt) = self.fusion() {
            match prompt.material_of(action) {
                Some(zone) => {
                    self.toggle_material(zone, cx);
                }
                None => self.decide_fusion(cx),
            }
            return;
        }
        self.apply(action, "click", Instant::now(), cx);
    }

    /// `from` のカードを `onto` にドロップする。対応する合法手がなければ何もしない。
    pub fn dropped(&mut self, from: Zone, onto: Zone, cx: &mut Context<Self>) {
        let started = Instant::now();
        self.selection.dragging = None;
        let action = self
            .session()
            .filter(|_| self.operable())
            .and_then(|session| self.cards().interaction(session).drop_action(from, onto));
        match action {
            Some(action) => self.apply(action, "drag", started, cx),
            None => self.changed_screen(cx),
        }
    }

    /// 行動一覧でホバーしている項目を更新する。
    pub fn hover_action(&mut self, action: Option<Action>, cx: &mut Context<Self>) {
        if self.selection.hovered != action {
            self.selection.hovered = action;
            self.changed_screen(cx);
        }
    }

    pub(super) fn drag_started(&mut self, from: Zone, cx: &mut Context<Self>) {
        self.selection.dragging = Some(from);
        self.selection.selected = None;
        self.metrics.borrow_mut().drag_started = Some(Instant::now());
        self.metrics.borrow_mut().drags.push(Vec::new());
        self.changed_screen(cx);
    }
}
