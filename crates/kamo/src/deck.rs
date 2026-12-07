//! デッキの行。`.damo` と記録のデッキの区画が同じ型と関数を使う。

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use cardsim_core::{CardId, Class, Seat};
use cardsim_loadout::{DeckList, Format};

use crate::error::{ErrorKind, ReadError};
use crate::lex::{self, Args, Cursor, RawLine, write_line};
use crate::syntax::{
    Annotated, Annotations, Token, name, require, seat, seat_name, u32_number, write_string,
};

/// デッキのカード1行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CardEntry {
    pub id: CardId,
    pub count: u32,
}

/// デッキの中身の行。`.damo` の本体と、記録のデッキの区画の本体。
/// `deck-name` は省いてよい。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeckBody {
    pub name: Option<Annotated<String>>,
    pub cards: Vec<Annotated<CardEntry>>,
}

impl DeckBody {
    /// デッキ名。行が無ければ `None`。
    pub fn name(&self) -> Option<&str> {
        self.name.as_ref().map(|name| name.value.as_str())
    }

    /// クラス `class` の [`DeckList`] にする。
    /// 同じIDの行はまとめて枚数を足し、枚数0の行は落とす。
    pub fn to_deck_list(&self, class: Class) -> DeckList {
        DeckList::from_entries(
            class,
            self.cards
                .iter()
                .map(|card| (card.value.id, card.value.count)),
        )
    }
}

/// デッキの区画の出どころ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeckSource {
    Observed,
    Declared,
    Unknown,
    Assumed,
}

/// 記録のデッキの区画。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckSection {
    pub source: DeckSource,
    /// `deck` の行の注釈。
    pub open: Annotations,
    pub deck: DeckBody,
    /// `end-deck` の行の注釈。
    pub close: Annotations,
}

/// `.damo`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckFile {
    /// `damo` の行の注釈。
    pub header: Annotations,
    /// `format` の行。
    /// `damo` の行の直後に0か1つ。
    /// 形式の語は目当ての形式、環境と一覧の連番は組んだときの環境を表す [arch:user-store.format]。
    pub format: Option<Annotated<Format>>,
    /// デッキのクラス。省けない [kamo:deck]。
    pub class: Annotated<Class>,
    pub deck: DeckBody,
}

impl DeckFile {
    /// 形式の行。行が無ければ `None`。
    pub fn format(&self) -> Option<Format> {
        self.format.as_ref().map(|format| format.value)
    }

    /// デッキのクラス。
    pub fn class(&self) -> Class {
        self.class.value
    }

    /// 組んだデッキの値。クラスは `self.class` を使う。
    pub fn deck_list(&self) -> DeckList {
        self.deck.to_deck_list(self.class.value)
    }
}

/// デッキの行を読むときの、すでに読んだ行。
#[derive(Default)]
pub(crate) struct DeckState {
    name: bool,
    class: bool,
    cards: bool,
}

/// デッキの区画をどこで使うか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SectionRule {
    /// 記録の見出し。`observed`・`declared`・`unknown`。
    Record,
    /// 仮定のシート。`assumed` だけ。
    Guess,
}

const DECK_KEYS: &[&str] = &["source"];

impl DeckSource {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Observed => "observed",
            Self::Declared => "declared",
            Self::Unknown => "unknown",
            Self::Assumed => "assumed",
        }
    }

    fn parse(token: Token<'_>) -> Result<Self, ReadError> {
        match name(token)? {
            "observed" => Ok(Self::Observed),
            "declared" => Ok(Self::Declared),
            "unknown" => Ok(Self::Unknown),
            "assumed" => Ok(Self::Assumed),
            _ => Err(token.error(ErrorKind::NotCanonical)),
        }
    }
}

/// クラスの語。
pub fn class_name(class: Class) -> &'static str {
    match class {
        Class::Neutral => "neutral",
        Class::Forest => "forest",
        Class::Sword => "sword",
        Class::Rune => "rune",
        Class::Dragon => "dragon",
        Class::Abyss => "abyss",
        Class::Haven => "haven",
        Class::Portal => "portal",
    }
}

