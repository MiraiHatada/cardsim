//! 画面側と同じAPI（[`Board::show`] と [`BoardInput`]）で盤面の表示と入力を確かめる。

use std::cell::RefCell;
use std::rc::Rc;

use cardsim_app::{
    ActionCue, BoardCardView, BoardStats, BoardView, CardId, CardInfo, CardKind, Class, CrestView,
    DiscName, Evolution, ExtraPp, FaceView, FaithView, HandCardView, HandStats, HandView,
    InstanceId, Keywords, Labels, PhaseView, Place, Seat, SeatView, Theme, Zone,
};
use cardsim_gui_board::{Board, BoardInput, BoardScene, DragPreview, InfoCard, Marks, ids};
use cardsim_gui_parts::art::ArtStore;
use cardsim_gui_parts::palette;
use gpui_kit::base::Root;
use gpui_kit::prelude::*;
use gpui_kit::test::{TestEventExt as _, TestWindowExt as _};
use gpui_kit::{
    AnyWindowHandle, Bounds, Entity, MouseButton, TestAppContext, WindowBounds, WindowOptions,
    point, px, size,
};

type Log = Rc<RefCell<Vec<String>>>;

const HAND: Zone = Zone {
    seat: Seat::First,
    place: Place::Hand(0),
};
const ATTACKER: Zone = Zone {
    seat: Seat::First,
    place: Place::Board(0),
};
const ENEMY: Zone = Zone {
    seat: Seat::Second,
    place: Place::Board(0),
};

fn info(name: &str) -> CardInfo {
    CardInfo {
        id: CardId::new(1),
        name: name.to_string(),
        cost: 2,
        kind: CardKind::Follower,
        atk: 2,
        life: 2,
        tribes: Vec::new(),
        text: String::new(),
        evo_text: None,
    }
}

fn follower(instance: u32, name: &str) -> BoardCardView {
    BoardCardView {
        slot: 0,
        instance: InstanceId(instance),
        id: CardId::new(1),
        name: name.to_string(),
        image_key: None,
        class: None,
        evolution: Evolution::None,
        keywords: Keywords::default(),
        is_follower: true,
        kind: CardKind::Follower,
        stats: BoardStats {
            atk: 2,
            life: 2,
            max_life: 2,
            cost: 2,
            printed_cost: 2,
            printed_atk: 2,
            printed_life: 2,
        },
        countdown: None,
        sigils: 0,
        has_sigils: false,
        sigil_kind: None,
        info: Some(info(name)),
        counts: Vec::new(),
    }
}

fn hand_card(name: &str) -> HandView {
    HandView::FaceUp(HandCardView {
        id: CardId::new(1),
        name: name.to_string(),
        image_key: None,
        class: None,
        stats: Some(HandStats {
            cost: 2,
            printed_cost: 2,
            atk: 2,
            life: 2,
            printed_atk: 2,
            printed_life: 2,
            is_follower: true,
            kind: CardKind::Follower,
        }),
        info: Some(info(name)),
        counts: Vec::new(),
    })
}

fn seat(seat: Seat, board: BoardCardView, hand: Vec<HandView>) -> SeatView {
    SeatView {
        seat,
        active: seat == Seat::First,
        life: 20,
        max_life: 20,
        leader_barrier: false,
        leader_zero_shield: false,
        leader_damage_taken_bonus: 0,
        pp: 2,
        max_pp: 2,
        ep: 2,
        sep: 2,
        extra_pp: ExtraPp::None,
        extra_pp_returns_in: None,
        crests: Vec::new(),
        faiths: Vec::new(),
        deck_len: 30,
        deck_victory: false,
        cemetery_count: 0,
        hand_len: hand.len(),
        combo: 0,
        board: vec![board],
        hand,
    }
}

