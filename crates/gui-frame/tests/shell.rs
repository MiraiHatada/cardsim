//! 枠の振る舞い：画面の切り替え、メニュー、題名、知らせ、設定の保存。
//!
//! 画面は、押した回数を数えるだけの作り物を使う。

use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use cardsim_app::{
    AgentKind, Cards, Locale, Match, MenuName, Notice, ScreenName, Session, Settings, Theme,
};
use cardsim_gui_frame::{
    About, MenuItem, OpenMenu, Request, Screen, ScreenEntry, ScreenMenus, SettingsStore, Shared,
    Shell, ShowScreen, ThemeDark, ThemeLight, ids,
};
use cardsim_gui_parts::{id, palette};
use gpui_kit::base::Root;
use gpui_kit::prelude::*;
use gpui_kit::test::{TestEventExt as _, TestWindowExt as _};
use gpui_kit::{
    AnyWindowHandle, App, Bounds, Context, ElementId, Entity, FocusHandle, Focusable, IntoElement,
    Render, TestAppContext, VisualTestContext, Window, WindowBounds, WindowOptions, div,
};

gpui_kit::actions!(shell_test, [Count, Never]);

/// 操作 `Count` を受けた回数を数える画面。
struct Counter {
    focus: FocusHandle,
    count: usize,
}

impl Focusable for Counter {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Counter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Count, _, cx| {
                this.count += 1;
                cx.notify();
            }))
            .on_action(cx.listener(|_, _: &Never, _, _| panic!("a disabled item was chosen")))
    }
}

#[cfg(feature = "control")]
impl cardsim_gui_frame::control::Controlled for Counter {
    fn state(&self, _cx: &App) -> serde_json::Value {
        serde_json::json!({})
    }
}

impl Screen for Counter {
    const NAME: ScreenName = ScreenName::Play;

    fn title_detail(&self, _cx: &App) -> Option<String> {
        (self.count > 0).then(|| format!("{}", self.count))
    }

    fn menus(&self, _cx: &App) -> ScreenMenus {
        ScreenMenus {
            edit: vec![MenuItem::action("undo", Count)],
            own: Some((
                MenuName::Game,
                vec![
                    MenuItem::enabled_if(false, "never", Never),
                    MenuItem::action("count", Count),
                ],
            )),
            ..ScreenMenus::default()
        }
    }
}

/// 開いた枠。`built` は画面を作った回数。
struct Opened {
    handle: AnyWindowHandle,
    shell: Entity<Shell>,
    built: Rc<Cell<usize>>,
}

fn open(cx: &mut TestAppContext, settings: SettingsStore) -> Opened {
    cx.update(cardsim_gui_frame::init);
    let built = Rc::new(Cell::new(0));
    let counter = built.clone();
    cx.update(|cx| {
        let cards = Arc::new(Cards::default());
        let shared = Shared::new(cards, PathBuf::new(), None, settings, cx);
        let screens = vec![ScreenEntry::new(move |_, _, cx| {
            counter.set(counter.get() + 1);
            Counter {
                focus: cx.focus_handle(),
                count: 0,
            }
        })];
        let (window, shell) = gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::maximized(None, cx))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Shell::new(shared, screens, ScreenName::Play, window, cx)),
        )
        .expect("open the test window");
        Opened {
            handle: window.downcast::<Root>().expect("a Base Root").into(),
            shell,
            built,
        }
    })
}

impl Opened {
    fn render(&self, cx: &mut TestAppContext) {
        cx.update_window(self.handle, |_, window, cx| window.render_frame(cx))
            .expect("the window is open");
    }

    fn click(&self, cx: &mut TestAppContext, id: ElementId) {
        self.render(cx);
        cx.update_window(self.handle, |_, window, cx| window.click(id, cx))
            .expect("the window is open");
        self.render(cx);
    }

    fn press(&self, cx: &mut TestAppContext, key: &str) {
        self.render(cx);
        cx.update_window(self.handle, |_, window, cx| window.press(key, cx))
            .expect("the window is open");
        self.render(cx);
    }

    /// 開いたメニューの `index` 番の項目を押す。区切りも1つに数える。
    fn choose(&self, cx: &mut TestAppContext, index: usize) {
        self.render(cx);
        cx.update_window(self.handle, |_, window, cx| {
            window.within("popup-menu").click(index, cx);
        })
        .expect("the window is open");
        self.render(cx);
    }

