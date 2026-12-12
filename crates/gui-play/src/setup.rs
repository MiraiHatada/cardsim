//! 対局を始める前の画面。設定の変更は [`SetupChange`] の値で呼び側へ返し、呼び側が今の設定へ当てる。

use std::time::Duration;

use cardsim_app::{AgentKind, Notice, Seat, StoredDeck};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, IntoElement, ParentElement, Role, TestSupportExt as _, div, px};

use crate::ids;
use cardsim_gui_parts::widgets::{Handler, Ui, labelled};

use super::{Humans, PlayConfig};

/// 始める前の画面の部品が呼び側へ返す入力。`PlayView::setup_input` が作る。
#[derive(Clone)]
pub(super) struct SetupInput {
    /// 設定の1項目を変えた。
    pub change: Handler<SetupChange>,
    /// 対局を始めるボタンをクリックした。
    pub start: Handler<()>,
}

/// 始める前の画面で起きた、設定の1項目の変更。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SetupChange {
    /// `Seat` のデッキを `usize` 番にする。
    Deck(Seat, usize),
    Humans(Humans),
    Agent(AgentKind),
    /// 相手の着手までの最短待ち時間（ミリ秒）。
    Delay(u64),
    /// seed を1つ下げる。0より下がらない。
    SeedDown,
    SeedUp,
}

impl SetupChange {
    /// `config` の該当する1項目だけを変える。
    pub(super) fn apply(&self, config: &mut PlayConfig) {
        match *self {
            SetupChange::Deck(seat, index) => config.decks[seat.index()] = index,
            SetupChange::Humans(humans) => config.humans = humans,
            SetupChange::Agent(agent) => config.agent = agent,
            SetupChange::Delay(ms) => config.delay = Duration::from_millis(ms),
            SetupChange::SeedDown => config.seed = config.seed.saturating_sub(1),
            SetupChange::SeedUp => config.seed = config.seed.saturating_add(1),
        }
    }
}

