//! 記録の「詳細」で直す欄の状態と、保存。
//!
//! 名前とメモの入力欄は、編集を始めた記録の `RecordId` を持つ。保存はその記録へ書き、今選んでいる記録へは書かない。
//! 直すとすぐDBに保存し、成功したら一覧を読み直す。
//! 選ぶ欄の値は画面に持たずDBの値を描くので、保存に失敗しても戻す操作は要らない。

use std::ops::Range;
use std::time::Duration;

use cardsim_app::{
    DeckId, DeckVersionId, MatchKind, PlayerId, RecordEdit, RecordId, Seat, SeatPlayer, UserStore,
    edit_record, record_choices,
};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::{
    AppContext as _, Context, Entity, EntityInputHandler as _, Focusable as _, Subscription, Window,
};

use crate::RecordsView;
use crate::view::{Band, BandLine};

/// 入力を止めてからメモを保存するまでの時間。
const MEMO_SAVE_DELAY: Duration = Duration::from_millis(500);

/// 名前の入力欄。
pub(super) struct NameField {
    /// 編集を始めた記録。
    pub(super) record: RecordId,
    pub(super) input: Entity<InputState>,
    /// 最後にDBと一致していた名前。`None` なら名前なし。
    pub(super) original: Option<String>,
    /// 最後の `Change` で見た文字。変換のEscを見分ける。
    pub(super) last_value: String,
    pub(super) _events: Subscription,
}

/// メモの入力欄。
pub(super) struct MemoField {
    /// 編集を始めた記録。
    pub(super) record: RecordId,
    pub(super) input: Entity<TextareaState>,
    /// 最後にDBと一致していたメモ。
    pub(super) original: String,
    /// 最後に入力欄から読んだ確定した文字（変換中の範囲を除く）。ウィンドウの無い、アプリを終えるときに書く。
    pub(super) committed: String,
    /// 入力が止まってからの保存の世代。古い保存を捨てる。
    pub(super) generation: u64,
    pub(super) _events: Subscription,
}

/// タグを足す入力欄。記録を選び直すと作り直す。
pub(super) struct TagField {
    pub(super) record: RecordId,
    pub(super) input: Entity<InputState>,
    pub(super) _events: Subscription,
}

/// 新しいプレイヤーの名前の入力欄。
pub(super) struct NewPlayerField {
    pub(super) record: RecordId,
    pub(super) input: Entity<InputState>,
    pub(super) _events: Subscription,
}

/// プレイヤーの選択肢を選んだときの行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerPick {
    /// 決めない。
    None,
    /// 自分。
    SelfSeat,
    /// 知っている名前のプレイヤー。
    Player(PlayerId),
    /// 新しい名前を書く入力欄を開く。
    NewName,
}