    fn exists(&self, cx: &mut TestAppContext, id: impl Into<ElementId>) -> bool {
        self.render(cx);
        let id = id.into();
        cx.update_window(self.handle, |_, window, _| window.try_find(id).is_some())
            .expect("the window is open")
    }

    fn front(&self, cx: &TestAppContext) -> ScreenName {
        cx.update(|cx| self.shell.read(cx).front())
    }

    fn menu(&self, cx: &TestAppContext) -> Option<MenuName> {
        cx.update(|cx| self.shell.read(cx).menu_open())
    }

    fn title(&self, cx: &TestAppContext) -> String {
        cx.update(|cx| self.shell.read(cx).title().to_string())
    }

    fn count(&self, cx: &TestAppContext) -> usize {
        cx.update(|cx| {
            let counter = self.shell.read(cx).screen::<Counter>();
            counter.expect("the screen was opened").read(cx).count
        })
    }
}

#[gpui_kit::test]
fn a_screen_is_built_once_and_keeps_its_state_while_another_is_in_front(cx: &mut TestAppContext) {
    let opened = open(cx, SettingsStore::default());
    cx.dispatch_action(opened.handle, Count);
    assert_eq!(opened.count(cx), 1);

    opened.click(cx, ids::nav(ScreenName::Records));
    assert_eq!(opened.front(cx), ScreenName::Records);
    cx.dispatch_action(opened.handle, Count);
    assert_eq!(
        opened.count(cx),
        1,
        "a screen behind does not receive actions"
    );

    opened.click(cx, ids::nav(ScreenName::Play));
    assert_eq!(opened.front(cx), ScreenName::Play);
    cx.dispatch_action(opened.handle, Count);
    assert_eq!(opened.count(cx), 2, "the screen in front has the focus");
    assert_eq!(opened.built.get(), 1);
}

#[gpui_kit::test]
fn a_screen_that_does_not_exist_yet_says_so_and_still_takes_the_keys(cx: &mut TestAppContext) {
    let opened = open(cx, SettingsStore::default());
    assert!(!opened.exists(cx, ids::SHELL_UNAVAILABLE));
    opened.press(cx, "ctrl-3");
    assert_eq!(opened.front(cx), ScreenName::Records);
    assert!(opened.exists(cx, ids::SHELL_UNAVAILABLE));
    opened.press(cx, "ctrl-,");
    assert_eq!(opened.front(cx), ScreenName::Settings);
    opened.press(cx, "ctrl-1");
    assert_eq!(opened.front(cx), ScreenName::Play);
    assert!(!opened.exists(cx, ids::SHELL_UNAVAILABLE));
}

#[gpui_kit::test]
fn the_title_follows_the_screen_in_front_and_its_detail(cx: &mut TestAppContext) {
    let opened = open(cx, SettingsStore::default());
    assert_eq!(opened.title(cx), "cardsim 対局検証");
    cx.dispatch_action(opened.handle, Count);
    assert_eq!(opened.title(cx), "cardsim 対局検証 — 1");
    cx.dispatch_action(opened.handle, ShowScreen(ScreenName::Records));
    assert_eq!(opened.title(cx), "cardsim 記録");
}

#[gpui_kit::test]
fn a_menu_item_acts_on_the_screen_in_front_and_gives_the_focus_back(cx: &mut TestAppContext) {
    let opened = open(cx, SettingsStore::default());
    opened.click(cx, ids::menu(MenuName::Game));
    assert_eq!(opened.menu(cx), Some(MenuName::Game));

    opened.choose(cx, 0);
    assert_eq!(
        opened.menu(cx),
        Some(MenuName::Game),
        "a disabled item does not dismiss the menu"
    );
    opened.choose(cx, 1);
    assert_eq!(opened.menu(cx), None);
    assert_eq!(opened.count(cx), 1);

    cx.dispatch_action(opened.handle, Count);
    assert_eq!(opened.count(cx), 2, "the focus is back on the screen");
}