/// クラスの語を読む。`neutral` は使う場所が断る（席とデッキのクラスはニュートラルにならない）。
pub(crate) fn parse_class(token: Token<'_>) -> Result<Class, ReadError> {
    match name(token)? {
        "neutral" => Ok(Class::Neutral),
        "forest" => Ok(Class::Forest),
        "sword" => Ok(Class::Sword),
        "rune" => Ok(Class::Rune),
        "dragon" => Ok(Class::Dragon),
        "abyss" => Ok(Class::Abyss),
        "haven" => Ok(Class::Haven),
        "portal" => Ok(Class::Portal),
        _ => Err(token.error(ErrorKind::NotCanonical)),
    }
}

/// デッキのクラスとして読む。クラスの語のうち `neutral` は断る。
pub(crate) fn parse_deck_class(token: Token<'_>) -> Result<Class, ReadError> {
    match parse_class(token)? {
        Class::Neutral => Err(token.error(ErrorKind::NotCanonical)),
        class => Ok(class),
    }
}

/// `.damo` を読む。
pub fn parse_deck(input: &str) -> Result<DeckFile, ReadError> {
    let lines = lex::bind(lex::lines(input)?)?;
    let mut cursor = Cursor::new(&lines);
    let first = cursor.next_required()?;
    crate::record::reject_mark(first)?;
    crate::record::reject_indent(first)?;
    let mut args = Args::new(first);
    let row = args.positional()?;
    if crate::syntax::name(row)? != "damo" {
        return Err(ReadError::new(
            first.number,
            row.column,
            ErrorKind::UnknownRow,
        ));
    }
    let version = args.positional()?;
    if u32_number(version)? != crate::GRAMMAR_VERSION {
        return Err(ReadError::new(
            first.number,
            version.column,
            ErrorKind::GrammarVersion,
        ));
    }
    args.finish(&[])?;
    let header = first.annotations();
    let format = if cursor.peek().is_some_and(|line| line.first() == "format") {
        Some(crate::format::parse_line(cursor.next_required()?)?)
    } else {
        None
    };
    let mut deck = DeckBody::default();
    let mut state = DeckState::default();
    let mut class = None;
    let mut last = (first.number, first.end_column);
    while let Some(line) = cursor.next() {
        last = (line.number, line.end_column);
        if line.first() == "end-deck" {
            return Err(ReadError::new(
                line.number,
                line.first_column(),
                ErrorKind::NotCanonical,
            ));
        }
        deck_line(line, &mut deck, &mut state, &mut class, true)?;
    }
    let Some(class) = class else {
        return Err(ReadError::new(last.0, last.1, ErrorKind::NotCanonical));
    };
    Ok(DeckFile {
        header,
        format,
        class,
        deck,
    })
}

/// `.damo` を書く。
pub fn write_deck(file: &DeckFile) -> String {
    let mut out = String::new();
    write_line(
        &mut out,
        &["damo".to_string(), crate::GRAMMAR_VERSION.to_string()],
        &file.header,
    );
    if let Some(format) = &file.format {
        crate::format::write_line(&mut out, format);
    }
    write_deck_name(&mut out, &file.deck, true);
    write_line(
        &mut out,
        &[
            "class".to_string(),
            class_name(file.class.value).to_string(),
        ],
        &file.class.annotations,
    );
    write_deck_cards(&mut out, &file.deck, true);
    out
}

/// デッキの注釈（生成の注釈・自由な注釈・注釈だけの行）をすべて消して書き直した本文と、消した注釈の数を返す。
pub fn rewrite_deck_without_annotations(text: &str) -> Result<(String, usize), ReadError> {
    let mut file = parse_deck(text)?;
    let mut removed = clear_annotations(&mut file.header);
    if let Some(format) = &mut file.format {
        removed += clear_annotations(&mut format.annotations);
    }
    removed += clear_annotations(&mut file.class.annotations);
    if let Some(name) = &mut file.deck.name {
        removed += clear_annotations(&mut name.annotations);
    }
    for card in &mut file.deck.cards {
        removed += clear_annotations(&mut card.annotations);
    }
    Ok((write_deck(&file), removed))
}

