//! 仮定のシート。

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use cardsim_core::Seat;
use cardsim_loadout::Format;

use crate::deck::{self, DeckSection, SectionRule};
use crate::error::{ErrorKind, ReadError};
use crate::hash::{self, Hash};
use crate::lex::{self, Args, Cursor};
use crate::record::{FileKind, first_line};
use crate::syntax::{Annotated, Annotations, require};

/// 仮定のシートのデッキの区画。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuessDeck {
    pub seat: Seat,
    pub section: DeckSection,
}

/// `.kamo` の仮定のシート。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guess {
    /// `kamo` の行の注釈。
    pub header: Annotations,
    pub format: Annotated<Format>,
    pub record: Annotated<Hash>,
    pub decks: Vec<GuessDeck>,
}

/// 仮定のシートを読む。
pub fn parse_guess(input: &str) -> Result<Guess, ReadError> {
    let lines = lex::bind(lex::lines(input)?)?;
    let mut cursor = Cursor::new(&lines);
    let first = cursor.next_required()?;
    let (header, kind) = first_line(first)?;
    if kind != FileKind::Guess {
        return Err(ReadError::new(
            first.number,
            first.first_column(),
            ErrorKind::NotCanonical,
        ));
    }
    let format = crate::format::parse_line(cursor.next_required()?)?;
    let record_place = cursor.next_required()?;
    let record = record_line(record_place)?;
    let mut decks = Vec::new();
    while let Some(line) = cursor.peek() {
        crate::record::reject_mark(line)?;
        crate::record::reject_indent(line)?;
        if line.first() != "deck" {
            return Err(ReadError::new(
                line.number,
                line.first_column(),
                ErrorKind::UnknownRow,
            ));
        }
        let (seat, section) = deck::section(&mut cursor, None, SectionRule::Guess)?;
        if decks.len() >= 2 {
            return Err(ReadError::new(
                line.number,
                line.first_column(),
                ErrorKind::NotCanonical,
            ));
        }
        if let Some(previous) = decks.last() {
            let previous: &GuessDeck = previous;
            if !(previous.seat == Seat::First && seat == Seat::Second) {
                return Err(ReadError::new(
                    line.number,
                    line.first_column(),
                    ErrorKind::NotCanonical,
                ));
            }
        }
        decks.push(GuessDeck { seat, section });
    }
    if decks.is_empty() {
        return Err(ReadError::new(
            record_place.number,
            record_place.end_column,
            ErrorKind::NotCanonical,
        ));
    }
    Ok(Guess {
        header,
        format,
        record,
        decks,
    })
}

/// 仮定のシートを書く。
pub fn write_guess(guess: &Guess) -> String {
    let mut out = String::new();
    crate::lex::write_line(
        &mut out,
        &[
            "kamo".to_string(),
            crate::GRAMMAR_VERSION.to_string(),
            "guess".to_string(),
        ],
        &guess.header,
    );
    crate::format::write_line(&mut out, &guess.format);
    crate::lex::write_line(
        &mut out,
        &["record".to_string(), guess.record.value.to_string()],
        &guess.record.annotations,
    );
    for deck in &guess.decks {
        assert_eq!(
            deck.section.source,
            deck::DeckSource::Assumed,
            "a guess's deck section is assumed"
        );
        // デッキの区画は見出しと別のまとまりなので、空行で区切る。
        out.push('\n');
        deck::write_section(&mut out, deck.seat, &deck.section);
    }
    out
}

fn record_line(line: &lex::RawLine) -> Result<Annotated<Hash>, ReadError> {
    crate::record::reject_mark(line)?;
    crate::record::reject_indent(line)?;
    let mut args = Args::new(line);
    require(&args.positional()?, "record")?;
    let record = hash::parse(args.positional()?)?;
    args.finish(&[])?;
    Ok(Annotated {
        value: record,
        annotations: line.annotations(),
    })
}