/// 先攻の手札の行き先は自分の場、先攻のフォロワーの行き先は相手のフォロワー。`operable` にかかわらず同じ印を付ける。
fn scene(operable: bool) -> BoardScene {
    BoardScene {
        board: Rc::new(BoardView {
            turn: 3,
            phase: PhaseView::Main { seat: Seat::First },
            seats: [
                seat(
                    Seat::First,
                    follower(1, "attacker"),
                    vec![hand_card("held")],
                ),
                seat(Seat::Second, follower(2, "enemy"), Vec::new()),
            ],
        }),
        bottom: Seat::First,
        players: ["a".to_string(), "b".to_string()],
        classes: [None; 2],
        result: None,
        disc: DiscName::EndTurn,
        only_end_turn_left: false,
        operable,
        marks: Marks {
            selected: Some(ATTACKER),
            sources: vec![HAND, ATTACKER],
            cues: vec![(HAND, ActionCue::Play)],
            targets: vec![ENEMY],
            drops: vec![
                (Zone::field(Seat::First), vec![HAND]),
                (ENEMY, vec![ATTACKER]),
            ],
            ..Marks::default()
        },
    }
}

/// `scene` を出した盤面だけのウィンドウと、盤面が返した入力の記録。
fn open(cx: &mut TestAppContext, scene: BoardScene) -> (AnyWindowHandle, Log) {
    let (handle, _, log) = open_board(cx, scene);
    (handle, log)
}

/// [`open`] と同じウィンドウを、描くものを後から入れ替えられる形で開く。
fn open_board(cx: &mut TestAppContext, scene: BoardScene) -> (AnyWindowHandle, Entity<Board>, Log) {
    open_sized(cx, scene, None)
}

/// 盤面の領域を `area` の大きさにして開く。省くと画面いっぱい。
fn open_sized(
    cx: &mut TestAppContext,
    scene: BoardScene,
    area: Option<(f32, f32)>,
) -> (AnyWindowHandle, Entity<Board>, Log) {
    let log = Log::default();
    let push = |log: &Log| {
        let log = log.clone();
        move |line: String| log.borrow_mut().push(line)
    };
    let (inspect, press, drop, drag, cancel) =
        (push(&log), push(&log), push(&log), push(&log), push(&log));
    let (end_turn, latest, extra_pp) = (push(&log), push(&log), push(&log));
    let input = BoardInput {
        inspect: Rc::new(move |card: &InfoCard, _, _| {
            inspect(format!("inspect {}", card.info.name));
        }),
        press: Rc::new(move |&zone: &Zone, _, _| press(format!("press {}", ids::zone(zone)))),
        drop: Rc::new(move |&(from, onto): &(Zone, Zone), _, _| {
            drop(format!("drop {} {}", ids::zone(from), ids::zone(onto)));
        }),
        drag: Rc::new(move |card, _, cx| {
            drag(format!("drag {}", ids::zone(card.from)));
            cx.new(|_| DragPreview::new(card.name.clone(), |_| {}))
        }),
        cancel: Rc::new(move |(): &(), _, _| cancel("cancel".to_string())),
        end_turn: Rc::new(move |(): &(), _, _| end_turn("end turn".to_string())),
        latest: Rc::new(move |(): &(), _, _| latest("latest".to_string())),
        extra_pp: Rc::new(move |(): &(), _, _| extra_pp("extra pp".to_string())),
    };
    let options = cx.update(|cx| {
        gpui_kit::init(cx);
        palette::set_theme(Theme::default(), cx);
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(match area {
                Some((width, height)) => {
                    Bounds::new(point(px(0.), px(0.)), size(px(width), px(height)))
                }
                None => Bounds::maximized(None, cx),
            })),
            ..Default::default()
        }
    });
    let art = cx.new(|_| ArtStore::new(None));
    let board = cx.new(|cx| {
        let mut board = Board::new(art, Labels::JA, input, |_| {}, cx);
        board.show(Some(scene), cx);
        board
    });
    let shown = board.clone();
    let task = cx.update(|cx| gpui_kit::open_window(options, cx, move |_, _| shown));
    let (window, _) = cx
        .foreground_executor()
        .block_test(task)
        .expect("open the test window");
    let handle = window.downcast::<Root>().expect("a Base Root").into();
    (handle, board, log)
}

