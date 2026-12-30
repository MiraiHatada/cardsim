//! 画面側と同じAPI（[`Board::show`] と [`BoardInput`]）で盤面の表示と入力を確かめる。

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use cardsim_app::{
    Action, ActionCue, BoardCardView, BoardStats, BoardView, CardAction, CardId, CardInfo,
    CardKind, Class, CrestKey, CrestView, DiscName, Evolution, ExtraPp, FaceView, FaithView,
    FusionMaterial, FusionPrompt, HandCardView, HandStats, HandView, InstanceId, Keywords, Labels,
    ModeOption, ModePrompt, PhaseView, Place, PlayingCard, Seat, SeatView, Theme, Zone,
};
use cardsim_gui_board::{Board, BoardInput, BoardScene, DragPreview, Marks, ids};
use cardsim_gui_parts::art::ArtStore;
use cardsim_gui_parts::palette;
use cardsim_gui_parts::widgets::InfoCard;
use gpui_kit::base::Root;
use gpui_kit::prelude::*;
use gpui_kit::test::{TestEventExt as _, TestWindowExt as _};
use gpui_kit::{
    AnyWindowHandle, Bounds, Entity, MouseButton, Pixels, TestAppContext, WindowBounds,
    WindowOptions, point, px, size,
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
        evolved: None,
        alt_forms: Vec::new(),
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
        instance: InstanceId(0),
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
        playing: None,
        acting: None,
        mode: None,
        fusion: None,
        card_action: None,
        mulligan: None,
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
    let (mode, fuse, card_action) = (push(&log), push(&log), push(&log));
    let inspect_crest = push(&log);
    let input = BoardInput {
        inspect: Rc::new(move |(_, card): &(Zone, InfoCard), _, _| {
            inspect(format!("inspect {}", card.info.name));
        }),
        inspect_crest: Rc::new(move |(key, card): &(CrestKey, InfoCard), _, _| {
            inspect_crest(format!("{key:?} {}", card.info.name));
        }),
        press: Rc::new(move |&zone: &Zone, _, _| press(format!("press {}", ids::zone(zone)))),
        drop: Rc::new(move |&(from, onto): &(Zone, Zone), _, _| {
            drop(format!("drop {} {}", ids::zone(from), ids::zone(onto)));
        }),
        drag: Rc::new(move |card, _, cx| {
            drag(format!("drag {}", ids::zone(card.from)));
            cx.new(|_| DragPreview::new(card, |_| {}))
        }),
        cancel: Rc::new(move |(): &(), _, _| cancel("cancel".to_string())),
        end_turn: Rc::new(move |(): &(), _, _| end_turn("end turn".to_string())),
        latest: Rc::new(move |(): &(), _, _| latest("latest".to_string())),
        extra_pp: Rc::new(move |(): &(), _, _| extra_pp("extra pp".to_string())),
        mode: Rc::new(move |&index: &usize, _, _| mode(format!("mode {index}"))),
        card_action: Rc::new(move |action: &Action, _, _| card_action(format!("{action:?}"))),
        fuse: Rc::new(move |(): &(), _, _| fuse("fuse".to_string())),
        mulligan_inspect: Rc::new(|_: &(Seat, InfoCard), _, _| {}),
        mulligan_swap: Rc::new(|_: &(Seat, usize, bool), _, _| {}),
        mulligan_decide: Rc::new(|_: &Seat, _, _| {}),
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

/// マウスを `to` の札（`None` なら盤面の隅）へ動かし、浮き終えたところで攻撃側と相手の札の幅を測る。
fn widths_pointing_at(
    cx: &mut TestAppContext,
    handle: AnyWindowHandle,
    to: Option<Zone>,
    button: Option<MouseButton>,
) -> [Pixels; 2] {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let to = to.map_or(point(px(1.), px(1.)), |zone| {
            window.find(ids::zone(zone)).bounds().center()
        });
        window.pointer_move(to, button, cx);
    })
    .expect("the window is open");
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.update_window(handle, |_, window, cx| {
        window.refresh();
        window.render_frame(cx);
        [ATTACKER, ENEMY].map(|zone| window.find(ids::zone(zone)).bounds().size.width)
    })
    .expect("the window is open")
}