impl RecordsView {
    /// 選んだ記録の入力欄を用意し、記録が替わったら作り直す。2件以上ならまとめて直す欄の入力欄を用意する。
    pub(super) fn ensure_detail_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_bulk_tag_field(window, cx);
        let Some(id) = self.one_selected() else {
            self.name_field = None;
            self.memo_field = None;
            self.tag_field = None;
            self.new_player_fields = [None, None];
            return;
        };
        if self
            .name_field
            .as_ref()
            .is_none_or(|field| field.record != id)
        {
            let name = self
                .library
                .records
                .iter()
                .find(|summary| summary.id == id)
                .and_then(|summary| summary.name.clone());
            let text = name.clone().unwrap_or_default();
            let placeholder = self.labels.record_name_placeholder();
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
            input.update(cx, |state, cx| state.set_value(text.clone(), window, cx));
            let events = cx.subscribe_in(&input, window, |this, input, event, window, cx| {
                this.name_event(input, event, window, cx);
            });
            self.name_field = Some(NameField {
                record: id,
                input,
                original: name,
                last_value: text,
                _events: events,
            });
        }
        if self
            .memo_field
            .as_ref()
            .is_none_or(|field| field.record != id)
        {
            let memo = self
                .library
                .records
                .iter()
                .find(|summary| summary.id == id)
                .map(|summary| summary.memo.clone())
                .unwrap_or_default();
            let input = cx.new(|cx| TextareaState::new(window, cx));
            input.update(cx, |state, cx| state.set_value(memo.clone(), window, cx));
            let events = cx.subscribe_in(&input, window, |this, input, event, window, cx| {
                this.memo_event(input, event, window, cx);
            });
            self.memo_field = Some(MemoField {
                record: id,
                input,
                committed: memo.clone(),
                original: memo,
                generation: 0,
                _events: events,
            });
        }
        if self
            .tag_field
            .as_ref()
            .is_none_or(|field| field.record != id)
        {
            let placeholder = self.labels.record_tag_add_placeholder();
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
            let events = cx.subscribe_in(&input, window, |this, input, event, window, cx| {
                this.tag_event(input, event, window, cx);
            });
            self.tag_field = Some(TagField {
                record: id,
                input,
                _events: events,
            });
        }
        for field in &mut self.new_player_fields {
            if field.as_ref().is_some_and(|field| field.record != id) {
                *field = None;
            }
        }
    }

    /// 読み直しでDBの値が変わっていたら、触っていない欄だけ値を替える。
    ///
    /// フォーカスのある欄と、書きかけの文字（最後に書けた値と違う文字）は替えない。
    pub(super) fn sync_detail_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.one_selected() else {
            return;
        };
        let summary = self.library.records.iter().find(|summary| summary.id == id);
        if let Some(field) = self.name_field.as_ref() {
            let value = field.input.read(cx).value().to_string();
            let focused = field.input.read(cx).focus_handle(cx).is_focused(window);
            let current = field.original.clone().unwrap_or_default();
            if !focused && value == current {
                let database = summary.and_then(|summary| summary.name.clone());
                let text = database.clone().unwrap_or_default();
                if database != field.original {
                    let input = field.input.clone();
                    input.update(cx, |state, cx| state.set_value(text.clone(), window, cx));
                    if let Some(field) = self.name_field.as_mut() {
                        field.original = database;
                        field.last_value = text;
                    }
                }
            }
        }
        if let Some(field) = self.memo_field.as_ref() {
            let value = field.input.read(cx).value().to_string();
            let focused = field.input.read(cx).focus_handle(cx).is_focused(window);
            if !focused && value == field.original {
                let database = summary
                    .map(|summary| summary.memo.clone())
                    .unwrap_or_default();
                if database != field.original {
                    let input = field.input.clone();
                    input.update(cx, |state, cx| {
                        state.set_value(database.clone(), window, cx);
                    });
                    if let Some(field) = self.memo_field.as_mut() {
                        field.committed = database.clone();
                        field.original = database;
                    }
                }
            }
        }
    }

    /// 書いている途中の名前とメモを、それぞれの記録へ保存する。
    pub fn commit_detail(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_name(cx);
        if let Some(field) = self.memo_field.as_ref() {
            // フォーカスが外れた通知は次の描画で届く。通知を待たずに画面に見えている文字を保存できるよう、先に変換を確定する。
            field
                .input
                .clone()
                .update(cx, |state, cx| state.unmark_text(window, cx));
            self.save_memo_now(window, cx);
        }
    }

    /// 書いている途中の名前を、その記録へ保存する。新しいプレイヤーの入力をやめる。
    ///
    /// メモは変換中の範囲を除くのに `window` が要るので、ここでは書かない。
    pub fn commit_name(&mut self, cx: &mut Context<Self>) {
        if self.name_field.is_some() {
            self.save_name_now(cx);
        }
        self.new_player_fields = [None, None];
    }

    /// 名前の入力欄。
    pub fn name_input(&self) -> Option<&Entity<InputState>> {
        self.name_field.as_ref().map(|field| &field.input)
    }

    /// メモの入力欄。
    pub fn memo_input(&self) -> Option<&Entity<TextareaState>> {
        self.memo_field.as_ref().map(|field| &field.input)
    }

    /// タグの入力欄。
    pub fn tag_input(&self) -> Option<&Entity<InputState>> {
        self.tag_field.as_ref().map(|field| &field.input)
    }

    /// 新しいプレイヤーの入力欄。
    pub fn new_player_input(&self, seat: usize) -> Option<&Entity<InputState>> {
        self.new_player_fields[seat]
            .as_ref()
            .map(|field| &field.input)
    }

    /// 選んだ記録の選択肢を、要るときに読む。2件以上を選んでいれば、記録で絞らずに全部のデッキとタグを読む。
    pub(super) fn ensure_choices(&mut self, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            self.choices = None;
            self.choices_key = None;
            return;
        }
        let selected = self.one_selected();
        if self.choices_key == Some((selected, self.list_revision)) {
            return;
        }
        let read = UserStore::open(&self.user_db).and_then(|store| {
            record_choices(
                &store,
                &cardsim_app::builtin_archetypes(),
                &self.library,
                selected,
            )
        });
        self.choices_key = Some((selected, self.list_revision));
        match read {
            Ok(choices) => self.choices = Some(choices),
            Err(error) => {
                self.choices = None;
                self.band = Some(Band {
                    lines: vec![BandLine::new(
                        self.labels.record_choices_unreadable(),
                        error,
                    )],
                });
            }
        }
        // 選択肢は表示データにも入る（まとめて直す欄のデッキ）。読んだ後に作り直す。
        self.changed_screen(cx);
    }

    /// 記録 `record` の、帯に出す呼び名。名前が無ければ「記録 #番号」。
    fn record_title(&self, record: RecordId) -> String {
        self.library
            .records
            .iter()
            .find(|summary| summary.id == record)
            .and_then(|summary| summary.name.clone())
            .unwrap_or_else(|| self.labels.record_title(&record.to_string()))
    }

    /// 保存に失敗した帯を出す。
    fn save_failed(&mut self, record: RecordId, error: String, cx: &mut Context<Self>) {
        let title = self.record_title(record);
        self.band = Some(Band {
            lines: vec![BandLine::new(
                self.labels.record_detail_save_failed(&title),
                error,
            )],
        });
        self.changed_screen(cx);
    }

    /// 欄を1つ直し、成功したら一覧を読み直す。
    fn apply_edit(&mut self, record: RecordId, edit: &RecordEdit, cx: &mut Context<Self>) -> bool {
        match edit_record(
            &self.user_db,
            &cardsim_app::builtin_archetypes(),
            record,
            edit,
        ) {
            Ok(()) => {
                self.band = None;
                self.refresh(cx);
                true
            }
            Err(error) => {
                self.save_failed(record, error, cx);
                false
            }
        }
    }

    /// 名前を保存する。前後の空白を落とし、空なら名前なしに戻す。
    ///
    /// 書けたら、ほかの画面にも知らせる。失敗したら書いた文字は消さずに残す。
    pub fn save_name_now(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(field) = self.name_field.as_ref() else {
            return true;
        };
        let record = field.record;
        let original = field.original.clone();
        let text = field.input.read(cx).value().to_string();
        let trimmed = text.trim();
        let name = (!trimmed.is_empty()).then(|| trimmed.to_string());
        if name == original {
            return true;
        }
        match edit_record(
            &self.user_db,
            &cardsim_app::builtin_archetypes(),
            record,
            &RecordEdit::Name(name.clone()),
        ) {
            Ok(()) => {
                if let Some(field) = self.name_field.as_mut() {
                    field.original = name.clone();
                }
                self.band = None;
                self.refresh(cx);
                self.record_names
                    .update(cx, |names, cx| names.rename(record, name, cx));
                true
            }
            Err(error) => {
                self.save_failed(record, error, cx);
                false
            }
        }
    }

    /// メモを保存する。変換中の範囲を除いた、確定した文字を書く。変わっていなければ書かない。
    pub fn save_memo_now(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(field) = self.memo_field.as_ref() else {
            return true;
        };
        let record = field.record;
        let original = field.original.clone();
        let input = field.input.clone();
        let (value, marked) = input.update(cx, |state, cx| {
            (
                state.value().to_string(),
                state.marked_text_range(window, cx),
            )
        });
        let text = committed_text(&value, marked);
        if let Some(field) = self.memo_field.as_mut() {
            field.committed = text.clone();
        }
        self.write_memo(record, &original, text, cx)
    }

    /// `MemoField::committed` に覚えた確定した文字を書く。アプリを終えるときのように、ウィンドウが無く変換中の範囲を読めない所で使う。
    pub fn save_memo_committed(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(field) = self.memo_field.as_ref() else {
            return true;
        };
        let (record, original, text) = (
            field.record,
            field.original.clone(),
            field.committed.clone(),
        );
        self.write_memo(record, &original, text, cx)
    }

    /// メモを書く。変わっていなければ書かない。
    fn write_memo(
        &mut self,
        record: RecordId,
        original: &str,
        text: String,
        cx: &mut Context<Self>,
    ) -> bool {
        if text == original {
            return true;
        }
        match edit_record(
            &self.user_db,
            &cardsim_app::builtin_archetypes(),
            record,
            &RecordEdit::Memo(text.clone()),
        ) {
            Ok(()) => {
                if let Some(field) = self.memo_field.as_mut() {
                    field.original = text;
                }
                self.band = None;
                self.refresh(cx);
                true
            }
            Err(error) => {
                self.save_failed(record, error, cx);
                false
            }
        }
    }

    /// 世代 `generation` のメモの保存。古い世代は書かない。
    fn save_memo_if(
        &mut self,
        record: RecordId,
        generation: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(field) = self.memo_field.as_ref() else {
            return;
        };
        if field.record != record || field.generation != generation {
            return;
        }
        self.save_memo_now(window, cx);
    }

    /// 対戦の種類を直す。
    pub fn select_kind(&mut self, kind: MatchKind, cx: &mut Context<Self>) {
        let Some(record) = self.one_selected() else {
            return;
        };
        if self.apply_edit(record, &RecordEdit::MatchKind(kind), cx) {
            self.ensure_choices(cx);
        }
    }

    /// 席のプレイヤーを選ぶ。
    pub fn select_player(
        &mut self,
        seat: Seat,
        pick: PlayerPick,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(record) = self.one_selected() else {
            return;
        };
        let player = match pick {
            PlayerPick::None => SeatPlayer::None,
            PlayerPick::SelfSeat => SeatPlayer::SelfSeat,
            PlayerPick::Player(id) => SeatPlayer::Player(id),
            PlayerPick::NewName => {
                self.begin_new_player(seat, window, cx);
                return;
            }
        };
        let applied = self.apply_edit(record, &RecordEdit::Player { seat, player }, cx);
        if applied {
            self.ensure_choices(cx);
        }
    }

    /// 新しいプレイヤーの名前の入力欄を開く。
    fn begin_new_player(&mut self, seat: Seat, window: &mut Window, cx: &mut Context<Self>) {
        let seat_index = seat.index();
        if self.new_player_fields[seat_index].is_some() {
            return;
        }
        let Some(record) = self.one_selected() else {
            return;
        };
        let placeholder = self.labels.record_new_player_placeholder();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        input.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        });
        let events = cx.subscribe_in(&input, window, move |this, input, event, window, cx| {
            this.new_player_event(seat, input, event, window, cx);
        });
        self.new_player_fields[seat_index] = Some(NewPlayerField {
            record,
            input,
            _events: events,
        });
        self.changed_screen(cx);
    }

    /// 新しいプレイヤーの入力を閉じる（取り消す）。
    pub fn cancel_new_player(&mut self, seat: Seat, window: &mut Window, cx: &mut Context<Self>) {
        let seat_index = seat.index();
        if self.new_player_fields[seat_index].take().is_some() {
            self.focus_list(window, cx);
            self.changed_screen(cx);
        }
    }

    /// 席のプレイヤーを書いた名前の人にして、入力を閉じる。書けなければ入力を開いたままにする。
    fn save_new_player(&mut self, seat: Seat, cx: &mut Context<Self>) -> bool {
        let seat_index = seat.index();
        let Some(field) = self.new_player_fields[seat_index].as_ref() else {
            return false;
        };
        let record = field.record;
        let name = field.input.read(cx).value().to_string();
        let player = SeatPlayer::Named(name);
        let saved = self.apply_edit(record, &RecordEdit::Player { seat, player }, cx);
        if saved {
            self.new_player_fields[seat_index] = None;
            self.ensure_choices(cx);
        }
        saved
    }

    /// 別のデッキを選ぶと、その席に最新版を割り当てる。同じデッキの別の版を選ぶには版の欄を使う。
    ///
    /// 欄を開いた直後に Enter を押すと今のデッキが選ばれるため、同じデッキなら版を更新しない。
    pub fn select_deck(&mut self, seat: Seat, deck: DeckId, cx: &mut Context<Self>) {
        let Some(record) = self.one_selected() else {
            return;
        };
        let bound = self
            .screen(cx)
            .detail
            .and_then(|detail| detail.seats[seat.index()].deck_id);
        if bound == Some(deck) {
            return;
        }
        let latest = self
            .choices
            .as_ref()
            .and_then(|choices| {
                choices
                    .deck_choices(seat.index())
                    .iter()
                    .find(|choice| choice.id == deck)
            })
            .and_then(cardsim_app::DeckChoice::latest);
        if self.apply_edit(
            record,
            &RecordEdit::DeckVersion {
                seat,
                version: latest,
            },
            cx,
        ) {
            self.ensure_choices(cx);
        }
    }

    /// 席のデッキの版を選ぶ。
    pub fn select_version(&mut self, seat: Seat, version: DeckVersionId, cx: &mut Context<Self>) {
        let Some(record) = self.one_selected() else {
            return;
        };
        if self.apply_edit(
            record,
            &RecordEdit::DeckVersion {
                seat,
                version: Some(version),
            },
            cx,
        ) {
            self.ensure_choices(cx);
        }
    }

    /// 選んだ記録にタグを足す。足せたら入力欄を空にする。
    pub fn add_tag(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(record) = self.one_selected() else {
            return false;
        };
        let tag = text.trim();
        if tag.is_empty() {
            return false;
        }
        let added = self.apply_edit(record, &RecordEdit::TagAdd(tag.to_string()), cx);
        if added {
            if let Some(field) = self.tag_field.as_ref() {
                let input = field.input.clone();
                input.update(cx, |state, cx| state.set_value("", window, cx));
            }
            self.ensure_choices(cx);
        }
        added
    }

    /// 選んだ記録からタグを外す。
    pub fn remove_tag(&mut self, tag: &str, cx: &mut Context<Self>) {
        let Some(record) = self.one_selected() else {
            return;
        };
        if self.apply_edit(record, &RecordEdit::TagRemove(tag.to_string()), cx) {
            self.ensure_choices(cx);
        }
    }

    /// 詳細の欄でEscを押した。
    ///
    /// 新しいプレイヤーの入力を開いていればやめ、名前の入力にフォーカスがあれば取り消す。
    /// 変換の途中のEscは入力欄が変換を確定してからここへ伝わるので、文字が変わっていれば編集を続ける。
    /// それ以外では、書きかけのメモを保存して一覧へフォーカスを戻す。
    pub fn escape_detail(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for index in 0..2 {
            let focused = self.new_player_fields[index]
                .as_ref()
                .is_some_and(|field| field.input.read(cx).focus_handle(cx).is_focused(window));
            if focused {
                let seat = if index == 0 {
                    Seat::First
                } else {
                    Seat::Second
                };
                self.cancel_new_player(seat, window, cx);
                return;
            }
        }
        if let Some(field) = self.name_field.as_ref() {
            let focused = field.input.read(cx).focus_handle(cx).is_focused(window);
            if focused {
                let value = field.input.read(cx).value().to_string();
                if value != field.last_value {
                    if let Some(field) = self.name_field.as_mut() {
                        field.last_value = value;
                    }
                    return;
                }
                self.cancel_name(window, cx);
                return;
            }
        }
        self.save_memo_now(window, cx);
        self.focus_list(window, cx);
    }

    /// 名前の入力欄の知らせ。
    ///
    /// 変換の途中でないEnterで確定して、一覧へフォーカスを戻す。書けなかったら欄に残す。
    fn name_event(
        &mut self,
        input: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => {
                let value = input.read(cx).value().to_string();
                if let Some(field) = self.name_field.as_mut() {
                    field.last_value = value;
                }
                self.changed_screen(cx);
            }
            InputEvent::PressEnter { .. } => {
                // 変換の途中のEnterは変換だけに使う。確定した後のEnterで保存する。
                if !input.read(cx).is_composing() && self.save_name_now(cx) {
                    self.focus_list(window, cx);
                }
            }
            InputEvent::Blur => {
                self.save_name_now(cx);
            }
            InputEvent::Focus => {}
        }
    }

    /// 名前の編集を取り消して、元の名前へ戻す。
    pub(super) fn cancel_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.name_field.as_ref() else {
            self.focus_list(window, cx);
            return;
        };
        let value = field.original.clone().unwrap_or_default();
        let input = field.input.clone();
        input.update(cx, |state, cx| state.set_value(value, window, cx));
        if let Some(field) = self.name_field.as_mut() {
            field.last_value = field.original.clone().unwrap_or_default();
        }
        self.focus_list(window, cx);
        self.changed_screen(cx);
    }

    /// メモの入力欄の知らせ。
    fn memo_event(
        &mut self,
        _input: &Entity<TextareaState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => {
                let Some(field) = self.memo_field.as_ref() else {
                    return;
                };
                let input = field.input.clone();
                let (value, marked) = input.update(cx, |state, cx| {
                    (
                        state.value().to_string(),
                        state.marked_text_range(window, cx),
                    )
                });
                let Some(field) = self.memo_field.as_mut() else {
                    return;
                };
                field.committed = committed_text(&value, marked);
                field.generation = field.generation.wrapping_add(1);
                let generation = field.generation;
                let record = field.record;
                cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor().timer(MEMO_SAVE_DELAY).await;
                    cx.update(|window, cx| {
                        this.update(cx, |this, cx| {
                            this.save_memo_if(record, generation, window, cx);
                        })
                        .ok();
                    })
                    .ok();
                })
                .detach();
                self.changed_screen(cx);
            }
            InputEvent::Blur => {
                self.save_memo_now(window, cx);
            }
            InputEvent::PressEnter { .. } | InputEvent::Focus => {}
        }
    }

    /// タグの入力欄の知らせ。
    ///
    /// 変換の途中でないEnterで足して、一覧へフォーカスを戻す。足せなかったら欄に残す。
    fn tag_event(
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
            if self.add_tag(&text, window, cx) {
                self.focus_list(window, cx);
            }
        }
    }

    /// 新しいプレイヤーの入力欄の知らせ。
    ///
    /// 変換の途中でないEnterで決めて、一覧へフォーカスを戻す。決められなかったら欄に残す。
    /// フォーカスが外れたらやめる。
    fn new_player_event(
        &mut self,
        seat: Seat,
        input: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::PressEnter { .. } => {
                if !input.read(cx).is_composing() && self.save_new_player(seat, cx) {
                    self.focus_list(window, cx);
                }
            }
            InputEvent::Blur => {
                let seat_index = seat.index();
                if self.new_player_fields[seat_index].take().is_some() {
                    self.changed_screen(cx);
                }
            }
            InputEvent::Change | InputEvent::Focus => {}
        }
    }

    /// 一覧へフォーカスを戻す。
    pub fn focus_list(&self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.table_focus(cx);
        if !focus.is_focused(window) {
            window.focus(&focus, cx);
        }
    }
}

