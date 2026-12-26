//! 盤面から画面へ返す入力。

use std::rc::Rc;

use cardsim_app::{CardInfo, DiscName, Seat, Zone};
use cardsim_gui_parts::palette::Palette;
use cardsim_gui_parts::widgets::Handler;
use gpui_kit::prelude::*;
use gpui_kit::{App, ClickEvent, Div, Entity, Stateful, Window};

use crate::drag::{DragCard, DragPreview};

/// 詳細を出すカード。
#[derive(Clone, Debug)]
pub struct InfoCard {
    pub image_key: Option<String>,
    pub info: CardInfo,
}

/// 盤面での操作を画面に知らせるコールバック。
/// 操作を受けない盤面（[`BoardScene::operable`](crate::BoardScene::operable) が偽）は、`inspect`・`cancel`・`latest` だけを返す。
#[derive(Clone)]
pub struct BoardInput {
    /// クリックしたカードに詳細情報があれば `press` より先に呼ぶ。
    pub inspect: Handler<InfoCard>,
    /// 盤面の場所をクリックした。
    pub press: Handler<Zone>,
    /// `.0` のカードを `.1` に落とした。
    pub drop: Handler<(Zone, Zone)>,
    /// カードをつかみ始めた。カーソルに付ける絵を返す。
    pub drag: DragHandler,
    /// 盤面の余白をクリックすると選択を解除する。操作を受けない盤面では、場の空き枠をクリックしても呼ぶ。
    pub cancel: Handler<()>,
    /// 「ターン終了」の丸を押した。
    pub end_turn: Handler<()>,
    /// 「最新の手へ戻る」の丸を押した。操作を受けない盤面でも呼ぶ。
    pub latest: Handler<()>,
    /// 番の側の「PP+1」を押した。有効化と解除を切り替える。
    pub extra_pp: Handler<()>,
}

/// つかんだカードを受け、カーソルに付ける絵を返す関数。
pub type DragHandler = Rc<dyn Fn(&DragCard, &mut Window, &mut App) -> Entity<DragPreview>>;

/// 盤面の要素と [`BoardInput`] の間に立ち、`operable` が偽なら対局の操作を返さない。
/// 要素は `BoardInput` の `press`・`drop`・`drag` を直接呼ばず、必ずここを通す。
#[derive(Clone, Copy)]
pub(crate) struct Touch<'a> {
    pub input: &'a BoardInput,
    pub operable: bool,
}

/// クリックを盤面の余白に伝えずに `call` を呼ぶ。
fn on_press(call: &Handler<()>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
    let call = call.clone();
    move |_, window, cx| {
        cx.stop_propagation();
        call(&(), window, cx);
    }
}

impl Touch<'_> {
    /// 右の丸。過去の手から戻るのは、対局を動かさないのでいつでも受ける。
    pub(crate) fn press_disc(
        self,
        disc: DiscName,
    ) -> Option<impl Fn(&ClickEvent, &mut Window, &mut App) + use<>> {
        match disc {
            DiscName::Latest => Some(on_press(&self.input.latest)),
            DiscName::EndTurn => self.operable.then(|| on_press(&self.input.end_turn)),
            DiscName::Waiting | DiscName::Record | DiscName::Over | DiscName::Mulligan => None,
        }
    }

    /// 「PP+1」。`owned` は持ち主の番でエクストラPPの権利があるか。
    pub(crate) fn press_extra_pp(
        self,
        owned: bool,
    ) -> Option<impl Fn(&ClickEvent, &mut Window, &mut App) + use<>> {
        (self.operable && owned).then(|| on_press(&self.input.extra_pp))
    }

    /// カードかリーダーのクリック。`info` があれば詳細を出してから場所を返す。
    pub(crate) fn press(
        self,
        zone: Zone,
        info: Option<InfoCard>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
        let inspect = self.input.inspect.clone();
        let press = self.operable.then(|| self.input.press.clone());
        move |_, window, cx| {
            // マリガンでも手を確定するときでも、盤面が変わる前にカードの詳細を表示する。
            if let Some(card) = &info {
                inspect(card, window, cx);
            }
            cx.stop_propagation();
            if let Some(press) = &press {
                press(&zone, window, cx);
            }
        }
    }

    /// 場の空いた所のクリック。操作を受けない盤面でも選択は解ける。
    pub(crate) fn press_field(
        self,
        seat: Seat,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
        let press = self.operable.then(|| self.input.press.clone());
        let cancel = self.input.cancel.clone();
        move |_, window, cx| {
            cx.stop_propagation();
            match &press {
                Some(press) => press(&Zone::field(seat), window, cx),
                None => cancel(&(), window, cx),
            }
        }
    }

    /// `tile` をつかめるようにする。カーソルに付ける絵は画面側で作る。
    pub(crate) fn drag_source(
        self,
        tile: Stateful<Div>,
        from: Zone,
        name: String,
    ) -> Stateful<Div> {
        if !self.operable {
            return tile;
        }
        let drag = self.input.drag.clone();
        tile.on_drag(
            DragCard {
                from,
                name: name.into(),
            },
            move |card, _offset, window, cx| drag(card, window, cx),
        )
    }

    /// `element` を `froms` のカードの落とし先にする。ドラッグ中に指している間は色を付ける。
    pub(crate) fn droppable(
        self,
        palette: &'static Palette,
        element: Stateful<Div>,
        froms: &[Zone],
        onto: Zone,
    ) -> Stateful<Div> {
        if !self.operable || froms.is_empty() {
            return element;
        }
        let froms: Rc<[Zone]> = froms.into();
        let hover = froms.clone();
        let drop = self.input.drop.clone();
        element
            .drag_over::<DragCard>(move |style, drag, _, _| {
                if hover.contains(&drag.from) {
                    style.bg(palette.drop_hover)
                } else {
                    style
                }
            })
            .can_drop(move |value, _, _| {
                value
                    .downcast_ref::<DragCard>()
                    .is_some_and(|drag| froms.contains(&drag.from))
            })
            .on_drop(move |drag: &DragCard, window, cx| {
                cx.stop_propagation();
                drop(&(drag.from, onto), window, cx);
            })
    }
}