#[gpui_kit::test]
fn another_heading_opens_on_hover_only_while_a_menu_is_open(cx: &mut TestAppContext) {
    let opened = open(cx, SettingsStore::default());
    let hover = |cx: &mut TestAppContext, menu: MenuName| {
        opened.render(cx);
        cx.update_window(opened.handle, |_, window, cx| {
            let at = window.find(ids::menu(menu)).bounds().center();
            window.pointer_move(at, None, cx);
        })
        .expect("the window is open");
        opened.render(cx);
    };
    hover(cx, MenuName::Screen);
    assert_eq!(opened.menu(cx), None);

    opened.click(cx, ids::menu(MenuName::File));
    assert!(opened.exists(cx, id("popup-menu")));
    hover(cx, MenuName::Screen);
    assert_eq!(opened.menu(cx), Some(MenuName::Screen));

    opened.click(cx, ids::menu(MenuName::Screen));
    assert_eq!(opened.menu(cx), None, "pressing the open heading closes it");
}

/// 「編集」はファイルと画面の間に出て、画面が項目を入れれば開く。何も入れない画面では開かない。
#[gpui_kit::test]
fn the_edit_menu_sits_between_file_and_screen_and_stays_shut_when_empty(cx: &mut TestAppContext) {
    let screens = vec![
        ScreenEntry::new(|_, _, cx| Counter {
            focus: cx.focus_handle(),
            count: 0,
        }),
        ScreenEntry::new(|_, _, cx| Silent {
            focus: cx.focus_handle(),
        }),
    ];
    let opened = open_with(cx, screens, ScreenName::Play);
    opened.render(cx);

    // 見出しはファイル・編集・画面・対局・表示・ヘルプの順に左から並ぶ。
    let x = |menu: MenuName| -> f32 {
        cx.update_window(opened.handle, |_, window, _| {
            window.find(ids::menu(menu)).bounds().origin.x.into()
        })
        .expect("the window is open")
    };
    let xs = [
        MenuName::File,
        MenuName::Edit,
        MenuName::Screen,
        MenuName::Game,
        MenuName::View,
        MenuName::Help,
    ]
    .map(x);
    assert!(
        xs.windows(2).all(|pair| pair[0] < pair[1]),
        "the menu headings are in order: {xs:?}"
    );

    // 画面が入れた「元に戻す」は、選ぶと画面へ届く。
    opened.click(cx, ids::menu(MenuName::Edit));
    let open = cx.update(|cx| opened.shell.read(cx).menu_open());
    assert_eq!(open, Some(MenuName::Edit));
    cx.update_window(opened.handle, |_, window, cx| {
        window.within("popup-menu").click(0, cx);
    })
    .expect("the window is open");
    let count = cx.update(|cx| {
        let counter = opened.shell.read(cx).screen::<Counter>();
        counter.expect("the screen was opened").read(cx).count
    });
    assert_eq!(count, 1, "the edit item reaches the screen");

    // 何も入れない画面では、見出しはあっても開かない。
    cx.dispatch_action(opened.handle, ShowScreen(ScreenName::Records));
    opened.render(cx);
    assert!(opened.exists(cx, ids::menu(MenuName::Edit)));
    opened.click(cx, ids::menu(MenuName::Edit));
    let open = cx.update(|cx| opened.shell.read(cx).menu_open());
    assert_eq!(open, None, "an empty Edit menu does not open");
    opened.press(cx, "alt-e");
    let open = cx.update(|cx| opened.shell.read(cx).menu_open());
    assert_eq!(open, None, "the access key does not open it either");
}

#[gpui_kit::test]
fn the_access_keys_open_only_the_menus_of_the_screen_in_front(cx: &mut TestAppContext) {
    let opened = open(cx, SettingsStore::default());
    opened.press(cx, "alt-g");
    assert_eq!(opened.menu(cx), Some(MenuName::Game));
    opened.press(cx, "escape");
    assert_eq!(opened.menu(cx), None);

    opened.press(cx, "ctrl-3");
    assert!(!opened.exists(cx, ids::menu(MenuName::Game)));
    opened.press(cx, "alt-g");
    assert_eq!(opened.menu(cx), None);
    opened.press(cx, "alt-f");
    assert_eq!(opened.menu(cx), Some(MenuName::File));
}

