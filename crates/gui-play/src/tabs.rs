//! 対局検証のタブの並び。開いた記録と対局を1つずつタブに持ち、前のタブだけを描く。
//!
//! 対局の状態はタブの中の [`PlayView`] が持ち、この画面はタブの並びだけを持つ。
//! 枠に渡す題名・メニュー・ステータスバーは前のタブのものを取り次ぐ。
//! タブの `cx.notify()` は自分にも届けて、後ろのタブの保存していない印を描き直す。
//!
//! タブの名前は利用者が付けられる。タブの並びは `Play` のキーコンテキストの外に置き、名前の入力欄に対局検証のキーが効かないようにする。

use std::rc::Rc;

use cardsim_app::{Labels, MenuName, Notice, StoredDeck};
use cardsim_gui_frame::{MenuItem, NAV_W, Request, ScreenMenus, Shared};
use cardsim_gui_parts::palette;
use cardsim_gui_parts::tabs::{TabBarInput, TabClick, TabId, TabItem, TabSet, tab_bar};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, KeyDownEvent, PromptButton,
    PromptLevel, Render, ScrollHandle, Subscription, Window, div,
};

use crate::ids;
use crate::view::PlayView;
use crate::{Gap, PlayOptions};

/// 前に出したタブを、横にスクロールして見える所まで動かすフレーム数。
/// 最初のフレームで頼んだスクロールは捨てられるので、数フレームのあいだ頼み直す。
const FOLLOW_FRAMES: u8 = 3;

/// 名前を編集しているタブ。
struct Editing {
    /// 編集しているタブ。
    tab: TabId,
    /// 名前の入力欄。
    input: Entity<InputState>,
    /// 編集を始めたときの名前。変えずに終えたら、名前を付けたことにしない。
    original: String,
    /// 最後に `InputEvent::Change` で見た入力欄の文字。
    /// 変換の途中のEscは、入力欄が変換を確定してから画面へ伝わる。
    /// 文字が変わっていれば変換のEsc、変わっていなければ画面のEscと見分ける。
    last_value: String,
    /// 入力欄の出来事（決定・取り消し・変化）。
    _events: Subscription,
}

/// 対局検証の画面。
pub struct PlayTabs {
    tabs: TabSet<Entity<PlayView>>,
    shared: Shared,
    /// 起動時に読み込んだデッキの一覧。DBが無いときは新しいタブでもこの一覧を使う。
    decks: Vec<StoredDeck>,
    /// 手と手の間。全タブで共通。
    gap: Gap,
    labels: Labels,
    tab_scroll: ScrollHandle,
    /// 前に出したタブを横スクロールで見える所まで動かす残りのフレーム数。
    follow: u8,
    /// 閉じてよいかを聞いているタブ。答えを待つ間は、ほかの問いを出さない。
    asking: Option<TabId>,
    /// タブの `cx.notify()` を中継する見張り。
    observed: Vec<(TabId, Subscription)>,
    /// 名前を編集しているタブ。同時に1つだけ。
    editing: Option<Editing>,
    /// 直前に押したタブ。2回のクリックが同じタブの上だったときだけ編集を始める。
    last_click: Option<TabId>,
    /// 次に付ける「新しい対局」の番号。
    next_number: usize,
}

impl PlayTabs {
    pub fn new(shared: Shared, options: PlayOptions, cx: &mut Context<Self>) -> Self {
        let labels = shared.labels;
        let decks = options.decks.clone();
        let gap = options.gap;
        let record_tab = options
            .initial_match
            .as_ref()
            .is_some_and(|game| game.session().is_read_only());
        let number = usize::from(!record_tab);
        let view = new_view(&shared, &decks, options, number, cx);
        let mut this = Self {
            tabs: TabSet::new(view.clone()),
            shared,
            decks,
            gap,
            labels,
            tab_scroll: ScrollHandle::new(),
            follow: 0,
            asking: None,
            observed: Vec::new(),
            editing: None,
            last_click: None,
            next_number: if record_tab { 1 } else { 2 },
        };
        this.watch(this.tabs.front_id(), &view, cx);
        this
    }

    /// 前に出ているタブ。
    pub fn front_view(&self) -> &Entity<PlayView> {
        self.tabs.front()
    }

    /// タブの数。
    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    /// 名前を編集している入力欄。編集していなければ `None`。
    pub fn editing_input(&self) -> Option<Entity<InputState>> {
        self.editing.as_ref().map(|editing| editing.input.clone())
    }

