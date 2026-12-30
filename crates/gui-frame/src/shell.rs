use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use cardsim_app::{MenuName, Notice, ScreenName, Theme};
use cardsim_gui_parts::palette;
use cardsim_gui_parts::widgets::confirm::{Answer, Confirm, confirm};
use cardsim_gui_parts::widgets::{Handler, labelled, named_menu_item};
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::component::{Icon, IconName, TitleBar, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, AnyWindowHandle, App, Bounds, Context, DismissEvent, Entity, FocusHandle,
    Focusable as _, IntoElement, ParentElement, Render, Role, Subscription, Task,
    TestSupportExt as _, Window, WindowBounds, WindowOptions, div, px, size,
};

use crate::chrome::{MENU_TEXT, MenuInput, StatusBar, menu_bar, nav, status_bar, title_bar};
use crate::screen::{MenuItem, ScreenEntry, ScreenHandle, ScreenMenus};
use crate::{
    About, ChooseTheme, NextMenu, OpenMenu, PreviousMenu, Quit, SHELL_KEY_CONTEXT, Shared,
    ShowScreen, ids,
};

/// 枠の知らせをステータスバーに出しておく時間。
const NOTICE_TIME: Duration = Duration::from_secs(5);

/// 前に出たことのある画面。
struct OpenedScreen {
    screen: Box<dyn ScreenHandle>,
    _observed: Subscription,
}

/// 開いているメニュー。
struct OpenedMenu {
    name: MenuName,
    popup: Entity<PopupMenu>,
    _dismissed: Subscription,
}

/// ウィンドウの中身の全体。
pub struct Shell {
    shared: Shared,
    /// まだ前に出ていない画面の作り方。
    entries: BTreeMap<ScreenName, ScreenEntry>,
    opened: BTreeMap<ScreenName, OpenedScreen>,
    front: ScreenName,
    /// まだ作っていない画面が前にあるときのフォーカスの置き場。
    focus: FocusHandle,
    menu: Option<OpenedMenu>,
    notice: Option<Notice>,
    /// 知らせを消すまでの待ち。差し替えると前の待ちは止まる。
    notice_timer: Option<Task<()>>,
    title: String,
    /// 画面が預けた頼みの見張り。
    requests_observed: Option<Subscription>,
    /// ウィンドウのアクティブ状態が変わったときにタイトルバーを描き直すための購読。
    _activation: Subscription,
    #[cfg(feature = "control")]
    renders: usize,
}

