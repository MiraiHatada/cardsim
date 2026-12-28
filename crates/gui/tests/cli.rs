//! コマンドラインの入口：`--help` は0、知らない引数は2で終わる。

use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cardsim-gui"))
        .args(args)
        .output()
        .expect("cardsim-gui runs")
}

#[test]
fn help_exits_with_zero() {
    let output = run(&["--help"]);
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("--play"), "{stdout}");
    assert!(stdout.contains("--open-record"), "{stdout}");
    assert!(stdout.contains("--from-record"), "{stdout}");
    assert!(stdout.contains("--import-record"), "{stdout}");
    assert!(stdout.contains("--rehash-record"), "{stdout}");
}

/// `--rehash-record` には書き直す記録のパスが要る。
#[test]
fn the_rehash_record_flag_needs_a_record() {
    let output = run(&["--rehash-record"]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--rehash-record"), "{stderr}");
}

#[test]
fn an_unknown_argument_exits_with_two() {
    assert_eq!(run(&["--no-such-flag"]).status.code(), Some(2));
}

/// 独自に解析する引数（席・相手・手と手の間・テーマ・言語）は、未定義の値を受け付けない。
#[test]
fn values_the_tool_parses_are_refused_when_unknown() {
    // 終了コードは `--open`・`--play` の無いときも2なので、解析が断った値と引数の名前を誤りの文で見る。
    for (flag, value) in [
        ("--human", "nobody"),
        ("--agent", "nobody"),
        ("--gap", "400"),
        ("--theme", "plaid"),
        ("--lang", "fr"),
    ] {
        let output = run(&[flag, value]);
        assert_eq!(output.status.code(), Some(2), "{flag}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(&format!("invalid value '{value}' for '{flag}")),
            "{flag}: {stderr}"
        );
    }
}

/// DBの記録を指すIDは数でなければ断る。
#[test]
fn the_record_id_flags_refuse_what_is_not_a_number() {
    for args in [
        vec!["--open-record", "one"],
        vec!["--play", "--from-record", "one"],
    ] {
        let output = run(&args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("invalid value 'one'"), "{args:?}: {stderr}");
    }
}

/// 記録から続けるときはいつも新しい乱数で始まるので、`--reseed` は知らない引数にする。
#[test]
fn the_reseed_flag_is_unknown() {
    let output = run(&["--play", "--from", "game.kamo", "--reseed", "keep"]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--reseed"), "{stderr}");
}
