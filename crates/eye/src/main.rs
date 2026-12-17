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

/// 実行ファイルに埋め込む数字の見本（`assets/recognition/digits.bin`）。
#[cfg(windows)]
const EMBEDDED_DIGITS: &[u8] = include_bytes!("../../../assets/recognition/digits.bin");

/// 実行ファイルに埋め込む目印の見本（`assets/recognition/marks.bin`）。
#[cfg(windows)]
const EMBEDDED_MARKS: &[u8] = include_bytes!("../../../assets/recognition/marks.bin");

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
        default_value_t = 250,
        help = "Milliseconds between captures"
    )]
    interval_ms: u64,
    #[arg(
        long,
        value_name = "GIB",
        default_value_t = 10,
        help = "Stop saving a session when it reaches this many GiB"
    )]
    session_capacity_gib: u64,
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
    #[arg(
        long,
        value_name = "PATH",
        help = "Digit samples file (default: the samples embedded in the executable)"
    )]
    digits: Option<std::path::PathBuf>,
    #[arg(
        long,
        value_name = "PATH",
        help = "Mark samples file (default: the samples embedded in the executable)"
    )]
    marks: Option<std::path::PathBuf>,
    #[arg(
        long,
        value_name = "F",
        allow_negative_numbers = true,
        help = "Gate of the board matching (default: 23.0)"
    )]
    board_gate: Option<f32>,
}

/// 数字の見本の中身。`named` があればそのファイルを読み、無ければ埋め込んだ見本を返す。
/// 名指したファイルを読めないのは誤り（打ち間違いで黙って数字を失わせない）。
#[cfg(windows)]
fn digit_samples(
    named: Option<&std::path::Path>,
) -> Result<std::borrow::Cow<'static, [u8]>, String> {
    match named {
        Some(path) => std::fs::read(path)
            .map(std::borrow::Cow::Owned)
            .map_err(|error| format!("failed to read digits file '{}': {error}", path.display())),
        None => Ok(std::borrow::Cow::Borrowed(EMBEDDED_DIGITS)),
    }
}

#[cfg(windows)]
fn win_main() -> Result<(), String> {
    let args = Cli::parse();
    let digits = digit_samples(args.digits.as_deref())?;
    // 見本が無いか形式が合わなければ、成果物の不足を通知し、場面を `unseen` にする。
    let marks = match args.marks.as_deref() {
        Some(path) => std::fs::read(path).ok(),
        None => Some(EMBEDDED_MARKS.to_vec()),
    };
    let parsed_marks = marks
        .as_deref()
        .and_then(|bytes| cardsim_vision::marks::Marks::from_bytes(bytes).ok());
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
        digits: Some(digits),
        marks: marks.map(std::borrow::Cow::Owned),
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
        session_capacity: args.session_capacity_gib.saturating_mul(1024 * 1024 * 1024),
        ..cardsim_vision::serve::ServeConfig::default()
    };
    let stage = Box::new(cardsim_vision::serve::EyeStage::new(
        parsed_marks,
        config.stable_frames,
        config.max_gap_ms,
    ));
    cardsim_vision::serve::serve(
        Box::new(std::io::BufReader::new(std::io::stdin())),
        Box::new(std::io::stdout()),
        Box::new(std::io::stderr()),
        capture,
        stage,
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

    /// 埋め込んだ見本は今の形で読め、見本が1つ以上ある（形を変えたのに見本を作り直し忘れると落ちる）。
    #[test]
    fn the_embedded_digit_samples_are_readable() {
        let digits = cardsim_vision::glyph::Digits::from_bytes(EMBEDDED_DIGITS)
            .expect("the embedded digit samples have the current shape");
        assert!(
            !digits.samples.is_empty(),
            "the embedded digit samples are not empty"
        );
    }

    /// 埋め込んだ目印の見本を `Marks` として読み込める。
    #[test]
    fn the_embedded_mark_samples_are_readable() {
        cardsim_vision::marks::Marks::from_bytes(EMBEDDED_MARKS)
            .expect("the embedded mark samples have the current shape");
    }

    /// 名指した見本を読めないときは、パスを含む誤りになる。埋め込みへは戻さない。
    #[test]
    fn a_named_digits_file_that_cannot_be_read_is_an_error_with_its_path() {
        let missing = std::env::temp_dir()
            .join(format!("cardsim-eye-missing-{}", std::process::id()))
            .join("digits.bin");
        let error =
            digit_samples(Some(&missing)).expect_err("a named digits file that cannot be read");
        assert!(error.contains(&missing.display().to_string()), "{error}");
    }
}
