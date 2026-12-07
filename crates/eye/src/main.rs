#![cfg_attr(
    windows,
    expect(
        clippy::print_stderr,
        reason = "the process reports its errors on the standard error"
    )
)]

//! 目のプロセス。標準入力の命令を読み、撮ったフレームを `cardsim-vision` で読んで標準出力に1件1行で出す。

#[cfg(not(windows))]
fn main() {
    eprintln!("error: cardsim-eye is only supported on Windows");
    std::process::exit(1);
}

#[cfg(windows)]
fn main() {
    if let Err(error) = win_main() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
use clap::Parser;

/// 目のプロセスの引数。撮影の元と間隔、読みの成果物のパスと盤面の照合の閾値を決める。
#[cfg(windows)]
#[derive(Parser)]
#[command(
    name = "cardsim-eye",
    about = "Reads the screen of the game and serves the eye protocol on the standard input and output"
)]
struct Cli {
    #[arg(
        long,
        value_name = "DIR",
        help = "Replay a saved session instead of capturing the game window"
    )]
    session: Option<std::path::PathBuf>,
    #[arg(long, value_name = "NAME", default_value = cardsim_eye::capture::DEFAULT_PROCESS, help = "Process name of the game")]
    process: String,
    #[arg(long, value_name = "SUBSTR", help = "Window title substring")]
    title: Option<String>,
    #[arg(
        long,
        value_name = "MS",
        default_value_t = 1000,
        help = "Milliseconds between captures"
    )]
    interval_ms: u64,
    #[arg(
        long,
        value_name = "PATH",
        help = "Card catalog path (default: fetched/cards.json under the data root)"
    )]
    cards: Option<std::path::PathBuf>,
    #[arg(
        long,
        value_name = "PATH",
        help = "Card images directory (default: fetched/images under the data root)"
    )]
    images: Option<std::path::PathBuf>,
    #[arg(
        long,
        value_name = "PATH",
        help = "Art index path (default: cache/eye/index.bin under the data root)"
    )]
    index: Option<std::path::PathBuf>,
    #[arg(
        long,
        value_name = "PATH",
        help = "Board index path (default: cache/eye/board.bin under the data root)"
    )]
    board_index: Option<std::path::PathBuf>,
    #[arg(long, value_name = "PATH", help = "Digit templates")]
    digits: Option<std::path::PathBuf>,
    #[arg(
        long,
        value_name = "F",
        allow_negative_numbers = true,
        help = "Gate of the board matching (default: 23.0)"
    )]
    board_gate: Option<f32>,
}

#[cfg(windows)]
fn win_main() -> Result<(), String> {
    let args = Cli::parse();
    let dirs = cardsim_vision::data_dirs()?;
    let capture: Box<dyn cardsim_vision::serve::Capture> = match args.session {
        Some(dir) => Box::new(cardsim_vision::serve::SessionSource::open(&dir)?),
        None => Box::new(cardsim_eye::WindowSource::new(&args.process, args.title)),
    };
    let reader_config = cardsim_vision::reader::ReaderConfig {
        cards: args.cards,
        images: args.images,
        index: args.index,
        board_index: args.board_index,
        digits: args.digits,
        board_gate: args.board_gate,
        // 計測と枠の測定値は、開発のときに環境変数で頼む。
        timing: std::env::var_os("CARDSIM_EYE_TIMING").is_some(),
        overlay: std::env::var_os("CARDSIM_EYE_OVERLAY").is_some(),
        ..cardsim_vision::reader::ReaderConfig::default()
    };
    let reader_dirs = dirs.clone();
    // 成果物を開くのに時間がかかるので、`serve` が握手を書いた後に読みのスレッドの中で組む。
    // 欠けた成果物は `serve` が `missing_artifacts` の状態で伝え、読みは続ける。
    // `BuiltReader::error` を見て終えるのは、1枚だけ読む呼び手（example `eye` の `read`）。
    let reader = Box::new(move || {
        reader_config
            .build(&reader_dirs, Box::new(std::io::stderr()))
            .reader
    });
    let config = cardsim_vision::serve::ServeConfig {
        sessions_dir: Some(dirs.eye_sessions()),
        interval_ms: args.interval_ms,
        ..cardsim_vision::serve::ServeConfig::default()
    };
    cardsim_vision::serve::serve(
        Box::new(std::io::BufReader::new(std::io::stdin())),
        Box::new(std::io::stdout()),
        Box::new(std::io::stderr()),
        capture,
        reader,
        std::sync::Arc::new(cardsim_vision::serve::SystemClock::new()),
        config,
    );
    Ok(())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// clap の宣言の整合を確かめる（組み合わせごとには叩かない）。
    #[test]
    fn the_argument_declaration_is_consistent() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }
}
