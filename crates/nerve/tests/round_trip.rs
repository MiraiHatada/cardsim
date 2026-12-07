//! すべての種別が、書いて読むと同じ値に戻る。

use cardsim_core::{CardId, Rarity};
use cardsim_nerve::{
    AbilityBadge, Artifact, Board, BoardAmulet, BoardSlot, Colour, Command, CommandLine, Decision,
    Envelope, ErrorMessage, Event, EyeLine, Hand, HandCard, Handshake, Heartbeat, Hud, Reading,
    Scene, SessionMode, Side, Status, TurnButton, read_command, read_event, write_command,
    write_event,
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
        turn: Some(Side::Enemy),
        my_pp: Some(5),
        my_pp_max: Some(7),
        combo: Some(3),
        my_hand: Some(8),
        my_deck: Some(29),
        my_grave: Some(1),
        enemy_life: Some(18),
        my_life: Some(20),
        enemy_ep: Some(2),
        enemy_sep: Some(1),
        my_ep: Some(3),
        my_sep: Some(0),
        extra_pp_cooldown: Some(9),
        extra_pp_side: Some(Side::Me),
    }
}

fn every_event_kind() {
    round_trip_event(Event::Handshake(Handshake {
        protocol: cardsim_nerve::PROTOCOL_VERSION,
        build: "0.1.0+日本".to_string(),
    }));
    round_trip_event(Event::Reading(Reading {
        scene: Scene::Battle,
        hud: every_hud_value(),
        hand: Some(Hand {
            cards: vec![
                HandCard {
                    index: 0,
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
                    card: None,
                    name: None,
                    ocr: String::new(),
                    cost_badge_x: 100.0,
                    art: None,
                    art_conf: 0.0,
                    name_rate: None,
                    name_margin: None,
                },
            ],
        }),
        board: Some(Board {
            slots: vec![
                BoardSlot {
                    side: Side::Enemy,
                    index: 0,
                    x0: 1.5,
                    y0: 2.25,
                    x1: 3.75,
                    y1: 4.0,
                    card: Some(CardId::new(10721120)),
                    margin: 25.5,
                    judged: true,
                    decision: Decision::Ncc,
                    ncc: Some(0.75),
                    rarity: Some(Rarity::Legend),
                    sphere: Some(Colour::Blue),
                    light: Some(Colour::Magenta),
                    ability_badges: vec![AbilityBadge::LastWords, AbilityBadge::Engage],
                },
                BoardSlot {
                    side: Side::Me,
                    index: 0,
                    x0: -1.0,
                    y0: 500.0,
                    x1: 120.5,
                    y1: 700.0,
                    card: None,
                    margin: 0.0,
                    judged: false,
                    decision: Decision::NoCandidates,
                    ncc: None,
                    rarity: None,
                    sphere: None,
                    light: None,
                    ability_badges: Vec::new(),
                },
            ],
            amulets: vec![
                BoardAmulet {
                    side: Side::Enemy,
                    index: 0,
                    x0: 0.0,
                    y0: 1.0,
                    x1: 2.0,
                    y1: 3.0,
                    card: None,
                },
                BoardAmulet {
                    side: Side::Me,
                    index: 0,
                    x0: 4.0,
                    y0: 5.0,
                    x1: 6.0,
                    y1: 7.0,
                    card: Some(CardId::new(90012345)),
                },
            ],
            gate: 23.0,
        }),
        turn_button: TurnButton {
            side: Some(Side::Me),
            green_ring: true,
        },
    }));
    round_trip_event(Event::Status(Status::WindowNotFound));
    round_trip_event(Event::Status(Status::WindowMinimized));
    round_trip_event(Event::Status(Status::CaptureFailed));
    round_trip_event(Event::Status(Status::ScreenCopied));
    round_trip_event(Event::Status(Status::MissingArtifacts {
        missing: vec![Artifact::Catalog, Artifact::Index, Artifact::Digits],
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
    let line = "0 0 reading scene=battle turn_button.green_ring=false \
                hand.count=1 hand=0,-,-,\"\",0,-,0,-,-\n";
    let parsed = read_event(line).expect("the line is valid");
    let Event::Reading(reading) = parsed.event else {
        panic!("expected a reading");
    };
    let hand = reading.hand.expect("a hand");
    assert_eq!(hand.cards[0].card, None);
    assert_eq!(hand.cards[0].name, None);
    assert_eq!(hand.cards[0].art, None);
    assert_eq!(hand.cards[0].name_rate, None);
    assert_eq!(hand.cards[0].name_margin, None);
}

fn reading_with(hand: Option<Hand>, board: Option<Board>) -> Reading {
    Reading {
        scene: Scene::Battle,
        hud: Hud::default(),
        hand,
        board,
        turn_button: TurnButton {
            side: None,
            green_ring: false,
        },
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
        slots: Vec::new(),
        amulets: Vec::new(),
        gate: 23.0,
    }
}

/// 読んでいない手札と、空の手札は別の値として往復する。
#[test]
fn an_unread_hand_is_not_an_empty_hand() {
    let unread = reading_with(None, None);
    let empty = reading_with(Some(Hand::default()), None);
    let unread_line = line_of(&unread);
    let empty_line = line_of(&empty);
    assert!(!unread_line.contains("hand.count"), "{unread_line:?}");
    assert!(empty_line.contains("hand.count=0"), "{empty_line:?}");
    assert_ne!(unread_line, empty_line);
    assert_eq!(read_reading(&unread_line), unread);
    assert_eq!(read_reading(&empty_line), empty);
}

/// 読んでいない盤面と、枠もアミュレットも無い盤面は別の値として往復する。
#[test]
fn an_unread_board_is_not_an_empty_board() {
    let unread = reading_with(None, None);
    let empty = reading_with(None, Some(empty_board()));
    let unread_line = line_of(&unread);
    let empty_line = line_of(&empty);
    assert!(!unread_line.contains("board.slots"), "{unread_line:?}");
    assert!(empty_line.contains("board.slots=0"), "{empty_line:?}");
    assert!(empty_line.contains("board.amulets=0"), "{empty_line:?}");
    assert!(empty_line.contains("board.gate=23"), "{empty_line:?}");
    assert_ne!(unread_line, empty_line);
    assert_eq!(read_reading(&unread_line), unread);
    assert_eq!(read_reading(&empty_line), empty);
}

/// 手で書いた行から、読んでいない手札・空の手札・空の盤面を読む。
#[test]
fn the_hand_written_lines_of_absent_and_empty_zones_read_back() {
    assert_eq!(
        read_reading("0 0 reading scene=battle turn_button.green_ring=false\n"),
        reading_with(None, None)
    );
    assert_eq!(
        read_reading("0 0 reading scene=battle hand.count=0 turn_button.green_ring=false\n"),
        reading_with(Some(Hand::default()), None)
    );
    assert_eq!(
        read_reading(
            "0 0 reading scene=battle board.slots=0 board.amulets=0 board.gate=23 \
             turn_button.green_ring=false\n"
        ),
        reading_with(None, Some(empty_board()))
    );
}

/// 待機の場面も、書いて読むと同じ値に戻り、手で書いた行からも読める。
#[test]
fn an_idle_scene_returns_to_the_same_value() {
    let idle = Reading {
        scene: Scene::Idle,
        ..reading_with(None, None)
    };
    let line = line_of(&idle);
    assert!(line.contains(" scene=idle "), "{line:?}");
    assert_eq!(read_reading(&line), idle);
    assert_eq!(
        read_reading("0 0 reading scene=idle turn_button.green_ring=false\n").scene,
        Scene::Idle
    );
}
