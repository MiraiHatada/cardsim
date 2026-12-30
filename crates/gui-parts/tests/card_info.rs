//! カード情報欄の絵の大きさ、要素の並び、スクロールを確かめる。

use std::path::{Path, PathBuf};

use cardsim_app::{AltForm, AltFormInfo, CardId, CardInfo, CardKind, EvolvedLine, Labels, Theme};
use cardsim_gui_parts::art::{ArtSize, ArtStore};
use cardsim_gui_parts::palette;
use cardsim_gui_parts::widgets::{CardInfoPanel, InfoCard, Ui, card_info_panel, info_art_size};
use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyElement, AnyWindowHandle, App, Bounds, Context, Entity, IntoElement, Render, Role,
    ScrollDelta, TestAppContext, TestSupportExt as _, Window, WindowBounds, WindowOptions, div,
    point, px,
};

/// カード情報欄のID。
const PANEL: &str = "info";

/// 欄1つだけを左上に描く。
struct Host {
    card: Option<InfoCard>,
    width: f32,
    height: f32,
    reserved: f32,
    /// 画面ごとの行として渡す文。
    row: Option<&'static str>,
    art: Entity<ArtStore>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = Ui {
            palette: palette::current(cx),
            labels: Labels::default(),
            art: self.art.read(cx),
            zoom: 1.,
        };
        let rows = self.row.map(|row| -> AnyElement {
            gpui_kit::div()
                .id("row")
                .role(Role::Label)
                .aria_value(row)
                .h(px(20.))
                .child(row)
                .test_support()
                .into_any_element()
        });
        div().size_full().child(
            card_info_panel(
                ui,
                PANEL,
                CardInfoPanel {
                    card: self.card.as_ref(),
                    width: self.width,
                    height: self.height,
                    reserved: self.reserved,
                    rows,
                },
            )
            .test_support(),
        )
    }
}

/// 対局検証の欄の大きさ。
fn play(card: Option<InfoCard>) -> Config {
    Config {
        card,
        width: 404.,
        height: 480.,
        reserved: 200.,
        row: None,
        images: None,
    }
}

struct Config {
    card: Option<InfoCard>,
    width: f32,
    height: f32,
    reserved: f32,
    row: Option<&'static str>,
    images: Option<PathBuf>,
}

/// 絵の読み込み処理を済ませてからテスト用の窓を開き、欄を描く。
fn open(cx: &mut TestAppContext, config: Config) -> AnyWindowHandle {
    let art = cx.update(|cx| {
        gpui_kit::init(cx);
        palette::set_theme(Theme::default(), cx);
        let art = cx.new(|_| ArtStore::new(config.images.clone()));
        if let Some(key) = config.card.as_ref().and_then(|card| card.image_key.clone()) {
            art.update(cx, |art, cx| art.request(&[(key, ArtSize::Detail)], cx));
        }
        art
    });
    cx.run_until_parked();
    let options = cx.update(|cx| WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::maximized(None, cx))),
        ..Default::default()
    });
    let Config {
        card,
        width,
        height,
        reserved,
        row,
        ..
    } = config;
    let host = move || Host {
        card,
        width,
        height,
        reserved,
        row,
        art,
    };
    let task = cx.update(|cx| gpui_kit::open_window(options, cx, move |_, cx| cx.new(|_| host())));
    let (window, _) = cx
        .foreground_executor()
        .block_test(task)
        .expect("open the test window");
    let handle: AnyWindowHandle = window;
    render(cx, handle);
    handle
}

fn render(cx: &mut TestAppContext, handle: AnyWindowHandle) {
    cx.update_window(handle, |_, window: &mut Window, cx| window.render_frame(cx))
        .expect("the window is open");
}

fn with_window<R>(
    cx: &mut TestAppContext,
    handle: AnyWindowHandle,
    f: impl FnOnce(&mut Window, &mut App) -> R,
) -> R {
    cx.update_window(handle, |_, window, cx| f(window, cx))
        .expect("the window is open")
}

/// `card-info-{name}` ディレクトリに公式の画像と同じ大きさの絵を1枚置く。
fn images(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("card-info-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a temporary directory");
    image::RgbaImage::from_pixel(530, 687, image::Rgba([200, 40, 40, 255]))
        .save(dir.join("art.png"))
        .expect("the PNG is written");
    dir
}

fn card(info: CardInfo) -> InfoCard {
    InfoCard {
        image_key: Some("art".to_string()),
        info,
    }
}