/// クリックで選んだだけの札は浮かず、効果を使っている札は浮く。
#[gpui_kit::test]
fn a_card_is_lifted_while_it_acts_and_not_while_it_is_read(cx: &mut TestAppContext) {
    let mut read = scene(true);
    read.marks.targets.clear();
    let mut using = read.clone();
    using.marks.using = Some(ATTACKER);
    let [[read, _], [used, other]] = [read, using].map(|scene| {
        let (handle, _) = open(cx, scene);
        widths_pointing_at(cx, handle, None, None)
    });
    assert_eq!(read, other, "a card being read keeps its size");
    assert!(used > other * 1.04, "{used:?} {other:?}");
}

/// 攻撃の相手を選んでいる間、攻撃する札は初めから浮き、相手の札はマウスがその上にある間だけ浮く [fact:screen.attack-lift]。
/// ボタンを押したまま運んでいる間も、マウスの位置で決まる。
#[gpui_kit::test]
fn only_the_aimed_card_is_lifted_while_attacking(cx: &mut TestAppContext) {
    let mut attack = scene(true);
    attack.marks.attacker = Some(ATTACKER);
    for button in [None, Some(MouseButton::Left)] {
        let (handle, log) = open(cx, attack.clone());
        let [attacker, enemy] = widths_pointing_at(cx, handle, None, None);
        assert!(attacker > enemy * 1.04, "{attacker:?} {enemy:?}");
        if let Some(button) = button {
            cx.update_window(handle, |_, window, cx| {
                let from = window.find(ids::zone(ATTACKER)).bounds().center();
                window.pointer_down(from, button, cx);
            })
            .expect("the window is open");
        }
        let aimed = widths_pointing_at(cx, handle, Some(ENEMY), button);
        assert_eq!(aimed, [attacker, attacker], "{button:?}");
        let away = widths_pointing_at(cx, handle, None, button);
        assert_eq!(away, [attacker, enemy], "{button:?}");
        assert_eq!(!log.borrow().is_empty(), button.is_some(), "it is held");
    }
}

/// 相手の手札が7枚で、相手のリーダーを選べる場面。`choosing` なら効果の対象として選ぶ。
fn leader_target(choosing: bool) -> BoardScene {
    let mut scene = scene(true);
    let mut board = (*scene.board).clone();
    board.seats[1].hand = (0..7)
        .map(|slot| hand_card(&format!("far{slot}")))
        .collect();
    board.seats[1].hand_len = 7;
    scene.board = Rc::new(board);
    let leader = Zone::leader(Seat::Second);
    scene.marks.targets = vec![leader];
    scene.marks.drops = vec![(leader, vec![ATTACKER])];
    scene.marks.bright = choosing.then(|| vec![leader]);
    scene
}

/// リーダーを選べる間は、器の中と、その奥にある手札のどこを押してもリーダーになる。
/// 器の横へ外れた所は、場に近い側では拾わない。攻撃でも効果でも、盤面の倍率がいくつでも同じ。
#[gpui_kit::test]
fn a_leader_is_picked_in_the_light_and_anywhere_behind_it(cx: &mut TestAppContext) {
    for (scale, area) in [(0.9, (1236., 648.)), (1.4, (1731., 1008.))] {
        for choosing in [false, true] {
            let (handle, _, log) = open_sized(cx, leader_target(choosing), Some(area));
            cx.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                // 体力の帯の左上（盤面の450, 143）からの位置で押す。器は盤面の横250〜810、縦40〜190。
                let bar = window.find(ids::leader(Seat::Second)).bounds().origin;
                let mut press = |x: f32, y: f32| {
                    let at = point(px((x - 450.) * scale), px((y - 143.) * scale)) + bar;
                    window.pointer_down(at, MouseButton::Left, cx);
                    window.pointer_up(at, MouseButton::Left, cx);
                };
                press(716., 66.); // 器の光が掛かった手札
                press(791., 131.); // 器の丸い角の外にある手札
                press(166., 46.); // 器から離れた、左端の手札
                press(330., 160.); // 体力の横の、器の中
                press(422., 163.); // 器の中のEPの丸
                press(638., 163.); // 器の中のSEPの丸
                press(262., 180.); // 器の丸い角の外で、手札より場の側
            })
            .expect("the window is open");
            let leader = "press leader-second";
            assert_eq!(
                *log.borrow(),
                [leader, leader, leader, leader, leader, leader, "cancel"],
                "scale {scale}, choosing {choosing}"
            );
            log.borrow_mut().clear();
            cx.update_window(handle, |_, window, cx| {
                window.drag_to(ids::zone(ATTACKER), ids::reach(Seat::Second), cx);
            })
            .expect("the window is open");
            assert_eq!(
                log.borrow().last().map(String::as_str),
                Some("drop board-first-0 leader-second"),
                "scale {scale}"
            );
        }
    }
}

