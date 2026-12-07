//! example の `card` は `--help` で0を返す。

use std::process::{Command, Output};

/// example は `cargo run` で動かす（example の実行ファイルのディレクトリは呼び出し側から分からない）。
fn example(name: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO"))
        .args(["run", "-q", "-p", "cardsim-files", "--example", name, "--"])
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo runs")
}

#[test]
fn the_card_example_prints_its_help_and_exits_with_zero() {
    let output = example("card", &["--help"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
