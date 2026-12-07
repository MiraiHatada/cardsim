//! コマンドラインの入口：`--help` は0、知らない引数は2で終わる。

use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_cardsim-mock-site"))
        .args(args)
        .output()
        .expect("cardsim-mock-site runs")
}

#[test]
fn help_exits_with_zero() {
    let output = run(&["--help"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&output.stdout).contains("--data-b"));
}

#[test]
fn an_unknown_argument_exits_with_two() {
    let output = run(&["--no-such-flag"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--no-such-flag"));
}