/// 選んでいる途中は、「ターン終了」の丸と「PP+1」も暗い所になり、押すと選択をやめる。
/// 明るく残した体力とPP、使っている札を押しても何も起きない。
#[gpui_kit::test]
fn the_dark_board_only_takes_a_choice_back(cx: &mut TestAppContext) {
    let mut scene = scene(true);
    let mut board = (*scene.board).clone();
    board.seats[1].active = true;
    board.seats[1].extra_pp = ExtraPp::Available;
    scene.board = Rc::new(board);
    let HandView::FaceUp(card) = hand_card("played") else {
        unreachable!("the card is face up");
    };
    scene.playing = Some(PlayingCard {
        seat: Seat::First,
        hand: 0,
        card,
    });
    scene.marks = Marks {
        targets: vec![ENEMY],
        bright: Some(vec![ENEMY]),
        ..Marks::default()
    };
    let (handle, log) = open(cx, scene);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(ids::pp(Seat::First), cx);
        window.click(ids::playing(Seat::First), cx);
        assert!(log.borrow().is_empty(), "{:?}", log.borrow());
        window.click(ids::TURN_DISC, cx);
        window.click(ids::extra_pp(Seat::Second), cx);
        window.click(ids::deck(Seat::First), cx);
        window.click(ids::zone(ENEMY), cx);
    })
    .expect("the window is open");
    assert_eq!(
        *log.borrow(),
        [
            "cancel",
            "cancel",
            "cancel",
            "inspect enemy",
            "press board-second-0"
        ]
    );
}

/// 相手の手札が9枚で、場が左から `field` の5枚のとき、相手の場を対象に選んでいる場面。
fn choosing_among(field: [Evolution; 5]) -> BoardScene {
    let mut scene = scene(true);
    let enemy = &mut Rc::make_mut(&mut scene.board).seats[1];
    enemy.hand = (0..9)
        .map(|slot| hand_card(&format!("far{slot}")))
        .collect();
    enemy.hand_len = 9;
    let card = enemy.board[0].clone();
    // 相手の場は0番が右端 [rule:order.board]。
    let cards = field
        .into_iter()
        .rev()
        .enumerate()
        .map(|(slot, evolution)| {
            let mut card = card.clone();
            card.slot = slot;
            card.evolution = evolution;
            card
        });
    enemy.board = cards.collect();
    let targets: Vec<Zone> = (0..5).map(|slot| Zone::board(Seat::Second, slot)).collect();
    scene.marks = Marks {
        targets: targets.clone(),
        bright: Some(targets),
        ..Marks::default()
    };
    let HandView::FaceUp(card) = hand_card("played") else {
        unreachable!("the card is face up");
    };
    scene.playing = Some(PlayingCard {
        seat: Seat::First,
        hand: 0,
        card,
    });
    scene
}

/// 使っている札は手札の1.3倍で場の左に出る。
/// 相手の手札が9枚でも、超進化2枚を含む5枚が場に並んでも、低い窓でも、どの札にも掛からない。
#[gpui_kit::test]
fn the_card_being_played_stands_clear_of_the_other_cards(cx: &mut TestAppContext) {
    use Evolution::{None as Plain, SuperEvolved as Wide};
    for area in [(1236., 720.), (1113., 560.)] {
        let scene = choosing_among([Wide, Wide, Plain, Plain, Plain]);
        let (handle, _, _) = open_sized(cx, scene, Some(area));
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let played = window.find(ids::playing(Seat::First)).bounds();
            let hand = window.find(ids::hand(Seat::Second, 0)).bounds();
            let field = window
                .find(ids::zone(Zone::board(Seat::Second, 4)))
                .bounds();
            let ratio = f32::from(played.size.width) / f32::from(hand.size.width);
            assert!((ratio - 1.3).abs() < 0.02, "{area:?} {ratio}");
            assert!(
                played.top() > hand.bottom().max(px(0.)),
                "{area:?} {played:?}"
            );
            assert!(
                played.right() < field.left(),
                "{area:?} {played:?} {field:?}"
            );
        })
        .expect("the window is open");
    }
}