/// 変換中の範囲を除いた、確定した文字。
///
/// `marked` は入力欄の値の中の、UTF-16の単位での変換中の範囲。`None` なら値の全体が確定している。
fn committed_text(value: &str, marked: Option<Range<usize>>) -> String {
    let Some(marked) = marked else {
        return value.to_string();
    };
    let start = byte_index(value, marked.start);
    let end = byte_index(value, marked.end);
    let (start, end) = (start.min(end), start.max(end));
    let mut committed = String::with_capacity(value.len());
    committed.push_str(&value[..start]);
    committed.push_str(&value[end..]);
    committed
}

/// UTF-16の位置 `position` を、`text` のバイトの位置に直す。
///
/// 変換中の範囲は入力欄が自分の値について返すので、文字の途中には落ちない。
/// 落ちたときは、その文字の後ろに丸める（サロゲートペアを割らない）。
fn byte_index(text: &str, position: usize) -> usize {
    let mut units = 0;
    for (index, character) in text.char_indices() {
        if units >= position {
            return index;
        }
        units += character.len_utf16();
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 絵文字の後ろにある変換中の範囲を、UTF-16の単位から正しく除く。
    #[test]
    fn the_composing_range_after_a_surrogate_pair_is_removed() {
        // 😀はUTF-16で2単位、にほんごは4単位。
        assert_eq!(committed_text("😀にほんご", Some(2..6)), "😀");
    }

    /// 変換中の範囲の中の絵文字も、1文字としてまとめて除く。
    #[test]
    fn the_composing_range_with_a_surrogate_pair_inside_is_removed() {
        // 「に」の後ろの😀は2単位なので、😀ほんごは1..6。
        assert_eq!(committed_text("に😀ほんご", Some(1..6)), "に");
    }

    /// 変換中でなければ、値の全体が確定している。
    #[test]
    fn the_whole_value_is_committed_when_nothing_is_marked() {
        assert_eq!(committed_text("前置きにほんご", None), "前置きにほんご");
        assert_eq!(
            committed_text("前置きにほんご", Some(3..3)),
            "前置きにほんご"
        );
    }

    /// 変換中の範囲より前の文字は、そのまま残る。
    #[test]
    fn the_text_before_the_composing_range_is_kept() {
        assert_eq!(committed_text("前置きにほんご", Some(3..7)), "前置き");
    }
}
