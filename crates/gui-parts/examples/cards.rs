//! 札・行・枚数の部品を試せるウィンドウ。
//!
//! 仮のカード名と枚数で操作を試す。カードの目録もゲームのルールも参照しない。
//!
//! - `--theme <名前>`：配色。ウィンドウ上部のボタンでも切り替えられる。
//! - `--images <ディレクトリ>`：PNGをファイル名順に使う。省略すると絵は表示しない。
//! - `--card <幅>`・`--row <幅>`：札と行の初期幅。
//! - `--shot <PNG>`：ウィンドウを表示せずに描画し、PNGへ保存して終了する。

#![allow(
    clippy::print_stderr,
    reason = "a command reports its errors to the console"
)]

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use cardsim_app::{CardKind, Class, Evolution, Labels, Theme};
use cardsim_gui_parts::art::{ArtSize, ArtStore};
use cardsim_gui_parts::palette::{self, Palette};
use cardsim_gui_parts::widgets::{
    CardFace, CardFrame, CardNumbers, CardPress, CardRow, CardSize, CopyEdit, RowMark, StatValues,
    Ui, card_row, counted_card,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, AnyWindowHandle, AsyncApp, Bounds, Context, Entity, IntoElement, Render,
    TestSupportExt as _, Window, WindowBounds, WindowOptions, div, px, size,
};

/// カード1種類あたりの枚数の上限。
const LIMIT: u8 = 3;
/// 札の幅の選択肢。最初がデッキ編集の最低の幅。
const WIDTHS: [f32; 3] = [112., 132., 168.];
/// 行の幅の選択肢。
const ROW_WIDTHS: [f32; 3] = [340., 240., 180.];
/// 窓の幅と高さ。
const WINDOW: (f32, f32) = (1000., 780.);
/// 残しておく出来事の数。
const LOG: usize = 14;
/// 撮る前に絵の読み込みを待つ間隔と回数。
const SHOT_STEP: Duration = Duration::from_millis(20);
const SHOT_STEPS: usize = 500;

struct Card {
    name: &'static str,
    class: Class,
    kind: CardKind,
    cost: i32,
    stats: Option<(i32, i32)>,
    mark: Option<RowMark<'static>>,
    count: u8,
}

/// 枚数の下限と上限、使用不可、変更の印、長い名前を試すカード。
fn cards() -> Vec<Card> {
    let card = |name, class, kind, cost, stats, mark, count| Card {
        name,
        class,
        kind,
        cost,
        stats,
        mark,
        count,
    };
    let (follower, spell, amulet) = (CardKind::Follower, CardKind::Spell, CardKind::Amulet);
    vec![
        card(
            "二枚の竜",
            Class::Dragon,
            follower,
            1,
            Some((1, 2)),
            None,
            2,
        ),
        card(
            "上限の剣士",
            Class::Sword,
            follower,
            2,
            Some((2, 2)),
            None,
            3,
        ),
        card(
            "まだ無い妖精",
            Class::Forest,
            follower,
            2,
            Some((2, 1)),
            None,
            0,
        ),
        card("一枚の呪文", Class::Rune, spell, 3, None, None, 1),
        card(
            "使えない祈り",
            Class::Haven,
            amulet,
            4,
            None,
            Some(RowMark::Unusable("Banned")),
            2,
        ),
        card(
            "強くなった機械",
            Class::Portal,
            follower,
            5,
            Some((4, 4)),
            Some(RowMark::Changed("3/3→4/4")),
            3,
        ),
        card(
            "とても長い名前を持つ夜の館の主人とその従者たち",
            Class::Abyss,
            follower,
            10,
            Some((10, 10)),
            Some(RowMark::Changed("Text")),
            1,
        ),
        card("だれでも使える石", Class::Neutral, amulet, 0, None, None, 3),
    ]
}

struct Gallery {
    cards: Vec<Card>,
    keys: Vec<String>,
    art: Entity<ArtStore>,
    picked: Option<usize>,
    width: f32,
    row_width: f32,
    log: Vec<String>,
    presses: usize,
}

impl Gallery {
    fn new(images: Option<PathBuf>, width: f32, row_width: f32, cx: &mut Context<Self>) -> Self {
        let cards = cards();
        let keys = images
            .as_deref()
            .map_or_else(Vec::new, |dir| picture_keys(dir, cards.len()));
        let art = cx.new(|_| ArtStore::new(images));
        cx.observe(&art, |_, _, cx| cx.notify()).detach();
        let wanted: Vec<_> = keys
            .iter()
            .flat_map(|key| [(key.clone(), ArtSize::Card), (key.clone(), ArtSize::Band)])
            .collect();
        art.update(cx, |art, cx| art.request(&wanted, cx));
        Self {
            cards,
            keys,
            art,
            picked: Some(0),
            width,
            row_width,
            log: Vec::new(),
            presses: 0,
        }
    }