/// 超進化が4枚以上並ぶと使っている札が左端の札に掛かるが、残った右の側を押せば選べる。
#[gpui_kit::test]
fn the_leftmost_card_stays_pickable_beside_the_card_being_played(cx: &mut TestAppContext) {
    use Evolution::{None as Plain, SuperEvolved as Wide};
    for leftmost in [Wide, Plain] {
        for area in [(1236., 720.), (1113., 560.)] {
            let scene = choosing_among([leftmost, Wide, Wide, Wide, Wide]);
            let (handle, _, log) = open_sized(cx, scene, Some(area));
            cx.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                let played = window.find(ids::playing(Seat::First)).bounds();
                let card = window
                    .find(ids::zone(Zone::board(Seat::Second, 4)))
                    .bounds();
                assert!(played.right() > card.left(), "the played card overlaps");
                let open = card.right() - played.right();
                assert!(
                    open > card.size.width * 0.4,
                    "{leftmost:?} {area:?} {open:?}"
                );
                // 残った所の左の端、右の端、その下の帯。
                for at in [
                    point(played.right() + px(4.), card.center().y),
                    point(card.right() - px(6.), card.center().y),
                    point(card.left() + px(8.), card.bottom() - px(6.)),
                ] {
                    window.pointer_down(at, MouseButton::Left, cx);
                    window.pointer_up(at, MouseButton::Left, cx);
                }
            })
            .expect("the window is open");
            let pressed: Vec<String> = log
                .borrow()
                .iter()
                .filter(|line| !line.starts_with("inspect"))
                .cloned()
                .collect();
            assert_eq!(
                pressed, ["press board-second-4"; 3],
                "{leftmost:?} {area:?}"
            );
        }
    }
}

/// 4つから2つを選ぶ【モード】で、1つ目を選び終えた場面。選択肢のうち1つは53字。
fn choosing_modes() -> BoardScene {
    let mut scene = choosing_among([Evolution::None; 5]);
    scene.marks = Marks::default();
    let option = |index: usize, text: String| ModeOption {
        index,
        text,
        picked: index == 1,
    };
    scene.mode = Some(ModePrompt {
        card_name: "played".to_string(),
        count: 2,
        modes: (0..4)
            .map(|index| option(index, "字".repeat(if index == 0 { 53 } else { 20 })))
            .collect(),
    });
    scene
}

/// 【アクト】と【融合】のボタンは選んだカードの持ち主の側だけで有効になる。反対側を押しても選択は外れない。
/// 操作を受けない盤面では、どちらも押せない。
#[gpui_kit::test]
fn only_the_side_of_the_chosen_card_can_engage_or_fuse(cx: &mut TestAppContext) {
    for operable in [true, false] {
        let mut scene = scene(operable);
        scene.card_action = Some(CardAction {
            action: Action::Fuse { hand: 0 },
            seat: Seat::First,
            cost: None,
        });
        let (handle, log) = open(cx, scene);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            for (seat, label) in [(Seat::First, "融合"), (Seat::Second, "アクト・融合")] {
                let button = window.find(ids::card_action(seat));
                assert_eq!(button.label().map(str::to_string).as_deref(), Some(label));
                window.click(ids::card_action(seat), cx);
            }
        })
        .expect("the window is open");
        let expected: &[&str] = if operable { &["Fuse { hand: 0 }"] } else { &[] };
        assert_eq!(*log.borrow(), expected);
    }
}

/// 手札の2枚目に【融合】する場面。`count` は素材の候補の枚数、`picked` は選んだ素材の位置。
fn choosing_materials(count: usize, picked: &[usize]) -> BoardScene {
    let mut scene = scene(true);
    scene.marks = Marks::default();
    let mut board = (*scene.board).clone();
    let hand = &mut board.seats[Seat::First.index()].hand;
    *hand = (0..=count)
        .map(|slot| hand_card(&format!("held {slot}")))
        .collect();
    board.seats[Seat::First.index()].hand_len = count + 1;
    scene.board = Rc::new(board);
    scene.fusion = Some(FusionPrompt {
        card: Zone::hand(Seat::First, 1),
        materials: (0..=count)
            .filter(|&slot| slot != 1)
            .map(|slot| FusionMaterial {
                slot,
                picked: picked.contains(&slot),
            })
            .collect(),
    });
    scene
}