#[gpui_kit::test]
fn the_screen_menu_moves_between_the_screens(cx: &mut TestAppContext) {
    let opened = open(cx, SettingsStore::default());
    cx.dispatch_action(opened.handle, OpenMenu(MenuName::Screen));
    // ホーム、対局検証、デッキ編集の順。
    opened.choose(cx, 2);
    assert_eq!(opened.front(cx), ScreenName::Deck);
    assert_eq!(opened.menu(cx), None);
    // 移った先からもメニューが効く。
    cx.dispatch_action(opened.handle, OpenMenu(MenuName::Screen));
    opened.choose(cx, 1);
    assert_eq!(opened.front(cx), ScreenName::Play);
}

#[gpui_kit::test]
fn a_notice_of_the_frame_goes_away_by_itself(cx: &mut TestAppContext) {
    let opened = open(cx, SettingsStore::default());
    assert!(!opened.exists(cx, ids::SHELL_NOTICE));
    cx.dispatch_action(opened.handle, About);
    assert!(opened.exists(cx, ids::SHELL_NOTICE));

    // 途中でもう一度出すと、そこから数え直す。
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.dispatch_action(opened.handle, About);
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    assert!(opened.exists(cx, ids::SHELL_NOTICE));
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    assert!(!opened.exists(cx, ids::SHELL_NOTICE));
}

/// 一時ディレクトリの設定ファイル。`name` ごとに分ける。
fn temp_settings(name: &str, saved: &Settings) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cardsim-theme-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a temporary directory");
    let path = dir.join("settings.toml");
    saved.save(&path).expect("the settings are written");
    path
}

fn settings(theme: Theme, lang: Locale) -> Settings {
    Settings {
        theme,
        lang,
        ..Settings::default()
    }
}

#[gpui_kit::test]
fn the_theme_switches_and_is_saved(cx: &mut TestAppContext) {
    let light = settings(Theme::Light, Locale::Ja);
    let path = temp_settings("switch", &light);
    let store = SettingsStore::new(light.clone(), light, Some(path.clone()));
    let opened = open(cx, store);
    for (dark, theme) in [(true, Theme::Dark), (false, Theme::Light)] {
        if dark {
            cx.dispatch_action(opened.handle, ThemeDark);
        } else {
            cx.dispatch_action(opened.handle, ThemeLight);
        }
        assert_eq!(cx.update(|cx| palette::theme(cx)), theme);
        assert_eq!(Settings::load(&path).0.theme, theme);
    }
}

#[gpui_kit::test]
fn the_language_of_the_launch_argument_is_not_saved(cx: &mut TestAppContext) {
    let saved = settings(Theme::Light, Locale::Ja);
    let path = temp_settings("arguments", &saved);
    // `--lang en` で開いた状態。
    let current = settings(Theme::Light, Locale::En);
    let opened = open(cx, SettingsStore::new(saved, current, Some(path.clone())));
    cx.dispatch_action(opened.handle, ThemeDark);
    let written = Settings::load(&path).0;
    assert_eq!(written.theme, Theme::Dark);
    assert_eq!(written.lang, Locale::Ja);
}

#[gpui_kit::test]
fn choosing_the_theme_on_screen_saves_it(cx: &mut TestAppContext) {
    let saved = settings(Theme::Dark, Locale::Ja);
    let path = temp_settings("launch-theme", &saved);
    // 保存した値は暗で、`--theme light` で開いた状態。
    let current = settings(Theme::Light, Locale::Ja);
    let opened = open(cx, SettingsStore::new(saved, current, Some(path.clone())));
    assert_eq!(cx.update(|cx| palette::theme(cx)), Theme::Light);
    cx.dispatch_action(opened.handle, ThemeLight);
    assert_eq!(Settings::load(&path).0.theme, Theme::Light);
}

#[gpui_kit::test]
fn a_failure_to_save_the_settings_is_shown(cx: &mut TestAppContext) {
    let light = settings(Theme::Light, Locale::Ja);
    // ディレクトリには書けない。
    let path = temp_settings("failure", &light);
    let directory = path.parent().expect("a directory").to_path_buf();
    let opened = open(
        cx,
        SettingsStore::new(light.clone(), light, Some(directory)),
    );
    cx.dispatch_action(opened.handle, ThemeDark);
    assert_eq!(cx.update(|cx| palette::theme(cx)), Theme::Dark);
    assert!(opened.exists(cx, ids::SHELL_NOTICE));
}

