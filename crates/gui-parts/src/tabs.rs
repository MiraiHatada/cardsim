//! 画面のタブの並び。タブの状態と、並びを描く部品。
//!
//! タブはすき間なく並べ、縦の線で区切る。前のタブは上の端に色の線を重ね、下の線を出さずにツールバーとつなげる。
//! 保存していないタブは閉じる印の場所に丸を出し、マウスがタブのどこかに乗ると×に替える。
//! 名前を編集している間は、そのタブの名前の場所が入力欄になる。

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Entity, IntoElement, MouseButton, ParentElement, Role, ScrollHandle,
    TestSupportExt as _, Window, div, px, svg,
};

use crate::palette::Palette;
use crate::widgets::{Handler, labelled, with_tooltip};

/// タブの並びの高さ。
pub const TAB_H: f32 = 30.;

/// タブの幅の下限。
const TAB_MIN: f32 = 90.;

/// 名前に合わせたタブの幅の範囲。
const TAB_NAME_MIN: f32 = 120.;
const TAB_NAME_MAX: f32 = 220.;

/// 名前を編集しているタブの幅の上限。
const TAB_EDIT_MAX: f32 = 360.;

/// タブの名前の文字の大きさ。
const TAB_TEXT: f32 = 12.;

/// タブの左の余白。名前の1文字目はここから始まる。
const TAB_PAD_LEFT: f32 = 12.;

/// タブの右の余白。
const TAB_PAD_RIGHT: f32 = 6.;

/// 名前と印の間。
const MARK_GAP: f32 = 6.;

/// 閉じる印の枠の大きさと角の丸み。
const MARK_W: f32 = 18.;
const MARK_RADIUS: f32 = 3.;

/// 印の絵の大きさ。丸と×で同じにする。
const MARK_ICON: f32 = 12.;

/// 足すボタンの幅と高さ、絵の大きさ。
const ADD_W: f32 = 30.;
const ADD_H: f32 = 29.;
const ADD_ICON: f32 = 12.;

/// 名前を編集しているタブの、左右の余白。
const EDIT_PAD: f32 = 6.;

/// 編集しているタブの入力欄の、内側の左右の余白と枠の太さ。
const EDIT_INPUT_PAD: f32 = 5.;
const EDIT_INPUT_BORDER: f32 = 1.;

/// 入力欄がカーソルの右に残す幅。文字の右がこれより狭くなると、`Input` は文字を左へ流す。
const EDIT_CARET_ROOM: f32 = 10.;

/// 入力欄の高さ。
const EDIT_INPUT_H: f32 = 20.;

/// 前のタブの上の端に重ねる線の太さ。
const ACCENT_H: f32 = 2.;

/// タブの右の縦線と、後ろのタブの下の線の太さ。
const TAB_BORDER: f32 = 1.;

/// ×の絵。24×24の升目の (12,12) が中心。
const TAB_CLOSE_SVG: &str = r#"<svg viewBox="0 0 24 24"><path d="M4.5 4.5 19.5 19.5M19.5 4.5 4.5 19.5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/></svg>"#;

/// 丸の絵。×と同じ升目・同じ大きさで描く。
const TAB_UNSAVED_SVG: &str =
    r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="6" fill="currentColor"/></svg>"#;

/// ＋の絵。24×24の升目の (12,12) が中心。
const TAB_ADD_SVG: &str = r#"<svg viewBox="0 0 24 24"><path d="M12 3V21M3 12H21" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/></svg>"#;

/// タブに付く番号。足した順に増え、閉じても使い回さない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TabId(u64);

impl TabId {
    /// 文字列のIDを作るための数値。
    #[must_use]
    pub fn raw(self) -> u64 {
        self.0
    }
}

/// タブの並びと、前にあるタブ。
///
/// タブは足したときに付く [`TabId`] で指す。番号は使い回さない。
/// 空にはできない。
#[derive(Debug)]
pub struct TabSet<T> {
    /// 並びの順（足した順）。
    tabs: Vec<(TabId, T)>,
    /// 前にあるタブ。
    front: TabId,
    /// 次に付ける番号。
    next_id: u64,
}

impl<T> TabSet<T> {
    /// タブ1つから作る。番号は1。
    pub fn new(content: T) -> Self {
        let id = TabId(1);
        Self {
            tabs: vec![(id, content)],
            front: id,
            next_id: 2,
        }
    }