    /// 並びの `index` 番目のタブの中身。
    pub fn tab_view(&self, index: usize) -> Option<&Entity<PlayView>> {
        self.tabs.iter().nth(index).map(|(_, view)| view)
    }

    /// タブの `cx.notify()` を自分にも届ける。
    fn watch(&mut self, id: TabId, view: &Entity<PlayView>, cx: &mut Context<Self>) {
        let subscription = cx.observe(view, |_, _, cx| cx.notify());
        self.observed.push((id, subscription));
    }

    /// 次に付ける「新しい対局」の番号。
    fn take_number(&mut self) -> usize {
        let number = self.next_number;
        self.next_number += 1;
        number
    }

    /// タブの名前。編集しているタブは入力欄の文字を返す。
    /// それ以外は利用者が付けた名前、DBの記録なら「無題」、ファイルから開いた記録ならファイル名、残りは「新しい対局 (番号)」。
    fn tab_name(&self, id: TabId, view: &PlayView, cx: &App) -> String {
        if let Some(editing) = &self.editing
            && editing.tab == id
        {
            return editing.input.read(cx).value().to_string();
        }
        if let Some(name) = view.name() {
            return name.to_string();
        }
        if view.game().is_some_and(|game| game.record().is_some()) {
            return self.labels.untitled().to_string();
        }
        if let Some(file_name) = view.record_file_name() {
            return file_name.to_string();
        }
        self.labels.new_game_tab_name(view.number())
    }

    /// `index` 番目のタブにマウスを乗せたときの説明。
    pub fn tab_tooltip(&self, index: usize, cx: &App) -> Option<String> {
        let (id, view) = self.tabs.iter().nth(index)?;
        self.tab_tooltip_of(id, view.read(cx), cx)
    }

    /// タブにマウスを乗せたときの説明。名前の下にデッキの組み合わせ、DBの記録にはさらに対局の日時を出す。
    /// 始める前の画面は名前だけ。編集しているタブには説明を出さない。
    fn tab_tooltip_of(&self, id: TabId, view: &PlayView, cx: &App) -> Option<String> {
        if self
            .editing
            .as_ref()
            .is_some_and(|editing| editing.tab == id)
        {
            return None;
        }
        let mut text = self.tab_name(id, view, cx);
        if !view.is_setup()
            && let Some(titles) = view.deck_titles()
        {
            text.push('\n');
            text.push_str(&self.labels.deck_matchup(&titles));
        }
        if let Some(time) = view.record_time() {
            text.push('\n');
            text.push_str(&self.labels.time_text(&time));
        }
        Some(text)
    }

    /// キーボードのフォーカスを前のタブへ移す。
    fn focus_front(&self, window: &mut Window, cx: &mut App) {
        let focus = self.tabs.front().read(cx).focus.clone();
        window.focus(&focus, cx);
    }

    /// 前のタブを `id` にする。無い番号なら偽。
    fn select_tab(&mut self, id: TabId, cx: &mut Context<Self>) -> bool {
        let previous = self.tabs.front_id();
        if !self.tabs.select(id) {
            return false;
        }
        self.front_changed(previous, cx);
        true
    }

    /// タブの並びの前が変わった後に、タブの前後を伝え直す。
    fn front_changed(&mut self, previous: TabId, cx: &mut Context<Self>) {
        let front = self.tabs.front_id();
        if previous != front
            && let Some(view) = self.tabs.get(previous)
        {
            view.update(cx, |view, cx| view.set_tab_in_front(false, cx));
        }
        let view = self.tabs.front().clone();
        view.update(cx, |view, cx| view.set_tab_in_front(true, cx));
        self.follow = FOLLOW_FRAMES;
        cx.notify();
    }

    /// 前のタブを `id` にして、キーボードのフォーカスもそこへ移す。
    fn activate(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.is_some() {
            self.finish_edit(true, window, cx);
        }
        if self.select_tab(id, cx) {
            self.focus_front(window, cx);
        }
    }

    /// タブを押した。同じタブの名前の上で2回続けて押されたときだけ、名前の編集を始める。
    fn clicked(&mut self, click: &TabClick, window: &mut Window, cx: &mut Context<Self>) {
        let same = self.last_click == Some(click.id);
        self.last_click = Some(click.id);
        if same && click.click_count >= 2 {
            self.last_click = None;
            self.begin_edit(click.id, window, cx);
        } else {
            self.activate(click.id, window, cx);
        }
    }