fn info(kind: CardKind, text: &str) -> CardInfo {
    CardInfo {
        id: CardId::new(1),
        name: "test card".to_string(),
        cost: 9,
        kind,
        atk: 7,
        life: 7,
        tribes: Vec::new(),
        text: text.to_string(),
        evolved: None,
        alt_forms: Vec::new(),
    }
}

fn long_text() -> String {
    vec!["a long line of the text of the card"; 60].join("\n")
}

/// 欄の高さから見出しの高さ30と文面に残す高さを引く。絵の幅の上限は欄の幅から左右の余白を10ずつ引いた値。
#[test]
fn the_art_fills_what_the_panel_leaves_above_the_text() {
    let close = |size: Option<(f32, f32)>, width: f32, height: f32| {
        let size = size.expect("there is room for the art");
        assert!((size.0 - width).abs() < 0.05, "width {size:?}");
        assert!((size.1 - height).abs() < 0.05, "height {size:?}");
    };
    // `480 − 30 − 200 = 250`。幅は `250 × 530 / 687`。
    close(info_art_size(404., 480., 200.), 192.87, 250.);
    // 高さを `800 − 30 − 370 = 400` にすると幅が約309になる。幅を上限の300に抑えるので、高さは `300 × 687 / 530`。
    close(info_art_size(320., 800., 370.), 300., 388.87);
    // `600 − 30 − 370 = 200`。
    close(info_art_size(320., 600., 370.), 154.29, 200.);
}

#[test]
fn a_panel_without_room_for_the_art_has_none() {
    assert_eq!(info_art_size(404., 230., 200.), None);
    assert_eq!(info_art_size(404., 100., 200.), None);
    assert_eq!(info_art_size(20., 480., 200.), None);
}

#[gpui_kit::test]
fn the_art_has_one_size_whatever_the_text(cx: &mut TestAppContext) {
    let sizes: Vec<_> = ["short", "long"]
        .into_iter()
        .map(|which| {
            let text = if which == "short" {
                "a".to_string()
            } else {
                long_text()
            };
            let config = Config {
                images: Some(images(which)),
                ..play(Some(card(info(CardKind::Follower, &text))))
            };
            let handle = open(cx, config);
            with_window(cx, handle, |window, _| {
                window.find("info-art").bounds().size
            })
        })
        .collect();
    assert_eq!(sizes[0], sizes[1]);
    assert!((f32::from(sizes[0].height) - 250.).abs() < 1.5, "{sizes:?}");
}

#[gpui_kit::test]
fn a_card_without_a_picture_starts_at_the_name(cx: &mut TestAppContext) {
    let handle = open(cx, play(Some(card(info(CardKind::Follower, "a")))));
    with_window(cx, handle, |window, _| {
        assert!(window.try_find("info-art").is_none());
        let body = window.find("info-body").bounds();
        assert_eq!(window.find("info-name").bounds().top(), body.top());
    });
}

#[gpui_kit::test]
fn a_panel_with_no_card_asks_for_a_click(cx: &mut TestAppContext) {
    let handle = open(cx, play(None));
    with_window(cx, handle, |window, _| {
        assert_eq!(
            window.find("info-empty").value(),
            Some("カードをクリックすると詳細表示")
        );
        assert!(window.try_find("info-name").is_none());
    });
}

#[gpui_kit::test]
fn the_numbers_are_the_stats_of_a_follower_and_the_cost_and_kind_of_others(
    cx: &mut TestAppContext,
) {
    for (kind, numbers) in [
        (CardKind::Follower, "9/7/7"),
        (CardKind::Spell, "コスト9 スペル"),
        (CardKind::Amulet, "コスト9 アミュレット"),
    ] {
        let handle = open(cx, play(Some(card(info(kind, "a")))));
        with_window(cx, handle, |window, _| {
            assert_eq!(window.find("info-numbers").value(), Some(numbers));
        });
    }
}

#[gpui_kit::test]
fn a_long_name_wraps_and_the_numbers_stay_on_one_line(cx: &mut TestAppContext) {
    let mut long = info(CardKind::Follower, "a");
    long.name = "a very long name of a card ".repeat(4);
    let handle = open(cx, play(Some(card(long))));
    with_window(cx, handle, |window, _| {
        let panel = window.find(PANEL).bounds();
        let name = window.find("info-name").bounds();
        let numbers = window.find("info-numbers").bounds();
        assert!(name.size.height > numbers.size.height * 1.5, "{name:?}");
        assert!(numbers.left() >= name.right(), "{numbers:?}");
        assert!(numbers.right() <= panel.right(), "{numbers:?}");
    });
}

