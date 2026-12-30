//! まとめて直す操作。2件以上を選んでいるときだけ働く。
//!
//! 1回の操作は `cardsim-app` の [`cardsim_app::edit_records`] に渡し、取引1つで全部を書く。
//! 直したら一覧を読み直す。欄の値は一覧の記録から作るので、画面は値を覚えない。

use cardsim_app::{BulkEdit, DeckChoice, DeckId, DeckVersionId, MatchKind, RecordId, edit_records};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{App, AppContext as _, Context, Entity, Subscription, Window};

use crate::view::{Band, BandLine, RecordsView};

/// まとめて直す欄でタグを足す入力欄。
pub(super) struct BulkTagField {
    pub(super) input: Entity<InputState>,
    pub(super) _events: Subscription,
}

impl RecordsView {
    /// 選んだ記録のID。並びはIDの昇順。
    pub(super) fn selected_ids(&self) -> Vec<RecordId> {
        self.selected.iter().copied().collect()
    }

    /// まとめて直す。成功したら一覧を読み直す。
    fn apply_bulk(&mut self, edit: &BulkEdit, cx: &mut Context<Self>) -> bool {
        let ids = self.selected_ids();
        if ids.len() < 2 {
            return false;
        }
        match edit_records(
            &self.user_db,
            &cardsim_app::builtin_archetypes(),
            &ids,
            edit,
        ) {
            Ok(()) => {
                self.band = None;
                self.refresh(cx);
                true
            }
            Err(error) => {
                let what = self.labels.record_bulk_save_failed(ids.len());
                self.band = Some(Band {
                    lines: vec![BandLine::new(what, error)],
                });
                self.changed_screen(cx);
                false
            }
        }
    }

    /// まとめて直す欄が出している対戦の種類。
    fn shown_kind(&self, cx: &App) -> Option<MatchKind> {
        self.screen(cx).bulk.and_then(|bulk| bulk.kind)
    }

    /// まとめて直す欄に表示する「自分」のデッキ。
    fn shown_deck(&self, cx: &App) -> Option<DeckId> {
        self.screen(cx).bulk.and_then(|bulk| bulk.deck)
    }

    /// まとめて直す欄が出している、自分のデッキの版。
    fn shown_version(&self, cx: &App) -> Option<DeckVersionId> {
        self.screen(cx).bulk.and_then(|bulk| bulk.version)
    }

    /// 選んだ記録すべての対戦の種類を変える。今と同じ種類なら書かない。
    pub fn select_bulk_kind(&mut self, kind: MatchKind, cx: &mut Context<Self>) {
        if self.shown_kind(cx) == Some(kind) {
            return;
        }
        self.apply_bulk(&BulkEdit::MatchKind(kind), cx);
    }

    /// 選んだ記録の「自分」の席に、選択したデッキの最新版を割り当てる。
    /// 表示中のデッキを選び直しても、記録ごとの版は変えない。版を揃えるには版の欄を使う。
    pub fn select_bulk_deck(&mut self, deck: DeckId, cx: &mut Context<Self>) {
        if self.shown_deck(cx) == Some(deck) {
            return;
        }
        let latest = self
            .choices
            .as_ref()
            .and_then(|choices| choices.deck(deck))
            .and_then(DeckChoice::latest);
        let Some(version) = latest else {
            return;
        };
        self.apply_bulk(&BulkEdit::SelfDeckVersion(Some(version)), cx);
    }

    /// 選んだ記録の「自分」の席のデッキの版を変える。今と同じ版なら書かない。
    pub fn select_bulk_version(&mut self, version: DeckVersionId, cx: &mut Context<Self>) {
        if self.shown_version(cx) == Some(version) {
            return;
        }
        self.apply_bulk(&BulkEdit::SelfDeckVersion(Some(version)), cx);
    }

    /// 選んだ記録すべてにタグを足す。足せたら入力欄を空にする。
    pub fn add_bulk_tag(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let tag = text.trim();
        if tag.is_empty() {
            return false;
        }
        if !self.apply_bulk(&BulkEdit::TagAdd(tag.to_string()), cx) {
            return false;
        }
        if let Some(field) = &self.bulk_tag_field {
            let input: Entity<InputState> = field.input.clone();
            input.update(cx, |state, cx| state.set_value("", window, cx));
        }
        true
    }

    /// 選んだ記録すべてからタグを外す。
    pub fn remove_bulk_tag(&mut self, tag: &str, cx: &mut Context<Self>) {
        self.apply_bulk(&BulkEdit::TagRemove(tag.to_string()), cx);
    }

    /// まとめて直す欄のタグの入力欄を用意する。2件以上を選んでいなければ捨てる。
    pub(super) fn ensure_bulk_tag_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.len() < 2 {
            self.bulk_tag_field = None;
            return;
        }
        if self.bulk_tag_field.is_some() {
            return;
        }
        let placeholder = self.labels.record_bulk_tag_placeholder();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let events = cx.subscribe_in(&input, window, |this, input, event, window, cx| {
            this.bulk_tag_event(input, event, window, cx);
        });
        self.bulk_tag_field = Some(BulkTagField {
            input,
            _events: events,
        });
    }

    /// まとめて直す欄の、タグを足す入力欄。
    pub fn bulk_tag_input(&self) -> Option<&Entity<InputState>> {
        self.bulk_tag_field.as_ref().map(|field| &field.input)
    }

    /// まとめて直す欄のタグの入力欄の知らせ。
    ///
    /// 変換の途中でないEnterで足して、一覧へフォーカスを戻す。足せなかったら欄に残す。
    fn bulk_tag_event(
        &mut self,
        input: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let InputEvent::PressEnter { .. } = event {
            if input.read(cx).is_composing() {
                return;
            }
            let text = input.read(cx).value().to_string();
            if self.add_bulk_tag(&text, window, cx) {
                self.focus_list(window, cx);
            }
        }
    }
}
