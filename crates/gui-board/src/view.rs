use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use cardsim_app::{Labels, Seat};
use cardsim_gui_parts::art::ArtStore;
use cardsim_gui_parts::palette::{self, Palette};
use cardsim_gui_parts::widgets::{CARD_H, ORNAMENT_H, Ui};
use gpui_kit::prelude::*;
use gpui_kit::{
    Animation, AnimationExt as _, App, Context, Div, Entity, IntoElement, ParentElement, Render,
    StyleRefinement, TestSupportExt as _, WeakEntity, Window, div, pulsating_between,
};

use crate::counts::{compact_counts, count_box, is_compact};
use crate::crests::crest_row;
use crate::hand::{Peek, hand_row};
use crate::ids;
use crate::input::{BoardInput, Touch};
use crate::leader::leader_bar;
use crate::row::board_row;
use crate::scene::BoardScene;
use crate::turn::{deck_pile, extra_pp, middle_line, pp_box, result_plate, turn_disc};
use crate::zoom::{BOARD_H, BOARD_W, zoomed};
use cardsim_gui_parts::unit::{unit, zoom};

/// 場の段の高さ。進化したカードがなくても飾りの分を確保する。
pub(crate) const FIELD_ROW_H: f32 = CARD_H + ORNAMENT_H;

/// 場の段の幅。右の列を除いた領域で、中央が場・リーダー・手札の中央になる。
pub(crate) const FIELD_ROW_W: f32 = 1060.;

/// 点滅の1周期（ミリ秒）。
const PULSE_MS: u64 = 900;

/// 盤面の段。描画結果を段ごとにキャッシュし、枠が点滅する段だけを描き直す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// 場。
    Field(Seat),
    /// 手札と、その席のリーダー・枚数・クレスト・PP・デッキの山。
    Hand(Seat),
}

impl Stage {
    const ALL: [Stage; 4] = [
        Stage::Field(Seat::First),
        Stage::Field(Seat::Second),
        Stage::Hand(Seat::First),
        Stage::Hand(Seat::Second),
    ];

    fn index(self) -> usize {
        match self {
            Stage::Field(Seat::First) => 0,
            Stage::Field(Seat::Second) => 1,
            Stage::Hand(Seat::First) => 2,
            Stage::Hand(Seat::Second) => 3,
        }
    }

    /// 段の場所と大きさ。キャッシュは中身を測れないので、ここで決める。
    /// 手札の段は盤面の全体に重ね、中で場所を決める。何も無い所は下の段のクリックを遮らない。
    fn style(self, scene: &BoardScene) -> StyleRefinement {
        let style = StyleRefinement::default().absolute().left_0();
        match self {
            Stage::Field(seat) => style
                .top(unit(if seat == scene.bottom { 356. } else { 194. }))
                .w(unit(FIELD_ROW_W))
                .h(unit(FIELD_ROW_H)),
            Stage::Hand(_) => style.top_0().w(unit(BOARD_W)).h(unit(BOARD_H)),
        }
    }
}

/// 盤面のビュー。[`Board::show`] で最後に渡された盤面を描く。
///
/// 画像の読み込み完了やテーマの変更は監視しない。どちらの場合も画面側で `show` を呼び直す。
pub struct Board {
    scene: Option<Rc<BoardScene>>,
    art: Entity<ArtStore>,
    labels: Labels,
    input: BoardInput,
    stages: [Entity<StageView>; 4],
    stage_drawn: Box<dyn Fn(Stage)>,
    /// 上に隠れている高さ（等倍の寸法）。変わるときは段の位置も変わるので、キャッシュは残らない。
    cut: Rc<Cell<f32>>,
}

impl Board {
    /// 画面側で描き直しの回数を数えられるように、段の `render` のたびに `stage_drawn` を呼ぶ。
    pub fn new(
        art: Entity<ArtStore>,
        labels: Labels,
        input: BoardInput,
        stage_drawn: impl Fn(Stage) + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let board = cx.weak_entity();
        let stages = Stage::ALL.map(|stage| {
            let board = board.clone();
            cx.new(move |_| StageView {
                board,
                stage,
                out: None,
            })
        });
        Self {
            scene: None,
            art,
            labels,
            input,
            stages,
            stage_drawn: Box::new(stage_drawn),
            cut: Rc::default(),
        }
    }

    /// 描くものを入れ替え、すべての段を描き直させる。`None` なら何も描かない。
    pub fn show(&mut self, scene: Option<BoardScene>, cx: &mut Context<Self>) {
        self.scene = scene.map(Rc::new);
        for stage in &self.stages {
            stage.update(cx, |_, cx| cx.notify());
        }
        cx.notify();
    }

    fn ui<'a>(&self, window: &Window, cx: &'a App) -> Ui<'a> {
        Ui {
            palette: palette::current(cx),
            labels: self.labels,
            art: self.art.read(cx),
            zoom: zoom(window),
        }
    }

    fn touch(&self, scene: &BoardScene) -> Touch<'_> {
        Touch {
            input: &self.input,
            operable: scene.operable,
        }
    }
}

