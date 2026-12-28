//! 標準入力の1行ずつを、封筒と種別と欄に分けて標準出力へ出す。

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the command line entry point prints its output"
)]

use std::io::{self, Read};
use std::process::ExitCode;

use cardsim_core::CardId;
use cardsim_nerve::{
    Board, BoardCard, Command, CommandLine, CrestCount, CrestSlot, Crests, Envelope, Event,
    EyeLine, Hand, Handshake, Heartbeat, Hud, LineError, Overlay, Reading, SceneState, Side,
    Status, TurnButton, read_command, read_event,
};

/// 読み取った1行。
#[derive(Debug)]
enum Line {
    Event(EyeLine),
    Command(CommandLine),
    Unknown { envelope: Envelope, name: String },
}

fn main() -> ExitCode {
    let mut input = String::new();
    if let Err(error) = io::stdin().read_to_string(&mut input) {
        eprintln!("cannot read the standard input: {error}");
        return ExitCode::FAILURE;
    }
    let mut failed = false;
    for (index, line) in input.split_inclusive('\n').enumerate() {
        let number = index + 1;
        match read_line(line) {
            Ok(Line::Event(parsed)) => print_event(number, &parsed),
            Ok(Line::Command(parsed)) => print_command(number, &parsed),
            Ok(Line::Unknown { envelope, name }) => {
                print_header(number, envelope.seq, envelope.time_ms);
                println!("kind: unknown ({name})");
            }
            Err(error) => {
                eprintln!("line {number}: {error}");
                failed = true;
            }
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// 既知の種別はどちらかの向きとして読み、読めなければ誤りにする。
///
/// 目→app と app→目 に無い種別だけを `Unknown` として返す。
/// 既知の種別の欄が足りないときに、もう一方の向きの「知らない種別」に落とさない。
fn read_line(line: &str) -> Result<Line, LineError> {
    let event = read_event(line);
    let command = read_command(line);
    match (event, command) {
        (Ok(parsed), _) if !matches!(parsed.event, Event::Unknown { .. }) => {
            Ok(Line::Event(parsed))
        }
        (_, Ok(parsed)) if !matches!(parsed.command, Command::Unknown { .. }) => {
            Ok(Line::Command(parsed))
        }
        (Ok(parsed), Ok(_)) => {
            let EyeLine { envelope, event } = parsed;
            match event {
                Event::Unknown { name } => Ok(Line::Unknown { envelope, name }),
                event => Ok(Line::Event(EyeLine { envelope, event })),
            }
        }
        (Err(error), _) => Err(error),
        (_, Err(error)) => Err(error),
    }
}

fn print_event(number: usize, line: &EyeLine) {
    print_header(number, line.envelope.seq, line.envelope.time_ms);
    match &line.event {
        Event::Handshake(handshake) => print_handshake(handshake),
        Event::Scene(scene) => print_scene(scene),
        Event::Reading(reading) => print_reading(reading),
        Event::Status(status) => print_status(status),
        Event::Heartbeat(heartbeat) => print_heartbeat(heartbeat),
        Event::Error(error) => {
            println!("kind: error");
            println!("message: {:?}", error.message);
        }
        Event::Unknown { name } => println!("kind: unknown ({name})"),
    }
}

fn print_command(number: usize, line: &CommandLine) {
    print_header(number, line.envelope.seq, line.envelope.time_ms);
    match &line.command {
        Command::Start => println!("kind: start"),
        Command::Stop => println!("kind: stop"),
        Command::SetInterval { ms } => {
            println!("kind: set_interval");
            println!("ms: {ms}");
        }
        Command::SelectWindow { title } => {
            println!("kind: select_window");
            println!("title: {title:?}");
        }
        Command::StartSession { mode } => {
            println!("kind: start_session");
            println!("mode: {}", mode.name());
        }
        Command::StopSession => println!("kind: stop_session"),
        Command::Quit => println!("kind: quit"),
        Command::Unknown { name } => println!("kind: unknown ({name})"),
    }
}

fn print_header(number: usize, seq: u64, time_ms: u64) {
    println!("--- line {number}: seq {seq}, time {time_ms} ms");
}

fn print_handshake(handshake: &Handshake) {
    println!("kind: handshake");
    println!("protocol: {}", handshake.protocol);
    println!("build: {:?}", handshake.build);
}

fn print_scene(scene: &SceneState) {
    println!("kind: scene");
    println!("scene: {}", scene.scene.name());
    print_optional_word("turn", scene.turn.map(Side::name));
    print_optional_word(
        "turn_clue",
        scene.turn_clue.map(cardsim_nerve::TurnClue::name),
    );
    if !scene.overlays.is_empty() {
        let names: Vec<&str> = scene.overlays.iter().copied().map(Overlay::name).collect();
        println!("overlays: {}", names.join(", "));
    }
}

fn print_reading(reading: &Reading) {
    println!("kind: reading");
    print_hud(&reading.hud);
    match &reading.hand {
        Some(hand) => print_hand(hand),
        None => println!("hand: not read"),
    }
    match &reading.board {
        Some(board) => print_board(board),
        None => println!("board: not read"),
    }
    match &reading.crests {
        Some(crests) => print_crests(crests),
        None => println!("crests: not read"),
    }
    print_turn_button(&reading.turn_button);
}

fn print_hud(hud: &Hud) {
    println!("hud:");
    option("enemy_hand", hud.enemy_hand);
    option("enemy_deck", hud.enemy_deck);
    option("enemy_grave", hud.enemy_grave);
    option("enemy_pp", hud.enemy_pp);
    option("enemy_pp_max", hud.enemy_pp_max);
    option("my_pp", hud.my_pp);
    option("my_pp_max", hud.my_pp_max);
    option("my_combo", hud.my_combo);
    option("enemy_combo", hud.enemy_combo);
    option("my_hand", hud.my_hand);
    option("my_deck", hud.my_deck);
    option("my_grave", hud.my_grave);
    option("enemy_life", hud.enemy_life);
    option("my_life", hud.my_life);
    option("enemy_ep", hud.enemy_ep);
    option("enemy_sep", hud.enemy_sep);
    option("my_ep", hud.my_ep);
    option("my_sep", hud.my_sep);
    option("enemy_ep_unlock", hud.enemy_ep_unlock);
    option("enemy_sep_unlock", hud.enemy_sep_unlock);
    option("my_ep_unlock", hud.my_ep_unlock);
    option("my_sep_unlock", hud.my_sep_unlock);
    option("extra_pp_cooldown", hud.extra_pp_cooldown);
    print_optional_word("extra_pp_side", hud.extra_pp_side.map(Side::name));
    print_optional_word(
        "extra_pp_state",
        hud.extra_pp_state.map(cardsim_nerve::ExtraPpState::name),
    );
}

fn print_hand(hand: &Hand) {
    println!("hand: {} card(s), {}", hand.cards.len(), hand.layout.name());
    for card in &hand.cards {
        println!(
            "  {}: seen={}, cost_badge_x={}, card={}, inliers={}, unidentified={}",
            card.index,
            card.seen,
            card.cost_badge_x,
            card_id(card.card),
            optional_number(card.inliers),
            word_or_none(card.unidentified.map(cardsim_nerve::Unidentified::name)),
        );
    }
}

fn print_board(board: &Board) {
    println!("board:");
    println!("  my_count: {}", optional_number(board.my_count));
    println!("  enemy_count: {}", optional_number(board.enemy_count));
    println!("  cards: {}", board.cards.len());
    for card in &board.cards {
        print_card(card);
    }
}

fn print_card(card: &BoardCard) {
    println!(
        "    side={}, index={}, box=({}, {})-({}, {}), kind={}, super_evolved={}, evolved={}, attack={}, attack_tone={}, health={}, health_tone={}, countdown={}, stack={}, card={}, inliers={}, unidentified={}, rarity={}, ward={}, barrier={}, light={}, ability_badges={}",
        card.side.name(),
        optional_number(card.index),
        card.x0,
        card.y0,
        card.x1,
        card.y1,
        word_or_none(card.kind.map(cardsim_nerve::BoardKind::name)),
        card.super_evolved,
        optional_number(card.evolved),
        optional_number(card.attack),
        word_or_none(card.attack_tone.map(cardsim_nerve::Tone::name)),
        optional_number(card.health),
        word_or_none(card.health_tone.map(cardsim_nerve::Tone::name)),
        optional_number(card.countdown),
        optional_number(card.stack),
        card_id(card.card),
        optional_number(card.inliers),
        word_or_none(card.unidentified.map(cardsim_nerve::Unidentified::name)),
        word_or_none(card.rarity.map(cardsim_core::Rarity::name)),
        optional_number(card.ward),
        optional_number(card.barrier),
        word_or_none(card.light.map(cardsim_nerve::Colour::name)),
        badges(card),
    );
}

fn print_crests(crests: &Crests) {
    println!("crests:");
    for (side, slots) in [(Side::Me, &crests.me), (Side::Enemy, &crests.enemy)] {
        for (index, slot) in slots.iter().enumerate() {
            let line = match slot {
                CrestSlot::Unknown => "unknown".to_string(),
                CrestSlot::Empty => "empty".to_string(),
                CrestSlot::Present { card, count } => {
                    let count = match count {
                        CrestCount::NoBadge => "no_badge".to_string(),
                        CrestCount::Read(number) => number.to_string(),
                        CrestCount::Unreadable => "unreadable".to_string(),
                    };
                    format!("card={}, count={count}", card_id(*card))
                }
            };
            println!("  {} {index}: {line}", side.name());
        }
    }
}

fn print_turn_button(button: &TurnButton) {
    println!("turn_button: green_ring={}", button.green_ring);
}

fn print_status(status: &Status) {
    println!("kind: status");
    match status {
        Status::WindowNotFound => println!("status: window_not_found"),
        Status::WindowMinimized => println!("status: window_minimized"),
        Status::CaptureFailed => println!("status: capture_failed"),
        Status::ScreenCopied => println!("status: screen_copied"),
        Status::MissingArtifacts { missing } => {
            println!("status: missing_artifacts");
            let names: Vec<&str> = missing.iter().map(|artifact| artifact.name()).collect();
            println!("missing: {}", names.join(", "));
        }
        Status::ReadingAborted => println!("status: reading_aborted"),
        Status::SessionFull => println!("status: session_full"),
    }
}

fn print_heartbeat(heartbeat: &Heartbeat) {
    println!("kind: heartbeat");
    println!(
        "last_frame_ms: {}",
        optional_number(heartbeat.last_frame_ms)
    );
    println!(
        "last_captured_ms: {}",
        optional_number(heartbeat.last_captured_ms)
    );
}

fn option<T: std::fmt::Display>(name: &str, value: Option<T>) {
    if let Some(value) = value {
        println!("  {name}: {value}");
    }
}

fn print_optional_word(name: &str, value: Option<&str>) {
    if let Some(value) = value {
        println!("  {name}: {value}");
    }
}

fn card_id(value: Option<CardId>) -> String {
    value.map_or_else(|| "none".to_string(), |id| id.to_string())
}

fn optional_number<T: std::fmt::Display>(value: Option<T>) -> String {
    value.map_or_else(|| "none".to_string(), |number| number.to_string())
}

fn word_or_none(value: Option<&str>) -> String {
    value.map_or_else(|| "none".to_string(), str::to_string)
}

fn badges(card: &BoardCard) -> String {
    if card.ability_badges.is_empty() {
        "none".to_string()
    } else {
        card.ability_badges
            .iter()
            .map(|badge| badge.name())
            .collect::<Vec<_>>()
            .join("|")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 既知の種別の欄が足りない行は、知らない種別ではなく誤りにする。
    #[test]
    fn a_known_kind_with_a_broken_body_is_an_error() {
        let error = read_line("0 0 set_interval\n").expect_err("the command has no ms");
        assert!(error.to_string().contains("ms"), "{error}");
        let error = read_line("0 0 reading\n").expect_err("the reading has no ring");
        assert!(error.to_string().contains("green_ring"), "{error}");
        assert!(
            read_line("0 0 set_interval ms=500\n")
                .is_ok_and(|line| matches!(line, Line::Command(_)))
        );
    }

    /// どちらにも無い種別だけを知らない種別として出す。
    #[test]
    fn only_a_truly_unknown_kind_is_reported_as_unknown() {
        let line = read_line("0 0 future_kind a=1\n").expect("an unknown kind is not an error");
        assert!(
            matches!(&line, Line::Unknown { name, .. } if name == "future_kind"),
            "{line:?}"
        );
    }

    /// 目→app と app→目 の既知の種別を、それぞれの向きとして読む。
    #[test]
    fn both_directions_are_told_apart() {
        assert!(
            read_line("0 0 handshake protocol=1 build=\"x\"\n")
                .is_ok_and(|line| matches!(line, Line::Event(_)))
        );
        assert!(read_line("0 0 quit\n").is_ok_and(|line| matches!(line, Line::Command(_))));
    }
}