/// 1行の注釈をすべて消し、消した数を返す。
fn clear_annotations(annotations: &mut Annotations) -> usize {
    let removed = annotations.before.len()
        + annotations.generated.len()
        + usize::from(annotations.trailing.is_some());
    *annotations = Annotations::empty();
    removed
}

/// デッキの区画を読む。`expected` が無ければ行の席をそのまま使う。
pub(crate) fn section(
    cursor: &mut Cursor<'_>,
    expected: Option<Seat>,
    rule: SectionRule,
) -> Result<(Seat, DeckSection), ReadError> {
    let line = cursor.next_required()?;
    crate::record::reject_mark(line)?;
    crate::record::reject_indent(line)?;
    let mut args = Args::new(line);
    let row = args.positional()?;
    require(&row, "deck")?;
    let found = seat(args.positional()?)?;
    if expected.is_some_and(|expected| found != expected) {
        return Err(ReadError::new(
            line.number,
            line.first_column(),
            ErrorKind::NotCanonical,
        ));
    }
    let source = DeckSource::parse(args.key("source", DECK_KEYS)?)?;
    match rule {
        SectionRule::Record if source == DeckSource::Assumed => {
            return Err(ReadError::new(
                line.number,
                line.first_column(),
                ErrorKind::NotCanonical,
            ));
        }
        SectionRule::Guess if source != DeckSource::Assumed => {
            return Err(ReadError::new(
                line.number,
                line.first_column(),
                ErrorKind::NotCanonical,
            ));
        }
        _ => {}
    }
    args.finish(DECK_KEYS)?;
    let open = line.annotations();
    let mut deck = DeckBody::default();
    let mut state = DeckState::default();
    let mut ignored_class = None;
    let close = loop {
        let line = cursor.next_required()?;
        crate::record::reject_mark(line)?;
        crate::record::reject_indent(line)?;
        if line.first() == "end-deck" {
            let mut args = Args::new(line);
            let row = args.positional()?;
            require(&row, "end-deck")?;
            args.finish(&[])?;
            break line.annotations();
        }
        if source == DeckSource::Unknown {
            return Err(ReadError::new(
                line.number,
                line.first_column(),
                ErrorKind::NotCanonical,
            ));
        }
        // クラスは席の見出しが持つ。区画の中の `class` は `format` と同じく正規形でない。
        deck_line(line, &mut deck, &mut state, &mut ignored_class, false)?;
    };
    Ok((
        found,
        DeckSection {
            source,
            open,
            deck,
            close,
        },
    ))
}