/// 列の幅を置くと、設定のファイルに保存し、読み直すと同じ値になる。
#[gpui_kit::test]
fn column_widths_are_saved_to_the_settings_file(cx: &mut TestAppContext) {
    let light = settings(Theme::Light, Locale::Ja);
    let path = temp_settings("columns", &light);
    let store = cx.update(|cx| {
        cx.new(|_| SettingsStore::new(light.clone(), light.clone(), Some(path.clone())))
    });
    let widths: BTreeMap<String, f32> =
        [("name".to_string(), 210.), ("time".to_string(), 100.)].into();
    let result =
        cx.update(|cx| store.update(cx, |store, cx| store.set_column_widths(widths.clone(), cx)));
    assert_eq!(result, Ok(()));
    assert_eq!(
        cx.update(|cx| store.read(cx).column_widths().clone()),
        widths
    );
    let (saved, warnings) = Settings::load(&path);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(saved.record_columns, widths);
    assert_eq!(saved.theme, Theme::Light, "the other fields are kept");
}

/// 置き場の無い `SettingsStore` は、列の幅を覚えるだけでファイルを書かない。
#[gpui_kit::test]
fn column_widths_need_no_file_when_the_store_has_no_place(cx: &mut TestAppContext) {
    let light = settings(Theme::Light, Locale::Ja);
    let store = cx.update(|cx| cx.new(|_| SettingsStore::new(light.clone(), light.clone(), None)));
    let widths: BTreeMap<String, f32> = [("name".to_string(), 210.)].into();
    let result =
        cx.update(|cx| store.update(cx, |store, cx| store.set_column_widths(widths.clone(), cx)));
    assert_eq!(result, Ok(()));
    assert_eq!(
        cx.update(|cx| store.read(cx).column_widths().clone()),
        widths
    );
}

/// 何も持たない画面。頼みの宛先でない画面として開く。
struct Silent {
    focus: FocusHandle,
}

impl Focusable for Silent {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Silent {
    fn render(&mut self, _: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.focus)
    }
}

#[cfg(feature = "control")]
impl cardsim_gui_frame::control::Controlled for Silent {
    fn state(&self, _cx: &App) -> serde_json::Value {
        serde_json::json!({})
    }
}

impl Screen for Silent {
    const NAME: ScreenName = ScreenName::Records;
}

/// 頼みを受け取る画面。「対局を開く」の宛先になる。
struct Receiver {
    focus: FocusHandle,
    received: usize,
    title: Option<String>,
}

impl Focusable for Receiver {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Receiver {
    fn render(&mut self, _: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.focus)
    }
}

#[cfg(feature = "control")]
impl cardsim_gui_frame::control::Controlled for Receiver {
    fn state(&self, _cx: &App) -> serde_json::Value {
        serde_json::json!({})
    }
}

impl Screen for Receiver {
    const NAME: ScreenName = ScreenName::Play;

    fn accept(&mut self, request: Request, _cx: &mut Context<Self>) -> Result<(), Notice> {
        let Request::OpenMatch { title, .. } = request;
        self.received += 1;
        self.title = Some(title);
        Ok(())
    }
}

/// 頼みを断る画面。
struct Refuser {
    focus: FocusHandle,
    received: usize,
}

impl Focusable for Refuser {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Refuser {
    fn render(&mut self, _: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.focus)
    }
}

#[cfg(feature = "control")]
impl cardsim_gui_frame::control::Controlled for Refuser {
    fn state(&self, _cx: &App) -> serde_json::Value {
        serde_json::json!({})
    }
}

impl Screen for Refuser {
    const NAME: ScreenName = ScreenName::Play;

    fn accept(&mut self, _request: Request, _cx: &mut Context<Self>) -> Result<(), Notice> {
        self.received += 1;
        Err(Notice::NoDecks)
    }
}

/// 頼みを宛先の画面へ渡すテスト用の枠。
struct RequestOpened {
    handle: AnyWindowHandle,
    shell: Entity<Shell>,
    requests: Entity<cardsim_gui_frame::Requests>,
}