    /// 末尾に足して前に出す。
    #[must_use]
    pub fn add(&mut self, content: T) -> TabId {
        let id = TabId(self.next_id);
        self.next_id += 1;
        self.tabs.push((id, content));
        self.front = id;
        id
    }

    /// そのタブを前に出す。並びは変えない。無ければ偽。
    #[must_use]
    pub fn select(&mut self, id: TabId) -> bool {
        if !self.contains(id) {
            return false;
        }
        self.front = id;
        true
    }

    /// 前にあるタブの番号。
    #[must_use]
    pub fn front_id(&self) -> TabId {
        self.front
    }

    /// 前にあるタブの中身。
    #[must_use]
    pub fn front(&self) -> &T {
        self.get(self.front).expect("the front tab is in the set")
    }

    /// 前にあるタブの中身。
    #[must_use]
    pub fn front_mut(&mut self) -> &mut T {
        let front = self.front;
        self.get_mut(front).expect("the front tab is in the set")
    }

    /// 番号のタブの中身。
    #[must_use]
    pub fn get(&self, id: TabId) -> Option<&T> {
        self.tabs
            .iter()
            .find(|(tab, _)| *tab == id)
            .map(|(_, content)| content)
    }

    /// 番号のタブの中身。
    #[must_use]
    pub fn get_mut(&mut self, id: TabId) -> Option<&mut T> {
        self.tabs
            .iter_mut()
            .find(|(tab, _)| *tab == id)
            .map(|(_, content)| content)
    }

    /// 番号のタブがあるか。
    #[must_use]
    pub fn contains(&self, id: TabId) -> bool {
        self.index(id).is_some()
    }

    /// タブの数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.tabs.len()
    }

    /// 並びの順の番号。
    pub fn ids(&self) -> impl Iterator<Item = TabId> + '_ {
        self.tabs.iter().map(|(id, _)| *id)
    }

    /// 並びの順の番号と中身。
    pub fn iter(&self) -> impl Iterator<Item = (TabId, &T)> {
        self.tabs.iter().map(|(id, content)| (*id, content))
    }

    /// 番号のタブの、並びの順の位置。
    #[must_use]
    pub fn position(&self, id: TabId) -> Option<usize> {
        self.index(id)
    }

    /// 前にあるタブを1つ右へ移す。右の端では左の端へ回る。
    #[expect(
        clippy::should_implement_trait,
        reason = "the tab set is not an iterator; next moves the front tab"
    )]
    #[must_use]
    pub fn next(&mut self) -> TabId {
        let index = self.index(self.front).expect("the front tab is in the set");
        let next = (index + 1) % self.tabs.len();
        self.front = self.tabs[next].0;
        self.front
    }

    /// 前にあるタブを1つ左へ移す。左の端では右の端へ回る。
    #[must_use]
    pub fn previous(&mut self) -> TabId {
        let index = self.index(self.front).expect("the front tab is in the set");
        let previous = if index == 0 {
            self.tabs.len() - 1
        } else {
            index - 1
        };
        self.front = self.tabs[previous].0;
        self.front
    }

    /// 閉じる。無い番号なら何もしない。
    ///
    /// 最後の1つなら `replacement` の中身に置き換え、番号はそのまま残す。
    /// 最後の1つを `None` で閉じるのは誤り。debug ではアサートする。
    /// 前にあるタブを閉じたら右隣、右が無ければ左隣を前に出す。
    /// 前にあるタブ以外を閉じても前は変わらない。
    pub fn close(&mut self, id: TabId, replacement: Option<T>) {
        let Some(index) = self.index(id) else {
            return;
        };
        if self.tabs.len() == 1 {
            match replacement {
                Some(content) => self.tabs[0].1 = content,
                None => debug_assert!(false, "the last tab needs a replacement"),
            }
            return;
        }
        let was_front = self.front == id;
        self.tabs.remove(index);
        if was_front {
            let next = index.min(self.tabs.len() - 1);
            self.front = self.tabs[next].0;
        }
    }

    fn index(&self, id: TabId) -> Option<usize> {
        self.tabs.iter().position(|(tab, _)| *tab == id)
    }
}

