//! 対局を始める前の画面。左右のデッキの下に設定欄と「対局を始める」ボタンを置く。
//! 値は [`Setup`] が持ち、部品は押されたことを [`SetupInput`] で返すだけ。

mod controls;
mod pickers;
mod seat;
mod state;

use cardsim_app::{AgentKind, DeckId, Environment, FormatWord, GameForm, TurnOrder};
use cardsim_gui_parts::art::ArtSize;
use cardsim_gui_parts::widgets::{ButtonRole, Handler, RoleButton, Ui, labelled};
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, FontWeight, IntoElement, ParentElement, Rgba, Role, TestSupportExt as _, div,
    px,
};

use crate::ids;

pub(crate) use state::{Field, Picker, Setup, random_seed};

/// 左右の枠と入れ替えボタンを合わせた幅の上限。
const FRAMES_MAX_W: f32 = 1480.;
/// 2つの枠の高さの上限。
const FRAMES_MAX_H: f32 = 640.;
/// 左右の枠の高さの下限。窓が低いときは枠を縮めず、画面全体を縦にスクロールする。
const FRAMES_MIN_H: f32 = 320.;
/// 2つの枠の間の幅。入れ替えのボタンを置く。
const SWAP_W: f32 = 64.;

/// 各部品から操作を受け取るハンドラー。`PlayView::setup_input` が作る。
#[derive(Clone)]
pub(crate) struct SetupInput {
    /// 一覧を開くか閉じる。
    pub open: Handler<(Picker, bool)>,
    /// 枠の番号とデッキ。
    pub pick_deck: Handler<(usize, DeckId)>,
    pub pick_agent: Handler<AgentKind>,
    /// 使用不可のデッキの行を開くか畳む。
    pub toggle_unusable: Handler<()>,
    /// 左右のデッキを入れ替える。
    pub swap: Handler<()>,
    pub form: Handler<GameForm>,
    pub turn_order: Handler<TurnOrder>,
    /// シードを振り直す。
    pub reroll: Handler<()>,
    pub format: Handler<FormatWord>,
    pub environment: Handler<Environment>,
    pub start: Handler<()>,
    /// デッキのファイルを選んで読み込む。
    pub import: Handler<()>,
}

/// デッキの目印とカードの行に使う画像のキーとサイズ。
pub(crate) fn art_keys(setup: &Setup) -> Vec<(String, ArtSize)> {
    (0..2)
        .filter_map(|side| setup.deck(side))
        .flat_map(|deck| {
            let faces = deck
                .view
                .faces
                .iter()
                .map(|key| (key.clone(), ArtSize::Card));
            let rows = deck
                .view
                .rows
                .iter()
                .filter_map(|row| Some((row.image_key.clone()?, ArtSize::Band)));
            faces.chain(rows)
        })
        .collect()
}

pub(crate) fn setup_panel(ui: Ui, setup: &Setup, input: &SetupInput, cx: &App) -> AnyElement {
    if setup.decks.is_empty() {
        return empty(ui, setup, input);
    }
    let swap = {
        let press = input.swap.clone();
        div()
            .flex_none()
            .w(px(SWAP_W))
            .flex()
            .items_center()
            .justify_center()
            .child(
                RoleButton::symbol(ui.palette, ids::PLAY_SWAP, ButtonRole::Normal, "⇄")
                    .large()
                    .on_click(move |_, window, cx| press(&(), window, cx)),
            )
    };
    let frames = div()
        .flex_1()
        .min_h(px(FRAMES_MIN_H))
        .max_h(px(FRAMES_MAX_H))
        .w_full()
        .max_w(px(FRAMES_MAX_W))
        .flex()
        .child(seat::frame(ui, setup, 0, input, cx))
        .child(swap)
        .child(seat::frame(ui, setup, 1, input, cx));
    v_flex()
        .id("play-setup")
        .size_full()
        .overflow_y_scroll()
        .items_center()
        .pt(px(22.))
        .px(px(32.))
        .pb(px(18.))
        .gap(px(18.))
        .text_size(px(13.))
        .child(frames)
        .child(controls::settings(ui, setup, input))
        .child(controls::start(ui, setup, input))
        .into_any_element()
}

/// デッキが1つも無いときの画面。
fn empty(ui: Ui, setup: &Setup, input: &SetupInput) -> AnyElement {
    let labels = ui.labels;
    let import = input.import.clone();
    v_flex()
        .id(ids::PLAY_SETUP_EMPTY)
        .size_full()
        .items_center()
        .gap(px(14.))
        .text_size(px(13.))
        // 上の余白。窓が低いときはここから縮める。
        .child(div().h(px(240.)).min_h_0())
        .child(
            div()
                .text_size(px(16.))
                .font_weight(FontWeight::BOLD)
                .child(labels.no_deck_yet()),
        )
        .child(
            div()
                .text_color(ui.palette.muted)
                .child(labels.no_deck_yet_note()),
        )
        .child(
            RoleButton::new(
                ui.palette,
                ids::PLAY_EMPTY_IMPORT,
                ButtonRole::Primary,
                labels.import_damo(),
            )
            .on_click(move |_, window, cx| import(&(), window, cx)),
        )
        .when_some(setup.notice.clone(), |panel, notice| {
            panel.child(notice_line(notice, ui.palette.notice))
        })
        .test_support()
        .into_any_element()
}

/// 開始ボタンを押せない理由や、対局の開始・デッキの読み込みに失敗した理由を示す行。
fn notice_line(text: String, color: Rgba) -> impl IntoElement {
    labelled(ids::PLAY_NOTICE, Role::Status, text.clone())
        .text_color(color)
        .child(text)
        .test_support()
}
