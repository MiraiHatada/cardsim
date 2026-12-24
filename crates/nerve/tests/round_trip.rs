//! すべての種別が、書いて読むと同じ値に戻る。

use cardsim_core::{CardId, Rarity};
use cardsim_nerve::{
    AbilityBadge, Artifact, Board, BoardCard, BoardKind, Colour, Command, CommandLine, Envelope,
    ErrorMessage, Event, ExtraPpState, EyeLine, Hand, HandCard, HandLayout, Handshake, Heartbeat,
    Hud, Overlay, Reading, Scene, SceneState, SessionMode, Side, Status, Tone, TurnButton,
    TurnClue, Unidentified, read_command, read_event, write_command, write_event,
};

fn round_trip_event(event: Event) {
    let envelope = Envelope {
        seq: 21,
        time_ms: 3456,
    };
    let line = write_event(envelope, &event);
    assert_eq!(
        read_event(&line),
        Ok(EyeLine { envelope, event }),
        "line: {line:?}"
    );
}

fn round_trip_command(command: Command) {
    let envelope = Envelope {
        seq: 3,
        time_ms: 45,
    };
    let line = write_command(envelope, &command);
    assert_eq!(
        read_command(&line),
        Ok(CommandLine { envelope, command }),
        "line: {line:?}"
    );
}

fn every_hud_value() -> Hud {
    Hud {
        enemy_hand: Some(4),
        enemy_deck: Some(27),
        enemy_grave: Some(6),
        enemy_pp: Some(2),
        enemy_pp_max: Some(4),
        my_pp: Some(5),
        my_pp_max: Some(7),
        my_combo: Some(3),
        enemy_combo: Some(4),
        my_hand: Some(8),
        my_deck: Some(29),
        my_grave: Some(1),
        enemy_life: Some(-1),
        my_life: Some(20),
        enemy_ep: Some(2),
        enemy_sep: Some(1),
        my_ep: Some(1),
        my_sep: Some(0),
        enemy_ep_unlock: Some(2),
        enemy_sep_unlock: Some(4),
        my_ep_unlock: Some(1),
        my_sep_unlock: Some(3),
        extra_pp_cooldown: Some(9),
        extra_pp_side: Some(Side::Me),
        extra_pp_state: Some(ExtraPpState::Armed),
    }
}