/// 素材を押すとその場所を返す。「決定」は1枚選ぶまで何も返さず、押しても選択をやめない。
/// 素材が何枚でも、低い窓でも、盤面に収まり、融合するカードにも「決定」にも掛からない。
#[gpui_kit::test]
fn materials_are_picked_beside_the_card_they_are_fused_into(cx: &mut TestAppContext) {
    for area in [(1236., 720.), (1113., 560.)] {
        for count in [1, 5, 8] {
            let (handle, board, log) = open_sized(cx, choosing_materials(count, &[]), Some(area));
            let last = Zone::hand(Seat::First, if count == 1 { 0 } else { count });
            cx.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                let base = window.find(ids::hand(Seat::First, 1)).bounds();
                let decide = window.find(ids::FUSE).bounds();
                assert!(base.top() > px(0.) && decide.bottom() < px(area.1));
                for slot in (0..=count).filter(|&slot| slot != 1) {
                    let tile = window.find(ids::hand(Seat::First, slot)).bounds();
                    assert!(tile.left() > base.right() && tile.right() < px(area.0));
                    assert!(tile.top() > px(0.) && tile.bottom() < decide.top());
                }
                window.click(ids::FUSE, cx);
                window.click(ids::hand(Seat::First, 1), cx);
                // 札と「決定」の間や、札のすぐ外の押しそこねでは、選択をやめない。
                let tile = window.find(ids::zone(last)).bounds();
                for missed in [
                    point(tile.right() + px(5.), tile.center().y),
                    point(base.right() + px(20.), base.center().y),
                    point(decide.left() - px(9.), decide.center().y),
                    point(decide.center().x, decide.top() - px(4.)),
                ] {
                    window.pointer_down(missed, MouseButton::Left, cx);
                    window.pointer_up(missed, MouseButton::Left, cx);
                }
                window.click(ids::zone(last), cx);
                // 「決定」の横や、短い段の外の何も無い所では、選択をやめる。
                let row = window.find(ids::zone(last)).bounds();
                for empty in [
                    point(decide.right() + px(60.), decide.center().y),
                    point(row.right() + px(40.), row.center().y),
                ] {
                    window.pointer_down(empty, MouseButton::Left, cx);
                    window.pointer_up(empty, MouseButton::Left, cx);
                }
            })
            .expect("the window is open");
            let picks = |log: &Log| -> Vec<String> {
                let log = log.borrow();
                let lines = log.iter().filter(|line| !line.starts_with("inspect"));
                lines.cloned().collect()
            };
            let pressed = format!("press {}", ids::zone(last));
            assert_eq!(picks(&log), [pressed.as_str(), "cancel", "cancel"]);
            log.borrow_mut().clear();
            board.update(cx, |board, cx| {
                board.show(Some(choosing_materials(count, &[0])), cx);
            });
            cx.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                window.click(ids::FUSE, cx);
                window.click(ids::deck(Seat::First), cx);
            })
            .expect("the window is open");
            assert_eq!(picks(&log), ["fuse", "cancel"], "{area:?} {count}");
        }
    }
}

/// 行動一覧で指している素材だけが、中心を動かさずに大きくなる。
#[gpui_kit::test]
fn the_material_pointed_at_in_the_action_list_stands_out(cx: &mut TestAppContext) {
    let plain = choosing_materials(3, &[]);
    let mut pointed = plain.clone();
    pointed.marks.hovered = vec![Zone::hand(Seat::First, 2)];
    let [plain, pointed] = [plain, pointed].map(|scene| {
        let (handle, _) = open(cx, scene);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            [0, 2].map(|slot| window.find(ids::hand(Seat::First, slot)).bounds())
        })
        .expect("the window is open")
    });
    assert_eq!(pointed[0], plain[0]);
    assert!(pointed[1].size.width > plain[1].size.width * 1.04);
    let moved = pointed[1].center() - plain[1].center();
    assert!(
        moved.x.abs() < px(0.5) && moved.y.abs() < px(0.5),
        "{moved:?}"
    );
}