    fn press(&mut self, index: usize, press: CardPress, cx: &mut Context<Self>) {
        let card = &mut self.cards[index];
        match press {
            CardPress::Pick => self.picked = Some(index),
            CardPress::Add => card.count += 1,
            CardPress::Remove => card.count -= 1,
        }
        self.presses += 1;
        self.log
            .insert(0, format!("{}. {press:?}: {}", self.presses, card.name));
        self.log.truncate(LOG);
        cx.notify();
    }

    fn edit(&self, index: usize, cx: &Context<Self>) -> CopyEdit {
        CopyEdit {
            can_add: self.cards[index].count < LIMIT,
            remove_label: "Remove one".into(),
            add_label: "Add one".into(),
            press: Rc::new(cx.listener(move |this, press, _, cx| this.press(index, *press, cx))),
        }
    }

    fn tile(&self, ui: Ui, index: usize, cx: &Context<Self>) -> AnyElement {
        let card = &self.cards[index];
        let numbers = match (card.stats, card.kind) {
            (Some((atk, life)), _) => CardNumbers::Stats(StatValues {
                atk,
                life,
                printed_atk: atk,
                printed_life: life,
                max_life: None,
            }),
            (None, CardKind::Spell) => kind("Spell"),
            (None, _) => kind("Amulet"),
        };
        let face = CardFace {
            name: card.name,
            class: Some(card.class),
            kind: Some(card.kind),
            image_key: self.keys.get(index).map(String::as_str),
            evolution: Evolution::None,
            cost: Some((card.cost, card.cost)),
            keywords: Vec::new(),
            numbers,
            unusable: matches!(card.mark, Some(RowMark::Unusable(_))),
        };
        let frame = if self.picked == Some(index) {
            CardFrame::Picked
        } else {
            CardFrame::Plain
        };
        counted_card(
            ui,
            format!("card-{index}"),
            card.name,
            CardSize::tile(self.width),
            &face,
            frame,
            card.count,
            self.edit(index, cx),
        )
        .test_support()
        .into_any_element()
    }

    fn row(&self, ui: Ui, index: usize, editable: bool, cx: &Context<Self>) -> AnyElement {
        let card = &self.cards[index];
        let row = CardRow {
            name: card.name,
            cost: Some((card.cost, card.cost)),
            image_key: self.keys.get(index).map(String::as_str),
            count: card.count,
            mark: card.mark,
            picked: editable && self.picked == Some(index),
        };
        let (id, edit) = if editable {
            (format!("row-{index}"), Some(self.edit(index, cx)))
        } else {
            (format!("read-{index}"), None)
        };
        card_row(ui, id, card.name, &row, edit)
            .test_support()
            .into_any_element()
    }

    /// ウィンドウ上部の配色と幅の切り替えボタン。
    fn bar(&self, palette: &'static Palette, cx: &Context<Self>) -> AnyElement {
        let button = |id: String, on: bool| {
            div()
                .id(id.clone())
                .px(px(8.))
                .py(px(3.))
                .rounded(px(4.))
                .border_1()
                .border_color(palette.border)
                .when(on, |button| button.bg(palette.selected))
                .hover(|style| style.bg(palette.hover))
                .child(id)
        };
        let current = palette::current(cx);
        div()
            .flex()
            .flex_wrap()
            .gap(px(6.))
            .children(Theme::ALL.map(|theme| {
                button(
                    theme.name().to_string(),
                    std::ptr::eq(current, Palette::of(theme)),
                )
                .on_click(cx.listener(move |_, _, _, cx| {
                    palette::set_theme(theme, cx);
                    cx.notify();
                }))
            }))
            .children(WIDTHS.map(|width| {
                button(format!("card {width}"), self.width == width).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.width = width;
                        cx.notify();
                    },
                ))
            }))
            .children(ROW_WIDTHS.map(|width| {
                button(format!("row {width}"), self.row_width == width).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.row_width = width;
                        cx.notify();
                    },
                ))
            }))
            .into_any_element()
    }
}