/// カード・リーダー・場の空いた所を押し、手札と場のカードを落とせる所まで運ぶ。
fn touch_everything(cx: &mut TestAppContext, handle: AnyWindowHandle) {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(ids::zone(HAND), cx);
        window.click(ids::zone(ATTACKER), cx);
        window.click(ids::leader(Seat::Second), cx);
        window.click_at(ids::field(Seat::First), point(px(2.), px(2.)), cx);
        window.click(ids::PLAY_FIELD_GAP, cx);
        window.drag_to(ids::zone(HAND), ids::field(Seat::First), cx);
        window.drag_to(ids::zone(ATTACKER), ids::zone(ENEMY), cx);
    })
    .expect("the window is open");
}

#[gpui_kit::test]
fn an_operable_board_reports_the_presses_the_drags_and_the_drops(cx: &mut TestAppContext) {
    let (handle, log) = open(cx, scene(true));
    touch_everything(cx, handle);
    assert_eq!(
        *log.borrow(),
        [
            "inspect held",
            "press hand-first-0",
            "inspect attacker",
            "press board-first-0",
            "press leader-second",
            "press field-first",
            "cancel",
            "drag hand-first-0",
            "drop hand-first-0 field-first",
            "drag board-first-0",
            "drop board-first-0 board-second-0",
        ]
    );
}

/// 印が同じでも、操作を受けない盤面はカードの詳細と選択の解除だけを返す。
#[gpui_kit::test]
fn an_inoperable_board_only_inspects_cards_and_cancels_the_selection(cx: &mut TestAppContext) {
    let (handle, log) = open(cx, scene(false));
    touch_everything(cx, handle);
    assert_eq!(
        *log.borrow(),
        [
            "inspect held",
            "inspect attacker",
            "cancel",
            "cancel",
            // つかめないカードを押して別の段で離すと、両方の段を含む盤面へのクリックになる。
            "cancel",
            "cancel",
        ]
    );
}

#[gpui_kit::test]
fn an_inoperable_board_still_draws_the_marks(cx: &mut TestAppContext) {
    let (handle, _) = open(cx, scene(false));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(ids::zone(ATTACKER)).selected(), Some(true));
        assert_eq!(window.find(ids::zone(HAND)).selected(), Some(false));
    })
    .expect("the window is open");
}

/// つかんでいる間に操作を受けなくなった盤面は、行き先で離しても落としたことにしない。
#[gpui_kit::test]
fn a_drag_held_until_the_board_becomes_inoperable_drops_nothing(cx: &mut TestAppContext) {
    let (handle, board, log) = open_board(cx, scene(true));
    let onto = cx
        .update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let start = window.find(ids::zone(ATTACKER)).bounds().center();
            let onto = window.find(ids::zone(ENEMY)).bounds().center();
            window.pointer_move(start, None, cx);
            window.pointer_down(start, MouseButton::Left, cx);
            window.pointer_move(onto, Some(MouseButton::Left), cx);
            assert!(cx.has_active_drag(), "the move starts the drag");
            onto
        })
        .expect("the window is open");
    board.update(cx, |board, cx| board.show(Some(scene(false)), cx));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.pointer_up(onto, MouseButton::Left, cx);
    })
    .expect("the window is open");
    let log = log.borrow();
    assert!(log.contains(&"drag board-first-0".to_string()));
    assert!(!log.iter().any(|line| line.starts_with("drop")), "{log:?}");
}