impl Render for Board {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(scene) = &self.scene else {
            return div().into_any_element();
        };
        let cancel = self.input.cancel.clone();
        let scene = scene.clone();
        let stages = self.stages.clone();
        let board = cx.weak_entity();
        let cut = self.cut.clone();
        div()
            .id(ids::PLAY_FIELD)
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(palette::current(cx).panel)
            .test_support()
            // 盤面の余白をクリックすると選択を解除する。クリックを処理する子要素はイベントの伝播を止める。
            .on_click(move |_, window, cx| cancel(&(), window, cx))
            .child(zoomed(move |fit, window, cx| {
                cut.set(fit.cut);
                let cached =
                    |stage: Stage| stages[stage.index()].clone().cached(stage.style(&scene));
                let (top, bottom) = (scene.bottom.other(), scene.bottom);
                let Some(board) = board.upgrade() else {
                    return div().into_any_element();
                };
                let board = board.read(cx);
                let ui = board.ui(window, cx);
                let touch = board.touch(&scene);
                div()
                    .relative()
                    .size_full()
                    .text_color(ui.palette.text)
                    .child(cached(Stage::Field(top)))
                    .child(middle_line(ui))
                    .child(cached(Stage::Field(bottom)))
                    .child(cached(Stage::Hand(bottom)))
                    .child(cached(Stage::Hand(top)))
                    .child(turn_disc(ui, &scene, touch))
                    .children(result_plate(ui, &scene))
                    .into_any_element()
            }))
            .into_any_element()
    }
}

/// 段のビュー。盤面が生きている間だけ描く。
struct StageView {
    board: WeakEntity<Board>,
    stage: Stage,
    /// マウスを乗せて下へ出している、隠れた札。
    out: Option<usize>,
}

impl StageView {
    fn hovered(&mut self, slot: usize, over: bool, cx: &mut Context<Self>) {
        let out = if over {
            Some(slot)
        } else {
            self.out.filter(|&out| out != slot)
        };
        if self.out != out {
            self.out = out;
            cx.notify();
        }
    }
}

impl Render for StageView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(board) = self.board.upgrade() else {
            return div().into_any_element();
        };
        let board = board.read(cx);
        (board.stage_drawn)(self.stage);
        let Some(scene) = &board.scene else {
            return div().into_any_element();
        };
        let ui = board.ui(window, cx);
        let touch = board.touch(scene);
        let seat = match self.stage {
            Stage::Field(seat) => return board_row(ui, scene, seat, touch),
            Stage::Hand(seat) => seat,
        };
        let view = scene.board.seat(seat);
        let class = scene.classes[seat.index()];
        let layer = div().relative().size_full();
        if seat == scene.bottom {
            return layer
                .children(leader_bar(ui, scene, seat, 531., touch))
                .children(crest_row(ui, view, 12., 538., false))
                .child(count_box(ui, view, class, 12., 579., false))
                .child(pp_box(ui, scene, view, 420.))
                .children(extra_pp(ui, view, 488., touch))
                .child(deck_pile(ui, view, 548.))
                .child(hand_row(ui, scene, seat, 578., None, touch))
                .into_any_element();
        }
        let cut = board.cut.get();
        // 攻撃や効果の対象を選ぶ間は、リーダーを隠さないように手札を下げない。
        let peek = (cut > 0. && scene.marks.targets.is_empty()).then(|| Peek {
            cut,
            out: self.out,
            hover: Rc::new(cx.listener(|this, &(slot, over): &(usize, bool), _, cx| {
                this.hovered(slot, over, cx);
            })),
        });
        layer
            .children(leader_bar(ui, scene, seat, 143., touch))
            .children(crest_row(ui, view, 856., 141., true))
            .child(if is_compact(cut) {
                compact_counts(ui, view, class)
            } else {
                count_box(ui, view, class, 946., 14., true)
            })
            .child(pp_box(ui, scene, view, 232.))
            .children(extra_pp(ui, view, 182., touch))
            .child(deck_pile(ui, view, 63.))
            .child(hand_row(ui, scene, seat, 6., peek.as_ref(), touch))
            .into_any_element()
    }
}

/// 盤面の座標（等倍）に置く要素。
pub(crate) fn at(left: f32, top: f32) -> Div {
    div().absolute().left(unit(left)).top(unit(top))
}

/// 行き先・選べる対象の上に重ねる点滅する枠。
pub(crate) fn pulse(palette: &'static Palette, id: String, radius: f32) -> impl IntoElement {
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .rounded(unit(radius))
        .border(unit(2.))
        .border_color(palette.target)
        .with_animation(
            cardsim_gui_parts::id(id),
            Animation::new(Duration::from_millis(PULSE_MS))
                .repeat_synced()
                .with_easing(pulsating_between(0.25, 1.0)),
            gpui_kit::Styled::opacity,
        )
}
