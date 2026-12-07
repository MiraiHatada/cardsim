//! 公式の効果文をパースし、スクリプトを正として構造を照合する開発用ツール。
//! 守る不変条件は `README.md` が持つ。
//!
//! `check` は、完全に読めたカードの未承認の構造差と、選んだカードの印刷された性質の違いを報告する。
//! データにスクリプトのあるカードが無ければ、違いが無くても終了コード1。
//! `measure` は読取状況を集計し、`draft` は実装用の下書き、`dump` はカードごとの詳細を出力する。
//!
//! `--rotation-only` はローテーション対象に絞り、そのカードのクレストと別形態も含める。
//! `--set` は指定した弾に絞る。複数指定とカンマ区切りに対応する。

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the tool prints its reports"
)]

mod allowlist;
mod check;
mod compare;
mod draft;
mod inspect;
mod markup;
mod measure;
mod morph;
mod names;
mod parse;
mod selection;
mod survey;

pub use check::{check, check_one};
pub use draft::draft_mode;
pub use inspect::{dump, list, stats};
pub use measure::measure;
pub use selection::{DEFAULT_DATA, Scope, Selection, TargetCard, load};
pub use survey::survey_mode;