/// テスト用の2つの画面を登録して枠を開く。`first` を前に出す。
fn open_with(
    cx: &mut TestAppContext,
    screens: Vec<ScreenEntry>,
    first: ScreenName,
) -> RequestOpened {
    cx.update(cardsim_gui_frame::init);
    cx.update(|cx| {
        let shared = Shared::new(
            Arc::new(Cards::default()),
            PathBuf::new(),
            None,
            SettingsStore::default(),
            cx,
        );
        let requests = shared.requests.clone();
        let (window, shell) = gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::maximized(None, cx))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Shell::new(shared, screens, first, window, cx)),
        )
        .expect("open the test window");
        RequestOpened {
            handle: window.downcast::<Root>().expect("a Base Root").into(),
            shell,
            requests,
        }
    })
}

impl RequestOpened {
    fn render(&self, cx: &mut TestAppContext) {
        cx.update_window(self.handle, |_, window, cx| window.render_frame(cx))
            .expect("the window is open");
    }

    fn click(&self, cx: &mut TestAppContext, id: ElementId) {
        self.render(cx);
        cx.update_window(self.handle, |_, window, cx| window.click(id, cx))
            .expect("the window is open");
        self.render(cx);
    }

    fn press(&self, cx: &mut TestAppContext, key: &str) {
        self.render(cx);
        cx.update_window(self.handle, |_, window, cx| window.press(key, cx))
            .expect("the window is open");
        self.render(cx);
    }
}

/// 「対局を開く」の頼みを預ける。対局は空の履歴でよい。
fn put_request(cx: &mut TestAppContext, opened: &RequestOpened, title: &str) {
    let game = Match::from_session(
        Arc::new(Cards::default()),
        Session::default(),
        AgentKind::Greedy,
        1,
    );
    let requests = opened.requests.clone();
    cx.update(|cx| {
        requests.update(cx, |requests, cx| {
            requests.put(
                Request::OpenMatch {
                    game,
                    title: title.to_string(),
                    name: None,
                },
                cx,
            );
        });
    });
}

/// まだ作っていない宛先の画面は、頼みを渡すときに作られ、1回だけ受け取り、前に出る。
#[gpui_kit::test]
fn a_request_builds_the_screen_it_goes_to_and_brings_it_to_the_front_once(cx: &mut TestAppContext) {
    let built = Rc::new(Cell::new(0));
    let counter = built.clone();
    let screens = vec![
        ScreenEntry::new(|_, _, cx| Silent {
            focus: cx.focus_handle(),
        }),
        ScreenEntry::new(move |_, _, cx| {
            counter.set(counter.get() + 1);
            Receiver {
                focus: cx.focus_handle(),
                received: 0,
                title: None,
            }
        }),
    ];
    let opened = open_with(cx, screens, ScreenName::Records);
    opened.render(cx);
    assert!(
        cx.update(|cx| opened.shell.read(cx).screen::<Receiver>().is_none()),
        "the destination screen is not built yet"
    );

    put_request(cx, &opened, "記録 #7");
    opened.render(cx);
    assert_eq!(built.get(), 1, "the destination is built for the request");
    let receiver = cx
        .update(|cx| opened.shell.read(cx).screen::<Receiver>())
        .expect("the destination screen is built");
    let (received, title) = cx.update(|cx| {
        let receiver = receiver.read(cx);
        (receiver.received, receiver.title.clone())
    });
    assert_eq!(received, 1, "the request is delivered once");
    assert_eq!(title.as_deref(), Some("記録 #7"), "the title goes with it");
    let front = cx.update(|cx| opened.shell.read(cx).front());
    assert_eq!(
        front,
        ScreenName::Play,
        "the destination comes to the front"
    );

    // もう一度画面を切り替えても、2回目は届かない。
    cx.dispatch_action(opened.handle, ShowScreen(ScreenName::Records));
    opened.render(cx);
    cx.dispatch_action(opened.handle, ShowScreen(ScreenName::Play));
    opened.render(cx);
    assert_eq!(
        cx.update(|cx| receiver.read(cx).received),
        1,
        "one request is delivered once"
    );
}