#[gpui_kit::test]
fn the_heading_stays_while_the_text_scrolls(cx: &mut TestAppContext) {
    let handle = open(cx, play(Some(card(info(CardKind::Follower, &long_text())))));
    let (heading, name) = with_window(cx, handle, |window, _| {
        (
            window.find("info-heading").bounds(),
            window.find("info-name").bounds(),
        )
    });
    with_window(cx, handle, |window, cx| {
        window.scroll(
            "info-body",
            ScrollDelta::Pixels(point(px(0.), px(-100.))),
            cx,
        );
    });
    render(cx, handle);
    with_window(cx, handle, |window, _| {
        assert_eq!(window.find("info-heading").bounds(), heading);
        assert!(window.find("info-name").bounds().top() < name.top());
    });
}

/// 画面ごとの行は、名前の行と文面の間に出る。渡さなければ場所を取らない。
#[gpui_kit::test]
fn the_rows_of_the_screen_sit_between_the_name_and_the_text(cx: &mut TestAppContext) {
    let mut tops = Vec::new();
    for row in [Some("class and rarity"), None] {
        let config = Config {
            row,
            ..play(Some(card(info(CardKind::Follower, "a"))))
        };
        let handle = open(cx, config);
        with_window(cx, handle, |window, _| {
            let name = window.find("info-name").bounds();
            let text = window.find("info-text").bounds();
            if row.is_some() {
                let shown = window.find("row");
                assert_eq!(shown.value(), Some("class and rarity"));
                assert!(shown.bounds().top() >= name.bottom());
                assert!(shown.bounds().bottom() <= text.top());
            } else {
                assert!(window.try_find("row").is_none());
            }
            tops.push(f32::from(text.top() - name.bottom()));
        });
    }
    // 行の高さ20と行間の余白8の分だけ文面が下がる。
    assert!((tops[0] - tops[1] - 28.).abs() < 0.5, "{tops:?}");
}

#[gpui_kit::test]
fn the_evolved_text_is_shown_once_more_only_when_it_differs(cx: &mut TestAppContext) {
    let same = open(cx, play(Some(card(info(CardKind::Follower, "a\nb")))));
    with_window(cx, same, |window, _| {
        assert_eq!(window.find("info-text").value(), Some("a\nb"));
        assert!(window.try_find("info-evolved").is_none());
    });
    let mut differing = info(CardKind::Follower, "a");
    let line = |text: &str, in_body| EvolvedLine {
        text: text.to_string(),
        in_body,
    };
    differing.evolved = Some(vec![vec![line("a", true)], vec![line("b", false)]]);
    let handle = open(cx, play(Some(card(differing))));
    with_window(cx, handle, |window, _| {
        assert_eq!(window.find("info-evolved").value(), Some("進化後"));
        let common = window.find("info-evolved-line-0");
        let new = window.find("info-evolved-line-1");
        assert_eq!(common.value(), Some("a"));
        assert_eq!(new.value(), Some("b"));
        // 本体にもある行だけに、薄い色に対応する読み上げ用の補足が付く。
        assert_eq!(common.description(), Some("本体にもある行"));
        assert_eq!(new.description(), None);
        assert!(new.bounds().top() > common.bounds().bottom());
    });
}

#[gpui_kit::test]
fn each_alternate_form_has_a_frame_below_the_text(cx: &mut TestAppContext) {
    let mut with_forms = info(CardKind::Follower, "a");
    with_forms.alt_forms = vec![
        AltFormInfo {
            form: AltForm::Accelerate,
            cost: 1,
            text: "draw".to_string(),
        },
        AltFormInfo {
            form: AltForm::Crystallize,
            cost: 2,
            text: "heal".to_string(),
        },
    ];
    let handle = open(cx, play(Some(card(with_forms))));
    with_window(cx, handle, |window, _| {
        let text = window.find("info-text").bounds();
        let first = window.find("info-form-0");
        let second = window.find("info-form-1");
        assert_eq!(first.value(), Some("アクセラレート　コスト1・スペル\ndraw"));
        assert_eq!(second.value(), Some("結晶　コスト2・アミュレット\nheal"));
        assert!(first.bounds().top() >= text.bottom());
        assert!(second.bounds().top() >= first.bounds().bottom());
    });
}