fn kind(label: &'static str) -> CardNumbers<'static> {
    CardNumbers::Kind {
        label,
        countdown: None,
    }
}

impl Render for Gallery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = palette::current(cx);
        let ui = Ui {
            palette,
            labels: Labels::JA,
            art: self.art.read(cx),
        };
        let all = 0..self.cards.len();
        let rows = |editable| {
            div()
                .w(px(self.row_width))
                .border_t_1()
                .border_color(palette.border)
                .children(all.clone().map(|index| self.row(ui, index, editable, cx)))
        };
        div()
            .size_full()
            .p(px(12.))
            .bg(palette.background)
            .text_color(palette.text)
            .text_size(px(12.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(self.bar(palette, cx))
            .child(
                div()
                    .flex()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_wrap()
                            .content_start()
                            .gap(px(8.))
                            .children(all.clone().map(|index| self.tile(ui, index, cx))),
                    )
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .flex_col()
                            .gap(px(12.))
                            .child(rows(true))
                            .child(rows(false)),
                    ),
            )
            .child(
                div()
                    .text_color(palette.muted)
                    .children(self.log.iter().map(|line| div().child(line.clone()))),
            )
    }
}

/// PNGをファイル名順に最大 `count` 枚選び、拡張子を除いた名前をキーとして返す。
fn picture_keys(dir: &Path, count: usize) -> Vec<String> {
    let entries = std::fs::read_dir(dir)
        .unwrap_or_else(|error| fail(&format!("read {}: {error}", dir.display())));
    let mut keys: Vec<String> = entries
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let png = path.extension().is_some_and(|extension| extension == "png");
            png.then(|| path.file_stem()?.to_str().map(str::to_string))?
        })
        .collect();
    keys.sort();
    keys.truncate(count);
    keys
}

/// 画像の読み込みとウィンドウのサイズ変更を待って撮影する。
/// 非表示のウィンドウでは、サイズ変更を要求し直して何度か描画しないと反映されない。
async fn shoot(
    window: AnyWindowHandle,
    view: Entity<Gallery>,
    path: PathBuf,
    cx: &mut AsyncApp,
) -> Result<(), String> {
    let (width, height) = WINDOW;
    let mut ready = false;
    for _ in 0..SHOT_STEPS {
        ready = cx
            .update_window(window, |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
                let now = window.viewport_size();
                let sized = (now.width.as_f32() - width).abs() <= 1.
                    && (now.height.as_f32() - height).abs() <= 1.;
                if !sized {
                    window.resize(size(px(width + 64.), px(height + 64.)));
                    window.resize(size(px(width), px(height)));
                }
                sized && view.read(cx).art.read(cx).pending() == 0
            })
            .map_err(|error| error.to_string())?;
        if ready {
            break;
        }
        cx.background_executor().timer(SHOT_STEP).await;
    }
    if !ready {
        return Err("the window did not reach its size or load its pictures in time".to_string());
    }
    cx.update_window(window, |_, window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
        let image = window
            .render_to_image()
            .map_err(|error| error.to_string())?;
        image.save(&path).map_err(|error| error.to_string())
    })
    .map_err(|error| error.to_string())?
}

fn fail(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(1);
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut theme, mut images, mut shot) = (Theme::default(), None, None);
    let (mut width, mut row_width) = (WIDTHS[0], ROW_WIDTHS[0]);
    let number = |text: &str| {
        text.parse()
            .unwrap_or_else(|_| fail(&format!("not a width: {text}")))
    };
    while let Some(name) = args.next() {
        let Some(value) = args.next() else {
            fail(&format!("{name} needs a value"));
        };
        match name.as_str() {
            "--theme" => {
                theme = Theme::parse(&value)
                    .unwrap_or_else(|| fail(&format!("unknown theme: {value}")));
            }
            "--images" => images = Some(PathBuf::from(value)),
            "--card" => width = number(&value),
            "--row" => row_width = number(&value),
            "--shot" => shot = Some(PathBuf::from(value)),
            _ => fail(&format!("unknown argument: {name}")),
        }
    }
    let app = gpui_kit::application().with_assets(gpui_kit::assets::Assets);
    app.run(move |cx| {
        gpui_kit::init(cx);
        palette::set_theme(theme, cx);
        let bounds = Bounds::centered(None, size(px(WINDOW.0), px(WINDOW.1)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            show: shot.is_none(),
            focus: shot.is_none(),
            ..Default::default()
        };
        let opening = gpui_kit::open_window(options, cx, move |_, cx| {
            cx.new(|cx| Gallery::new(images, width, row_width, cx))
        });
        cx.spawn(async move |cx| {
            let (window, view) = match opening.await {
                Ok(opened) => opened,
                Err(error) => fail(&format!("failed to open the window: {error}")),
            };
            if let Some(path) = shot {
                if let Err(error) = shoot(window, view, path, cx).await {
                    fail(&format!("failed to take the picture: {error}"));
                }
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.on_window_closed(|cx, _| cx.quit()).detach();
    });
}
