//! 公開版の書き出しが、デッキから注釈を消すときの入口。
//!
//! 引数の `.damo` を読み、注釈をすべて消した本文と消した数をまとめたJSONにして標準出力へ出す。
//! ファイルの読み込みはここで行い、デッキの読みと書き換えは `cardsim_kamo` が行う。
//!
//! ```text
//! cargo run -q -p cardsim-kamo --example rewrite-decks -- fixtures/decks/a.damo
//! ```
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the example prints its output"
)]

use std::io::Write;
use std::process::exit;

/// 書き換えた1ファイル。
struct Rewritten {
    path: String,
    text: String,
    removed: usize,
}

fn main() {
    let paths: Vec<String> = std::env::args().skip(1).collect();
    if paths.is_empty() {
        eprintln!("usage: rewrite-decks <path>...");
        exit(2);
    }
    let mut files = Vec::new();
    let mut failed = false;
    for path in paths {
        match rewrite(&path) {
            Ok(file) => files.push(file),
            Err(error) => {
                eprintln!("{path}: {error}");
                failed = true;
            }
        }
    }
    let mut out = String::new();
    write_json(&mut out, &files);
    println!("{out}");
    // `process::exit` は標準出力のバッファを流さないので、流してから終わる。
    if let Err(error) = std::io::stdout().flush() {
        eprintln!("cannot write the output: {error}");
        exit(1);
    }
    if failed {
        // 読めたファイルの結果は残す。読めなかったファイルは標準エラーに出ている。
        exit(1);
    }
}

/// デッキを読み、注釈を消して書き直す。
fn rewrite(path: &str) -> Result<Rewritten, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("cannot read the file: {error}"))?;
    let (text, removed) = cardsim_kamo::rewrite_deck_without_annotations(&text)
        .map_err(|error| format!("cannot parse the deck: {error}"))?;
    Ok(Rewritten {
        path: path.to_string(),
        text,
        removed,
    })
}

/// 結果のJSONを、空白を入れずに書く。
fn write_json(out: &mut String, files: &[Rewritten]) {
    out.push_str("{\"files\":[");
    for (index, file) in files.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str("{\"path\":");
        write_json_string(out, &file.path);
        out.push_str(",\"text\":");
        write_json_string(out, &file.text);
        out.push_str(",\"removed\":");
        out.push_str(&file.removed.to_string());
        out.push('}');
    }
    out.push_str("]}");
}

/// JSONの文字列を書く。`"`・`\`・制御文字だけをエスケープし、それ以外はそのまま書く。
fn write_json_string(out: &mut String, value: &str) {
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{00}'..='\u{1f}' => {
                let code = c as u32;
                out.push_str(&format!("\\u00{code:02x}"));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}
