//! 記録のハッシュ。

use core::fmt;

use crate::error::{ErrorKind, ReadError};
use crate::syntax::Token;

/// 記録と盤面の文字列のハッシュ。FNV-1a の64ビット。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Hash(u64);

const FNV_OFFSET: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

impl Hash {
    /// 値から作る。
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// 64ビットの値。
    pub const fn value(self) -> u64 {
        self.0
    }

    /// バイト列の FNV-1a の64ビット。
    pub fn of(bytes: &[u8]) -> Self {
        let mut value = FNV_OFFSET;
        for &byte in bytes {
            value ^= u64::from(byte);
            value = value.wrapping_mul(FNV_PRIME);
        }
        Self(value)
    }
}

impl fmt::Display for Hash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:016x}", self.0)
    }
}

/// ハッシュの語。小文字の16進16桁。
pub(crate) fn parse(token: Token<'_>) -> Result<Hash, ReadError> {
    if token.quoted {
        return Err(token.error(ErrorKind::NotCanonical));
    }
    if token.text.len() != 16 {
        return Err(ReadError::new(token.line, token.column, ErrorKind::Lexical));
    }
    if !token
        .text
        .chars()
        .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
    {
        return Err(ReadError::new(token.line, token.column, ErrorKind::Lexical));
    }
    let value = u64::from_str_radix(token.text, 16)
        .map_err(|_| ReadError::new(token.line, token.column, ErrorKind::Lexical))?;
    Ok(Hash(value))
}
