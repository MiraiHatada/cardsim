//! 右の列：PP、エクストラPP、デッキの山、「ターン終了」の丸。入力は `Touch` を通して返す。

use cardsim_app::{DiscName, ExtraPp, Seat, SeatView, StatRow};
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, BoxShadow, FontWeight, IntoElement, ParentElement, Pixels, Rgba, Role, Stateful,
    TestSupportExt as _, div, pattern_slash, point, px,
};

use crate::ids;
use crate::input::Touch;
use crate::scene::BoardScene;
use crate::veil::hold;
use crate::view::at;
use cardsim_gui_parts::unit::unit;
use cardsim_gui_parts::widgets::{Ui, labelled};

const LEFT: f32 = 1068.;
const WIDTH: f32 = 156.;
/// PPの丸の数。最大PPの上限。
const PIPS: u8 = 10;

/// ぼかさない影。
fn hard_shadow(color: Rgba, offset: f32, spread: f32) -> BoxShadow {
    BoxShadow {
        color: color.into(),
        offset: point(px(offset), px(offset)),
        blur_radius: Pixels::ZERO,
        spread_radius: px(spread),
        inset: false,
    }
}

/// PPの数と丸。番の側の枠を青く光らせる。
pub(crate) fn pp_box(ui: Ui, scene: &BoardScene, view: &SeatView, top: f32) -> AnyElement {
    let palette = ui.palette;
    // 伏せた相手の決定でPPの枠が変わらないように、マリガン中は盤面の手番ではなく、戻すカードを選んでいる側を示す。
    let turn = match &scene.mulligan {
        Some(mulligan) => mulligan.choosing() == Some(view.seat),
        None => view.active && scene.disc != DiscName::Over,
    };
    let border = if turn { 2. } else { 1. };
    let armed = view.extra_pp == ExtraPp::Armed;
    let label = format!(
        "{} {}/{}",
        ui.labels.stat(StatRow::Pp),
        view.pp,
        view.max_pp
    );
    hold(
        scene.marks.dimmed(),
        labelled(ids::pp(view.seat), Role::Group, label),
    )
    .aria_selected(turn)
    .absolute()
    .left(unit(LEFT))
    .top(unit(top))
    .w(unit(WIDTH))
    .h(unit(56.))
    .pt(unit(7. - border))
    .rounded(unit(6.))
    .border(unit(border))
    .border_color(if turn { palette.accent } else { palette.border })
    .bg(palette.background)
    .when(turn, |pp| {
        pp.shadow(vec![hard_shadow(palette.selected, 0., 3. * ui.zoom)])
    })
    .text_size(unit(13.))
    .text_color(palette.muted)
    .child(
        h_flex()
            .h(unit(26.))
            .items_baseline()
            .justify_center()
            .child(ui.labels.stat(StatRow::Pp))
            .child(
                h_flex()
                    .ml(unit(8.))
                    .mr(unit(4.))
                    .text_size(unit(24.))
                    .line_height(unit(26.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette.text)
                    .child(view.pp.to_string())
                    .when(armed, |count| {
                        count.child(div().text_color(palette.armed).child("+1"))
                    }),
            )
            .child(format!("/ {}", view.max_pp)),
    )
    .child(
        h_flex()
            .mt(unit(6.))
            .justify_center()
            .gap(unit(4.))
            .children((0..PIPS).map(|pip| {
                div()
                    .size(unit(10.))
                    .rounded_full()
                    .bg(if pip < view.pp {
                        palette.life
                    } else {
                        palette.bar_track
                    })
                    .when(pip >= view.max_pp.max(view.pp), |pip| pip.opacity(0.35))
            })),
    )
    .test_support()
    .into_any_element()
}

/// 「PP+1」のボタン。後攻だけに表示し、権利を使い切っても残す [rule:extra-pp.rights]。
/// 選んでいる途中は幕の下にあり、押すと選択をやめる。
pub(crate) fn extra_pp(
    ui: Ui,
    scene: &BoardScene,
    view: &SeatView,
    top: f32,
    touch: Touch<'_>,
) -> Option<AnyElement> {
    if view.seat != Seat::Second {
        return None;
    }
    let palette = ui.palette;
    let wait = (view.extra_pp == ExtraPp::None)
        .then_some(view.extra_pp_returns_in)
        .flatten()
        .map(|turns| ui.labels.extra_pp_wait(turns));
    let name = ui.labels.extra_pp_button();
    let state = ui.labels.extra_pp(view.extra_pp);
    let label = format!("{name} {}", wait.as_deref().unwrap_or(state));
    let (size, line) = if wait.is_some() {
        (14., 18.)
    } else {
        (16., 22.)
    };
    let button = labelled(ids::extra_pp(view.seat), Role::Button, label)
        .absolute()
        .left(unit(LEFT))
        .top(unit(top))
        .w(unit(WIDTH))
        .h(unit(40.))
        .rounded(unit(6.))
        .border(unit(1.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center();
    let button = match view.extra_pp {
        ExtraPp::None => button
            .border_color(palette.border)
            .text_color(palette.muted),
        ExtraPp::Available => button
            .border_color(palette.target)
            .text_color(palette.text)
            .when(!view.active, |button| button.opacity(0.6)),
        ExtraPp::Armed => button
            .border_color(palette.armed)
            .bg(palette.armed)
            .text_color(palette.background),
    };
    // 押せるのは持ち主の番だけ。
    let owned = view.active && view.extra_pp != ExtraPp::None;
    let press = touch.press_extra_pp(owned && !scene.marks.dimmed());
    Some(
        button
            .when_some(press, |button, press| {
                // 有効化中は背景に色が付いているので、別の色を重ねずに不透明度を下げる。
                button.on_click(press).hover(|button| match view.extra_pp {
                    ExtraPp::Armed => button.opacity(0.85),
                    _ => button.bg(palette.hover),
                })
            })
            .child(
                div()
                    .text_size(unit(size))
                    .line_height(unit(line))
                    .font_weight(FontWeight::BOLD)
                    .child(name),
            )
            .children(wait.map(|wait| {
                div()
                    .text_size(unit(11.))
                    .line_height(unit(14.))
                    .text_color(palette.spent)
                    .child(wait)
            }))
            .test_support()
            .into_any_element(),
    )
}

/// デッキの山。厚みは残りの枚数で決まる。0枚なら最後に引くカードの名前を出す [rule:zones.deck-out]。
pub(crate) fn deck_pile(ui: Ui, view: &SeatView, top: f32) -> AnyElement {
    let palette = ui.palette;
    let label = format!("{} {}", ui.labels.stat(StatRow::Deck), view.deck_len);
    let pile = labelled(ids::deck(view.seat), Role::Image, label)
        .absolute()
        .left(unit(1104.))
        .top(unit(top))
        .w(unit(84.))
        .h(unit(109.))
        .rounded(unit(7.));
    if view.deck_len == 0 {
        return pile
            .border(unit(1.))
            .border_dashed()
            .border_color(if view.deck_victory {
                palette.up
            } else {
                palette.down
            })
            .flex()
            .items_center()
            .justify_center()
            .whitespace_nowrap()
            .text_size(unit(12.))
            .text_color(palette.muted)
            .child(ui.labels.deck_bottom(view.deck_victory))
            .test_support()
            .into_any_element();
    }
    let thick = view.deck_len.div_ceil(10) as f32;
    pile.border(unit(2.))
        .border_color(if view.deck_victory {
            palette.up
        } else {
            palette.card_line
        })
        .bg(palette.card_back_dark)
        // 後の影ほど上に描かれる。
        .shadow(vec![
            hard_shadow(palette.card_line, (thick + 1.) * ui.zoom, 0.),
            hard_shadow(palette.card_back_dark, thick * ui.zoom, 0.),
        ])
        .child(div().size_full().rounded(unit(5.)).bg(pattern_slash(
            palette.card_back,
            7. * ui.zoom,
            7. * ui.zoom,
        )))
        .test_support()
        .into_any_element()
}

/// 右の列の真ん中の丸。いま指せるかを示す。選んでいる途中は幕の下にあり、押すと選択をやめる。
pub(crate) fn turn_disc(ui: Ui, scene: &BoardScene, touch: Touch<'_>) -> AnyElement {
    let palette = ui.palette;
    let text = ui.labels.disc(scene.disc);
    let disc = labelled(ids::TURN_DISC, Role::Button, text.replace('\n', ""))
        .absolute()
        .left(unit(1090.))
        .top(unit(296.))
        .size(unit(112.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .text_center();
    let dimmed = scene.marks.dimmed();
    let disc = match scene.disc {
        DiscName::EndTurn if dimmed => disc.bg(palette.primary).text_color(palette.on_fill),
        DiscName::EndTurn => disc
            .bg(palette.primary)
            .hover(|disc| disc.bg(palette.primary_hover))
            .active(|disc| disc.bg(palette.primary_pressed))
            .text_color(palette.on_fill)
            .when(scene.only_end_turn_left, |disc| {
                disc.border(unit(3.)).border_color(palette.ready)
            }),
        DiscName::Latest => disc
            .bg(palette.background)
            .hover(|disc| disc.bg(palette.panel2))
            .border(unit(2.))
            .border_color(palette.accent)
            .text_color(palette.accent),
        DiscName::Record => disc
            .border(unit(1.))
            .border_dashed()
            .border_color(palette.field_border)
            .text_color(palette.muted),
        DiscName::Waiting | DiscName::Over | DiscName::Mulligan => disc
            .bg(palette.panel2)
            .border(unit(2.))
            .border_color(palette.border)
            .text_color(palette.muted),
    };
    let size = match scene.disc {
        DiscName::Latest | DiscName::Record => 16.,
        _ => 18.,
    };
    let press = touch.press_disc(scene.disc).filter(|_| !dimmed);
    disc.when_some(press, Stateful::on_click)
        .text_size(unit(size))
        .line_height(unit(size * 1.3))
        .child(text)
        .test_support()
        .into_any_element()
}

/// 終局の勝敗と理由の札。左の空きに出す。
pub(crate) fn result_plate(ui: Ui, scene: &BoardScene) -> Option<AnyElement> {
    let palette = ui.palette;
    let result = scene.result?;
    let title = ui.labels.result(result.outcome, scene.bottom);
    let reason = result.reason.map_or("", |reason| {
        ui.labels.end_reason(reason, result.outcome, scene.bottom)
    });
    let line = match result.outcome {
        cardsim_app::Outcome::Win(seat) if seat == scene.bottom => palette.life,
        cardsim_app::Outcome::Win(_) => palette.down,
        cardsim_app::Outcome::Draw => palette.muted,
    };
    Some(
        labelled(ids::RESULT, Role::Status, format!("{title} {reason}"))
            .absolute()
            .left(unit(12.))
            .top(unit(297.))
            .w(unit(116.))
            .h(unit(96.))
            .rounded(unit(7.))
            .border(unit(1.))
            .border_color(palette.border)
            .bg(palette.panel2)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .child(
                div()
                    .text_size(unit(22.))
                    .line_height(unit(30.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(title),
            )
            .child(
                div()
                    .w(unit(28.))
                    .h(unit(2.))
                    .mt(unit(6.))
                    .mb(unit(8.))
                    .bg(line),
            )
            .child(
                div()
                    .text_size(unit(12.))
                    .line_height(unit(16.))
                    .text_color(palette.muted)
                    .child(reason),
            )
            .test_support()
            .into_any_element(),
    )
}

/// 場と場の間の線。押すと、盤面の余白と同じく選択を解除する。
pub(crate) fn middle_line(ui: Ui) -> AnyElement {
    at(130., 354.)
        .id(ids::PLAY_FIELD_GAP)
        .w(unit(800.))
        .h(unit(1.))
        .bg(ui.palette.field_border)
        .test_support()
        .into_any_element()
}

/// 【アクト】と【融合】に共通のボタン。選んだカードでどちらかを実行できるときだけ黄色くする。
/// 選んでいる途中は幕の下にあり、押すと選択をやめる。
pub(crate) fn card_action(
    ui: Ui,
    scene: &BoardScene,
    seat: Seat,
    (left, top): (f32, f32),
    touch: Touch<'_>,
) -> AnyElement {
    let palette = ui.palette;
    let dimmed = scene.marks.dimmed();
    let action = scene
        .card_action
        .filter(|action| action.seat == seat && !dimmed);
    let label = ui.labels.card_action(action.as_ref());
    let button = labelled(ids::card_action(seat), Role::Button, label.clone())
        .absolute()
        .left(unit(left))
        .top(unit(top))
        .w(unit(112.))
        .h(unit(27.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(unit(6.))
        .border(unit(1.));
    let button = match touch.press_card_action(action.map(|action| action.action)) {
        Some(press) => button
            .border_color(palette.extra)
            .bg(palette.extra)
            .text_color(palette.on_fill)
            .text_size(unit(14.))
            .hover(|button| button.opacity(0.85))
            .on_click(press),
        // 押せない間に押しても、選んだカードを外さない。
        None => hold(
            !dimmed,
            button
                .border_color(palette.border)
                .text_color(palette.muted)
                .text_size(unit(12.))
                .opacity(0.6),
        ),
    };
    button.child(label).test_support().into_any_element()
}
