//! 行動前の盤面から行動の説明文を作る。
//!
//! 不変条件の正は `README.md`（ユーザーが手で持つ）。以下は守り方と判断に要る事情。
//!
//! - [`describe_action`] はカード名を隠さずに説明文を作る。
//! - 手札の非公開情報を隠す場合は [`describe_step`] と [`describe_candidate`] を使う。
//!   席ごとの手札が表か（`[bool; 2]`）を受け、裏の手札から選んだカードは名前と位置を隠す [rule:spellboost.chosen-hidden]。
//! - 行動する席はこの crate が決める（呼び手に写させない）。
//! - 文言は `cardsim-locale` の [`cardsim_locale::Locale`] から引く。この crate は文を持たず、core の値を locale の語に写す所だけを持つ。
//! - 目録から引くのはカードの名前と【モード】の選択肢の文面だけ。数値・クラスは読まない。
//!
//! 外部の crate には依存しない（`#![no_std]`）。`String` は `alloc` から使う。

#![no_std]

extern crate alloc;

mod describe;

pub use describe::{
    card_name, describe_action, describe_candidate, describe_step, mode_text, short_card_name,
};