impl Shell {
    /// `first` の画面を前に出して始める。`screens` に無い画面は、使えないことを知らせる文を出す。
    pub fn new(
        shared: Shared,
        screens: Vec<ScreenEntry>,
        first: ScreenName,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut shell = Self {
            shared,
            entries: screens
                .into_iter()
                .map(|entry| (entry.name, entry))
                .collect(),
            opened: BTreeMap::new(),
            front: first,
            focus: cx.focus_handle(),
            menu: None,
            notice: None,
            notice_timer: None,
            title: String::new(),
            requests_observed: None,
            _activation: cx.observe_window_activation(window, |_, _, cx| cx.notify()),
            #[cfg(feature = "control")]
            renders: 0,
        };
        shell.requests_observed = Some(cx.observe_in(
            &shell.shared.requests,
            window,
            |shell, _, window, cx| shell.deliver_requests(window, cx),
        ));
        // ウィンドウの✕とAlt+F4は、保存していないものがあれば閉じる前に聞く。
        let weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |shell, cx| shell.close_window(window, cx))
                .unwrap_or(true)
        });
        shell.show(first, window, cx);
        shell
    }

    /// 前にある画面の名前。
    pub fn front(&self) -> ScreenName {
        self.front
    }

    /// 開いているメニュー。閉じていれば `None`。
    pub fn menu_open(&self) -> Option<MenuName> {
        self.menu.as_ref().map(|menu| menu.name)
    }

    /// ウィンドウの題名。
    pub fn title(&self) -> &str {
        &self.title
    }

    /// 画面のビュー。まだ前に出ていなければ `None`。
    pub fn screen<S: crate::Screen>(&self) -> Option<Entity<S>> {
        self.opened.get(&S::NAME)?.screen.entity().downcast().ok()
    }

    /// 前にある画面。まだ作っていない画面なら `None`。
    fn front_screen(&self) -> Option<&dyn ScreenHandle> {
        Some(self.opened.get(&self.front)?.screen.as_ref())
    }

    /// `name` の画面を前に出す。初めてなら作る。
    pub fn show(&mut self, name: ScreenName, window: &mut Window, cx: &mut Context<Self>) {
        self.front = name;
        // 画面は作られるときに、自分が前にあるかを読む。
        self.shared.front.update(cx, |front, cx| {
            front.screen = name;
            cx.notify();
        });
        self.open_screen(name, window, cx);
        self.sync_title(window, cx);
        self.close_menu(window, cx);
    }

    /// `name` の画面がまだ無ければ作る。`show` と、頼みを渡す前とで同じ関数を通る。
    fn open_screen(&mut self, name: ScreenName, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(entry) = self.entries.remove(&name) {
            let screen = (entry.build)(&self.shared, window, cx);
            let observed = screen.observe(window, cx);
            self.opened.insert(
                name,
                OpenedScreen {
                    screen,
                    _observed: observed,
                },
            );
        }
    }

    /// 預かった頼みを取り出し、宛先の画面へ1つずつ渡す。
    ///
    /// 受け取れたら宛先を前に出し（`show` と同じ道を通す）、断られたら前の画面を替えずに知らせを出す。
    /// 断られた頼みは捨てる。
    fn deliver_requests(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while let Some(request) = self
            .shared
            .requests
            .update(cx, |requests, _| requests.take())
        {
            let name = request.screen();
            self.open_screen(name, window, cx);
            let accepted = self
                .opened
                .get(&name)
                .map(|screen| screen.screen.accept(request, cx));
            match accepted {
                Some(Ok(())) => self.show(name, window, cx),
                Some(Err(notice)) => self.notify(notice, cx),
                None => debug_assert!(false, "a request has no screen to go to"),
            }
        }
    }

    /// 作った画面が持つ、保存していないものの数。
    fn unsaved_count(&self, cx: &App) -> usize {
        self.opened
            .values()
            .map(|screen| screen.screen.unsaved_count(cx))
            .sum()
    }

    /// ウィンドウを閉じてよいかを決める。問いを出したなら `false`。
    ///
    /// ウィンドウの✕・Alt+F4・メニューの「終了」が、どれもここを通る。
    fn close_window(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // 何かを聞いている間は、答えるまで閉じない。
        if window.has_active_prompt() {
            return false;
        }
        let unsaved = self.unsaved_count(cx);
        if unsaved == 0 {
            return true;
        }
        self.ask_quit(unsaved, window, cx);
        false
    }

    /// 保存していないものがあるときに、終了してよいかを聞く。
    fn ask_quit(&mut self, unsaved: usize, window: &mut Window, cx: &mut Context<Self>) {
        let labels = self.shared.labels;
        let question = Confirm {
            title: labels.prompt_quit().into(),
            message: labels.prompt_quit_unsaved(unsaved).into(),
            lose: labels.prompt_quit_without_saving().into(),
            save: None,
            cancel: labels.prompt_cancel().into(),
        };
        let answer = confirm(question, window, cx);
        cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await;
            this.update_in(cx, |shell, window, cx| {
                shell.quit_answered(answer, window, cx);
            })
            .ok();
        })
        .detach();
    }

    /// 終了の問いへの答え。取り消したら、保存していないものを持つ画面を前に出す。
    fn quit_answered(&mut self, answer: Answer, window: &mut Window, cx: &mut Context<Self>) {
        if answer == Answer::Lose {
            cx.quit();
            return;
        }
        let unsaved = self
            .opened
            .iter()
            .find(|(_, screen)| screen.screen.unsaved_count(cx) > 0)
            .map(|(name, _)| *name);
        if let Some(name) = unsaved {
            self.show(name, window, cx);
        }
    }

    /// メニューを閉じ、フォーカスを前の画面へ戻す。画面を切り替えたときもここを通る。
    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        window.focus(&self.front_focus(cx), cx);
        cx.notify();
    }

    fn front_focus(&self, cx: &App) -> FocusHandle {
        self.front_screen()
            .map_or_else(|| self.focus.clone(), |screen| screen.focus_handle(cx))
    }

    pub(crate) fn sync_title(&mut self, window: &mut Window, cx: &App) {
        let detail = self
            .front_screen()
            .and_then(|screen| screen.title_detail(cx));
        let title = self
            .shared
            .labels
            .window_title(self.front, detail.as_deref());
        if self.title != title {
            window.set_window_title(&title);
            self.title = title;
        }
    }

    /// 枠の知らせを数秒だけ出す。
    fn notify(&mut self, notice: Notice, cx: &mut Context<Self>) {
        self.notice = Some(notice);
        self.notice_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(NOTICE_TIME).await;
            this.update(cx, |this, cx| {
                this.notice = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        let saved = self
            .shared
            .settings
            .update(cx, |settings, cx| settings.choose_theme(theme, cx));
        if let Err(error) = saved {
            self.notify(Notice::SettingsSaveFailed { error }, cx);
        }
        cx.notify();
    }

    fn about(&mut self, cx: &mut Context<Self>) {
        let version = env!("CARGO_PKG_VERSION").to_string();
        self.notify(Notice::About { version }, cx);
    }

    /// メニューバーに並ぶメニューと項目。
    fn menus(&self, cx: &App) -> Vec<(MenuName, Vec<MenuItem>)> {
        let labels = self.shared.labels;
        let theme = self.shared.settings.read(cx).theme();
        let ScreenMenus {
            mut file,
            edit,
            own,
            mut view,
        } = self
            .front_screen()
            .map(|screen| screen.menus(cx))
            .unwrap_or_default();
        if !file.is_empty() {
            file.push(MenuItem::Separator);
        }
        file.push(MenuItem::action(
            labels.screen_name(ScreenName::Settings),
            ShowScreen(ScreenName::Settings),
        ));
        file.push(MenuItem::Separator);
        file.push(MenuItem::action(labels.menu_quit(), Quit));
        let screens = ScreenName::ALL
            .into_iter()
            .map(|screen| {
                MenuItem::check(
                    screen == self.front,
                    labels.screen_name(screen),
                    ShowScreen(screen),
                )
            })
            .collect();
        if !view.is_empty() {
            view.push(MenuItem::Separator);
        }
        view.extend(
            Theme::ALL
                .map(|choice| MenuItem::check(choice == theme, choice.name(), ChooseTheme(choice))),
        );
        let mut menus = vec![
            (MenuName::File, file),
            (MenuName::Edit, edit),
            (MenuName::Screen, screens),
        ];
        menus.extend(own);
        menus.push((MenuName::View, view));
        let help = vec![MenuItem::action(labels.menu_about(), About)];
        menus.push((MenuName::Help, help));
        menus
    }

    /// メニューを開く。開いていれば閉じる。
    fn toggle_menu(&mut self, name: MenuName, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu_open() == Some(name) {
            self.close_menu(window, cx);
        } else {
            self.open_menu(name, window, cx);
        }
    }

    /// メニューを開き、中身にフォーカスを移す（↑↓とEnterで選べる）。前の画面に無いメニューなら何もしない。
    ///
    /// 選んだ項目の操作は前の画面へ送り、画面が受けなければ枠が受ける。
    /// キーの割り当ては、項目の右の表示にも使う。
    fn open_menu(&mut self, name: MenuName, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, items)) = self.menus(cx).into_iter().find(|(menu, _)| *menu == name) else {
            return;
        };
        if items.is_empty() {
            return;
        }
        let focus = self.front_focus(cx);
        let text_size = Some(px(MENU_TEXT));
        let popup = PopupMenu::build(window, cx, move |menu, _, _| {
            let menu = menu.action_context(focus).min_w(px(240.));
            items.into_iter().fold(menu, |menu, item| match item {
                MenuItem::Separator => menu.separator(),
                MenuItem::Action {
                    label,
                    action,
                    enabled,
                } => {
                    let id = ids::menu_item(action.as_ref());
                    menu.item(named_menu_item(id, label, !enabled, text_size).action(action))
                }
                MenuItem::Check {
                    label,
                    action,
                    checked,
                } => {
                    let id = ids::menu_item(action.as_ref());
                    let mut item = named_menu_item(id, label, false, text_size).action(action);
                    // 部品の印（`checked`）を付けると、値を選ぶ欄とみなされ、その項目を選んだ状態で開く。
                    // メニューバーでは何も選ばずに開くので、同じ絵をアイコンとして置く。
                    if checked {
                        item = item.icon(Icon::new(IconName::Check));
                    }
                    menu.item(item)
                }
            })
        });
        let dismissed = cx.subscribe_in(&popup, window, |this, _, _: &DismissEvent, window, cx| {
            this.close_menu(window, cx);
        });
        window.focus(&popup.focus_handle(cx), cx);
        self.menu = Some(OpenedMenu {
            name,
            popup,
            _dismissed: dismissed,
        });
        cx.notify();
    }

    /// 項目のある隣のメニューを開く。端まで来たら反対側の端に戻る。
    fn open_neighbor(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let mut names: Vec<MenuName> = self
            .menus(cx)
            .into_iter()
            .filter(|(_, items)| !items.is_empty())
            .map(|(name, _)| name)
            .collect();
        if !forward {
            names.reverse();
        }
        let Some(at) = names
            .iter()
            .position(|name| Some(*name) == self.menu_open())
        else {
            return;
        };
        self.open_menu(names[(at + 1) % names.len()], window, cx);
    }

    fn menu_input(&self, cx: &Context<Self>) -> MenuInput {
        MenuInput {
            toggle: Rc::new(cx.listener(|this, menu: &MenuName, window, cx| {
                this.toggle_menu(*menu, window, cx);
            })),
            hover_open: Rc::new(cx.listener(|this, menu: &MenuName, window, cx| {
                if this.menu_open().is_some_and(|open| open != *menu) {
                    this.open_menu(*menu, window, cx);
                }
            })),
        }
    }

    /// 前の画面の中身。まだ作っていない画面なら、使えないことを知らせる文。
    fn content(&self, cx: &App) -> AnyElement {
        if let Some(screen) = self.front_screen() {
            return screen.view().into_any_element();
        }
        let text = self.shared.labels.screen_unavailable();
        div()
            .size_full()
            .track_focus(&self.focus)
            .flex()
            .items_center()
            .justify_center()
            .text_color(palette::current(cx).muted)
            .child(
                labelled(ids::SHELL_UNAVAILABLE, Role::Label, text)
                    .child(text)
                    .test_support(),
            )
            .into_any_element()
    }
}

