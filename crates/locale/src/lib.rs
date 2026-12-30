//! 画面と説明文の言語と文言。
//!
//! [`Locale`] は画面の言語と、言語ごとの文を持つ。設定ファイルと起動の引数に書く綴り（`ja`・`en`）もこの型が持つ。
//! 文言は名前（メソッド）と、言語ごとの文と、文が受ける引数（数・文字列・語）だけを持ち、core・app の型を知らない。
//! 画面の文言も行動の説明文の文言もここに置き、同じ文は1か所にだけ書く。
//! core の `Seat` などを [`SeatName`] に写すのは呼び手で、写す所は網羅の `match` にする。
//! 画面の型（`PhaseView` など）を読むのは app で、app の `Labels` が値をこの crate の語に写して文を引く。
//!
//! 取得物の言語（公式のどの版のデータか）は `cardsim-data` の `DataLang`。
//! 画面の言語と取得物の言語は別の概念なので、型を分ける。

#![no_std]

extern crate alloc;

use alloc::format;
use alloc::string::String;

mod screen;

pub use screen::{
    AltFormName, CARD_BACK, CardKindName, ClassName, CountName, DiscName, ExtraPpName, KeywordName,
    MatchKindName, MenuName, ScreenName, SideName, SigilName, StatRow,
};

/// 画面の言語。既定は日本語。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Locale {
    #[default]
    Ja,
    En,
}

/// 席の呼び名。core の `Seat` ではない。写すのは呼び手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeatName {
    First,
    Second,
}

impl Locale {
    /// すべての画面の言語。
    pub const ALL: [Locale; 2] = [Locale::Ja, Locale::En];

    /// 設定ファイルと起動の引数に書く値。
    pub fn code(self) -> &'static str {
        match self {
            Locale::Ja => "ja",
            Locale::En => "en",
        }
    }

    /// `code` の値から。知らない値は `None`。
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "ja" => Some(Locale::Ja),
            "en" => Some(Locale::En),
            _ => None,
        }
    }

    /// 席の名前。
    pub fn seat(self, seat: SeatName) -> &'static str {
        match (self, seat) {
            (Locale::Ja | Locale::En, SeatName::First) => "先攻",
            (Locale::Ja | Locale::En, SeatName::Second) => "後攻",
        }
    }

    /// 行動の説明の頭に付ける席の印。
    pub fn step_line(self, seat: SeatName, description: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("[{}] {description}", self.seat(seat)),
        }
    }

    /// 0から数えた `slot` を1から数えた手札の位置にする。
    pub fn hand_slot(self, slot: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!("手札の{}枚目", slot + 1),
        }
    }

    /// マリガンの説明（交換する枚数つき）。
    pub fn mulligan_action(self, swaps: u32) -> String {
        match self {
            Locale::Ja | Locale::En => format!("マリガン: {swaps}枚交換"),
        }
    }

    /// プレイの説明（カード名つき）。
    pub fn play_action(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("プレイ: {name}"),
        }
    }

    /// 攻撃の説明（起点と行き先つき）。
    pub fn attack_action(self, attacker: &str, target: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("攻撃: {attacker} → {target}"),
        }
    }

    /// 攻撃の行き先の「リーダー」。
    pub fn target_leader(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "リーダー",
        }
    }

    /// 進化の説明（カード名つき）。
    pub fn evolve_action(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("進化: {name}"),
        }
    }

    /// 超進化の説明（カード名つき）。
    pub fn super_evolve_action(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("超進化: {name}"),
        }
    }

    /// アクトの説明（カード名つき）。
    pub fn engage_action(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("アクト: {name}"),
        }
    }

    /// エクストラPPの有効化（ボタンと説明で共有する）。
    pub fn arm_extra_pp(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "エクストラPPを有効化",
        }
    }

    /// 融合の説明（カード名つき）。
    pub fn fuse_action(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("融合: {name}"),
        }
    }

    /// 相手のカードを選んだ説明。
    pub fn choose_enemy(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("選択: 相手の {name}"),
        }
    }

    /// 相手のリーダーを選んだ説明。
    pub fn choose_enemy_leader(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "選択: 相手のリーダー",
        }
    }

    /// 自分のカードを選んだ説明。
    pub fn choose_ally(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("選択: 自分の {name}"),
        }
    }

    /// 手札のカードを選んだ説明（名前つき）。
    pub fn choose_hand(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("選択: 手札の {name}"),
        }
    }

    /// 手札を選んだことだけの説明（名前と位置を隠す）。
    pub fn choose_hidden_hand(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "選択: 手札の 1 枚",
        }
    }

    /// 場所で言う選択の説明。
    pub fn choose_place(self, place: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("選択: {place}"),
        }
    }

    /// 選択を終える説明。
    pub fn choose_done(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "選択: 選び終える",
        }
    }

    /// 【モード】の選択の説明（番号と文面つき）。
    pub fn mode_action(self, index: usize, text: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("モード（{}）: {text}", index + 1),
        }
    }

    /// 「ターン終了」。
    pub fn end_turn(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "ターン終了",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 綴りの往復と知らない綴り。
    #[test]
    fn the_code_and_the_parse_round_trip() {
        assert_eq!(Locale::Ja.code(), "ja");
        assert_eq!(Locale::En.code(), "en");
        for locale in Locale::ALL {
            assert_eq!(Locale::parse(locale.code()), Some(locale));
        }
        assert_eq!(Locale::parse("jp"), None);
        assert_eq!(Locale::parse(""), None);
    }
}