    /// 右隣のタブへ移る。末尾では先頭へ回る。
    fn next_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_edit(true, window, cx);
        let previous = self.tabs.front_id();
        let _ = self.tabs.next();
        self.front_changed(previous, cx);
        self.focus_front(window, cx);
    }

    /// 左隣のタブへ移る。先頭では末尾へ回る。
    fn previous_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_edit(true, window, cx);
        let previous = self.tabs.front_id();
        let _ = self.tabs.previous();
        self.front_changed(previous, cx);
        self.focus_front(window, cx);
    }

    /// 新しい対局のタブを足す。前のタブが始める前の画面なら何もしない。
    fn new_game(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.last_click = None;
        self.finish_edit(true, window, cx);
        let front = self.tabs.front().clone();
        if front.read(cx).is_setup() {
            return;
        }
        let number = self.take_number();
        let view = new_view(
            &self.shared,
            &self.decks,
            setup_options(self.gap),
            number,
            cx,
        );
        let previous = self.tabs.front_id();
        let id = self.tabs.add(view.clone());
        self.watch(id, &view, cx);
        self.front_changed(previous, cx);
        self.focus_front(window, cx);
    }

    /// 前のタブを閉じる。
    fn close_front(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.tabs.front_id();
        self.close_tab(id, window, cx);
    }

    /// タブを閉じる。保存していない変化があれば、先に聞く。
    ///
    /// 問いを待つ間は、保存していない変化のあるタブを閉じようとしても何もしない。変化の無いタブは閉じてよい。
    /// 名前を編集しているなら、閉じる前に名前を決定する。
    fn close_tab(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        if !self.tabs.contains(id) {
            return;
        }
        self.last_click = None;
        self.finish_edit(true, window, cx);
        let Some(view) = self.tabs.get(id).cloned() else {
            return;
        };
        if view.read(cx).has_unsaved_changes() {
            if self.asking.is_some() {
                return;
            }
            // 何を閉じるのかが見えるよう、聞く前にそのタブを前に出す。
            self.activate(id, window, cx);
            self.ask_close(id, window, cx);
        } else {
            // 問わないタブは、前を動かさずに閉じる。
            self.remove(id, cx);
            self.focus_front(window, cx);
        }
    }

    /// 閉じてよいかを聞く。ボタンは「保存して閉じる」「保存せずに閉じる」「キャンセル」の順。
    fn ask_close(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        self.asking = Some(id);
        let labels = self.labels;
        let front = self.tabs.front_id();
        let detail = self.tab_name(front, self.tabs.front().read(cx), cx);
        let answers = [
            PromptButton::new(labels.prompt_save_and_close()),
            PromptButton::new(labels.prompt_close_without_saving()),
            PromptButton::cancel(labels.prompt_cancel()),
        ];
        let receiver = window.prompt(
            PromptLevel::Warning,
            labels.prompt_close_tab(),
            Some(&detail),
            &answers,
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let answer = receiver.await.ok();
            cx.update(|window, cx| {
                this.update(cx, |tabs, cx| tabs.close_answered(id, answer, window, cx))
                    .ok();
            })
            .ok();
        })
        .detach();
    }

    /// 閉じてよいかの答え。保存して閉じるときは、保存できたときだけ閉じる。
    fn close_answered(
        &mut self,
        id: TabId,
        answer: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.asking = None;
        // 答えを待つ間に並びが変わってもよいように、閉じるタブは番号で覚えている。
        let Some(view) = self.tabs.get(id).cloned() else {
            return;
        };
        match answer {
            Some(0) => {
                view.update(cx, PlayView::save);
                if view.read(cx).has_unsaved_changes() {
                    // 保存に失敗した。閉じず、理由は保存の失敗と同じ所に出す。
                    cx.notify();
                    return;
                }
                self.remove(id, cx);
            }
            Some(1) => self.remove(id, cx),
            _ => return,
        }
        self.focus_front(window, cx);
    }

    /// タブを並びから取り除く。最後の1つなら、始める前の画面に戻して残す。
    ///
    /// 最後のタブが始める前の画面なら、番号を変えずに中身だけ戻す。
    /// 対局と記録なら、次の番号を付けた始める前の画面に置き換える。
    fn remove(&mut self, id: TabId, cx: &mut Context<Self>) {
        let previous = self.tabs.front_id();
        if self.tabs.len() == 1 {
            let view = self.tabs.front().clone();
            if view.read(cx).is_setup() {
                view.update(cx, PlayView::reset);
                self.tabs.close(id, Some(view));
            } else {
                let number = self.take_number();
                let options = setup_options(self.gap);
                let setup = new_view(&self.shared, &self.decks, options, number, cx);
                self.observed.retain(|(tab, _)| *tab != id);
                self.watch(id, &setup, cx);
                self.tabs.close(id, Some(setup));
            }
        } else {
            self.tabs.close(id, None);
            self.observed.retain(|(tab, _)| *tab != id);
        }
        self.front_changed(previous, cx);
    }

    /// 前のタブの位置（並びの順）。
    fn front_index(&self) -> usize {
        self.tabs.position(self.tabs.front_id()).unwrap_or(0)
    }

    /// 名前の編集を始める。編集するのは前のタブだけなので、そのタブを先に前に出す。
    fn begin_edit(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .editing
            .as_ref()
            .is_some_and(|editing| editing.tab == id)
        {
            return;
        }
        if self.editing.is_some() {
            self.finish_edit(true, window, cx);
        }
        let previous = self.tabs.front_id();
        if !self.tabs.select(id) {
            return;
        }
        let Some(view) = self.tabs.get(id).cloned() else {
            return;
        };
        self.front_changed(previous, cx);
        let name = self.tab_name(id, view.read(cx), cx);
        let input = cx.new(|cx| InputState::new(window, cx));
        input.update(cx, |state, cx| {
            state.set_value(name.clone(), window, cx);
            state.focus(window, cx);
            state.select_all(window, cx);
        });
        let events = cx.subscribe_in(
            &input,
            window,
            |this, input, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => {
                    // 変換の途中のEnterは変換だけに使う。確定した後のEnterで終わる。
                    if !input.read(cx).is_composing() {
                        this.finish_edit(true, window, cx);
                    }
                }
                InputEvent::Blur => this.finish_edit_after_blur(window, cx),
                InputEvent::Change => {
                    if let Some(editing) = this.editing.as_mut() {
                        editing.last_value = input.read(cx).value().to_string();
                    }
                    this.follow = FOLLOW_FRAMES;
                    cx.notify();
                }
                InputEvent::Focus => {}
            },
        );
        self.editing = Some(Editing {
            tab: id,
            input,
            original: name.clone(),
            last_value: name,
            _events: events,
        });
        self.follow = FOLLOW_FRAMES;
        cx.notify();
    }

    /// 名前の編集を終える。`commit` が偽なら取り消す。
    ///
    /// 編集の状態を先に取り出してから決定か取り消しをし、最後にフォーカスを前のタブへ戻す。
    /// 逆にすると、フォーカスの移動で届く `Blur` が取り消した名前を入れてしまう。
    fn finish_edit(&mut self, commit: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editing) = self.editing.take() else {
            return;
        };
        if commit {
            self.apply_edit(&editing, cx);
        }
        self.focus_front(window, cx);
        cx.notify();
    }

    /// フォーカスが入力欄から外れたので、決定で終える。
    ///
    /// ほかの所（開いたメニュー、移った先の画面）がフォーカスを取った後に届くので、取り返さない。
    /// 行き先が無いとき（ウィンドウが後ろへ回ったときなど）だけ、前のタブへ戻す。
    fn finish_edit_after_blur(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editing) = self.editing.take() else {
            return;
        };
        self.apply_edit(&editing, cx);
        let left = editing.input.read(cx).focus_handle(cx);
        if window.focused(cx).is_none_or(|focused| focused == left) {
            self.focus_front(window, cx);
        }
        cx.notify();
    }

    /// 取り出した編集の文字を、そのタブの名前にする。
    ///
    /// 前後の空白を落とし、空なら名前を消す。編集を始めたときの文字のままなら、名前を付けたことにしない。
    fn apply_edit(&mut self, editing: &Editing, cx: &mut Context<Self>) {
        let text = editing.input.read(cx).value().to_string();
        let trimmed = text.trim();
        if trimmed != editing.original.trim() {
            let name = (!trimmed.is_empty()).then(|| trimmed.to_string());
            if let Some(view) = self.tabs.get(editing.tab).cloned() {
                view.update(cx, |view, cx| view.rename_to(name, cx));
            }
        }
    }

    /// `gui-ctl state` の `tabs`。タブごとの名前・保存していないか・前にあるか・編集しているか。
    #[cfg(feature = "control")]
    fn tab_state(&self, cx: &App) -> serde_json::Value {
        let tabs: Vec<serde_json::Value> = self
            .tabs
            .iter()
            .map(|(id, view)| {
                let view = view.read(cx);
                serde_json::json!({
                    "name": self.tab_name(id, view, cx),
                    "unsaved": view.has_unsaved_changes(),
                    "front": id == self.tabs.front_id(),
                    "editing": self.editing.as_ref().is_some_and(|editing| editing.tab == id),
                })
            })
            .collect();
        serde_json::Value::Array(tabs)
    }

    /// タブの並びの入力。
    fn tab_input(&self, cx: &Context<Self>) -> TabBarInput {
        TabBarInput {
            select: Rc::new(cx.listener(|this, click: &TabClick, window, cx| {
                this.clicked(click, window, cx);
            })),
            close: Rc::new(cx.listener(|this, id: &TabId, window, cx| {
                this.close_tab(*id, window, cx);
            })),
            add: Rc::new(cx.listener(|this, (): &(), window, cx| {
                this.new_game(window, cx);
            })),
            editing: self.editing.as_ref().map(|editing| editing.input.clone()),
            end_editing: Rc::new(cx.listener(|this, (): &(), window, cx| {
                this.finish_edit(true, window, cx);
            })),
            close_label: self.labels.tab_close().to_string(),
            add_label: self.labels.new_game().to_string(),
        }
    }
}

