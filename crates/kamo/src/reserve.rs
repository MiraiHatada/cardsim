//! 山札のカードの状態の書き方 [kamo:values]。
//!
//! 値の行のカードの `id` の直後に、別の語 `state:{キー:値,…}` を置き、印刷されたままの状態から変わった欄だけを決まった順で書く。
//! 状態を持てるのは `drew`・`dealt`・`random deck` の行だけ。
//! 並びの中の区切りは `/`（欄の区切りが `,` なので）。

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use cardsim_core::{CardId, Held, Keywords, ReserveState};

use crate::error::{ErrorKind, ReadError};
use crate::syntax::{Token, is_name, number_text, ordinal_u8};

/// 欄のキー [kamo:values]。並びが正規の順。
const KEYS: [&str; 17] = [
    "atk",
    "life",
    "deck-atk",
    "deck-life",
    "cost",
    "deck-halve",
    "deck-cost",
    "turn-cost",
    "opp-turn-cost",
    "opp-turn-cost-until",
    "lost",
    "evolves-seen",
    "boost",
    "fused",
    "granted",
    "kw",
    "fused-turn",
];

/// キーワードの語。`Keywords::ALL` と同じビットの順。
const KEYWORD_WORDS: &[(&str, Keywords); Keywords::COUNT] = &[
    ("ward", Keywords::WARD),
    ("storm", Keywords::STORM),
    ("rush", Keywords::RUSH),
    ("bane", Keywords::BANE),
    ("drain", Keywords::DRAIN),
    ("ambush", Keywords::AMBUSH),
    ("intimidate", Keywords::INTIMIDATE),
    ("aura", Keywords::AURA),
    ("barrier", Keywords::BARRIER),
    ("double-attack", Keywords::DOUBLE_ATTACK),
    ("cannot-attack", Keywords::CANNOT_ATTACK),
    ("indestructible", Keywords::INDESTRUCTIBLE),
    ("triple-attack", Keywords::TRIPLE_ATTACK),
    ("ignore-ward", Keywords::IGNORE_WARD),
    ("banish-on-leave", Keywords::BANISH_ON_LEAVE),
    ("damage-cap-3", Keywords::DAMAGE_CAP_3),
    ("choice-lock", Keywords::CHOICE_LOCK),
];

/// 山札のカードの値の語を読む。`{…}` と `#` はこの形式に無いので `lexical` にする。
pub(crate) fn card(token: Token<'_>) -> Result<CardId, ReadError> {
    if token.quoted {
        return Err(token.error(ErrorKind::NotCanonical));
    }
    if token.text.contains(['#', '{', '}']) {
        return Err(token.error(ErrorKind::Lexical));
    }
    match crate::syntax::card_value(token)? {
        crate::syntax::CardValue::Id(card) => Ok(card),
        crate::syntax::CardValue::Unknown | crate::syntax::CardValue::Unreadable => {
            Err(token.error(ErrorKind::KindMismatch))
        }
    }
}

/// `state:` の語の値を状態として読む。`{…}` の外の字と空の `{}` は断る。
pub(crate) fn parse_word(token: Token<'_>) -> Result<Box<ReserveState>, ReadError> {
    if token.quoted {
        return Err(token.error(ErrorKind::Lexical));
    }
    let Some(block) = token
        .text
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
    else {
        return Err(token.error(ErrorKind::Lexical));
    };
    if block.is_empty() {
        return Err(token.error(ErrorKind::NotCanonical));
    }
    parse(token, block)
}