/// タブ1つ分の表示。
pub struct TabItem {
    pub id: TabId,
    pub name: String,
    pub unsaved: bool,
    pub closable: bool,
    pub selected: bool,
    /// 名前を編集しているタブか。入力欄は [`TabBarInput::editing`] が持つ。
    pub editing: bool,
    /// マウスを乗せたときに出す説明。中身は呼び出し側が作る。
    pub tooltip: Option<String>,
}

/// タブのクリック。`click_count` は同じ場所を続けて押した回数。
pub struct TabClick {
    pub id: TabId,
    pub click_count: usize,
}

/// タブの並びが呼び出し側へ返す入力。
pub struct TabBarInput {
    pub select: Handler<TabClick>,
    pub close: Handler<TabId>,
    pub add: Handler<()>,
    /// 名前を編集しているタブの入力欄。
    pub editing: Option<Entity<InputState>>,
    /// 編集しているタブの外が押されたときに呼ぶ。呼び出し側は編集を決定で終える。
    pub end_editing: Handler<()>,
    /// 閉じるボタンのラベル。
    pub close_label: String,
    /// 足すボタンのラベル。
    pub add_label: String,
}

/// タブの並びを描く。
///
/// `available` は並びに使える幅。
/// 入りきらなければ、編集していないタブを均等に最小の90pxまで縮め、なお入らなければ横にスクロールする。
pub fn tab_bar(
    palette: &'static Palette,
    prefix: &str,
    available: f32,
    scroll: &ScrollHandle,
    tabs: &[TabItem],
    input: &TabBarInput,
    window: &Window,
) -> AnyElement {
    let widths = widths(tabs, (available - ADD_W).max(0.), &|text| {
        text_width(text, window)
    });
    div()
        .h(px(TAB_H))
        .flex_none()
        .relative()
        .flex()
        .items_end()
        .bg(palette.tab)
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(1.))
                .bg(palette.border),
        )
        .child(
            div()
                .id(format!("{prefix}-tabs"))
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .items_end()
                .overflow_x_scroll()
                .track_scroll(scroll)
                .children(
                    tabs.iter()
                        .zip(&widths)
                        .enumerate()
                        .map(|(index, (item, width))| {
                            tab(palette, prefix, index, item, *width, input)
                        }),
                )
                .child(add_button(palette, prefix, input)),
        )
        .into_any_element()
}

fn tab(
    palette: &'static Palette,
    prefix: &str,
    index: usize,
    item: &TabItem,
    width: f32,
    input: &TabBarInput,
) -> AnyElement {
    if item.editing {
        let editing = input
            .editing
            .as_ref()
            .expect("the editing tab has an input");
        return edit_tab(
            palette,
            prefix,
            index,
            item,
            width,
            editing,
            input.end_editing.clone(),
        );
    }
    let id = item.id;
    let select = input.select.clone();
    let group = format!("{prefix}-tab-{index}");
    let mut tab = labelled(
        format!("{prefix}-tab-{index}"),
        Role::Button,
        item.name.clone(),
    )
    .aria_selected(item.selected)
    .group(group.clone())
    .w(px(width))
    .h_full()
    .flex_none()
    .flex()
    .items_center()
    .gap(px(MARK_GAP))
    .pl(px(TAB_PAD_LEFT))
    .pr(px(TAB_PAD_RIGHT))
    .border_r(px(TAB_BORDER))
    .border_color(palette.border)
    .text_size(px(TAB_TEXT))
    .text_color(if item.selected {
        palette.text
    } else {
        palette.muted
    })
    .cursor_pointer()
    .when(item.selected, |tab| {
        tab.bg(palette.toolbar).child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(ACCENT_H))
                .bg(palette.accent),
        )
    })
    .when(!item.selected, |tab| {
        // 下の線は重ねて描く。枠にすると、中身が前のタブより上へ寄る。
        tab.bg(palette.tab)
            .hover(|style| style.bg(palette.tab_hover))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(TAB_BORDER))
                    .bg(palette.border),
            )
    })
    .child(
        div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .child(item.name.clone()),
    )
    .on_click(move |event, window, cx| {
        select(
            &TabClick {
                id,
                click_count: event.click_count(),
            },
            window,
            cx,
        );
    });
    if item.closable {
        let middle_close = input.close.clone();
        tab = tab
            .on_mouse_down(MouseButton::Middle, move |_, window, cx| {
                middle_close(&id, window, cx);
            })
            .child(mark(palette, prefix, index, item, &group, input));
    }
    let tab = with_tooltip(tab, item.tooltip.clone());
    tab.test_support().into_any_element()
}