/// 選択肢を押すとその番号を返す。選んだ選択肢も、外せるように番号を返す。選択肢の間は何も返さず、暗い札を押すと選択をやめる。
/// 選択肢は、低い窓でも盤面に収まり、使っている札に掛からず、いくつあっても札と真ん中の高さがそろう。
#[gpui_kit::test]
fn a_mode_is_picked_from_the_options_on_the_board(cx: &mut TestAppContext) {
    for area in [(1236., 720.), (1113., 560.)] {
        let (handle, _, log) = open_sized(cx, choosing_modes(), Some(area));
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let options = [0, 1, 2, 3].map(|index| window.find(ids::mode(index)).bounds());
            let played = window.find(ids::playing(Seat::First)).bounds();
            assert!(options[0].left() > played.right(), "{area:?}");
            assert!(options[0].top() > px(0.) && options[3].bottom() < px(area.1));
            assert!(
                options[0].size.height > options[2].size.height,
                "the long text takes two lines"
            );
            let middle = (options[0].top() + options[3].bottom()) / 2.;
            assert!(
                (middle - played.center().y).abs() < px(1.),
                "{area:?}: {middle:?} {played:?}"
            );
            window.click(ids::mode(0), cx);
            window.click(ids::mode(3), cx);
            window.click(ids::mode(1), cx);
            let between = point(
                options[0].center().x,
                (options[0].bottom() + options[1].top()) / 2.,
            );
            let beside = point(options[2].left() - px(12.), options[2].center().y);
            let below = point(options[3].center().x, options[3].bottom() + px(12.));
            for missed in [between, beside, below] {
                window.pointer_down(missed, MouseButton::Left, cx);
                window.pointer_up(missed, MouseButton::Left, cx);
            }
            assert_eq!(*log.borrow(), ["mode 0", "mode 3", "mode 1"], "{area:?}");
            window.click(ids::deck(Seat::First), cx);
        })
        .expect("the window is open");
        assert_eq!(
            *log.borrow(),
            ["mode 0", "mode 3", "mode 1", "cancel"],
            "{area:?}"
        );
    }
}

/// 場の札の【モード】では、選び終えた後の姿を選択肢の横に大きく出し、場の札も元の位置に残す。
#[gpui_kit::test]
fn a_card_on_the_field_stays_while_its_new_form_stands_beside_the_options(cx: &mut TestAppContext) {
    for source in [ATTACKER, ENEMY] {
        let mut scene = choosing_modes();
        scene.playing = None;
        scene.marks.using = Some(source);
        let mut acting = scene.board.seat(source.seat).board[0].clone();
        acting.name = "new form".to_string();
        acting.evolution = Evolution::Evolved;
        scene.acting = Some(acting);
        let (handle, log) = open(cx, scene);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let used = window.find(ids::playing(source.seat));
            assert!(used.label().is_some_and(|label| label.contains("new form")));
            let card = window.find(ids::zone(source));
            assert!(
                card.label()
                    .is_some_and(|label| !label.contains("new form"))
            );
            assert_eq!(card.selected(), Some(false));
            assert!(used.bounds().size.width > card.bounds().size.width * 1.3);
            assert!(used.bounds().right() < window.find(ids::mode(0)).bounds().left());
            window.click(ids::playing(source.seat), cx);
        })
        .expect("the window is open");
        assert!(log.borrow().is_empty(), "{:?}", log.borrow());
    }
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
            giver: None,
            countdown: None,
            counts: Vec::new(),
        }];
        seat.faiths = vec![FaithView {
            card: CardId::new(1),
            name: "faith".to_string(),
            face: face(),
            giver: None,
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

/// 手札と自分のリーダーを一緒に選べるときは、リーダーの範囲が手札を覆わず、どちらも押せる。
#[gpui_kit::test]
fn a_leader_offered_with_its_hand_leaves_the_hand_pressable(cx: &mut TestAppContext) {
    let mut scene = scene(true);
    let targets = vec![HAND, Zone::leader(Seat::First)];
    scene.marks = Marks {
        targets: targets.clone(),
        bright: Some(targets),
        ..Marks::default()
    };
    let (handle, log) = open(cx, scene);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(ids::zone(HAND), cx);
        window.click(ids::leader(Seat::First), cx);
    })
    .expect("the window is open");
    let presses: Vec<_> = log
        .take()
        .into_iter()
        .filter(|line| line.starts_with("press"))
        .collect();
    assert_eq!(presses, ["press hand-first-0", "press leader-first"]);
}