/// `{…}` の中身を状態として読む。
pub(crate) fn parse(token: Token<'_>, block: &str) -> Result<Box<ReserveState>, ReadError> {
    let error = |kind| ReadError::new(token.line, token.column, kind);
    let mut state = ReserveState::default();
    let mut last = None;
    for part in block.split(',') {
        let Some((key, value)) = part.split_once(':') else {
            return Err(error(ErrorKind::Lexical));
        };
        if !is_name(key) {
            return Err(error(ErrorKind::Lexical));
        }
        let Some(index) = KEYS.iter().position(|expected| *expected == key) else {
            return Err(error(ErrorKind::Lexical));
        };
        // 順の違いとキーの重なりは、どちらも正規形でない。
        if last.is_some_and(|last| index <= last) {
            return Err(error(ErrorKind::NotCanonical));
        }
        last = Some(index);
        match index {
            0 => state.atk_mod = signed(value, token, i32::MIN.into(), i32::MAX.into())? as i32,
            1 => state.life_mod = signed(value, token, i32::MIN.into(), i32::MAX.into())? as i32,
            2 => {
                state.deck_atk_mod = signed(value, token, i16::MIN.into(), i16::MAX.into())? as i16;
            }
            3 => {
                state.deck_life_mod =
                    signed(value, token, i16::MIN.into(), i16::MAX.into())? as i16;
            }
            4 => {
                state.cost_mod = signed(value, token, i32::MIN.into(), i32::MAX.into())? as i32;
            }
            5 => state.deck_halvings = count(value, token, u8::MAX.into())? as u8,
            6 => state.deck_cost_add = signed(value, token, i8::MIN.into(), i8::MAX.into())? as i8,
            7 => {
                state.temp_cost_mod =
                    signed(value, token, i32::MIN.into(), i32::MAX.into())? as i32;
            }
            8 => {
                state.opp_turn_cost_mod =
                    signed(value, token, i32::MIN.into(), i32::MAX.into())? as i32;
            }
            9 => state.opp_turn_cost_until = count(value, token, u32::MAX.into())? as u32,
            10 => state.held = lost(value, token)?,
            11 => state.evolutions_seen = count(value, token, u8::MAX.into())? as u8,
            12 => state.spellboosts = count(value, token, u8::MAX.into())? as u8,
            13 => state.fused = card_list(value, token)?,
            14 => state.granted = Some(Box::new(granted(value, token)?)),
            15 => state.keywords = keywords(value, token)?,
            16 => state.fused_turn = count(value, token, u32::MAX.into())? as u32,
            _ => unreachable!("the key table has the fields"),
        }
    }
    // 変化量や融合したカードがあれば、対応するターン番号も持つ。
    if state.opp_turn_cost_mod != 0 && state.opp_turn_cost_until == 0 {
        return Err(error(ErrorKind::NotCanonical));
    }
    if !state.fused.is_empty() && state.fused_turn == 0 {
        return Err(error(ErrorKind::NotCanonical));
    }
    Ok(Box::new(state))
}

/// 状態を `{…}` の中身に書く。印刷されたままの状態なら `None`。
///
/// `ReserveState` を `..` 無しで分解するので、core に欄を足すとここが止まる。
pub(crate) fn write(state: &ReserveState) -> Option<String> {
    let ReserveState {
        atk_mod,
        life_mod,
        deck_atk_mod,
        deck_life_mod,
        cost_mod,
        deck_halvings,
        deck_cost_add,
        temp_cost_mod,
        opp_turn_cost_mod,
        opp_turn_cost_until,
        held,
        evolutions_seen,
        spellboosts,
        fused,
        granted,
        keywords,
        fused_turn,
    } = state;
    let mut fields = String::new();
    if *atk_mod != 0 {
        push(&mut fields, "atk", &signed_word(i64::from(*atk_mod)));
    }
    if *life_mod != 0 {
        push(&mut fields, "life", &signed_word(i64::from(*life_mod)));
    }
    if *deck_atk_mod != 0 {
        push(
            &mut fields,
            "deck-atk",
            &signed_word(i64::from(*deck_atk_mod)),
        );
    }
    if *deck_life_mod != 0 {
        push(
            &mut fields,
            "deck-life",
            &signed_word(i64::from(*deck_life_mod)),
        );
    }
    if *cost_mod != 0 {
        push(&mut fields, "cost", &signed_word(i64::from(*cost_mod)));
    }
    if *deck_halvings != 0 {
        push(&mut fields, "deck-halve", &deck_halvings.to_string());
    }
    if *deck_cost_add != 0 {
        push(
            &mut fields,
            "deck-cost",
            &signed_word(i64::from(*deck_cost_add)),
        );
    }
    if *temp_cost_mod != 0 {
        push(
            &mut fields,
            "turn-cost",
            &signed_word(i64::from(*temp_cost_mod)),
        );
    }
    if *opp_turn_cost_mod != 0 {
        push(
            &mut fields,
            "opp-turn-cost",
            &signed_word(i64::from(*opp_turn_cost_mod)),
        );
    }
    if *opp_turn_cost_until != 0 {
        push(
            &mut fields,
            "opp-turn-cost-until",
            &opp_turn_cost_until.to_string(),
        );
    }
    if *held != Held::ALL {
        let mut numbers = String::new();
        for ability in 0..Held::WIDTH {
            if held.holds(ability) {
                continue;
            }
            if !numbers.is_empty() {
                numbers.push('/');
            }
            numbers.push_str(&(ability + 1).to_string());
        }
        push(&mut fields, "lost", &numbers);
    }
    if *evolutions_seen != 0 {
        push(&mut fields, "evolves-seen", &evolutions_seen.to_string());
    }
    if *spellboosts != 0 {
        push(&mut fields, "boost", &spellboosts.to_string());
    }
    if !fused.is_empty() {
        let mut ids = String::new();
        for card in fused {
            if !ids.is_empty() {
                ids.push('/');
            }
            ids.push_str(&card.raw().to_string());
        }
        push(&mut fields, "fused", &ids);
    }
    if let Some(granted) = granted
        && !granted.is_empty()
    {
        let mut items = String::new();
        for (card, ability) in granted.iter() {
            if !items.is_empty() {
                items.push('/');
            }
            // 能力の番号は1から。
            items.push_str(&format!("{}.{}", card.raw(), u16::from(*ability) + 1));
        }
        push(&mut fields, "granted", &items);
    }
    if let Some(words) = keywords_word(*keywords) {
        push(&mut fields, "kw", &words);
    }
    if *fused_turn != 0 {
        push(&mut fields, "fused-turn", &fused_turn.to_string());
    }
    (!fields.is_empty()).then_some(fields)
}

