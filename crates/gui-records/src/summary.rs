//! 選んだ記録の詳細。上は読むだけの事実、下は直せる欄。
//! 2件以上を選んでいるときは、同じ枠に `batch_panel` の中身を出す。
//!
//! 直す欄は、見本の並び（名前・種類・先攻と後攻の箱・タグ・メモ）に揃える。
//! 選ぶ欄は `gui-parts` の `select`、タグを外す×は `gui-parts` の `close_mark` を使う。

use cardsim_app::{DeckId, MatchKind, PlayerId, RecordChoices, Seat};
use cardsim_gui_parts::mark::close_mark;
use cardsim_gui_parts::palette::Palette;
use cardsim_gui_parts::widgets::{labelled, pane_heading};
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Entity, ParentElement, Role, TestSupportExt as _, div, px};

use crate::edit::PlayerPick;
use crate::input::{BulkInput, DetailInput};
use crate::screen::{RecordDetail, RecordSeatDetail, RecordsScreen};
use crate::{RecordsUi, ids};
use cardsim_gui_parts::widgets::{SelectItem, on, select};

/// 詳細の欄の幅。画面の見本に揃える。
const WIDTH: f32 = 420.;
/// 左の見出しの幅。
const LABEL_W: f32 = 76.;
/// 見出しの字の大きさ。
const LABEL_TEXT: f32 = 11.;
/// 席の箱の角の丸みと余白。
const SEAT_RADIUS: f32 = 4.;
const SEAT_PAD: f32 = 6.;
/// タグの候補を並べる上限。
const SUGGESTIONS: usize = 8;
/// メモの入力欄の高さ。
const MEMO_H: f32 = 110.;

/// 詳細とまとめて直す欄：読むだけの事実と、直す欄。
#[expect(
    clippy::too_many_arguments,
    reason = "the panel passes the display data and the editors separately"
)]
pub(super) fn panel(
    ui: RecordsUi,
    screen: &RecordsScreen,
    choices: Option<&RecordChoices>,
    name_input: Option<&Entity<InputState>>,
    memo_input: Option<&Entity<TextareaState>>,
    tag_input: Option<&Entity<InputState>>,
    bulk_tag_input: Option<&Entity<InputState>>,
    new_players: [Option<&Entity<InputState>>; 2],
    tag_query: &str,
    detail_focus: &gpui_kit::FocusHandle,
    input: &DetailInput,
    bulk_input: &BulkInput,
) -> AnyElement {
    let palette = ui.palette;
    let labels = ui.labels;
    let heading = match &screen.bulk {
        Some(bulk) => labels.record_bulk_heading(bulk.count),
        None => labels.record_summary_heading().to_string(),
    };
    let body = if let Some(bulk) = &screen.bulk {
        crate::batch_panel::body(ui, bulk, bulk_input, bulk_tag_input)
    } else {
        match &screen.detail {
            Some(detail) => detail_body(
                ui,
                detail,
                choices,
                name_input,
                memo_input,
                tag_input,
                new_players,
                tag_query,
                input,
            ),
            None => labelled(ids::RECORDS_CHOOSE, Role::Label, labels.record_choose())
                .py(px(6.))
                .text_size(px(12.))
                .text_color(palette.muted)
                .child(labels.record_choose())
                .test_support()
                .into_any_element(),
        }
    };
    div()
        .id(ids::RECORDS_DETAIL)
        .track_focus(detail_focus)
        .key_context(crate::RECORDS_DETAIL_KEY_CONTEXT)
        // 詳細の中を押したことをルートへ伝えない。ルートは既定のフォーカス移動を止めるので、伝わると入力欄に書けない。
        .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .w(px(WIDTH))
        .flex_none()
        .h_full()
        .flex()
        .flex_col()
        .border_l_1()
        .border_color(palette.border)
        .bg(palette.panel)
        .child(crate::layout::pane_heading_row(palette).child(pane_heading(palette, heading)))
        .child(
            v_flex()
                .id(ids::RECORDS_SUMMARY)
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .px(px(10.))
                .gap(px(8.))
                .py(px(6.))
                .child(body),
        )
        .into_any_element()
}