/// 枠線のすぐ内側を押すとその札が返り、札の1画素外側では返らない。
/// 描き直さず前のフレームの段を使い回しても同じ。
#[gpui_kit::test]
fn the_edge_of_a_card_is_pressed_where_it_is_drawn_at_any_scale(cx: &mut TestAppContext) {
    // 領域の大きさは、等倍1236×720に倍率を掛けたもの。札の幅は場が112、手札が100。
    for (scale, area) in [(0.9, (1113., 648.)), (1.4, (1731., 1008.))] {
        let (handle, _, log) = open_sized(cx, scene(true), Some(area));
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            for (zone, name, width) in [(ATTACKER, "attacker", 112.), (HAND, "held", 100.)] {
                let card = window.find(ids::zone(zone)).bounds();
                let drawn = card.size.width.as_f32();
                assert!(
                    (drawn - width * scale).abs() <= 1.,
                    "{scale}: {name} {drawn}"
                );
                let middle = card.center();
                // 枠線の太さは等倍で2。
                let inside = (2. * scale).ceil() + 1.;
                let edges = [
                    (point(card.left(), middle.y), (1., 0.)),
                    (point(card.right(), middle.y), (-1., 0.)),
                    (point(middle.x, card.top()), (0., 1.)),
                    (point(middle.x, card.bottom()), (0., -1.)),
                ];
                for (edge, (x, y)) in edges {
                    for (depth, hit) in [(inside, true), (-1., false)] {
                        let at = edge + point(px(x * depth), px(y * depth));
                        log.borrow_mut().clear();
                        window.pointer_move(at, None, cx);
                        window.pointer_down(at, MouseButton::Left, cx);
                        window.pointer_up(at, MouseButton::Left, cx);
                        let pressed = log.borrow().contains(&format!("press {}", ids::zone(zone)));
                        assert_eq!(pressed, hit, "{scale}: {name} at {at:?}");
                    }
                }
            }
        })
        .expect("the window is open");
    }
}

/// 等倍の盤面の大きさ。
const FULL: Option<(f32, f32)> = Some((1236., 720.));

/// 席の場に、古い順に `names` を並べる。
fn fill(scene: &mut BoardScene, seat: Seat, names: &[&str]) {
    let board = Rc::make_mut(&mut scene.board);
    board.seats[seat.index()].board = (0..)
        .zip(names)
        .map(|(slot, name)| BoardCardView {
            slot,
            ..follower(10 + slot as u32, name)
        })
        .collect();
}

/// 上の席の場は、最も古いカードが右端 [rule:order.board]。番号は変わらず、下に置く席を入れ替えても同じ。
#[gpui_kit::test]
fn the_leftmost_card_of_the_upper_field_is_the_newest(cx: &mut TestAppContext) {
    for (bottom, upper, lower) in [
        (Seat::First, Seat::Second, Seat::First),
        (Seat::Second, Seat::First, Seat::Second),
    ] {
        let mut scene = scene(true);
        scene.bottom = bottom;
        scene.marks = Marks::default();
        for seat in [upper, lower] {
            fill(&mut scene, seat, &["old", "middle", "new"]);
        }
        let (handle, _, log) = open_sized(cx, scene, FULL);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            for (seat, name, slot) in [(upper, "new", 2), (lower, "old", 0)] {
                // 3枚の左端の札の中央。幅112、間隔14で、列の中央は530。
                let row = window.find(ids::field(seat)).bounds();
                let at = point(row.left() + px(530. - 126.), row.center().y);
                log.borrow_mut().clear();
                window.pointer_move(at, None, cx);
                window.pointer_down(at, MouseButton::Left, cx);
                window.pointer_up(at, MouseButton::Left, cx);
                assert_eq!(
                    *log.borrow(),
                    [
                        format!("inspect {name}"),
                        format!("press {}", ids::board(seat, slot)),
                    ]
                );
            }
        })
        .expect("the window is open");
    }
}

/// 丸を押して返るのは、指せる番の「ターン終了」と、操作を受けないときも働く「最新の手へ戻る」だけ。
#[gpui_kit::test]
fn the_disc_ends_the_turn_or_returns_to_the_latest_move(cx: &mut TestAppContext) {
    for (disc, operable, expected) in [
        (DiscName::EndTurn, true, "end turn"),
        (DiscName::EndTurn, false, "cancel"),
        (DiscName::Latest, false, "latest"),
        (DiscName::Waiting, false, "cancel"),
        (DiscName::Record, false, "cancel"),
        (DiscName::Over, false, "cancel"),
    ] {
        let mut scene = scene(operable);
        scene.disc = disc;
        let (handle, log) = open(cx, scene);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click(ids::TURN_DISC, cx);
        })
        .expect("the window is open");
        assert_eq!(*log.borrow(), [expected], "{disc:?} operable {operable}");
    }
}