/// 閉じる印の枠。保存していないタブは、マウスがタブに乗っていない間だけ丸を見せる。
fn mark(
    palette: &'static Palette,
    prefix: &str,
    index: usize,
    item: &TabItem,
    group: &str,
    input: &TabBarInput,
) -> AnyElement {
    let id = item.id;
    let close = input.close.clone();
    let close_label = input.close_label.clone();
    let group_hover = group.to_string();
    let mark_group = format!("{prefix}-tab-mark-{index}");
    let frame = labelled(
        format!("{prefix}-tab-close-{index}"),
        Role::Button,
        close_label,
    )
    .group(mark_group.clone())
    .flex_none()
    .w(px(MARK_W))
    .h(px(MARK_W))
    .flex()
    .items_center()
    .justify_center()
    .rounded(px(MARK_RADIUS))
    .cursor_pointer()
    .hover(|style| style.bg(palette.mark_hover))
    .on_click(move |_, window, cx| {
        cx.stop_propagation();
        close(&id, window, cx);
    })
    .child(mark_icon(
        palette,
        item.unsaved,
        format!("{prefix}-tab-unsaved-{index}"),
        group_hover,
        mark_group,
    ));
    frame.test_support().into_any_element()
}

/// 丸と×を同じ枠に重ねる。丸は保存していないタブだけに出し、マウスがタブに乗ると×に替わる。
fn mark_icon(
    palette: &'static Palette,
    unsaved: bool,
    unsaved_id: String,
    group: String,
    mark_group: String,
) -> AnyElement {
    let cross = div()
        .absolute()
        .top_0()
        .left_0()
        .w(px(MARK_ICON))
        .h(px(MARK_ICON))
        .when(unsaved, |icon| {
            let group = group.clone();
            icon.opacity(0.)
                .group_hover(group, |style| style.opacity(1.))
        })
        .child(
            svg()
                .data(TAB_CLOSE_SVG.as_bytes())
                .size_full()
                .text_color(palette.muted)
                .group_hover(mark_group, |style| style.text_color(palette.text)),
        );
    let mut icon = div()
        .relative()
        .flex_none()
        .w(px(MARK_ICON))
        .h(px(MARK_ICON))
        .child(cross);
    if unsaved {
        icon = icon.child(
            div()
                .id(unsaved_id)
                .role(Role::Image)
                .absolute()
                .top_0()
                .left_0()
                .w(px(MARK_ICON))
                .h(px(MARK_ICON))
                .group_hover(group, |style| style.opacity(0.))
                .child(
                    svg()
                        .data(TAB_UNSAVED_SVG.as_bytes())
                        .size_full()
                        .text_color(palette.muted),
                )
                .test_support(),
        );
    }
    icon.into_any_element()
}

/// 名前を編集しているタブ。入力欄がタブの名前の場所に入る。
fn edit_tab(
    palette: &'static Palette,
    prefix: &str,
    index: usize,
    item: &TabItem,
    width: f32,
    editing: &Entity<InputState>,
    end: Handler<()>,
) -> AnyElement {
    let input_width = (width - EDIT_PAD * 2. - TAB_BORDER).max(0.);
    labelled(
        format!("{prefix}-tab-{index}"),
        Role::Button,
        item.name.clone(),
    )
    .aria_selected(true)
    // フォーカスを受けない所を押してもフォーカスは入力欄から外れないので、タブの外を押したことでも編集を終える。
    .on_mouse_down_out(move |_, window, cx| end(&(), window, cx))
    .w(px(width))
    .h_full()
    .flex_none()
    .flex()
    .items_center()
    .px(px(EDIT_PAD))
    .bg(palette.toolbar)
    .border_r(px(TAB_BORDER))
    .border_color(palette.border)
    .text_size(px(TAB_TEXT))
    .child(
        div()
            .relative()
            .w(px(input_width))
            .h(px(EDIT_INPUT_H))
            .flex()
            .items_center()
            .rounded(px(2.))
            .bg(palette.panel)
            .px(px(EDIT_INPUT_PAD + EDIT_INPUT_BORDER))
            // 枠は余白の上に重ねる。枠の太さが画素に丸められても、名前の1文字目の位置が動かない。
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .rounded(px(2.))
                    .border_1()
                    .border_color(palette.accent),
            )
            .child(
                Input::new(editing)
                    .id(crate::id(format!("{prefix}-tab-edit")))
                    .appearance(false)
                    .bordered(false)
                    .focus_bordered(false)
                    .cleanable(false)
                    // `Input` は自前の左右の余白を持ち、そのままだと1文字目が右へずれる。余白は外側の要素だけで作る。
                    .px(px(0.))
                    .w_full()
                    .h(px(EDIT_INPUT_H - EDIT_INPUT_BORDER * 2.))
                    .text_size(px(TAB_TEXT))
                    // タブの名前と同じ行の高さにして、文字の上下の位置をそろえる。
                    .line_height(gpui_kit::phi())
                    .text_color(palette.text),
            ),
    )
    .child(
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(ACCENT_H))
            .bg(palette.accent),
    )
    .test_support()
    .into_any_element()
}