/// 低い窓で上の手札から選ぶ間も、マウスを乗せた札は下へ出て全部見える。
#[gpui_kit::test]
fn a_hidden_card_comes_out_under_the_mouse_while_it_can_be_chosen(cx: &mut TestAppContext) {
    let card = Zone::hand(Seat::Second, 0);
    let mut scene = scene(true);
    Rc::make_mut(&mut scene.board).seats[1].hand = vec![hand_card("upper")];
    scene.marks = Marks {
        targets: vec![card],
        bright: Some(vec![card]),
        ..Marks::default()
    };
    let (handle, _, _) = open_sized(cx, scene, Some((1236., 568.)));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let bounds = window.find(ids::zone(card)).bounds();
        assert!(bounds.top() < px(0.));
        window.pointer_move(point(bounds.center().x, bounds.bottom() - px(5.)), None, cx);
        window.render_frame(cx);
        assert!(window.find(ids::zone(card)).bounds().top() >= px(0.));
    })
    .expect("the window is open");
}

/// つかんだカードの絵は、盤面と同じ倍率で描く。
#[gpui_kit::test]
fn the_held_card_is_as_large_as_the_board_makes_it(cx: &mut TestAppContext) {
    for (scale, width) in [(0.9, 68.4), (1., 76.), (1.4, 106.4)] {
        let area = ((1236_f32 * scale).ceil(), (720_f32 * scale).ceil());
        let (handle, _, _) = open_sized(cx, scene(true), Some(area));
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let from = window.find(ids::zone(HAND)).bounds().center();
            window.pointer_down(from, MouseButton::Left, cx);
            window.pointer_move(from + point(px(0.), px(-30.)), Some(MouseButton::Left), cx);
            window.render_frame(cx);
            let held = window.find(ids::DRAG_PREVIEW).bounds().size.width.as_f32();
            assert!((held - width).abs() <= 1., "{scale}: {held}");
            window.pointer_up(window.mouse_position(), MouseButton::Left, cx);
        })
        .expect("the window is open");
    }
}

/// 丸を押すと付与元のカードを読む。読んでいる丸だけに線が付き、対象を選ぶ間は押すと選択をやめる。
#[gpui_kit::test]
fn a_crest_and_a_faith_are_read_by_a_click(cx: &mut TestAppContext) {
    let mut scene = scene(false);
    let own = &mut Rc::make_mut(&mut scene.board).seats[0];
    own.faiths = vec![FaithView {
        card: CardId::new(1),
        name: "faith".to_string(),
        face: face(),
        giver: Some(info("faith giver")),
        value: 12,
        granted: 0,
    }];
    own.crests = vec![CrestView {
        instance: InstanceId(50),
        card: CardId::new(1),
        name: "crest".to_string(),
        face: face(),
        giver: Some(info("crest giver")),
        countdown: None,
        counts: Vec::new(),
    }];
    scene.marks.reading_crest = Some(CrestKey::Crest(InstanceId(50)));
    let mut choosing = scene.clone();
    choosing.marks.bright = Some(Vec::new());
    let click = |cx: &mut TestAppContext, scene: BoardScene| {
        let (handle, log) = open(cx, scene);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window
                    .try_find(ids::reading_crest(Seat::First, 0))
                    .is_none()
            );
            assert!(
                window
                    .try_find(ids::reading_crest(Seat::First, 1))
                    .is_some()
            );
            window.click(ids::crest(Seat::First, 0), cx);
            window.click(ids::crest(Seat::First, 1), cx);
        })
        .expect("the window is open");
        log.take()
    };
    assert_eq!(
        click(cx, scene),
        [
            "Faith(First, CardId(1)) faith giver",
            "Crest(InstanceId(50)) crest giver"
        ]
    );
    assert_eq!(click(cx, choosing), ["cancel", "cancel"]);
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