/// 「PP+1」は後攻だけにあり、持ち主の番で操作を受けるときだけ押せる。使った後は残りのターン数を示す。
#[gpui_kit::test]
fn extra_pp_is_pressed_only_by_its_owner(cx: &mut TestAppContext) {
    use ExtraPp::{Armed, Available, None as Used};
    for (extra_pp, returns_in, active, operable, value, pressed) in [
        (Available, None, true, true, "PP+1 権利あり", true),
        (Armed, None, true, true, "PP+1 有効化中", true),
        (Available, None, false, true, "PP+1 権利あり", false),
        (Available, None, true, false, "PP+1 権利あり", false),
        (Used, Some(2), true, true, "PP+1 2ターン後に再使用可", false),
        (Used, None, true, true, "PP+1 なし", false),
    ] {
        let mut scene = scene(operable);
        let board = Rc::make_mut(&mut scene.board);
        board.seats[0].active = !active;
        board.seats[1].active = active;
        board.seats[1].extra_pp = extra_pp;
        board.seats[1].extra_pp_returns_in = returns_in;
        let (handle, log) = open(cx, scene);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find(ids::extra_pp(Seat::First)).is_none());
            let button = window.find(ids::extra_pp(Seat::Second));
            assert_eq!(button.value(), Some(value));
            window.click(ids::extra_pp(Seat::Second), cx);
        })
        .expect("the window is open");
        assert_eq!(
            log.borrow().contains(&"extra pp".to_string()),
            pressed,
            "{value}, active {active}, operable {operable}"
        );
    }
}

/// エルフのコンボとナイトメアの墓場の数は、枚数欄の読み上げ用の文にそれぞれ1回だけ出る。
#[gpui_kit::test]
fn the_class_decides_the_key_count(cx: &mut TestAppContext) {
    let mut scene = scene(true);
    scene.classes = [Some(Class::Forest), Some(Class::Abyss)];
    for seat in &mut Rc::make_mut(&mut scene.board).seats {
        seat.cemetery_count = 7;
        seat.combo = 3;
    }
    let (handle, _, _) = open_sized(cx, scene, FULL);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let counts = |seat| window.find(ids::counts(seat)).value().map(str::to_string);
        assert_eq!(
            counts(Seat::First).as_deref(),
            Some("手札 1 デッキ 30 墓場 7 コンボ 3")
        );
        assert_eq!(
            counts(Seat::Second).as_deref(),
            Some("手札 0 デッキ 30 墓場 7")
        );
    })
    .expect("the window is open");
}

/// 上の席の枚数は、隠れる高さが33を超えるとまとめに替わる。下の席は替わらない。
#[gpui_kit::test]
fn only_the_upper_counts_become_compact_in_a_low_window(cx: &mut TestAppContext) {
    // 倍率0.9の下限で、高さ619は720−619/0.9＝32.2（切り上げて33）、618は33.3（34）だけ隠れる。
    for (height, compact) in [(619., false), (618., true)] {
        let (handle, _, _) = open_sized(cx, scene(true), Some((1113., height)));
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let has = |id| window.try_find(id).is_some();
            assert_eq!(has(ids::compact_counts(Seat::Second)), compact, "{height}");
            assert_eq!(has(ids::counts(Seat::Second)), !compact, "{height}");
            assert!(has(ids::counts(Seat::First)));
        })
        .expect("the window is open");
    }
}

/// 上に隠れた札は、マウスを乗せると隠れた分だけ下へ出る。出た札の上へ動かしても引っ込まず、離れると戻る。
/// 対象を選ぶ間と、隠れていないときは出ない。
#[gpui_kit::test]
fn a_card_hidden_above_comes_down_under_the_pointer(cx: &mut TestAppContext) {
    // 高さ540では、720−540/0.9＝120だけ隠れる。
    for (height, choosing, drop) in [(540., false, 120.), (540., true, 0.), (648., false, 0.)] {
        let mut scene = scene(true);
        Rc::make_mut(&mut scene.board).seats[1].hand = vec![HandView::Hidden, HandView::Hidden];
        if !choosing {
            scene.marks = Marks::default();
        }
        let (handle, _, _) = open_sized(cx, scene, Some((1113., height)));
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let id = ids::hand(Seat::Second, 0);
            let before = window.find(id.clone()).bounds();
            let low = point(before.center().x, before.bottom() - px(2.));
            window.pointer_move(low, None, cx);
            window.render_frame(cx);
            let out = window.find(id.clone()).bounds();
            let moved = (out.top() - before.top()).as_f32();
            assert!((moved - drop * 0.9).abs() <= 1., "{height}: moved {moved}");
            if drop > 0. {
                window.pointer_move(out.center() + point(px(0.), px(40.)), None, cx);
                window.render_frame(cx);
                assert_eq!(window.find(id.clone()).bounds(), out, "the card stays out");
                window.pointer_move(point(px(20.), px(height - 20.)), None, cx);
                window.render_frame(cx);
                assert_eq!(window.find(id).bounds(), before, "the card goes back");
            }
        })
        .expect("the window is open");
    }
}