fn every_event_kind() {
    round_trip_event(Event::Handshake(Handshake {
        protocol: cardsim_nerve::PROTOCOL_VERSION,
        build: "0.1.0+日本".to_string(),
    }));
    round_trip_event(Event::Scene(SceneState {
        scene: Scene::Battle,
        turn: Some(Side::Enemy),
        turn_clue: Some(TurnClue::Banner),
        overlays: vec![
            Overlay::BattleLog,
            Overlay::Fuse,
            Overlay::Mode,
            Overlay::Dialog,
            Overlay::TargetSelect,
            Overlay::Evolve,
            Overlay::SuperEvolve,
        ],
    }));
    round_trip_event(Event::Scene(SceneState {
        scene: Scene::Mulligan,
        turn: None,
        turn_clue: None,
        overlays: Vec::new(),
    }));
    round_trip_event(Event::Scene(SceneState {
        scene: Scene::Result,
        ..SceneState::default()
    }));
    round_trip_event(Event::Scene(SceneState::default()));
    round_trip_event(Event::Reading(Reading {
        hud: every_hud_value(),
        hand: Some(Hand {
            layout: HandLayout::Raised,
            cards: vec![
                HandCard {
                    index: 0,
                    seen: true,
                    card: Some(CardId::new(10122130)),
                    name: Some("妖精".to_string()),
                    ocr: "妖精 \"quoted\" \\ line".to_string(),
                    cost_badge_x: 0.12,
                    art: Some(CardId::new(10122130)),
                    art_conf: 1.25,
                    name_rate: Some(-0.5),
                    name_margin: Some(2.5),
                },
                HandCard {
                    index: 1,
                    seen: false,
                    card: None,
                    name: None,
                    ocr: String::new(),
                    cost_badge_x: 100.0,
                    art: None,
                    art_conf: 0.0,
                    name_rate: None,
                    name_margin: None,
                },
                HandCard {
                    index: 2,
                    seen: true,
                    card: None,
                    name: None,
                    ocr: String::new(),
                    cost_badge_x: 0.75,
                    art: None,
                    art_conf: 0.0,
                    name_rate: None,
                    name_margin: None,
                },
            ],
        }),
        board: Some(Board {
            my_count: Some(1),
            enemy_count: None,
            cards: vec![
                BoardCard {
                    side: Side::Enemy,
                    index: None,
                    x0: 1.5,
                    y0: 2.25,
                    x1: 3.75,
                    y1: 4.0,
                    kind: Some(BoardKind::Follower),
                    super_evolved: true,
                    evolved: Some(true),
                    attack: Some(12),
                    attack_tone: Some(Tone::Base),
                    health: Some(9),
                    health_tone: None,
                    countdown: None,
                    stack: None,
                    card: Some(CardId::new(10721120)),
                    inliers: Some(57),
                    unidentified: None,
                    rarity: Some(Rarity::Legend),
                    sphere: Some(Colour::Blue),
                    light: Some(Colour::Magenta),
                    ability_badges: vec![AbilityBadge::LastWords, AbilityBadge::Engage],
                },
                BoardCard {
                    side: Side::Me,
                    index: Some(0),
                    x0: -1.0,
                    y0: 500.0,
                    x1: 120.5,
                    y1: 700.0,
                    kind: Some(BoardKind::Amulet),
                    super_evolved: false,
                    evolved: None,
                    attack: None,
                    attack_tone: None,
                    health: None,
                    health_tone: None,
                    countdown: Some(2),
                    stack: Some(3),
                    card: None,
                    inliers: None,
                    unidentified: None,
                    rarity: None,
                    sphere: None,
                    light: None,
                    ability_badges: Vec::new(),
                },
                BoardCard {
                    side: Side::Enemy,
                    index: None,
                    x0: 5.0,
                    y0: 6.0,
                    x1: 7.0,
                    y1: 8.0,
                    kind: None,
                    super_evolved: false,
                    evolved: None,
                    attack: None,
                    attack_tone: None,
                    health: None,
                    health_tone: None,
                    countdown: None,
                    stack: None,
                    card: None,
                    inliers: Some(0),
                    unidentified: Some(Unidentified::NoMatch),
                    rarity: None,
                    sphere: None,
                    light: None,
                    ability_badges: Vec::new(),
                },
            ],
        }),
        turn_button: TurnButton { green_ring: true },
    }));
    round_trip_event(Event::Status(Status::WindowNotFound));
    round_trip_event(Event::Status(Status::WindowMinimized));
    round_trip_event(Event::Status(Status::CaptureFailed));
    round_trip_event(Event::Status(Status::ScreenCopied));
    round_trip_event(Event::Status(Status::MissingArtifacts {
        missing: vec![
            Artifact::Catalog,
            Artifact::Index,
            Artifact::Digits,
            Artifact::Marks,
            Artifact::Board,
        ],
    }));
    round_trip_event(Event::Status(Status::MissingArtifacts {
        missing: Vec::new(),
    }));
    round_trip_event(Event::Status(Status::ReadingAborted));
    round_trip_event(Event::Status(Status::SessionFull));
    round_trip_event(Event::Heartbeat(Heartbeat {
        last_frame_ms: Some(98765),
        last_captured_ms: Some(98766),
    }));
    round_trip_event(Event::Heartbeat(Heartbeat {
        last_frame_ms: None,
        last_captured_ms: None,
    }));
    round_trip_event(Event::Error(ErrorMessage {
        message: "capture failed: \"window\"\nsecond\tline".to_string(),
    }));
    round_trip_event(Event::Unknown {
        name: "future_kind".to_string(),
    });
}

/// 目からappへ送る種別は、どれも書いて読むと同じ値に戻る。
#[test]
fn every_event_kind_returns_to_the_same_value() {
    every_event_kind();
}

/// appから目へ送る種別は、どれも書いて読むと同じ値に戻る。
#[test]
fn every_command_kind_returns_to_the_same_value() {
    round_trip_command(Command::Start);
    round_trip_command(Command::Stop);
    round_trip_command(Command::SetInterval { ms: 1000 });
    round_trip_command(Command::SelectWindow {
        title: "Shadowverse: Worlds Beyond \"窓\"".to_string(),
    });
    round_trip_command(Command::StartSession {
        mode: SessionMode::All,
    });
    round_trip_command(Command::StartSession {
        mode: SessionMode::Changes,
    });
    round_trip_command(Command::StopSession);
    round_trip_command(Command::Quit);
    round_trip_command(Command::Unknown {
        name: "future_command".to_string(),
    });
}

/// 項目の値の並びの `-` は `None` として読む。
#[test]
fn a_dash_in_an_item_returns_as_none() {
    let line = "0 0 reading turn_button.green_ring=false \
                hand.layout=lowered hand.count=2 hand=0,false,-,-,\"\",0,-,0,-,- \
                hand=1,true,-,-,\"\",0,-,0,-,-\n";
    let parsed = read_event(line).expect("the line is valid");
    let Event::Reading(reading) = parsed.event else {
        panic!("expected a reading");
    };
    let hand = reading.hand.expect("a hand");
    assert_eq!(hand.layout, HandLayout::Lowered);
    assert!(!hand.cards[0].seen);
    assert!(hand.cards[1].seen);
    assert_eq!(hand.cards[0].card, None);
    assert_eq!(hand.cards[0].name, None);
    assert_eq!(hand.cards[0].art, None);
    assert_eq!(hand.cards[0].name_rate, None);
    assert_eq!(hand.cards[0].name_margin, None);
}

