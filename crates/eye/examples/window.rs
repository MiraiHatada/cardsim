#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the command line entry point prints its output"
)]

//! 撮影を使う目の開発の口。`snap`・`watch`・`list-windows`。

#[cfg(not(windows))]
fn main() {
    eprintln!("error: the window example is only supported on Windows");
    std::process::exit(1);
}

#[cfg(windows)]
fn main() {
    if let Err(err) = win_main() {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
use clap::{Args, Parser, Subcommand};

#[cfg(windows)]
#[derive(Parser)]
#[command(
    name = "window",
    about = "Captures the game window for the eye: snapshots, watched sessions and the list of windows"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[cfg(windows)]
#[derive(Subcommand)]
enum Command {
    #[command(about = "Capture the game window once and save it as a PNG")]
    Snap(SnapArgs),
    #[command(
        about = "Capture the game window repeatedly and save the frames when the picture changes and settles"
    )]
    Watch(WatchArgs),
    #[command(about = "List the windows that can be captured")]
    ListWindows,
}

#[cfg(windows)]
#[derive(Args)]
struct SnapArgs {
    #[arg(
        long,
        value_name = "DIR",
        help = "Output directory (default: user/eye/snaps under the data root)"
    )]
    out: Option<std::path::PathBuf>,
    #[arg(long, value_name = "NAME", default_value = cardsim_eye::capture::DEFAULT_PROCESS, help = "Process name of the game")]
    process: String,
    #[arg(long, value_name = "SUBSTR", help = "Window title substring")]
    title: Option<String>,
    #[arg(long, help = "Print the saved frame as JSON")]
    json: bool,
}

#[cfg(windows)]
#[derive(Args)]
struct WatchArgs {
    #[arg(long, value_name = "DIR", help = "Output directory")]
    out: Option<std::path::PathBuf>,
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
        value_name = "F",
        default_value_t = 0.02,
        allow_negative_numbers = true,
        help = "Amount of change that starts a new scene"
    )]
    change: f32,
    // 背景のアニメーションも変化量に含まれるため、静止判定には背景の微小な変化を許容する閾値を使う。
    #[arg(
        long,
        value_name = "F",
        default_value_t = 0.012,
        allow_negative_numbers = true,
        help = "Amount of change that still counts as standing still"
    )]
    stable: f32,
    #[arg(
        long,
        value_name = "N",
        default_value_t = 3,
        help = "Number of still frames that settle a scene"
    )]
    stable_frames: u32,
    #[arg(
        long,
        value_name = "MS",
        default_value_t = 3000,
        help = "Longest gap in milliseconds between two saved frames"
    )]
    max_gap_ms: u64,
    #[arg(long, value_name = "N", help = "Stop after saving this many frames")]
    max: Option<u64>,
}

#[cfg(windows)]
fn win_main() -> Result<(), String> {
    let dirs = cardsim_vision::data_dirs()?;
    match Cli::parse().command {
        Command::Snap(args) => run_snap(args, &dirs),
        Command::Watch(args) => run_watch(args, &dirs),
        Command::ListWindows => {
            run_list_windows();
            Ok(())
        }
    }
}

#[cfg(windows)]
fn normalize_path(path: &std::path::Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[cfg(windows)]
fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(windows)]
fn save_png(path: &std::path::Path, rgba: &[u8], width: u32, height: u32) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create directory '{}': {e}", parent.display()))?;
    }
    image::save_buffer_with_format(
        path,
        rgba,
        width,
        height,
        image::ColorType::Rgba8,
        image::ImageFormat::Png,
    )
    .map_err(|e| format!("failed to write PNG '{}': {e}", path.display()))
}

#[cfg(windows)]
fn run_list_windows() {
    for w in cardsim_eye::capture::list_windows() {
        let stem = if w.process_stem.is_empty() {
            "-"
        } else {
            &w.process_stem
        };
        println!("{} {} {}x{} {}", w.pid, stem, w.width, w.height, w.title);
    }
}

#[cfg(windows)]
fn run_snap(args: SnapArgs, dirs: &cardsim_vision::DataDirs) -> Result<(), String> {
    let SnapArgs {
        out: out_dir,
        process,
        title,
        json,
    } = args;
    let out_dir = out_dir.unwrap_or_else(|| dirs.eye_snaps());

    let hwnd =
        cardsim_eye::capture::find_window(&process, title.as_deref()).ok_or_else(
            || match &title {
                Some(t) => format!("window not found (process='{process}', title contains '{t}')"),
                None => format!("window not found (process='{process}')"),
            },
        )?;

    let frame = cardsim_eye::capture::grab(hwnd).map_err(|error| error.message())?;
    let (file_ts, iso_ts) = cardsim_vision::timefmt::now_pair();
    std::fs::create_dir_all(&out_dir)
        .map_err(|e| format!("failed to create directory '{}': {e}", out_dir.display()))?;
    let png_path = out_dir.join(format!("{file_ts}.png"));
    save_png(&png_path, &frame.rgba, frame.width, frame.height)?;

    let path_str = normalize_path(&png_path);
    if json {
        println!(
            "{{\"path\":\"{}\",\"width\":{},\"height\":{},\"time\":\"{}\"}}",
            json_escape(&path_str),
            frame.width,
            frame.height,
            json_escape(&iso_ts)
        );
    } else {
        println!("{path_str}");
    }
    Ok(())
}

#[cfg(windows)]
struct SaveJob {
    png_path: std::path::PathBuf,
    index_path: std::path::PathBuf,
    path_str: String,
    time_iso: String,
    width: u32,
    height: u32,
    reason: cardsim_vision::detect::SaveReason,
    rgba: Vec<u8>,
}

