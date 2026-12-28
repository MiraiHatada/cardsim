//! 目（`eye`）のプロセスと画面（app）の間を流れる1件1行の型と文法。
//!
//! 目のプロセスは、見えたものと状態を標準出力の1件1行で app へ送り、app は命令を標準入力の1件1行で送る。
//! この crate はその行の型と、行を書く・読む関数を持つ。
//! I/O・時刻・環境変数を使わない（時計は呼び手が読み、値として渡す）。
//!
//! # 1行の形
//!
//! ```text
//! <連番> <時刻> <種別> (<名前>=<値の並び>)*
//! ```
//!
//! - 文字はUTF-8。行の終わりはLFだけ。書き手は行の終わりにLFを1つ書き、読み手はLFで確定する。LFが無ければ途中で切れた行として誤りにする。
//!   `str::lines` はLFを落とすので、`str::split_inclusive('\n')` の断片をそのまま渡す。
//! - 連番と時刻は引用符を付けない10進数。連番は書く側がそのプロセスで0から数える。時刻は書く側が単調な時計で測った経過ミリ秒。
//!   起点は、目からappへの行では目のプロセスの起動、appから目への行ではappがその目を起こした時。
//! - 値の並びは `,` で区切る。値は `"…"` で囲んだ文字列か、引用符を付けない語（数・列挙の語・`-`）のどちらか。
//!   区切りに空白は使わない（文字列の中の空白はよい）。
//! - 文字列のエスケープはJSONの文字列のエスケープの一部。
//!   受けるのは `\"`・`\\`・`\/`・`\n`・`\r`・`\t`・`\uXXXX`（サロゲートを除く）だけで、`\b`・`\f` とサロゲートペアは誤りにする。
//!   目とappのどちらの書き手もこの crate の関数なので、JSONの書き手の出力を読むAPIではない。書き手は制御文字を `\u00XX` で書く。
//!   引用符の外に制御文字は置かない。
//! - 名前は小文字で始まり、小文字・数字・`_`・`.` からなる。封筒の後は名前つきの欄だけで、順序は問わない。
//!   値が単一の欄は、同じ名前が複数あれば最後のものを使う。
//!   項目の欄 `hand`・`board.card` は、同じ名前の欄を全部その順に並びとして読む。
//! - `Option` の欄は、`None` のときに行へ書かない。値の並びの中の `None` は `-` と書く。知らない欄は読み飛ばす。
//! - 手札と盤面の項目は値の並びを位置で読む。余分な値は読み飛ばし（後ろに欄を足す変更のため）、足りない値は誤りにする。
//! - 知らない種別の行は [`Event::Unknown`]・[`Command::Unknown`] として返し、呼び手が数えてログに出せるようにする。
//!   知らない種別の行も、欄の字句は検査する。
//!   `Unknown` は読み手が作る。
//!   書き手は名前を検査せずに種別として書くので、渡してよいのは読み手が返した `Unknown` だけ（既知の名前を持つ `Unknown` を作って書くと、読み戻しは既知の種別になる）。
//! - 壊れた行（途中で切れた・エスケープが壊れた・数が読めない・封筒が無い・空行）は [`LineError`] として返す。この crate の関数は panic しない。
//!
//! # 版
//!
//! [`PROTOCOL_VERSION`] は1行の文法か型の意味の版。
//! どちらかを変えたら上げる。
//! 知らない種別と欄を読み飛ばすので、種別と欄の追加は版を上げなくても読める。
//! 既知の欄の列挙の語（場面・状態・成果物・保存の残し方など）を足す変更は、古い読み手がその行を誤りにして捨てるので版を上げる。
//! 値の意味を変える変更も版を上げる。
//!
//! # 何を出すか
//!
//! 読み（[`Reading`]）は画面に見えていたものだけを持ち、意味づけを持たない。
//! 「ターン終了以外の合法手が無い」は緑の輪が見えたか（[`TurnButton::green_ring`]）にする。
//! 「攻撃できる」「選択中」は縁の光の色（[`BoardCard::light`]）と枠の場所（[`BoardCard::side`]・番号・矩形）にする。
//!
//! 1行を読みやすく出す example は `lines`（`cargo run -p cardsim-nerve --example lines`）。

#![no_std]

extern crate alloc;

mod command;
mod event;
mod line;
mod reading;
mod scene;
mod text;

pub use command::{Command, CommandLine, SessionMode, read_command, write_command};
pub use event::{
    Artifact, ErrorMessage, Event, EyeLine, Handshake, Heartbeat, Status, read_event, write_event,
};
pub use line::{Envelope, LineError};
pub use reading::{
    AbilityBadge, Board, BoardCard, BoardKind, CREST_SLOTS, Colour, CrestCount, CrestSlot, Crests,
    ExtraPpState, Hand, HandCard, HandLayout, Hud, Reading, Side, Tone, TurnButton, Unidentified,
};
pub use scene::{Overlay, Scene, SceneState, TurnClue};

/// 1行の文法と型の意味の版。いつ上げるかは crate の doc の「版」の節。
pub const PROTOCOL_VERSION: u32 = 9;