#[cfg(feature = "control")]
impl Shell {
    /// `gui-ctl` に渡す状態。前の画面の状態に、枠の状態を足す。
    pub(crate) fn state(&self, cx: &App) -> serde_json::Value {
        let mut state = self
            .front_screen()
            .map_or_else(|| serde_json::json!({}), |screen| screen.state(cx));
        if let serde_json::Value::Object(map) = &mut state {
            map.insert("front".into(), ids::screen_key(self.front).into());
            map.insert("title".into(), self.title.clone().into());
            map.insert(
                "menu_open".into(),
                self.menu_open().map(ids::menu_key).into(),
            );
        }
        state
    }

    /// 描いたフレームの累積数。
    pub(crate) fn frames(&self) -> usize {
        self.renders
    }

    /// 読み込み中のカード画像の数。
    pub(crate) fn images_pending(&self, cx: &App) -> usize {
        self.shared.art.read(cx).pending()
    }

    pub(crate) fn set_drag_frames(&self, on: bool, cx: &mut App) {
        if let Some(screen) = self.front_screen() {
            screen.set_drag_frames(on, cx);
        }
    }

    pub(crate) fn input(
        &self,
        id: &str,
        cx: &App,
    ) -> Option<gpui_kit::component::input::AnyInputState> {
        self.front_screen()?.input(id, cx)
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(feature = "control")]
        {
            self.renders += 1;
        }
        let palette = palette::current(cx);
        let labels = self.shared.labels;
        let headings: Vec<(MenuName, bool)> = self
            .menus(cx)
            .into_iter()
            .map(|(menu, items)| (menu, !items.is_empty()))
            .collect();
        let open = self.menu.as_ref().map(|menu| (menu.name, &menu.popup));
        let show: Handler<ScreenName> = Rc::new(cx.listener(|this, screen, window, cx| {
            this.show(*screen, window, cx);
        }));
        let available =
            |screen| self.entries.contains_key(&screen) || self.opened.contains_key(&screen);
        div()
            .id(ids::SHELL)
            .key_context(SHELL_KEY_CONTEXT)
            .on_action(cx.listener(|this, _: &Quit, window, cx| {
                if this.close_window(window, cx) {
                    cx.quit();
                }
            }))
            .on_action(cx.listener(|this, _: &About, _, cx| this.about(cx)))
            .on_action(
                cx.listener(|this, ChooseTheme(theme): &ChooseTheme, _, cx| {
                    this.set_theme(*theme, cx);
                }),
            )
            .on_action(cx.listener(|this, menu: &OpenMenu, window, cx| {
                this.toggle_menu(menu.0, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PreviousMenu, window, cx| {
                this.open_neighbor(false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &NextMenu, window, cx| {
                this.open_neighbor(true, window, cx);
            }))
            .on_action(cx.listener(|this, screen: &ShowScreen, window, cx| {
                this.show(screen.0, window, cx);
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(palette.background)
            .text_color(palette.text)
            .text_size(px(14.))
            .child(title_bar(
                palette,
                labels,
                menu_bar(palette, labels, &headings, open, &self.menu_input(cx)),
                window.is_window_active(),
                window.is_maximized(),
            ))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .child(nav(palette, labels, self.front, available, &show))
                    .child(
                        div()
                            .id(ids::SHELL_CONTENT)
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(self.content(cx)),
                    ),
            )
            .child(status_bar(
                palette,
                StatusBar {
                    screen: self.front_screen().and_then(|screen| screen.status(cx)),
                    notice: self.notice.as_ref().map(|notice| labels.notice(notice)),
                    environment: labels.environment(self.shared.cards.data_environment()),
                },
            ))
    }
}

/// ウィンドウの開き方。
#[derive(Clone, Copy)]
pub struct WindowMode {
    /// キーボードのフォーカスを取る。
    pub focus: bool,
    /// 見える状態で開く。
    pub show: bool,
}

/// ウィンドウを開き、`first` の画面を前に出す。
pub fn open(
    shared: Shared,
    screens: Vec<ScreenEntry>,
    first: ScreenName,
    mode: WindowMode,
    cx: &mut App,
) -> Task<gpui_kit::Result<(AnyWindowHandle, Entity<Shell>)>> {
    let (width, height) = crate::WINDOW_SIZE;
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    let (min_width, min_height) = crate::WINDOW_MIN_SIZE;
    gpui_kit::open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            focus: mode.focus,
            show: mode.show,
            window_min_size: Some(size(px(min_width), px(min_height))),
            // OSのタイトルバーを使わず、アプリの内側に描く。
            ..TitleBar::window_options()
        },
        cx,
        move |window, cx| cx.new(|cx| Shell::new(shared, screens, first, window, cx)),
    )
}