pub(super) fn setup_panel(
    ui: Ui,
    config: &PlayConfig,
    decks: &[StoredDeck],
    notice: Option<&Notice>,
    input: &SetupInput,
) -> AnyElement {
    let palette = ui.palette;
    let labels = ui.labels;
    let mut panel = v_flex()
        .p(px(24.))
        .gap(px(14.))
        .child(div().text_size(px(20.)).child(labels.play_title()));
    for seat in [Seat::First, Seat::Second] {
        let mut row = h_flex().gap(px(6.)).flex_wrap().child(
            div()
                .w(px(80.))
                .text_color(palette.header)
                .child(labels.seat_deck(seat)),
        );
        for (index, stored) in decks.iter().enumerate() {
            let selected = config.decks[seat.index()] == index;
            let change = input.change.clone();
            row = row.child(
                Button::new(ids::play_deck(seat, index))
                    .small()
                    .label(stored.name())
                    .when(
                        selected,
                        gpui_kit::component::button::ButtonVariants::primary,
                    )
                    .on_click(move |_, window, cx| {
                        change(&SetupChange::Deck(seat, index), window, cx);
                    }),
            );
        }
        panel = panel.child(row);
    }
    let mut humans = h_flex().gap(px(6.)).child(
        div()
            .w(px(80.))
            .text_color(palette.header)
            .child(labels.your_seat()),
    );
    for (id, value) in [
        (ids::PLAY_HUMAN_FIRST, Humans::First),
        (ids::PLAY_HUMAN_SECOND, Humans::Second),
        (ids::PLAY_HUMAN_BOTH, Humans::Both),
    ] {
        let change = input.change.clone();
        humans = humans.child(
            Button::new(id)
                .small()
                .label(labels.humans(value.seats()))
                .when(
                    config.humans == value,
                    gpui_kit::component::button::ButtonVariants::primary,
                )
                .on_click(move |_, window, cx| {
                    change(&SetupChange::Humans(value), window, cx);
                }),
        );
    }
    // 両方の席を人間が指すときは、CPUの種類と着手間隔を使わない。行は残し、押せない灰色にする。
    let no_cpu = config.humans == Humans::Both;
    let mut agents = h_flex().gap(px(6.)).child(
        div()
            .w(px(80.))
            .text_color(if no_cpu {
                palette.muted
            } else {
                palette.header
            })
            .child(labels.opponent()),
    );
    for kind in AgentKind::ALL {
        let change = input.change.clone();
        agents = agents.child(
            Button::new(ids::play_agent(kind.name()))
                .small()
                .label(labels.agent_kind_name(kind.name()))
                .when(
                    !no_cpu && config.agent == kind,
                    gpui_kit::component::button::ButtonVariants::primary,
                )
                .disabled(no_cpu)
                .on_click(move |_, window, cx| {
                    change(&SetupChange::Agent(kind), window, cx);
                }),
        );
    }
    let mut delays = h_flex().gap(px(6.)).child(
        div()
            .w(px(80.))
            .text_color(if no_cpu {
                palette.muted
            } else {
                palette.header
            })
            .child(labels.agent_delay()),
    );
    for ms in DELAYS_MS {
        let change = input.change.clone();
        delays = delays.child(
            Button::new(ids::play_delay(ms))
                .small()
                .label(labels.delay_ms(ms))
                .when(
                    !no_cpu && config.delay == Duration::from_millis(ms),
                    gpui_kit::component::button::ButtonVariants::primary,
                )
                .disabled(no_cpu)
                .on_click(move |_, window, cx| {
                    change(&SetupChange::Delay(ms), window, cx);
                }),
        );
    }
    let seed = config.seed.to_string();
    let (seed_down, seed_up) = (input.change.clone(), input.change.clone());
    let seeds =
        h_flex()
            .gap(px(6.))
            .items_center()
            .child(
                div()
                    .w(px(80.))
                    .text_color(palette.header)
                    .child(labels.seed()),
            )
            .child(
                Button::new(ids::PLAY_SEED_DOWN)
                    .small()
                    .label("−")
                    .disabled(config.seed == 0)
                    .on_click(move |_, window, cx| {
                        seed_down(&SetupChange::SeedDown, window, cx);
                    }),
            )
            .child(
                labelled(ids::PLAY_SEED, Role::Label, seed.clone())
                    .min_w(px(60.))
                    .flex()
                    .justify_center()
                    .child(seed)
                    .test_support(),
            )
            .child(Button::new(ids::PLAY_SEED_UP).small().label("+").on_click(
                move |_, window, cx| {
                    seed_up(&SetupChange::SeedUp, window, cx);
                },
            ));
    let start = input.start.clone();
    panel = panel
        .child(humans)
        .child(agents)
        .child(delays)
        .child(seeds)
        .child(
            h_flex().child(
                Button::new(ids::PLAY_START)
                    .primary()
                    .label(labels.start_game())
                    .on_click(move |_, window, cx| start(&(), window, cx)),
            ),
        );
    if let Some(notice) = notice {
        let text = labels.notice(notice);
        panel = panel.child(
            labelled(ids::PLAY_NOTICE, Role::Status, text.clone())
                .text_color(palette.notice)
                .child(text)
                .test_support(),
        );
    }
    panel.into_any_element()
}