/// 断られると、前の画面は替わらず、知らせが出る。
#[gpui_kit::test]
fn a_refused_request_keeps_the_previous_screen_and_shows_a_notice(cx: &mut TestAppContext) {
    let screens = vec![
        ScreenEntry::new(|_, _, cx| Silent {
            focus: cx.focus_handle(),
        }),
        ScreenEntry::new(|_, _, cx| Refuser {
            focus: cx.focus_handle(),
            received: 0,
        }),
    ];
    let opened = open_with(cx, screens, ScreenName::Records);
    opened.render(cx);
    assert!(!opened.exists(cx, ids::SHELL_NOTICE));

    put_request(cx, &opened, "記録 #7");
    opened.render(cx);
    let front = cx.update(|cx| opened.shell.read(cx).front());
    assert_eq!(
        front,
        ScreenName::Records,
        "the screen in front does not change"
    );
    assert!(opened.exists(cx, ids::SHELL_NOTICE), "the refusal is shown");
    let refuser = cx
        .update(|cx| opened.shell.read(cx).screen::<Refuser>())
        .expect("the destination screen is built");
    assert_eq!(
        cx.update(|cx| refuser.read(cx).received),
        1,
        "the request reached the destination"
    );
}

impl RequestOpened {
    fn exists(&self, cx: &mut TestAppContext, id: impl Into<ElementId>) -> bool {
        self.render(cx);
        let id = id.into();
        cx.update_window(self.handle, |_, window, _| window.try_find(id).is_some())
            .expect("the window is open")
    }
}

/// 保存していないものを `count` 個持つ画面。
struct Unsaved {
    focus: FocusHandle,
    count: usize,
}

impl Focusable for Unsaved {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Unsaved {
    fn render(&mut self, _: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.focus)
    }
}

#[cfg(feature = "control")]
impl cardsim_gui_frame::control::Controlled for Unsaved {
    fn state(&self, _cx: &App) -> serde_json::Value {
        serde_json::json!({})
    }
}

impl Screen for Unsaved {
    const NAME: ScreenName = ScreenName::Play;

    fn unsaved_count(&self, _cx: &App) -> usize {
        self.count
    }
}

/// 保存していないものを持つ画面を開く。前は記録の画面。
fn open_unsaved(cx: &mut TestAppContext, count: usize) -> RequestOpened {
    let screens = vec![
        ScreenEntry::new(|_, _, cx| Silent {
            focus: cx.focus_handle(),
        }),
        ScreenEntry::new(move |_, _, cx| Unsaved {
            focus: cx.focus_handle(),
            count,
        }),
    ];
    let opened = open_with(cx, screens, ScreenName::Records);
    // 保存していないものを持つ画面を作ってから、記録の画面へ戻る。
    cx.dispatch_action(opened.handle, ShowScreen(ScreenName::Play));
    opened.render(cx);
    cx.dispatch_action(opened.handle, ShowScreen(ScreenName::Records));
    opened.render(cx);
    opened
}

/// 保存していないものが無ければ聞かずに閉じ、あれば聞いて、キャンセルならその画面を前に出す。
#[gpui_kit::test]
fn closing_the_window_asks_when_a_screen_has_unsaved_things(cx: &mut TestAppContext) {
    // 0なら聞かずに閉じてよい。
    let opened = open_unsaved(cx, 0);
    let mut visual = VisualTestContext::from_window(opened.handle, cx);
    assert!(visual.simulate_close(), "the window closes without asking");
    assert!(!visual.has_pending_prompt(), "no question is asked");

    // 1以上なら聞く。
    let opened = open_unsaved(cx, 1);
    let mut visual = VisualTestContext::from_window(opened.handle, cx);
    assert!(!visual.simulate_close(), "the window stays open");
    assert!(visual.has_pending_prompt(), "the question comes first");
    // 答える前にもう一度閉じようとしても、問いは増えない。
    assert!(!visual.simulate_close(), "the window still waits");

    // キャンセルすると、保存していないものを持つ画面が前に出る。
    visual.simulate_prompt_answer("キャンセル");
    visual.run_until_parked();
    assert!(!visual.has_pending_prompt(), "only one question was asked");
    let front = visual.cx.update(|cx| opened.shell.read(cx).front());
    assert_eq!(front, ScreenName::Play, "the unsaved screen comes first");
}
