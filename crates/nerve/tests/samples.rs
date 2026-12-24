//! 手で書いた1行の見本と、書き手・読み手の一致。

use cardsim_core::{CardId, Rarity};
use cardsim_nerve::{
    AbilityBadge, Board, BoardCard, BoardKind, Colour, Command, CommandLine, Envelope, Event,
    ExtraPpState, EyeLine, Hand, HandCard, HandLayout, Handshake, Heartbeat, Hud, Overlay, Reading,
    Scene, SceneState, SessionMode, Side, Status, Tone, TurnButton, TurnClue, read_command,
    read_event, write_command, write_event,
};

fn envelope(seq: u64, time_ms: u64) -> Envelope {
    Envelope { seq, time_ms }
}

fn sample_reading() -> Reading {
    Reading {
        hud: Hud {
            my_pp: Some(3),
            my_pp_max: Some(5),
            my_combo: Some(2),
            enemy_combo: Some(0),
            my_hand: Some(5),
            my_deck: Some(30),
            enemy_life: Some(-1),
            my_life: Some(20),
            my_ep: Some(2),
            my_sep_unlock: Some(3),
            extra_pp_cooldown: Some(4),
            extra_pp_side: Some(Side::Me),
            extra_pp_state: Some(ExtraPpState::Used),
            ..Hud::default()
        },
        hand: Some(Hand {
            layout: HandLayout::Raised,
            cards: vec![HandCard {
                index: 0,
                seen: true,
                card: Some(CardId::new(10122130)),
                name: Some("妖精".to_string()),
                ocr: "妖精".to_string(),
                cost_badge_x: 0.5,
                art: None,
                art_conf: 0.0,
                name_rate: Some(0.12),
                name_margin: None,
            }],
        }),
        board: Some(Board {
            my_count: Some(0),
            enemy_count: None,
            cards: vec![BoardCard {
                side: Side::Enemy,
                index: None,
                x0: 1.5,
                y0: 2.25,
                x1: 3.75,
                y1: 4.0,
                kind: Some(BoardKind::Follower),
                super_evolved: false,
                evolved: Some(true),
                attack: Some(3),
                attack_tone: Some(Tone::Raised),
                health: Some(2),
                health_tone: Some(Tone::Damaged),
                countdown: None,
                stack: None,
                card: Some(CardId::new(10721120)),
                inliers: Some(42),
                unidentified: None,
                rarity: Some(Rarity::Gold),
                sphere: None,
                light: Some(Colour::Green),
                ability_badges: vec![AbilityBadge::LastWords, AbilityBadge::TurnFlag],
            }],
        }),
        turn_button: TurnButton { green_ring: true },
    }
}
/// 書き手の出力が、文法から手で書いた1行と一致する。
#[test]
fn the_writer_matches_hand_written_samples() {
    let samples: [(Envelope, Event, &str); 9] = [
        (
            envelope(7, 1200),
            Event::Handshake(Handshake {
                protocol: 1,
                build: "0.1.0".to_string(),
            }),
            "7 1200 handshake protocol=1 build=\"0.1.0\"\n",
        ),
        (
            envelope(8, 1300),
            Event::Reading(Reading {
                hud: Hud::default(),
                hand: None,
                board: None,
                turn_button: TurnButton { green_ring: false },
            }),
            "8 1300 reading turn_button.green_ring=false\n",
        ),
        (
            envelope(9, 1400),
            Event::Reading(sample_reading()),
            concat!(
                "9 1400 reading hud.my_pp=3 hud.my_pp_max=5 hud.my_combo=2 hud.enemy_combo=0 ",
                "hud.my_hand=5 hud.my_deck=30 hud.enemy_life=-1 hud.my_life=20 hud.my_ep=2 ",
                "hud.my_sep_unlock=3 hud.extra_pp_cooldown=4 hud.extra_pp_side=me ",
                "hud.extra_pp_state=used hand.layout=raised hand.count=1 ",
                "hand=0,true,10122130,\"妖精\",\"妖精\",0.5,-,0,0.12,- ",
                "board.cards=1 board.my_count=0 ",
                "board.card=enemy,-,1.5,2.25,3.75,4,follower,false,true,3,raised,2,damaged,-,-,",
                "10721120,42,-,gold,-,green,last_words|turn_flag ",
                "turn_button.green_ring=true\n",
            ),
        ),
        (
            envelope(10, 1500),
            Event::Status(Status::MissingArtifacts {
                missing: vec![
                    cardsim_nerve::Artifact::Catalog,
                    cardsim_nerve::Artifact::Digits,
                ],
            }),
            "10 1500 status status=missing_artifacts missing=catalog,digits\n",
        ),
        (
            envelope(11, 2400),
            Event::Heartbeat(Heartbeat {
                last_frame_ms: Some(2300),
                last_captured_ms: Some(2400),
            }),
            "11 2400 heartbeat last_frame_ms=2300 last_captured_ms=2400\n",
        ),
        (
            envelope(12, 2500),
            Event::Error(cardsim_nerve::ErrorMessage {
                message: "bad \"frame\"\nline\t2".to_string(),
            }),
            "12 2500 error message=\"bad \\\"frame\\\"\\nline\\t2\"\n",
        ),
        (
            envelope(0, 0),
            Event::Unknown {
                name: "future_kind".to_string(),
            },
            "0 0 future_kind\n",
        ),
        (
            envelope(13, 3000),
            Event::Status(Status::WindowMinimized),
            "13 3000 status status=window_minimized\n",
        ),
        (
            envelope(14, 3100),
            Event::Scene(SceneState {
                scene: Scene::Battle,
                turn: Some(Side::Me),
                turn_clue: Some(TurnClue::Button),
                overlays: vec![Overlay::BattleLog, Overlay::Fuse],
            }),
            "14 3100 scene scene=battle turn=me turn_clue=button overlays=battle_log,fuse\n",
        ),
    ];
    for (envelope, event, expected) in samples {
        assert_eq!(write_event(envelope, &event), expected);
    }
}