fn add_button(palette: &'static Palette, prefix: &str, input: &TabBarInput) -> AnyElement {
    let add = input.add.clone();
    labelled(
        format!("{prefix}-add"),
        Role::Button,
        input.add_label.clone(),
    )
    .flex_none()
    .w(px(ADD_W))
    .h(px(ADD_H))
    .flex()
    .items_center()
    .justify_center()
    .text_color(palette.tool_icon)
    .cursor_pointer()
    .hover(|style| style.bg(palette.tab_hover))
    .on_click(move |_, window, cx| add(&(), window, cx))
    .child(
        svg()
            .data(TAB_ADD_SVG.as_bytes())
            .w(px(ADD_ICON))
            .h(px(ADD_ICON))
            .text_color(palette.tool_icon),
    )
    .test_support()
    .into_any_element()
}

/// 文字を描いたときの幅を測る関数。
type Measure<'a> = &'a dyn Fn(&str) -> f32;

/// タブごとの幅。編集しているタブは全文が読める幅まで広げ、ほかのタブだけを縮める。
fn widths(tabs: &[TabItem], available: f32, measure: Measure<'_>) -> Vec<f32> {
    let mut widths: Vec<f32> = tabs.iter().map(|item| width_of(item, measure)).collect();
    for (index, item) in tabs.iter().enumerate() {
        if item.editing {
            widths[index] = edit_width_of(item, measure);
        }
    }
    // はみ出た幅を、編集していないタブだけで均等に分けて削る。
    // 90まで縮んだタブを外して数え直さないと、合計が収まらない。
    loop {
        let total: f32 = widths.iter().sum();
        if total <= available {
            break;
        }
        let shrinkable: Vec<usize> = (0..widths.len())
            .filter(|index| !tabs[*index].editing && widths[*index] > TAB_MIN)
            .collect();
        if shrinkable.is_empty() {
            break;
        }
        let cut = (total - available) / shrinkable.len() as f32;
        for index in shrinkable {
            widths[index] = (widths[index] - cut).max(TAB_MIN);
        }
    }
    widths
}

fn width_of(item: &TabItem, measure: Measure<'_>) -> f32 {
    name_width(&item.name, item.closable, measure)
}

/// 名前に合わせたタブの幅。閉じる印の分も足し、120〜220に収める。
fn name_width(name: &str, closable: bool, measure: Measure<'_>) -> f32 {
    let sides =
        TAB_PAD_LEFT + TAB_PAD_RIGHT + TAB_BORDER + if closable { MARK_W + MARK_GAP } else { 0. };
    (measure(name) + sides).clamp(TAB_NAME_MIN, TAB_NAME_MAX)
}