/// キーワードの語の並び（ビットの順）。1つも無ければ `None`。
pub(crate) fn keywords_word(keywords: Keywords) -> Option<String> {
    if keywords == Keywords::NONE {
        return None;
    }
    let covered = KEYWORD_WORDS
        .iter()
        .fold(Keywords::NONE, |all, (_, keyword)| all.union(*keyword));
    assert_eq!(
        keywords.without(covered),
        Keywords::NONE,
        "the keyword word table does not cover {keywords:?}"
    );
    let mut words = String::new();
    for (word, keyword) in KEYWORD_WORDS {
        if !keywords.contains(*keyword) {
            continue;
        }
        if !words.is_empty() {
            words.push('/');
        }
        words.push_str(word);
    }
    Some(words)
}

/// 欄を1つ足す。
fn push(out: &mut String, key: &str, value: &str) {
    if !out.is_empty() {
        out.push(',');
    }
    out.push_str(key);
    out.push(':');
    out.push_str(value);
}

/// 符号つきの数。正の数には `+` を付ける。
fn signed_word(value: i64) -> String {
    if value > 0 {
        format!("+{value}")
    } else {
        value.to_string()
    }
}

/// `text` を `token` と同じ場所を指す語にする。
fn at<'a>(token: Token<'_>, text: &'a str) -> Token<'a> {
    Token {
        text,
        quoted: false,
        line: token.line,
        column: token.column,
    }
}

/// 符号つきの数を読む。正の数には `+` が要り、`min` から `max` の外は `not canonical`。
///
/// 既定と同じ0は `not canonical`（その欄を書かないのが正規形）。
fn signed(value: &str, token: Token<'_>, min: i64, max: i64) -> Result<i64, ReadError> {
    let error = |kind| ReadError::new(token.line, token.column, kind);
    let (sign, digits) = match value.as_bytes().first() {
        Some(b'+') => (Some(1), &value[1..]),
        Some(b'-') => (Some(-1), &value[1..]),
        _ => (None, value),
    };
    let magnitude = number_text(digits, token.line, token.column)?;
    let magnitude = i64::try_from(magnitude).map_err(|_| error(ErrorKind::NotCanonical))?;
    let Some(sign) = sign else {
        // 符号の無い0は既定と同じ値。符号の無い正の数は形が違う。
        return Err(error(if magnitude == 0 {
            ErrorKind::NotCanonical
        } else {
            ErrorKind::Lexical
        }));
    };
    let value = sign * magnitude;
    if value == 0 {
        return Err(error(ErrorKind::NotCanonical));
    }
    if value < min || value > max {
        return Err(error(ErrorKind::NotCanonical));
    }
    Ok(value)
}