/// 保存した1枚の行を `output` に書く。
///
/// 書き出しの相手が閉じていたら誤りを返す（`println!` のように panic しない）。
#[cfg(windows)]
fn write_saved<W: std::io::Write>(
    output: &mut W,
    path: &str,
    width: u32,
    height: u32,
) -> Result<(), String> {
    writeln!(output, "saved {path} ({width}x{height})")
        .and_then(|()| output.flush())
        .map_err(|error| format!("failed to write the saved line: {error}"))
}

#[cfg(windows)]
fn run_watch(args: WatchArgs, dirs: &cardsim_vision::DataDirs) -> Result<(), String> {
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, mpsc};
    use std::time::{Duration, Instant};

    let WatchArgs {
        out: out_dir,
        process,
        title,
        interval_ms,
        change: change_threshold,
        stable: stable_threshold,
        stable_frames,
        max_gap_ms,
        max: max_saved,
    } = args;
    cardsim_eye::capture::lower_thread_priority();

    if max_saved == Some(0) {
        return Ok(());
    }

    let session_dir = out_dir.unwrap_or_else(|| {
        let ts = cardsim_vision::timefmt::file_timestamp();
        dirs.eye_sessions().join(ts)
    });
    std::fs::create_dir_all(&session_dir).map_err(|e| {
        format!(
            "failed to create directory '{}': {e}",
            session_dir.display()
        )
    })?;
    let index_path = session_dir.join("index.jsonl");

    let (tx, rx) = mpsc::channel::<SaveJob>();
    // 書き出しの相手が閉じた印。撮る側は次の回で止まる（`serve` と同じく、書き出しの誤りで終わる）。
    let closed = Arc::new(AtomicBool::new(false));
    let writer_closed = closed.clone();
    let writer = std::thread::spawn(move || -> Result<(), String> {
        let mut output = std::io::stdout();
        while let Ok(job) = rx.recv() {
            if let Err(e) = save_png(&job.png_path, &job.rgba, job.width, job.height) {
                eprintln!("error: {e}");
                continue;
            }
            let line = format!(
                "{{\"time\":\"{}\",\"path\":\"{}\",\"width\":{},\"height\":{},\"reason\":\"{}\"}}\n",
                json_escape(&job.time_iso),
                json_escape(&job.path_str),
                job.width,
                job.height,
                job.reason.name()
            );
            match std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&job.index_path)
                .and_then(|mut f| f.write_all(line.as_bytes()))
            {
                Ok(()) => {
                    if let Err(error) =
                        write_saved(&mut output, &job.path_str, job.width, job.height)
                    {
                        writer_closed.store(true, Ordering::Release);
                        return Err(error);
                    }
                }
                Err(e) => {
                    eprintln!(
                        "error: failed to append to '{}': {e}",
                        job.index_path.display()
                    );
                }
            }
        }
        Ok(())
    });

    let mut detector = cardsim_vision::detect::ChangeDetector::new(
        change_threshold,
        stable_threshold,
        stable_frames,
        max_gap_ms,
    );
    let interval = Duration::from_millis(interval_ms);
    let started = Instant::now();
    let mut current_hwnd = None;
    let mut saved_count: u64 = 0;

    loop {
        if closed.load(Ordering::Acquire) {
            break;
        }
        if current_hwnd.is_none() {
            current_hwnd = cardsim_eye::capture::find_window(&process, title.as_deref());
            if current_hwnd.is_none() {
                eprintln!("window not found (process='{process}'), retrying in 2s...");
                std::thread::sleep(Duration::from_secs(2));
                continue;
            }
        }

        let tick_start = Instant::now();
        let hwnd = current_hwnd.unwrap();
        match cardsim_eye::capture::grab(hwnd) {
            Ok(frame) => {
                let th = cardsim_vision::detect::thumb(&frame.rgba, frame.width, frame.height);
                let now_ms = started.elapsed().as_millis() as u64;
                if let Some(reason) = detector.push(th, now_ms) {
                    let (file_ts, time_iso) = cardsim_vision::timefmt::now_pair();
                    let png_path = session_dir.join(format!("{file_ts}.png"));
                    let path_str = normalize_path(&png_path);
                    let job = SaveJob {
                        png_path,
                        index_path: index_path.clone(),
                        path_str,
                        time_iso,
                        width: frame.width,
                        height: frame.height,
                        reason,
                        rgba: frame.rgba,
                    };
                    if tx.send(job).is_err() {
                        break;
                    }
                    saved_count += 1;
                    if let Some(limit) = max_saved
                        && saved_count >= limit
                    {
                        break;
                    }
                }
            }
            Err(err) => {
                eprintln!("window lost ({err}), searching again in 2s...");
                current_hwnd = None;
                std::thread::sleep(Duration::from_secs(2));
                continue;
            }
        }

        let elapsed = tick_start.elapsed();
        if elapsed < interval {
            std::thread::sleep(interval.checked_sub(elapsed).unwrap());
        }
    }

    drop(tx);
    writer
        .join()
        .map_err(|_| "the save thread panicked".to_string())??;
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

    /// 書き出しの相手が閉じていたら、panic せず誤りで終わる。
    #[test]
    fn writing_a_saved_line_to_a_closed_output_is_an_error() {
        struct Closed;
        impl std::io::Write for Closed {
            fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("the pipe is closed"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut output = Closed;
        let error = write_saved(&mut output, "frame.png", 640, 480)
            .expect_err("a closed output is an error");
        assert!(error.contains("closed"), "{error}");
    }
}