impl Focusable for PlayTabs {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.tabs.front().read(cx).focus.clone()
    }
}

/// 新しいタブでは保存した対局設定を使う。デッキの一覧は [`new_view`] が渡す。
fn setup_options(gap: Gap) -> PlayOptions {
    PlayOptions {
        decks: Vec::new(),
        new_game: None,
        seed: None,
        gap,
        initial_match: None,
        show_hidden: false,
        record_file_name: None,
        name: None,
    }
}

/// タブを1つ作る。`decks` は起動のときに読んだ一覧で、`options` の一覧を上書きする。
fn new_view(
    shared: &Shared,
    decks: &[StoredDeck],
    options: PlayOptions,
    number: usize,
    cx: &mut Context<PlayTabs>,
) -> Entity<PlayView> {
    let options = PlayOptions {
        decks: decks.to_vec(),
        ..options
    };
    let shared = shared.clone();
    cx.new(|cx| PlayView::new(shared, options, number, cx))
}

impl Render for PlayTabs {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = palette::current(cx);
        if self.follow > 0 && self.tabs.len() > 1 {
            self.follow -= 1;
            self.tab_scroll.scroll_to_item(self.front_index());
            cx.on_next_frame(window, |_, _, cx| cx.notify());
        }
        let front_id = self.tabs.front_id();
        let items: Vec<TabItem> = self
            .tabs
            .iter()
            .map(|(id, view)| {
                let view = view.read(cx);
                TabItem {
                    id,
                    name: self.tab_name(id, view, cx),
                    unsaved: view.has_unsaved_changes(),
                    closable: true,
                    selected: id == front_id,
                    editing: self
                        .editing
                        .as_ref()
                        .is_some_and(|editing| editing.tab == id),
                    tooltip: self.tab_tooltip_of(id, view, cx),
                }
            })
            .collect();
        let available = window.viewport_size().width.as_f32() - NAV_W;
        let input = self.tab_input(cx);
        let front = self.tabs.front().clone();
        div()
            .id(ids::PLAY_TABS)
            .on_action(cx.listener(|_, _: &crate::NewGame, window, cx| {
                // 前のタブのボタンから届いた action は、そのタブを更新している途中に来る。
                // タブの並びが前のタブを読めるよう、更新を終えてから足す。
                cx.defer_in(window, PlayTabs::new_game);
            }))
            .on_action(cx.listener(|this, _: &crate::CloseTab, window, cx| {
                this.close_front(window, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::NextTab, window, cx| {
                this.next_tab(window, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::PreviousTab, window, cx| {
                this.previous_tab(window, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::RenameTab, window, cx| {
                // メニューは閉じるときにフォーカスを前のタブへ戻す。戻った後に編集を始める。
                let id = this.tabs.front_id();
                cx.defer_in(window, move |this, window, cx| {
                    this.begin_edit(id, window, cx);
                });
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key != "escape" {
                    return;
                }
                let Some(editing) = this.editing.as_mut() else {
                    return;
                };
                // 変換の途中のEscは、入力欄が変換を確定してからここへ伝わる。
                // 入力欄の文字が変わっていれば変換のEscなので、編集は終えない。
                let value = editing.input.read(cx).value().to_string();
                if value != editing.last_value {
                    editing.last_value = value;
                    return;
                }
                this.finish_edit(false, window, cx);
                cx.stop_propagation();
            }))
            .size_full()
            .flex()
            .flex_col()
            .child(tab_bar(
                palette,
                ids::TAB_PREFIX,
                available,
                &self.tab_scroll,
                &items,
                &input,
                window,
            ))
            .child(div().flex_1().min_h_0().child(front))
    }
}

impl cardsim_gui_frame::Screen for PlayTabs {
    const NAME: cardsim_app::ScreenName = cardsim_app::ScreenName::Play;

    fn title_detail(&self, cx: &App) -> Option<String> {
        // 題名に足す語は、記録と対局ではタブの名前と同じ。始める前の画面では無し。
        let view = self.tabs.front().read(cx);
        (!view.is_setup()).then(|| self.tab_name(self.tabs.front_id(), view, cx))
    }

    fn menus(&self, cx: &App) -> ScreenMenus {
        let mut menus = self.tabs.front().read(cx).menus();
        menus
            .file
            .push(MenuItem::action(self.labels.tab_close(), crate::CloseTab));
        if let Some((MenuName::Game, items)) = &mut menus.own {
            let at = items.len().min(1);
            items.insert(
                at,
                MenuItem::action(self.labels.menu_rename(), crate::RenameTab),
            );
        }
        menus
    }

    fn status(&self, cx: &App) -> Option<AnyElement> {
        self.tabs.front().read(cx).status(cx)
    }

    fn unsaved_count(&self, cx: &App) -> usize {
        self.tabs
            .iter()
            .filter(|(_, view)| view.read(cx).has_unsaved_changes())
            .count()
    }

    fn accept(&mut self, request: Request, cx: &mut Context<Self>) -> Result<(), Notice> {
        let Request::OpenMatch { game, name } = request;
        // 名前を編集中なら、届いた記録を開く前に名前を決定する。
        if self.editing.is_some() {
            self.finish_edit_without_window(cx);
        }
        // 同じ記録を見るだけのタブがあれば、届いた対局を捨ててそのタブを前に出す。
        let duplicate = game.record().and_then(|record| {
            self.tabs
                .iter()
                .find(|(_, view)| view.read(cx).opened_record() == Some(record))
                .map(|(id, _)| id)
        });
        if let Some(id) = duplicate {
            self.select_tab(id, cx);
            return Ok(());
        }
        let front = self.tabs.front().clone();
        if front.read(cx).is_setup() {
            // 始める前の画面のタブは、そのまま記録のタブになる。
            front.update(cx, |view, cx| {
                view.open_record(game, name, cx);
            });
            self.follow = FOLLOW_FRAMES;
            cx.notify();
            return Ok(());
        }
        let view = new_view(
            &self.shared,
            &self.decks,
            PlayOptions {
                initial_match: Some(game),
                record_file_name: None,
                name,
                ..setup_options(self.gap)
            },
            0,
            cx,
        );
        let previous = self.tabs.front_id();
        let id = self.tabs.add(view.clone());
        self.watch(id, &view, cx);
        self.front_changed(previous, cx);
        Ok(())
    }
}

impl PlayTabs {
    /// `Window` を受け取らない所（枠から届いた頼み）で、編集を決定で終える。フォーカスは枠が移す。
    fn finish_edit_without_window(&mut self, cx: &mut Context<Self>) {
        let Some(editing) = self.editing.take() else {
            return;
        };
        self.apply_edit(&editing, cx);
        cx.notify();
    }
}

#[cfg(feature = "control")]
impl cardsim_gui_frame::control::Controlled for PlayTabs {
    fn state(&self, cx: &App) -> serde_json::Value {
        let mut state =
            cardsim_gui_frame::control::Controlled::state(self.tabs.front().read(cx), cx);
        if let serde_json::Value::Object(map) = &mut state {
            map.insert("tabs".into(), self.tab_state(cx));
        }
        state
    }

    fn set_drag_frames(&mut self, on: bool, cx: &mut Context<Self>) {
        let front = self.tabs.front().clone();
        front.update(cx, |view, cx| {
            cardsim_gui_frame::control::Controlled::set_drag_frames(view, on, cx);
        });
    }

    fn input(&self, id: &str, _cx: &App) -> Option<gpui_kit::component::input::AnyInputState> {
        if id != ids::TAB_EDIT {
            return None;
        }
        self.editing
            .as_ref()
            .map(|editing| gpui_kit::component::input::AnyInputState::Input(editing.input.clone()))
    }
}