/// 詳細の中身。
#[expect(
    clippy::too_many_arguments,
    reason = "the panel passes the display data and the editors separately"
)]
fn detail_body(
    ui: RecordsUi,
    detail: &RecordDetail,
    choices: Option<&RecordChoices>,
    name_input: Option<&Entity<InputState>>,
    memo_input: Option<&Entity<TextareaState>>,
    tag_input: Option<&Entity<InputState>>,
    new_players: [Option<&Entity<InputState>>; 2],
    tag_query: &str,
    input: &DetailInput,
) -> AnyElement {
    let palette = ui.palette;
    let labels = ui.labels;
    let facts = div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .py(px(0.))
        .children(
            detail
                .facts
                .iter()
                .enumerate()
                .map(|(index, (heading, value))| {
                    // 見出しは値より小さい字なので、上端でなくベースラインで揃える。
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(8.))
                        .child(
                            div()
                                .w(px(LABEL_W))
                                .flex_none()
                                .text_size(px(LABEL_TEXT))
                                .text_color(palette.muted)
                                .child(heading.clone()),
                        )
                        .child(
                            labelled(ids::summary_line(index), Role::Label, value.clone())
                                .flex_1()
                                .min_w_0()
                                .text_size(px(12.))
                                .child(value.clone())
                                .test_support(),
                        )
                }),
        )
        .into_any_element();

    let name = match name_input {
        Some(state) => input_field(
            ids::RECORDS_NAME_INPUT,
            labels.column_name(),
            Input::new(state).w_full(),
            true,
        ),
        None => div().into_any_element(),
    };

    let kind = select(
        palette,
        ids::RECORDS_KIND,
        labels.match_kind(detail.kind),
        false,
        true,
        [
            MatchKind::Ranked,
            MatchKind::Room,
            MatchKind::Tournament,
            MatchKind::Cpu,
            MatchKind::Unknown,
        ]
        .iter()
        .map(|kind| {
            SelectItem::pick(
                kind.word().to_string(),
                labels.match_kind(*kind),
                detail.kind == *kind,
                on(&input.kind, *kind),
            )
        })
        .collect(),
    );

    let seats = [Seat::First, Seat::Second]
        .map(|seat| seat_box(ui, detail, choices, seat, new_players[seat.index()], input));

    let tags = tag_row(ui, detail, choices, tag_input, tag_query, input);

    let memo = div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .text_size(px(LABEL_TEXT))
                .text_color(palette.muted)
                .child(labels.record_memo_heading()),
        )
        .child(match memo_input {
            Some(state) => input_field(
                ids::RECORDS_MEMO_INPUT,
                labels.record_memo_heading(),
                Textarea::new(state).h(px(MEMO_H)),
                true,
            ),
            None => div().into_any_element(),
        })
        .into_any_element();

    v_flex()
        .gap(px(8.))
        .child(facts)
        .child(label_row(palette, labels.column_name(), name))
        .child(label_row(palette, labels.column_kind(), kind))
        .children(seats)
        .child(tags)
        .child(memo)
        .into_any_element()
}

/// 左に見出し、右に値を並べる1行。
pub(super) fn label_row(palette: &'static Palette, heading: &str, value: AnyElement) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(
            div()
                .w(px(LABEL_W))
                .flex_none()
                .text_size(px(LABEL_TEXT))
                .text_color(palette.muted)
                .child(heading.to_string()),
        )
        .child(div().flex_1().min_w_0().child(value))
        .into_any_element()
}

