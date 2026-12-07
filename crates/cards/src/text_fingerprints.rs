//! スクリプトのあるカードの公式の文面のフィンガープリント。
//!
//! `text_fingerprints.txt` は1行に1枚、カードIDと16桁の16進のハッシュを空白1つで区切って持つ。
//! 文面そのものは持たない。
//! 表は、取得したデータを読む開発の側のテストが作り直す。
//!
//! 調整が発表されてから取得したデータが変わるまでの間は、そのパッチが変えるカードの行も「変更前」のハッシュのまま（新しい文面のハッシュはまだ取れない）。
//! 印の間の作り直しは、取得したデータが「変更前」なので同じ行を書く。
//! データが「変更後」になったら、印を外してから作り直す。
//!
//! 壊れた行は行番号つきで拒む。表はビルドに埋め込むので、壊れていればテストで必ず落ちる。

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use cardsim_core::CardId;

/// ハッシュの16進の桁数。
const HASH_DIGITS: usize = 16;

const TEXT_FINGERPRINTS: &str = include_str!("../text_fingerprints.txt");

/// スクリプトのあるカードの文面のフィンガープリント。カードIDで引く。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextFingerprints {
    /// カードID → 文面のハッシュ。
    hashes: BTreeMap<CardId, u64>,
}

/// 埋め込んだ文面のフィンガープリントの表。壊れた行があれば行番号を添えてパニックする。
pub fn text_fingerprints() -> TextFingerprints {
    TextFingerprints::parse(TEXT_FINGERPRINTS).unwrap_or_else(|error| panic!("{error}"))
}

impl TextFingerprints {
    /// 表の文字列を読む。壊れた行は行番号つきのエラーにする。
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut hashes = BTreeMap::new();
        let mut last_id = None;
        for (index, line) in text.lines().enumerate() {
            let line_number = index + 1;
            let fields: Vec<&str> = line.split_ascii_whitespace().collect();
            if fields.len() != 2 {
                return Err(format!(
                    "text_fingerprints.txt line {line_number}: a card needs 2 columns, found {}",
                    fields.len()
                ));
            }
            let id = fields[0].parse::<u32>().map_err(|_| {
                format!(
                    "text_fingerprints.txt line {line_number}: card id {:?} is not a number",
                    fields[0]
                )
            })?;
            if last_id == Some(id) {
                return Err(format!(
                    "text_fingerprints.txt line {line_number}: card {id} appears twice"
                ));
            }
            if let Some(previous) = last_id
                && id < previous
            {
                return Err(format!(
                    "text_fingerprints.txt line {line_number}: card {id} comes after card {previous}; the ids must be ascending"
                ));
            }
            last_id = Some(id);
            let hash = fields[1];
            if hash.len() != HASH_DIGITS || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err(format!(
                    "text_fingerprints.txt line {line_number}: hash {hash:?} is not {HASH_DIGITS} hex digits"
                ));
            }
            let hash = u64::from_str_radix(hash, 16).map_err(|_| {
                format!("text_fingerprints.txt line {line_number}: hash {hash:?} is not a number")
            })?;
            hashes.insert(CardId::new(id), hash);
        }
        if !text.ends_with('\n') {
            return Err(String::from(
                "text_fingerprints.txt: the last line must end with a newline",
            ));
        }
        Ok(Self { hashes })
    }

    /// `id` の文面のハッシュ。表に無ければ `None`。
    pub fn fingerprint(&self, id: CardId) -> Option<u64> {
        self.hashes.get(&id).copied()
    }

    pub fn len(&self) -> usize {
        self.hashes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.hashes.is_empty()
    }
}