/// デッキの中身の1行を読む。`allow_class` は `.damo` だけが `true` で、記録の区画は断る。
pub(crate) fn deck_line(
    line: &RawLine,
    deck: &mut DeckBody,
    state: &mut DeckState,
    class: &mut Option<Annotated<Class>>,
    allow_class: bool,
) -> Result<(), ReadError> {
    crate::record::reject_mark(line)?;
    crate::record::reject_indent(line)?;
    match line.first() {
        "deck-name" => {
            if state.name || state.class || state.cards {
                return Err(ReadError::new(
                    line.number,
                    line.first_column(),
                    ErrorKind::NotCanonical,
                ));
            }
            state.name = true;
            let mut args = Args::new(line);
            let row = args.positional()?;
            require(&row, "deck-name")?;
            let value = crate::syntax::string(args.positional()?)?;
            args.finish(&[])?;
            deck.name = Some(Annotated {
                value,
                annotations: line.annotations(),
            });
        }
        "class" => {
            // 記録の区画はクラスを席の見出しに持つので、区画の中の `class` は正規形でない。
            if !allow_class {
                return Err(ReadError::new(
                    line.number,
                    line.first_column(),
                    ErrorKind::NotCanonical,
                ));
            }
            if state.class || state.cards {
                return Err(ReadError::new(
                    line.number,
                    line.first_column(),
                    ErrorKind::NotCanonical,
                ));
            }
            state.class = true;
            let mut args = Args::new(line);
            let row = args.positional()?;
            require(&row, "class")?;
            let value = parse_deck_class(args.positional()?)?;
            args.finish(&[])?;
            *class = Some(Annotated {
                value,
                annotations: line.annotations(),
            });
        }
        "card" => {
            // `.damo` のクラスは省けず、`card` の行より前に置く。
            if allow_class && !state.class {
                return Err(ReadError::new(
                    line.number,
                    line.first_column(),
                    ErrorKind::NotCanonical,
                ));
            }
            state.cards = true;
            let mut args = Args::new(line);
            let row = args.positional()?;
            require(&row, "card")?;
            let id = crate::syntax::card_value(args.positional()?)?;
            let count = u32_number(args.key("count", &["count"])?)?;
            args.finish(&["count"])?;
            let crate::syntax::CardValue::Id(id) = id else {
                return Err(ReadError::new(
                    line.number,
                    line.first_column(),
                    ErrorKind::NotCanonical,
                ));
            };
            deck.cards.push(Annotated {
                value: CardEntry { id, count },
                annotations: line.annotations(),
            });
        }
        // `format` は `.damo` の `damo` の行の直後にだけ置ける。
        // 記録の区画の中と、デッキの中身の行より後ろは正規形でない。
        "format" => {
            return Err(ReadError::new(
                line.number,
                line.first_column(),
                ErrorKind::NotCanonical,
            ));
        }
        _ => {
            return Err(ReadError::new(
                line.number,
                line.first_column(),
                ErrorKind::UnknownRow,
            ));
        }
    }
    Ok(())
}

/// デッキの中身を書く。
pub(crate) fn write_deck_content(out: &mut String, deck: &DeckBody) {
    write_deck_content_with(out, deck, true);
}

/// デッキの中身を、注釈を除いた正規形で書く。
pub(crate) fn write_deck_content_canonical(out: &mut String, deck: &DeckBody) {
    write_deck_content_with(out, deck, false);
}

fn write_deck_content_with(out: &mut String, deck: &DeckBody, with_annotations: bool) {
    write_deck_name(out, deck, with_annotations);
    write_deck_cards(out, deck, with_annotations);
}

/// デッキ名の行を書く。行が無ければ何も書かない。
fn write_deck_name(out: &mut String, deck: &DeckBody, with_annotations: bool) {
    let Some(name) = &deck.name else {
        return;
    };
    let words = ["deck-name".to_string(), quoted(&name.value)];
    if with_annotations {
        write_line(out, &words, &name.annotations);
    } else {
        crate::lex::write_canonical_line(out, &words);
    }
}

/// カードの行を書く。
fn write_deck_cards(out: &mut String, deck: &DeckBody, with_annotations: bool) {
    for card in &deck.cards {
        let words = [
            "card".to_string(),
            card.value.id.to_string(),
            format!("count:{}", card.value.count),
        ];
        if with_annotations {
            write_line(out, &words, &card.annotations);
        } else {
            crate::lex::write_canonical_line(out, &words);
        }
    }
}

/// 区画を書く。
pub(crate) fn write_section(out: &mut String, seat: Seat, section: &DeckSection) {
    write_line(
        out,
        &[
            "deck".to_string(),
            seat_name(seat).to_string(),
            format!("source:{}", section.source.as_str()),
        ],
        &section.open,
    );
    write_deck_content(out, &section.deck);
    write_line(out, &["end-deck".to_string()], &section.close);
}

fn quoted(value: &str) -> String {
    let mut out = String::new();
    write_string(&mut out, value);
    out
}