fn reading_with(hand: Option<Hand>, board: Option<Board>) -> Reading {
    Reading {
        hud: Hud::default(),
        hand,
        board,
        turn_button: TurnButton { green_ring: false },
    }
}

fn line_of(reading: &Reading) -> String {
    write_event(
        Envelope {
            seq: 4,
            time_ms: 500,
        },
        &Event::Reading(reading.clone()),
    )
}

fn read_reading(line: &str) -> Reading {
    let Event::Reading(reading) = read_event(line).expect("the line is a reading").event else {
        panic!("expected a reading: {line:?}");
    };
    reading
}

fn empty_board() -> Board {
    Board {
        my_count: Some(0),
        enemy_count: Some(0),
        cards: Vec::new(),
    }
}

/// 手札を認識できなかった場合は欄を書かず、0枚の手札と区別する。
#[test]
fn an_unread_hand_is_not_an_empty_hand() {
    let unread = reading_with(None, None);
    let empty = reading_with(Some(empty_hand()), None);
    let unread_line = line_of(&unread);
    let empty_line = line_of(&empty);
    assert!(!unread_line.contains("hand."), "{unread_line:?}");
    assert!(
        empty_line.contains("hand.layout=raised hand.count=0"),
        "{empty_line:?}"
    );
    assert_ne!(unread_line, empty_line);
    assert_eq!(read_reading(&unread_line), unread);
    assert_eq!(read_reading(&empty_line), empty);
}

fn empty_hand() -> Hand {
    Hand {
        layout: HandLayout::Raised,
        cards: Vec::new(),
    }
}

/// 読んでいない盤面と、カードの無い盤面は別の値として往復する。
#[test]
fn an_unread_board_is_not_an_empty_board() {
    let unread = reading_with(None, None);
    let empty = reading_with(None, Some(empty_board()));
    let unread_line = line_of(&unread);
    let empty_line = line_of(&empty);
    assert!(!unread_line.contains("board.cards"), "{unread_line:?}");
    assert!(empty_line.contains("board.cards=0"), "{empty_line:?}");
    assert_ne!(unread_line, empty_line);
    assert_eq!(read_reading(&unread_line), unread);
    assert_eq!(read_reading(&empty_line), empty);
}

/// 手で書いた行から、読んでいない手札・空の手札・空の盤面を読む。
#[test]
fn the_hand_written_lines_of_absent_and_empty_zones_read_back() {
    assert_eq!(
        read_reading("0 0 reading turn_button.green_ring=false\n"),
        reading_with(None, None)
    );
    assert_eq!(
        read_reading("0 0 reading hand.layout=raised hand.count=0 turn_button.green_ring=false\n"),
        reading_with(Some(empty_hand()), None)
    );
    assert_eq!(
        read_reading(
            "0 0 reading board.cards=0 board.my_count=0 board.enemy_count=0 \
             turn_button.green_ring=false\n"
        ),
        reading_with(None, Some(empty_board()))
    );
}

/// PP+1ボタンの各状態を書き出し、読み戻せる。
#[test]
fn every_extra_pp_state_returns_to_the_same_value() {
    for state in [ExtraPpState::Ready, ExtraPpState::Armed, ExtraPpState::Used] {
        let mut hud = every_hud_value();
        hud.extra_pp_state = Some(state);
        round_trip_event(Event::Reading(Reading {
            hud,
            hand: None,
            board: None,
            turn_button: TurnButton { green_ring: false },
        }));
    }
}

/// 場面・ターンの持ち主と手がかり・覆いは、行に書き出して読み戻しても変わらない。
#[test]
fn a_scene_line_returns_to_the_same_value() {
    let state = SceneState {
        scene: Scene::Mulligan,
        turn: Some(Side::Enemy),
        turn_clue: Some(TurnClue::Button),
        overlays: vec![Overlay::Dialog, Overlay::Evolve],
    };
    let line = write_event(
        Envelope { seq: 1, time_ms: 2 },
        &Event::Scene(state.clone()),
    );
    assert_eq!(
        line,
        "1 2 scene scene=mulligan turn=enemy turn_clue=button overlays=dialog,evolve\n"
    );
    assert_eq!(
        read_event(&line),
        Ok(EyeLine {
            envelope: Envelope { seq: 1, time_ms: 2 },
            event: Event::Scene(state)
        })
    );
}
