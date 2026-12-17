//! 組み込みのデッキのアーキタイプの一覧。
//!
//! アーキタイプごとに `キー | クラス | 名前 | 属性, 属性 | 説明` の形で1行書く。
//! 属性と説明は省略できる。属性を省いて説明を書くときは属性の欄を空にする。
//! `#` で始まる行と空行は読み飛ばす。
//! 形式の誤り、キーの重複、同じクラス内での名前の重複、未知のクラス、説明に含まれる制御文字は行番号つきのエラー。

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use cardsim_core::Class;

const ARCHETYPES: &str = include_str!("../archetypes.txt");

/// 組み込みのアーキタイプ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuiltinArchetype {
    /// 名前の変更やビルドの更新でも変わらないキー。
    pub key: String,
    pub class: Class,
    pub name: String,
    pub attributes: Vec<String>,
    /// 説明。無ければ `None`。
    pub description: Option<String>,
}

/// 組み込みのアーキタイプの一覧。記述した順に並ぶ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BuiltinArchetypes {
    entries: Vec<BuiltinArchetype>,
}

/// 埋め込んだ一覧を読む。不正な行があればパニックする。
pub fn archetypes() -> BuiltinArchetypes {
    BuiltinArchetypes::parse(ARCHETYPES).unwrap_or_else(|error| panic!("{error}"))
}

impl BuiltinArchetypes {
    /// 一覧の文字列を読む。壊れた行はファイル名と行番号つきのエラーにする。
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut entries: Vec<BuiltinArchetype> = Vec::new();
        for (index, line) in text.lines().enumerate() {
            let number = index + 1;
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.split('|').map(str::trim).collect();
            if fields.len() < 3 || fields.len() > 5 {
                return Err(format!(
                    "archetypes.txt line {number}: expected 3 to 5 fields separated by `|`, found {}",
                    fields.len()
                ));
            }
            let key = fields[0];
            if key.is_empty()
                || !key
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
            {
                return Err(format!(
                    "archetypes.txt line {number}: key `{key}` is not lowercase letters, digits and hyphens"
                ));
            }
            let class_word = fields[1];
            let class = parse_class(class_word).ok_or_else(|| {
                format!("archetypes.txt line {number}: unknown class `{class_word}`")
            })?;
            let name = fields[2];
            if name.is_empty() || name.chars().any(char::is_control) {
                return Err(format!(
                    "archetypes.txt line {number}: name `{name}` is empty or has a control character"
                ));
            }
            let mut attributes = Vec::new();
            if let Some(field) = fields.get(3)
                && !field.is_empty()
            {
                for attribute in field.split(',') {
                    let attribute = attribute.trim();
                    if attribute.is_empty() || attribute.chars().any(char::is_control) {
                        return Err(format!(
                            "archetypes.txt line {number}: attribute `{attribute}` is empty or has a control character"
                        ));
                    }
                    attributes.push(attribute.to_string());
                }
            }
            let description = match fields.get(4).map(|field| field.trim()) {
                None | Some("") => None,
                Some(description) if description.chars().any(char::is_control) => {
                    return Err(format!(
                        "archetypes.txt line {number}: description `{description}` has a control character"
                    ));
                }
                Some(description) => Some(description.to_string()),
            };
            if entries.iter().any(|entry| entry.key == key) {
                return Err(format!(
                    "archetypes.txt line {number}: key `{key}` appears twice"
                ));
            }
            if entries
                .iter()
                .any(|entry| entry.class == class && entry.name == name)
            {
                return Err(format!(
                    "archetypes.txt line {number}: an archetype named `{name}` already exists for {class_word}"
                ));
            }
            entries.push(BuiltinArchetype {
                key: key.to_string(),
                class,
                name: name.to_string(),
                attributes,
                description,
            });
        }
        Ok(Self { entries })
    }

    /// 記述した順の一覧。
    pub fn entries(&self) -> &[BuiltinArchetype] {
        &self.entries
    }

    /// キーで引く。
    pub fn get(&self, key: &str) -> Option<&BuiltinArchetype> {
        self.entries.iter().find(|entry| entry.key == key)
    }
}

fn parse_class(word: &str) -> Option<Class> {
    match word {
        "neutral" => Some(Class::Neutral),
        "forest" => Some(Class::Forest),
        "sword" => Some(Class::Sword),
        "rune" => Some(Class::Rune),
        "dragon" => Some(Class::Dragon),
        "abyss" => Some(Class::Abyss),
        "haven" => Some(Class::Haven),
        "portal" => Some(Class::Portal),
        _ => None,
    }
}