/// 符号の無い回数・ターン番号を読む。0は既定なので `not canonical`。
fn count(value: &str, token: Token<'_>, max: u64) -> Result<u64, ReadError> {
    let error = |kind| ReadError::new(token.line, token.column, kind);
    let value = number_text(value, token.line, token.column)?;
    if value == 0 {
        return Err(error(ErrorKind::NotCanonical));
    }
    if value > max {
        return Err(error(ErrorKind::NotCanonical));
    }
    Ok(value)
}

/// 失った印刷された能力の番号（1から、昇順）を、まだ持っている能力の集合にする。
fn lost(value: &str, token: Token<'_>) -> Result<Held, ReadError> {
    let error = |kind| ReadError::new(token.line, token.column, kind);
    if value == "-" {
        return Err(error(ErrorKind::NotCanonical));
    }
    let mut held = Held::ALL;
    let mut last = 0;
    for part in value.split('/') {
        let number = number_text(part, token.line, token.column)?;
        let number = usize::try_from(number).map_err(|_| error(ErrorKind::NotCanonical))?;
        if number == 0 || number > Held::WIDTH {
            return Err(error(ErrorKind::NotCanonical));
        }
        if number <= last {
            return Err(error(ErrorKind::NotCanonical));
        }
        last = number;
        held = held.without(Held::bit(number - 1));
    }
    Ok(held)
}

/// カードIDの並び。空の並びは既定なので `not canonical`。
fn card_list(value: &str, token: Token<'_>) -> Result<Vec<CardId>, ReadError> {
    let error = |kind| ReadError::new(token.line, token.column, kind);
    if value == "-" {
        return Err(error(ErrorKind::NotCanonical));
    }
    value.split('/').map(|part| card_id(part, token)).collect()
}

/// カードIDを読む。
fn card_id(value: &str, token: Token<'_>) -> Result<CardId, ReadError> {
    let error = |kind| ReadError::new(token.line, token.column, kind);
    let number = number_text(value, token.line, token.column)?;
    let number = u32::try_from(number).map_err(|_| error(ErrorKind::Lexical))?;
    Ok(CardId::new(number))
}

/// 与えられたテキストを与えた順に読む。形は `カードID.能力の番号`（番号は1から）。
fn granted(value: &str, token: Token<'_>) -> Result<Vec<(CardId, u8)>, ReadError> {
    let error = |kind| ReadError::new(token.line, token.column, kind);
    if value == "-" {
        return Err(error(ErrorKind::NotCanonical));
    }
    value
        .split('/')
        .map(|part| {
            let Some((card, ability)) = part.split_once('.') else {
                return Err(error(ErrorKind::Lexical));
            };
            Ok((card_id(card, token)?, ordinal_u8(at(token, ability))?))
        })
        .collect()
}

/// キーワードの語の並びを、ビットの集合にする。語は `Keywords` のビットの順に並べる。
fn keywords(value: &str, token: Token<'_>) -> Result<Keywords, ReadError> {
    let error = |kind| ReadError::new(token.line, token.column, kind);
    if value == "-" {
        return Err(error(ErrorKind::NotCanonical));
    }
    let mut keywords = Keywords::NONE;
    let mut last = None;
    for part in value.split('/') {
        let Some(index) = KEYWORD_WORDS.iter().position(|(word, _)| *word == part) else {
            return Err(error(ErrorKind::Lexical));
        };
        if last.is_some_and(|last| index <= last) {
            return Err(error(ErrorKind::NotCanonical));
        }
        last = Some(index);
        keywords = keywords.union(KEYWORD_WORDS[index].1);
    }
    Ok(keywords)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 語の表が `Keywords::ALL` の各キーワードを1回ずつ、ビットの順に持つ。
    #[test]
    fn every_keyword_bit_has_a_word() {
        for (index, (word, keyword)) in KEYWORD_WORDS.iter().enumerate() {
            assert_eq!(
                *keyword,
                Keywords::ALL[index],
                "{word} is not the keyword at {index}"
            );
        }
    }
}
