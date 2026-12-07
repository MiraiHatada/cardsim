//! 文字列のエスケープ。書き手はJSONの文字列と同じ形で書き、読み手はJSONのエスケープの一部だけを受ける。

use alloc::string::String;
use alloc::vec::Vec;

const HEX: &[u8; 16] = b"0123456789abcdef";

/// `text` を `"` で囲み、引用符・バックスラッシュ・制御文字をエスケープして `out` へ書く。
pub(crate) fn write_quoted(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                let value = u32::from(c);
                out.push_str("\\u00");
                out.push(HEX[(value >> 4) as usize] as char);
                out.push(HEX[(value & 0xF) as usize] as char);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// `bytes[start]` の `"` から始まる文字列を読み、中身と、閉じる `"` の次の位置を返す。
///
/// エスケープは `\"`・`\\`・`\/`・`\n`・`\r`・`\t`・`\uXXXX` を受ける。
/// `\uXXXX` は符号位置1つ分を表す。
/// サロゲート（`\uD800`〜`\uDFFF`）は誤りにする。
pub(crate) fn read_quoted(
    bytes: &[u8],
    start: usize,
) -> Result<(String, usize), (usize, &'static str)> {
    let mut out = Vec::new();
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                return String::from_utf8(out)
                    .map(|text| (text, i + 1))
                    .map_err(|_| (i, "the string is not UTF-8"));
            }
            b'\\' => {
                i += 1;
                let Some(&escape) = bytes.get(i) else {
                    return Err((i, "the escape is cut"));
                };
                match escape {
                    b'"' => out.push(b'"'),
                    b'\\' => out.push(b'\\'),
                    b'/' => out.push(b'/'),
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'u' => {
                        let Some(digits) = bytes.get(i + 1..i + 5) else {
                            return Err((i, "the \\u escape is cut"));
                        };
                        let mut value = 0u32;
                        for &digit in digits {
                            let Some(hex) = hex_value(digit) else {
                                return Err((i, "a \\u escape needs four hexadecimal digits"));
                            };
                            value = value * 16 + hex;
                        }
                        let Some(c) = char::from_u32(value) else {
                            return Err((i, "the \\u escape is not a character"));
                        };
                        let mut buffer = [0u8; 4];
                        out.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
                        i += 4;
                    }
                    _ => return Err((i, "unknown escape")),
                }
                i += 1;
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    Err((start, "the string has no closing quote"))
}

fn hex_value(byte: u8) -> Option<u32> {
    match byte {
        b'0'..=b'9' => Some(u32::from(byte - b'0')),
        b'a'..=b'f' => Some(u32::from(byte - b'a') + 10),
        b'A'..=b'F' => Some(u32::from(byte - b'A') + 10),
        _ => None,
    }
}