/// 席の箱。プレイヤー・クラス・デッキと版・操作の担当。
fn seat_box(
    ui: RecordsUi,
    detail: &RecordDetail,
    choices: Option<&RecordChoices>,
    seat: Seat,
    new_player: Option<&Entity<InputState>>,
    input: &DetailInput,
) -> AnyElement {
    let palette = ui.palette;
    let labels = ui.labels;
    let index = seat.index();
    let seat_detail: &RecordSeatDetail = &detail.seats[index];
    let player = match new_player {
        Some(state) => input_field(
            ids::new_player_input(index),
            labels.record_new_player_placeholder(),
            Input::new(state).w_full(),
            true,
        ),
        None => select(
            palette,
            &ids::seat_player(index),
            &seat_detail.player.text,
            seat_detail.player.muted,
            true,
            player_items(labels, &detail.seats[index], choices, seat, input),
        ),
    };
    let class = div()
        .text_size(px(12.))
        .when(seat_detail.class.muted, |text| {
            text.text_color(palette.muted)
        })
        .child(seat_detail.class.text.clone())
        .into_any_element();
    let deck = select(
        palette,
        &ids::seat_deck(index),
        &seat_detail.deck.text,
        seat_detail.deck.muted,
        true,
        deck_items(labels, choices, index, seat, seat_detail.deck_id, input),
    );
    let version = match (seat_detail.version_id, seat_detail.version_number) {
        (Some(_), Some(number)) => {
            let versions = choices
                .and_then(|choices| {
                    choices
                        .deck_choices(index)
                        .iter()
                        .find(|choice| Some(choice.id) == seat_detail.deck_id)
                })
                .map(|choice| {
                    choice
                        .versions
                        .iter()
                        .map(|version| {
                            SelectItem::pick(
                                version.id.raw().to_string(),
                                labels.record_version_choice(version.number),
                                version.id == seat_detail.version_id.unwrap_or(version.id),
                                on(&input.version, (seat, version.id)),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            div()
                .w(px(84.))
                .flex_none()
                .child(select(
                    palette,
                    &ids::seat_version(index),
                    &labels.record_version_choice(number),
                    false,
                    // 結んだデッキがごみ箱にある間は、版を選び直せない。
                    !seat_detail.deck_trashed,
                    versions,
                ))
                .into_any_element()
        }
        _ => div().into_any_element(),
    };
    let deck_row = div()
        .flex()
        .gap(px(6.))
        .child(deck)
        .child(version)
        .into_any_element();
    let agent = div()
        .text_size(px(12.))
        .text_color(palette.muted)
        .child(seat_detail.agent.clone())
        .into_any_element();
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .rounded(px(SEAT_RADIUS))
        .p(px(SEAT_PAD))
        .border_1()
        .border_color(palette.border)
        .bg(match seat {
            Seat::First => palette.seat_first,
            Seat::Second => palette.seat_second,
        })
        .child(label_row(palette, labels.seat(seat), player))
        .child(label_row(palette, labels.record_class(), class))
        .child(label_row(palette, labels.record_deck(), deck_row))
        .child(label_row(palette, labels.record_agent(), agent))
        .into_any_element()
}

/// プレイヤーの選択肢。「未設定」「自分」「不明」、区切り、知っている名前、区切り、「新しい名前…」。
fn player_items(
    labels: cardsim_app::Labels,
    seat: &RecordSeatDetail,
    choices: Option<&RecordChoices>,
    seat_index: Seat,
    input: &DetailInput,
) -> Vec<SelectItem> {
    let pick = |pick: PlayerPick, label: String, checked: bool| {
        SelectItem::pick(
            ids::player_pick_value(pick),
            label,
            checked,
            on(&input.player, (seat_index, pick)),
        )
    };
    let mut items = vec![
        pick(
            PlayerPick::None,
            labels.record_player_none().into(),
            seat.player_id.is_none(),
        ),
        pick(
            PlayerPick::SelfSeat,
            labels.record_self().into(),
            seat.player_id == Some(PlayerId::SELF),
        ),
        pick(
            PlayerPick::Player(PlayerId::UNKNOWN),
            labels.record_player_unknown().into(),
            seat.player_id == Some(PlayerId::UNKNOWN),
        ),
    ];
    let players: Vec<&cardsim_app::PlayerChoice> = choices
        .map(|choices| {
            choices
                .players
                .iter()
                .filter(|player| player.id != PlayerId::SELF)
                .collect()
        })
        .unwrap_or_default();
    for (position, player) in players.iter().enumerate() {
        let mut item = pick(
            PlayerPick::Player(player.id),
            player.name.clone().unwrap_or_default(),
            seat.player_id == Some(player.id),
        );
        if position == 0 {
            item = item.after_separator();
        }
        items.push(item);
    }
    items.push(
        pick(
            PlayerPick::NewName,
            labels.record_player_new().into(),
            false,
        )
        .after_separator(),
    );
    items
}

/// デッキの選択肢。席のクラスに合うデッキだけ。
fn deck_items(
    labels: cardsim_app::Labels,
    choices: Option<&RecordChoices>,
    seat_index: usize,
    seat: Seat,
    current: Option<DeckId>,
    input: &DetailInput,
) -> Vec<SelectItem> {
    let decks: Vec<SelectItem> = choices
        .map(|choices| {
            choices
                .deck_choices(seat_index)
                .iter()
                .map(|deck| {
                    SelectItem::pick(
                        deck.id.raw().to_string(),
                        deck.name.clone(),
                        current == Some(deck.id),
                        on(&input.deck, (seat, deck.id)),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    if decks.is_empty() {
        vec![SelectItem::note(labels.record_deck_none())]
    } else {
        decks
    }
}

/// タグの欄。付いているタグと外す×、足すための入力欄、候補。
fn tag_row(
    ui: RecordsUi,
    detail: &RecordDetail,
    choices: Option<&RecordChoices>,
    tag_input: Option<&Entity<InputState>>,
    tag_query: &str,
    input: &DetailInput,
) -> AnyElement {
    let palette = ui.palette;
    let labels = ui.labels;
    let chips: Vec<AnyElement> = detail
        .tags
        .iter()
        .enumerate()
        .map(|(index, tag)| {
            let remove = on(&input.tag_remove, tag.clone());
            div()
                .flex()
                .items_center()
                .gap(px(2.))
                .rounded(px(10.))
                .border_1()
                .border_color(palette.border)
                .bg(palette.panel)
                .pl(px(8.))
                .pr(px(2.))
                .py(px(1.))
                .text_size(px(11.))
                .child(labels.record_tag(tag))
                .child(close_mark(
                    palette,
                    ids::tag_remove(index),
                    labels.record_tag_remove(tag),
                    18.,
                    None,
                    remove,
                ))
                .into_any_element()
        })
        .collect();
    let entry = match tag_input {
        Some(state) => input_field(
            ids::RECORDS_TAG_INPUT,
            labels.record_tag_add_placeholder(),
            Input::new(state).w_full(),
            true,
        ),
        None => div().into_any_element(),
    };
    let suggestions: Vec<AnyElement> = suggestion_tags(choices, tag_query)
        .into_iter()
        .enumerate()
        .map(|(index, tag)| {
            let add = on(&input.tag_add, tag.clone());
            let label = labels.record_tag(&tag);
            labelled(ids::tag_suggestion(index), Role::Button, label.clone())
                .px(px(6.))
                .py(px(2.))
                .rounded(px(3.))
                .text_size(px(11.))
                .text_color(palette.muted)
                .hover(|style| style.bg(palette.hover))
                .on_click(move |_, window, cx| add(&(), window, cx))
                .child(label)
                .test_support()
                .into_any_element()
        })
        .collect();
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(8.))
                .child(
                    div()
                        .w(px(LABEL_W))
                        .flex_none()
                        .pt(px(3.))
                        .text_size(px(LABEL_TEXT))
                        .text_color(palette.muted)
                        .child(labels.column_tags().to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(5.))
                        .children(chips),
                ),
        )
        // 足す入力欄は札の並びの下の行に、値の欄の左端に揃えて置く。札が折り返しても、入力欄の幅と左端は変わらない。
        .child(
            div()
                .pl(px(LABEL_W + 8.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(entry)
                .children(suggestions),
        )
        .into_any_element()
}

/// タグの候補。打った文字で始まるものを上から8つまで。
fn suggestion_tags(choices: Option<&RecordChoices>, query: &str) -> Vec<String> {
    let query = query.trim().trim_start_matches('#');
    choices
        .map(|choices| {
            choices
                .tags
                .iter()
                .filter(|tag| tag.starts_with(query))
                .take(SUGGESTIONS)
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// 入力欄。Escは詳細の欄の全体で受ける。
pub(super) fn input_field(
    id: &'static str,
    label: &str,
    element: impl IntoElement,
    grow: bool,
) -> AnyElement {
    let area = labelled(id, Role::TextInput, label.to_string());
    let area = if grow {
        area.flex_1().min_w_0()
    } else {
        area.flex_none().w(px(120.))
    };
    area.child(element).test_support().into_any_element()
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use cardsim_app::{Class, DeckChoice, Labels, SeatChoices};

    /// 何もしない入力。
    fn noop<T>() -> cardsim_gui_parts::widgets::Handler<T> {
        Rc::new(|_: &T, _: &mut gpui_kit::Window, _: &mut gpui_kit::App| {})
    }

    fn detail_input() -> DetailInput {
        DetailInput {
            kind: noop(),
            player: noop(),
            deck: noop(),
            version: noop(),
            tag_add: noop(),
            tag_remove: noop(),
        }
    }

    fn deck(id: DeckId, name: &str) -> DeckChoice {
        DeckChoice {
            id,
            name: name.to_string(),
            class: Class::Sword,
            versions: Vec::new(),
        }
    }

    /// デッキの選ぶ欄は、席に結んだデッキに印を付ける。
    #[test]
    fn the_deck_picker_marks_the_bound_deck() {
        let bound = DeckId::new(7);
        let choices = RecordChoices {
            players: Vec::new(),
            seats: [
                SeatChoices {
                    decks: vec![deck(DeckId::new(6), "ランプ"), deck(bound, "ミッドレンジ")],
                    archetypes: Vec::new(),
                },
                SeatChoices::default(),
            ],
            tags: Vec::new(),
        };
        let input = detail_input();
        let items = deck_items(
            Labels::JA,
            Some(&choices),
            Seat::First.index(),
            Seat::First,
            Some(bound),
            &input,
        );
        assert_eq!(
            items.iter().map(|item| item.checked).collect::<Vec<_>>(),
            [false, true],
            "the bound deck is checked and the other is not"
        );

        let items = deck_items(
            Labels::JA,
            Some(&choices),
            Seat::First.index(),
            Seat::First,
            None,
            &input,
        );
        assert!(
            items.iter().all(|item| !item.checked),
            "no deck is checked when the seat has none"
        );
    }
}