fn face() -> FaceView {
    FaceView {
        image_key: None,
        x: 500,
        y: 350,
        diameter: 195,
    }
}

/// 信仰、クレストの順に、自分は左端、相手は右端から埋める [rule:crest.shared-slots]。
/// 隣り合う丸の中心間の距離は等倍で39。倍率に比例して変わる。
#[gpui_kit::test]
fn faiths_and_crests_fill_the_slots_from_the_outer_end(cx: &mut TestAppContext) {
    let mut scene = scene(true);
    for seat in &mut Rc::make_mut(&mut scene.board).seats {
        seat.crests = vec![CrestView {
            instance: InstanceId(50),
            card: CardId::new(1),
            name: "crest".to_string(),
            face: face(),
            countdown: None,
            counts: Vec::new(),
        }];
        seat.faiths = vec![FaithView {
            card: CardId::new(1),
            name: "faith".to_string(),
            face: face(),
            value: 12,
            granted: 0,
        }];
    }
    for scale in [0.9, 1., 1.4] {
        let area = ((1236_f32 * scale).ceil(), (720_f32 * scale).ceil());
        let (handle, _, _) = open_sized(cx, scene.clone(), Some(area));
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            for (seat, step) in [(Seat::First, 39.), (Seat::Second, -39.)] {
                let crest = |slot| window.find(ids::crest(seat, slot));
                assert_eq!(crest(0).value(), Some("faith 12"));
                assert_eq!(crest(1).value(), Some("crest"));
                let moved = (crest(1).bounds().left() - crest(0).bounds().left()).as_f32();
                assert!((moved - step * scale).abs() <= 1., "{scale}: {moved}");
            }
        })
        .expect("the window is open");
    }
}

/// 効果が無ければ札は出ない。受けるダメージの増加は合計値を表示する。どちらの席でも札の領域は場の段と重ならない。
#[gpui_kit::test]
fn the_tags_of_a_leader_sum_the_bonus_and_stay_clear_of_the_field(cx: &mut TestAppContext) {
    for (barrier, zero, bonus, expected) in [
        (false, false, 0, None),
        (true, false, 0, Some("バリア")),
        (false, false, 3, Some("受けるダメージ+3")),
        (true, true, 12, Some("バリア ダメージ0 受けるダメージ+12")),
    ] {
        let mut scene = scene(true);
        for seat in &mut Rc::make_mut(&mut scene.board).seats {
            seat.leader_barrier = barrier;
            seat.leader_zero_shield = zero;
            seat.leader_damage_taken_bonus = bonus;
        }
        let (handle, _, _) = open_sized(cx, scene, FULL);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            for (seat, far_side) in [(Seat::First, 1.), (Seat::Second, -1.)] {
                let Some(tags) = window.try_find(ids::leader_tags(seat)) else {
                    assert_eq!(expected, None);
                    continue;
                };
                assert_eq!(tags.value(), expected);
                let (tags, leader) = (tags.bounds(), window.find(ids::leader(seat)).bounds());
                let side = (tags.center().x - leader.center().x).as_f32();
                assert!(side * far_side > 0., "the own tags are on the right");
                for field in [Seat::First, Seat::Second] {
                    let field = window.find(ids::field(field)).bounds();
                    assert!(!tags.intersects(&field), "{tags:?} {field:?}");
                }
            }
        })
        .expect("the window is open");
    }
}