/// 手で書いた命令の1行と、書き手の出力が一致する。
#[test]
fn the_written_commands_match_hand_written_samples() {
    let samples: [(Command, &str); 7] = [
        (Command::Start, "0 0 start\n"),
        (Command::Stop, "1 10 stop\n"),
        (
            Command::SetInterval { ms: 500 },
            "2 20 set_interval ms=500\n",
        ),
        (
            Command::SelectWindow {
                title: "Shadowverse: Worlds Beyond".to_string(),
            },
            "3 30 select_window title=\"Shadowverse: Worlds Beyond\"\n",
        ),
        (
            Command::StartSession {
                mode: SessionMode::All,
            },
            "4 40 start_session mode=all\n",
        ),
        (Command::StopSession, "5 50 stop_session\n"),
        (Command::Quit, "6 60 quit\n"),
    ];
    for (index, (command, expected)) in samples.into_iter().enumerate() {
        let line = write_command(envelope(index as u64, index as u64 * 10), &command);
        assert_eq!(line, expected);
    }
}

/// 手で書いた見本の行を読むと、見本の値に戻る。
#[test]
fn the_hand_written_samples_read_back() {
    let line = concat!(
        "9 1400 reading hud.my_pp=3 hud.my_pp_max=5 hud.my_combo=2 hud.enemy_combo=0 ",
        "hud.my_hand=5 hud.my_deck=30 hud.enemy_life=-1 hud.my_life=20 hud.my_ep=2 ",
        "hud.my_sep_unlock=3 hud.extra_pp_cooldown=4 hud.extra_pp_side=me ",
        "hud.extra_pp_state=used hand.layout=raised hand.count=1 ",
        "hand=0,true,10122130,\"妖精\",\"妖精\",0.5,-,0,0.12,- ",
        "board.cards=1 board.my_count=0 ",
        "board.card=enemy,-,1.5,2.25,3.75,4,follower,false,true,3,raised,2,damaged,-,-,",
        "10721120,42,-,gold,-,green,last_words|turn_flag ",
        "turn_button.green_ring=true\n",
    );
    assert_eq!(
        read_event(line),
        Ok(EyeLine {
            envelope: envelope(9, 1400),
            event: Event::Reading(sample_reading()),
        })
    );

    let commands = [
        ("0 0 start\n", Command::Start),
        ("1 10 stop\n", Command::Stop),
        (
            "2 20 set_interval ms=500\n",
            Command::SetInterval { ms: 500 },
        ),
        (
            "3 30 select_window title=\"Shadowverse: Worlds Beyond\"\n",
            Command::SelectWindow {
                title: "Shadowverse: Worlds Beyond".to_string(),
            },
        ),
        (
            "4 40 start_session mode=all\n",
            Command::StartSession {
                mode: SessionMode::All,
            },
        ),
        ("5 50 stop_session\n", Command::StopSession),
        ("6 60 quit\n", Command::Quit),
    ];
    for (index, (line, command)) in commands.into_iter().enumerate() {
        assert_eq!(
            read_command(line),
            Ok(CommandLine {
                envelope: envelope(index as u64, index as u64 * 10),
                command,
            })
        );
    }
}