/// 編集しているタブの幅。今の文字で決定したときの幅と同じにし、編集の始めと終わりで幅を動かさない。
/// それでは入力欄に収まらないときだけ、文字に合わせて広げる。
fn edit_width_of(item: &TabItem, measure: Measure<'_>) -> f32 {
    // 外側の余白、入力欄の内側の余白と枠、カーソルの右、タブの右の線。
    let sides =
        EDIT_PAD * 2. + EDIT_INPUT_PAD * 2. + EDIT_INPUT_BORDER * 2. + EDIT_CARET_ROOM + TAB_BORDER;
    (measure(&item.name) + sides).clamp(width_of(item, measure), TAB_EDIT_MAX)
}
/// タブの名前を今の書体で描いたときの幅。端の画素が欠けないように切り上げる。
///
/// かなと漢字、英字と数字で1文字の幅が違うので、文字数からは出せない。
fn text_width(text: &str, window: &Window) -> f32 {
    let run = window.text_style().to_run(text.len());
    window
        .text_system()
        .layout_line(text, px(TAB_TEXT), &[run], None)
        .width
        .as_f32()
        .ceil()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(tabs: &TabSet<&'static str>) -> Vec<&'static str> {
        tabs.iter().map(|(_, name)| *name).collect()
    }

    /// どの文字も幅10pxの書体。
    fn ten(text: &str) -> f32 {
        text.chars().count() as f32 * 10.
    }

    fn item(name: &str, unsaved: bool, closable: bool) -> TabItem {
        TabItem {
            id: TabId(1),
            name: name.to_string(),
            unsaved,
            closable,
            selected: false,
            editing: false,
            tooltip: None,
        }
    }

    #[test]
    fn closing_the_front_tab_leaves_the_right_neighbor_in_front() {
        let mut tabs = TabSet::new("a");
        let a = tabs.front_id();
        let b = tabs.add("b");
        let c = tabs.add("c");
        assert!(tabs.select(b));
        tabs.close(b, None);
        assert_eq!(tabs.front_id(), c);
        assert_eq!(names(&tabs), ["a", "c"]);
        tabs.close(c, None);
        assert_eq!(tabs.front_id(), a);
        assert_eq!(names(&tabs), ["a"]);
    }

    #[test]
    fn closing_a_tab_before_the_front_keeps_the_front() {
        let mut tabs = TabSet::new("a");
        let a = tabs.front_id();
        let b = tabs.add("b");
        let c = tabs.add("c");
        assert!(tabs.select(c));
        tabs.close(a, None);
        assert_eq!(tabs.front_id(), c);
        assert_eq!(names(&tabs), ["b", "c"]);
        tabs.close(b, None);
        assert_eq!(tabs.front_id(), c);
        assert_eq!(names(&tabs), ["c"]);
    }

    #[test]
    fn closing_a_tab_after_the_front_keeps_the_front() {
        let mut tabs = TabSet::new("a");
        let a = tabs.front_id();
        let b = tabs.add("b");
        let c = tabs.add("c");
        assert!(tabs.select(a));
        tabs.close(b, None);
        assert_eq!(tabs.front_id(), a);
        tabs.close(c, None);
        assert_eq!(tabs.front_id(), a);
        assert_eq!(names(&tabs), ["a"]);
    }

    #[test]
    fn closing_the_only_tab_replaces_its_content_and_keeps_the_id() {
        let mut tabs = TabSet::new("a");
        let id = tabs.front_id();
        tabs.close(id, Some("next"));
        assert_eq!(tabs.len(), 1);
        assert_eq!(tabs.front_id(), id);
        assert_eq!(*tabs.front(), "next");
        assert_eq!(tabs.get(id).copied(), Some("next"));
        assert_eq!(tabs.ids().collect::<Vec<_>>(), [id]);
    }

    #[test]
    fn closing_a_middle_tab_keeps_the_other_ids_on_their_tabs() {
        let mut tabs = TabSet::new("a");
        let a = tabs.front_id();
        let b = tabs.add("b");
        let c = tabs.add("c");
        tabs.close(b, None);
        assert_eq!(tabs.get(a).copied(), Some("a"));
        assert_eq!(tabs.get(c).copied(), Some("c"));
        assert!(tabs.get(b).is_none());
        assert_eq!(tabs.front_id(), c);
    }

    #[test]
    fn next_and_previous_wrap_at_the_ends() {
        let mut tabs = TabSet::new("a");
        let a = tabs.front_id();
        let b = tabs.add("b");
        let c = tabs.add("c");
        assert_eq!(tabs.front_id(), c);
        assert_eq!(tabs.next(), a);
        assert_eq!(tabs.next(), b);
        assert_eq!(tabs.previous(), a);
        assert_eq!(tabs.previous(), c);
        assert_eq!(tabs.front_id(), c);
    }

    #[test]
    fn a_closed_id_is_not_reused_and_cannot_be_selected() {
        let mut tabs = TabSet::new("a");
        let first = tabs.front_id();
        assert_eq!(first.raw(), 1);
        let closed = tabs.add("b");
        tabs.close(closed, None);
        let added = tabs.add("c");
        assert!(added > closed);
        assert_eq!(tabs.front_id(), added);
        assert!(!tabs.select(closed));
        assert_eq!(tabs.front_id(), added);
        assert_eq!(names(&tabs), ["a", "c"]);
    }

    #[test]
    fn a_tab_width_follows_the_drawn_width_of_the_name_and_its_parts() {
        // 左右の余白12と6、右の線1で19px。閉じる印があれば、印の枠18と間6を足して43px。
        let name = "123456789012345";
        assert_eq!(width_of(&item(name, false, false), &ten), 169.);
        assert_eq!(width_of(&item(name, true, true), &ten), 193.);
        assert_eq!(width_of(&item(name, true, true), &|_| 100.), 143.);
        assert_eq!(width_of(&item("12345", false, true), &ten), TAB_NAME_MIN);
        let long = "1234567890123456789012345678901234567890";
        assert_eq!(width_of(&item(long, false, false), &ten), TAB_NAME_MAX);
    }

    #[test]
    fn a_short_tab_stops_shrinking_so_the_others_shrink_more() {
        let tabs = [
            item("123456789012345", false, false),
            item("123456789012345", false, false),
            item("記録", false, false),
        ];
        // 169・169・120を、50ずつ削ると短いタブが90で止まり、足りない20を残りの2つで分ける。
        assert_eq!(widths(&tabs, 308., &ten), [109., 109., TAB_MIN]);
    }

    #[test]
    fn widths_shrink_evenly_down_to_the_minimum() {
        let tabs = [
            item("123456789012345", false, false),
            item("123456789012345", false, false),
            item("123456789012345", false, false),
        ];
        assert_eq!(widths(&tabs, 300., &ten), [100., 100., 100.]);
        assert_eq!(widths(&tabs, 100., &ten), [TAB_MIN, TAB_MIN, TAB_MIN]);
    }

    #[test]
    fn the_icons_share_the_view_box_and_center() {
        for svg in [TAB_CLOSE_SVG, TAB_UNSAVED_SVG, TAB_ADD_SVG] {
            assert!(svg.contains(r#"viewBox="0 0 24 24""#));
        }
        assert!(TAB_CLOSE_SVG.contains("M4.5 4.5 19.5 19.5"));
        assert!(TAB_UNSAVED_SVG.contains(r#"cx="12" cy="12" r="6""#));
        assert_eq!(MARK_ICON, ADD_ICON);
    }

    /// 編集していて、今の文字が `typed` のタブ。
    fn edited(typed: &str) -> TabItem {
        TabItem {
            editing: true,
            ..item(typed, false, true)
        }
    }

    #[test]
    fn the_editing_tab_is_as_wide_as_after_committing_the_typed_name() {
        // 余白と印と線の43pxを足した幅。7文字までは下限の120のまま。
        assert_eq!(widths(&[edited("1234567")], 800., &ten), [120.]);
        assert_eq!(widths(&[edited("123456789")], 800., &ten), [133.]);
        // 文字数ではなく、描いた幅で決まる。
        assert_eq!(widths(&[edited("123456789")], 800., &|_| 77.), [120.]);
        // 長い名前を消して短く打ち直すと、縮む。
        assert_eq!(widths(&[edited("")], 800., &ten), [120.]);
    }

    #[test]
    fn the_editing_tab_grows_past_the_usual_maximum_to_show_the_whole_name() {
        // 左右に、タブの余白6・入力欄の余白5・枠1の12pxずつ、カーソルの右の10px、右の線の1pxで35px。
        assert_eq!(widths(&[edited("123456789012345678")], 800., &ten), [220.]);
        assert_eq!(widths(&[edited("1234567890123456789")], 800., &ten), [225.]);
    }
    #[test]
    fn only_the_other_tabs_shrink_while_a_name_is_edited() {
        let long = "123456789012345678901234";
        let tabs = [
            item("123456789012345", false, true),
            edited(long),
            item("123456789012345", false, true),
        ];
        assert_eq!(widths(&tabs, 700., &ten), [193., 275., 193.]);
        assert_eq!(widths(&tabs, 550., &ten), [137.5, 275., 137.5]);
    }

    #[test]
    fn the_editing_tab_stops_at_the_maximum_width() {
        let long = "1234567890123456789012345678901234567890123456789012345678901234567890";
        assert_eq!(widths(&[edited(long)], 800., &ten), [TAB_EDIT_MAX]);
    }
}
