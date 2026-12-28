//! 画面下部の設定欄と「対局を始める」ボタン。

use cardsim_app::{FormatWord, GameForm, TurnOrder};
use cardsim_gui_parts::widgets::{
    ButtonRole, RoleButton, SelectItem, Ui, joined, on, select, select_above,
};
use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, IntoElement, ParentElement, Role, TestSupportExt as _, div, px};

use super::{Setup, SetupInput, notice_line};
use crate::ids;

/// シードの欄の幅。
const SEED_W: f32 = 104.;
/// 形式の欄の幅。
const FORMAT_W: f32 = 140.;
/// 環境の欄の幅。
const ENVIRONMENT_W: f32 = 180.;
/// 環境の一覧の高さの上限。超える分は中でスクロールする。
const ENVIRONMENT_LIST_H: f32 = 347.;

/// 見出しと入力部品を横に並べる。
fn line(ui: Ui, heading: &'static str) -> gpui_kit::Div {
    h_flex()
        .flex_none()
        .items_center()
        .gap(px(10.))
        .whitespace_nowrap()
        .child(div().text_color(ui.palette.muted).child(heading))
}

/// 対戦の形・自分の手番・シード・形式・環境。
pub(super) fn settings(ui: Ui, setup: &Setup, input: &SetupInput) -> AnyElement {
    let labels = ui.labels;
    let palette = ui.palette;
    let new_game = setup.new_game;
    let forms = [
        (ids::PLAY_HUMAN_ONE, GameForm::AgainstAgent),
        (ids::PLAY_HUMAN_BOTH, GameForm::Manual),
        (ids::PLAY_HUMAN_NONE, GameForm::Agents),
    ]
    .into_iter()
    .map(|(id, form)| {
        let press = input.form.clone();
        let role = ButtonRole::Choice {
            selected: new_game.form == form,
        };
        RoleButton::new(palette, id, role, labels.game_form(form))
            .on_click(move |_, window, cx| press(&form, window, cx))
    });
    let orders = (new_game.form == GameForm::AgainstAgent).then(|| {
        let choices = [
            (ids::PLAY_ORDER_RANDOM, TurnOrder::Random),
            (ids::PLAY_ORDER_FIRST, TurnOrder::First),
            (ids::PLAY_ORDER_SECOND, TurnOrder::Second),
        ]
        .into_iter()
        .map(|(id, order)| {
            let press = input.turn_order.clone();
            let role = ButtonRole::Choice {
                selected: new_game.turn_order == order,
            };
            RoleButton::new(palette, id, role, labels.turn_order(order))
                .on_click(move |_, window, cx| press(&order, window, cx))
        });
        line(ui, labels.own_turn_heading()).child(joined(palette, choices.collect()))
    });
    let reroll = input.reroll.clone();
    let seed = line(ui, labels.setup_seed_heading())
        .child(
            div()
                .id(ids::PLAY_SEED)
                .role(Role::TextInput)
                .aria_label(labels.setup_seed_heading())
                .aria_value(setup.seed.clone())
                .w(px(SEED_W))
                .when_some(setup.seed_field.as_ref(), |frame, field| {
                    frame.child(Input::new(&field.input))
                })
                .test_support(),
        )
        .child(
            RoleButton::new(
                palette,
                ids::PLAY_SEED_RANDOM,
                ButtonRole::Normal,
                labels.reroll_seed(),
            )
            .on_click(move |_, window, cx| reroll(&(), window, cx)),
        );
    let formats = [
        FormatWord::Rotation,
        FormatWord::Unlimited,
        FormatWord::Infinity,
    ]
    .into_iter()
    .map(|word| {
        SelectItem::pick(
            word.as_str().to_string(),
            labels.format_name(word),
            new_game.format == word,
            on(&input.format, word),
        )
    })
    .collect();
    let format =
        line(ui, labels.format_heading()).child(div().w(px(FORMAT_W)).flex().child(select(
            palette,
            ids::PLAY_FORMAT,
            labels.format_name(new_game.format),
            false,
            true,
            formats,
        )));
    let latest = setup.environments.first().copied();
    let environments = setup
        .environments
        .iter()
        .map(|&environment| {
            SelectItem::pick(
                format!("{}-{}", environment.card_set.number(), environment.revision),
                labels.environment_choice(environment, latest == Some(environment)),
                setup.environment == environment,
                on(&input.environment, environment),
            )
        })
        .collect();
    let chosen = labels.environment_choice(setup.environment, latest == Some(setup.environment));
    let environment = line(ui, labels.environment_heading()).child(
        div().w(px(ENVIRONMENT_W)).flex().child(select_above(
            palette,
            ids::PLAY_ENVIRONMENT,
            &chosen,
            environments,
            ENVIRONMENT_LIST_H,
        )),
    );
    h_flex()
        .flex_none()
        .flex_wrap()
        .justify_center()
        .items_center()
        .gap_x(px(28.))
        .gap_y(px(8.))
        .child(line(ui, labels.game_form_heading()).child(joined(palette, forms.collect())))
        .children(orders)
        .child(seed)
        .child(format)
        .child(environment)
        .into_any_element()
}

/// 「対局を始める」と、押せない理由の1文。
pub(super) fn start(ui: Ui, setup: &Setup, input: &SetupInput) -> AnyElement {
    let labels = ui.labels;
    let blocker = setup.blocker(labels);
    let press = input.start.clone();
    let button = RoleButton::new(
        ui.palette,
        ids::PLAY_START,
        ButtonRole::Primary,
        labels.start_game(),
    )
    .large()
    .enabled(blocker.is_none())
    .on_click(move |_, window, cx| press(&(), window, cx));
    // 直前に失敗した理由を先に出す。押せない理由に隠れると、何も起きなかったように見える。
    // 失敗の理由には通知用の色を使い、押せない理由には通常の文字色を使う。
    let failed = setup.notice.clone().map(|text| (text, ui.palette.notice));
    let notice = failed.or_else(|| blocker.map(|text| (text, ui.palette.text)));
    v_flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .child(button)
        .children(notice.map(|(text, color)| notice_line(text, color)))
        .into_any_element()
}