/// 対局の開始画面に表示する「相手の着手間隔」の選択肢（ミリ秒）。
pub const DELAYS_MS: [u64; 4] = [0, 400, 800, 1500];

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use cardsim_app::{Annotated, Annotations, DeckBody, DeckFile, DeckId, DeckVersionId, Labels};
    use gpui_kit::base::Root;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AnyWindowHandle, Bounds, Context, Render, TestAppContext, Window, WindowBounds,
        WindowOptions,
    };

    use cardsim_gui_parts::art::ArtStore;

    use super::*;

    /// DBから読んだデッキ1件。カードは要らない（この部品は名前だけを出す）。
    fn stored(name: &str, id: i64) -> StoredDeck {
        StoredDeck {
            id: DeckId::new(id),
            file: DeckFile {
                header: Annotations::default(),
                format: None,
                class: Annotated::new(cardsim_app::Class::Sword),
                deck: DeckBody {
                    name: Some(Annotated::new(name.to_string())),
                    cards: Vec::new(),
                },
            },
            version_id: DeckVersionId::new(id),
            version_number: 1,
            tags: Vec::new(),
            memo: String::new(),
        }
    }

    struct Host {
        config: PlayConfig,
        decks: Vec<StoredDeck>,
        art: ArtStore,
        log: Rc<RefCell<Vec<String>>>,
    }

    impl Host {
        /// 押された変更を書き留め、このホストの設定へ当てる。押せないボタンは何も返さない。
        fn input(&self, cx: &mut Context<Self>) -> SetupInput {
            SetupInput {
                change: Rc::new(cx.listener(|this, change: &SetupChange, _, cx| {
                    this.log.borrow_mut().push(format!("{change:?}"));
                    change.apply(&mut this.config);
                    cx.notify();
                })),
                start: Rc::new(cx.listener(|this, (): &(), _, cx| {
                    this.log.borrow_mut().push("start".to_string());
                    cx.notify();
                })),
            }
        }
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let ui = Ui {
                palette: cardsim_gui_parts::palette::current(cx),
                labels: Labels::JA,
                art: &self.art,
            };
            let input = self.input(cx);
            div()
                .size_full()
                .child(setup_panel(ui, &self.config, &self.decks, None, &input))
        }
    }

    fn open_with(
        cx: &mut TestAppContext,
        config: PlayConfig,
        decks: Vec<StoredDeck>,
    ) -> (AnyWindowHandle, Rc<RefCell<Vec<String>>>) {
        cx.update(cardsim_gui_frame::init);
        let log = Rc::new(RefCell::new(Vec::new()));
        let host_log = log.clone();
        let window = cx.update(|cx| {
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::maximized(None, cx))),
                    ..Default::default()
                },
                cx,
                |_, cx| {
                    cx.new(|_| Host {
                        config,
                        decks,
                        art: ArtStore::new(None),
                        log: host_log,
                    })
                },
            )
            .expect("open the test window")
            .0
        });
        let handle = window.downcast::<Root>().expect("a Base Root").into();
        (handle, log)
    }

    fn open(
        cx: &mut TestAppContext,
        config: PlayConfig,
    ) -> (AnyWindowHandle, Rc<RefCell<Vec<String>>>) {
        open_with(cx, config, vec![stored("a", 1), stored("b", 2)])
    }

    /// 各ボタンは、押した項目の変更を返す。設定そのものは返さない。
    /// 両方の席が人間の間は、CPUの種類と着手間隔のボタンを押しても何も返さない。
    #[gpui_kit::test]
    fn each_button_reports_its_change(cx: &mut TestAppContext) {
        let (handle, log) = open(cx, PlayConfig::default());
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click(ids::play_deck(Seat::Second, 0), cx);
            window.click(ids::play_agent("random"), cx);
            window.click(ids::play_delay(0), cx);
            window.click(ids::PLAY_HUMAN_BOTH, cx);
            window.click(ids::play_agent("greedy"), cx);
            window.click(ids::play_delay(400), cx);
            window.click(ids::PLAY_HUMAN_FIRST, cx);
            window.click(ids::PLAY_SEED_UP, cx);
            window.click(ids::PLAY_SEED_DOWN, cx);
            window.click(ids::PLAY_START, cx);
        })
        .expect("the window is open");
        assert_eq!(
            *log.borrow(),
            [
                "Deck(Second, 0)",
                "Agent(Random)",
                "Delay(0)",
                "Humans(Both)",
                "Humans(First)",
                "SeedUp",
                "SeedDown",
                "start",
            ]
        );
    }

    /// 両方の席が人間の間は、CPUの種類と着手間隔のボタンが押せない。先攻に戻すと押せる。
    #[gpui_kit::test]
    fn choosing_two_humans_disables_the_cpu_rows(cx: &mut TestAppContext) {
        let (handle, _) = open(cx, PlayConfig::default());
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert_ne!(
                window.find(ids::play_agent("greedy")).disabled(),
                Some(true),
                "the CPU kind is selectable while one seat is the CPU"
            );
            window.click(ids::PLAY_HUMAN_BOTH, cx);
            window.render_frame(cx);
            for kind in AgentKind::ALL {
                assert_eq!(
                    window.find(ids::play_agent(kind.name())).disabled(),
                    Some(true),
                    "the CPU kind {} is not selectable with two human seats",
                    kind.name()
                );
            }
            for ms in DELAYS_MS {
                assert_eq!(
                    window.find(ids::play_delay(ms)).disabled(),
                    Some(true),
                    "the delay {ms} is not selectable with two human seats"
                );
            }
            window.click(ids::PLAY_HUMAN_FIRST, cx);
            window.render_frame(cx);
            assert_ne!(
                window.find(ids::play_agent("greedy")).disabled(),
                Some(true),
                "the CPU kind is selectable again"
            );
            assert_ne!(
                window.find(ids::play_delay(400)).disabled(),
                Some(true),
                "the delay is selectable again"
            );
        })
        .expect("the window is open");
    }

    /// ボタンには、DBが持つデッキの名前を出す（ファイルのパスではない）。
    #[gpui_kit::test]
    fn the_buttons_show_the_deck_names_of_the_store(cx: &mut TestAppContext) {
        let (handle, _) = open_with(
            cx,
            PlayConfig::default(),
            vec![stored("保管したデッキ", 7), stored("b", 8)],
        );
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(
                window.find(ids::play_deck(Seat::First, 0)).label(),
                Some("保管したデッキ")
            );
            assert_eq!(
                window.find(ids::play_deck(Seat::Second, 0)).label(),
                Some("保管したデッキ")
            );
        })
        .expect("the window is open");
    }

    /// CPUの種類のボタンには、`agent` の語ではなく日本語の種類の名前を出す。要素IDは語のまま。
    #[gpui_kit::test]
    fn the_agent_buttons_show_the_cpu_kind_in_japanese(cx: &mut TestAppContext) {
        let (handle, _) = open(cx, PlayConfig::default());
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find(ids::play_agent("greedy")).label(), Some("貪欲"));
            assert_eq!(
                window.find(ids::play_agent("random")).label(),
                Some("ランダム")
            );
        })
        .expect("the window is open");
    }

    /// 続けて当てた2つの変更は、先の変更を消さずに両方が残る。
    #[test]
    fn applying_two_changes_in_a_row_keeps_both() {
        let mut config = PlayConfig::default();
        SetupChange::Humans(Humans::Both).apply(&mut config);
        SetupChange::SeedUp.apply(&mut config);
        assert_eq!(config.humans, Humans::Both);
        assert_eq!(config.seed, 2);
        SetupChange::Deck(Seat::Second, 3).apply(&mut config);
        SetupChange::Delay(0).apply(&mut config);
        assert_eq!(config.decks, [0, 3]);
        assert_eq!(config.delay, Duration::ZERO);
        assert_eq!(config.humans, Humans::Both);
        assert_eq!(config.seed, 2);
    }

    /// seed は0より下がらず、上げ下げは1ずつ。
    #[test]
    fn the_seed_never_goes_below_zero() {
        let mut config = PlayConfig {
            seed: 1,
            ..PlayConfig::default()
        };
        SetupChange::SeedDown.apply(&mut config);
        assert_eq!(config.seed, 0);
        SetupChange::SeedDown.apply(&mut config);
        assert_eq!(config.seed, 0);
        SetupChange::SeedUp.apply(&mut config);
        assert_eq!(config.seed, 1);
    }

    /// 相手の種類だけが変わり、ほかの項目は触らない。
    #[test]
    fn a_change_touches_only_its_own_item() {
        let mut config = PlayConfig::default();
        SetupChange::Agent(AgentKind::Random).apply(&mut config);
        let expected = PlayConfig {
            agent: AgentKind::Random,
            ..PlayConfig::default()
        };
        assert_eq!(
            format!("{config:?}"),
            format!("{expected:?}"),
            "only the agent differs"
        );
    }
}
