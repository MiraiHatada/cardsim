#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the command line entry point prints its output"
)]

#[cfg(not(windows))]
fn main() {
    eprintln!("error: the eye example is only supported on Windows");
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
    name = "eye",
    about = "Reads the screen of the game: builds the reference indexes and reads a saved frame"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[cfg(windows)]
#[derive(Subcommand)]
enum Command {
    #[command(about = "Build the art index of the card images")]
    Index(IndexArgs),
    #[command(about = "Detect the board frames in a frame and print the coordinates")]
    BoardDetect(BoardDetectArgs),
    #[command(about = "Build the index of synthesized board templates from the official images")]
    BoardIndex(BoardIndexArgs),
    #[command(about = "Read the hand, the board and the numbers of a frame")]
    Read(ReadArgs),
}

#[cfg(windows)]
#[derive(Args)]
struct IndexArgs {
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
        help = "Output index path (default: cache/eye/index.bin under the data root)"
    )]
    out: Option<std::path::PathBuf>,
}

#[cfg(windows)]
#[derive(Args)]
struct BoardDetectArgs {
    #[arg(value_name = "png", help = "Frame to read (PNG)")]
    png: std::path::PathBuf,
    #[arg(
        long,
        value_name = "overlay.png",
        help = "Also save an image with the detected frames drawn on it"
    )]
    out: Option<std::path::PathBuf>,
    #[arg(long, help = "Print the coordinates as JSON")]
    json: bool,
}

#[cfg(windows)]
#[derive(Args)]
struct BoardIndexArgs {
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
        help = "Output index path (default: cache/eye/board.bin under the data root)"
    )]
    out: Option<std::path::PathBuf>,
    #[arg(long, value_name = "LIST", value_delimiter = ',', allow_hyphen_values = true, value_parser = parse_scale, action = clap::ArgAction::Set, overrides_with = "scales", help = "Comma-separated scales of the templates (default: the built-in list)")]
    scales: Option<Vec<f32>>,
    #[arg(long, value_name = "LIST", value_delimiter = ';', allow_hyphen_values = true, value_parser = parse_center, action = clap::ArgAction::Set, overrides_with = "centers", help = "Centers of the templates as x,y pairs separated by ';' (default: the built-in list)")]
    centers: Option<Vec<(f32, f32)>>,
    // 絵の外周の1セル分には枠や光が混ざるため、既定では除く。
    #[arg(long, value_name = "MASK", value_parser = cardsim_vision::board::Mask::parse, help = "Mask of the template pictures: full, rim, rect:0.12 or ellipse:0.60 (default: rect:0.12)")]
    mask: Option<cardsim_vision::board::Mask>,
    #[arg(long, help = "Include every card, not only the candidates")]
    all: bool,
}

#[cfg(windows)]
#[derive(Args)]
struct ReadArgs {
    #[arg(value_name = "png", help = "Frame to read (PNG)")]
    png: std::path::PathBuf,
    #[arg(
        long,
        value_name = "PATH",
        help = "Digit templates (default: recognition/digits.bin under the data root)"
    )]
    digits: Option<std::path::PathBuf>,
    #[arg(
        long,
        value_name = "PATH",
        help = "Card catalog path (default: fetched/cards.json under the data root; if missing, hand is skipped)"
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
        help = "Narrow candidate card names to the cards of a .damo deck plus tokens"
    )]
    deck: Option<std::path::PathBuf>,
    #[arg(long, value_name = "CLASS", value_parser = cardsim_vision::art::parse_class, help = "Narrow candidate cards to class plus neutral tokens (canonical: neutral, forest, sword, rune, dragon, abyss, haven, portal)")]
    class: Option<cardsim_core::Class>,
    #[arg(
        long,
        value_name = "PATH",
        help = "Art index path (default: cache/eye/index.bin under the data root; if exists, enables art fusion)"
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
        value_name = "F",
        allow_negative_numbers = true,
        help = "Gate of the board matching (default: 23.0)"
    )]
    board_gate: Option<f32>,
    #[arg(long, help = "Skip hand reading")]
    no_hand: bool,
    #[arg(long, help = "Skip board reading")]
    no_board: bool,
    #[arg(long, help = "Skip the NCC matching")]
    no_ncc: bool,
}

/// `--scales` の1項目。前後の空白は捨てる。
#[cfg(windows)]
fn parse_scale(raw: &str) -> Result<f32, String> {
    raw.trim()
        .parse::<f32>()
        .map_err(|e| format!("invalid --scales value '{raw}': {e}"))
}

/// `x,y` の1組（`--centers` は `;` で区切る）。
#[cfg(windows)]
fn parse_center(raw: &str) -> Result<(f32, f32), String> {
    let mut it = raw.split(',');
    let mut next = || {
        it.next()
            .ok_or_else(|| format!("bad --centers value '{raw}'"))?
            .trim()
            .parse::<f32>()
            .map_err(|e| format!("invalid --centers value '{raw}': {e}"))
    };
    let x = next()?;
    let y = next()?;
    if it.next().is_some() {
        return Err(format!("bad --centers value '{raw}'"));
    }
    Ok((x, y))
}
#[cfg(windows)]
fn win_main() -> Result<(), String> {
    let dirs = cardsim_files::DataDirs::from_env(None)?;
    match Cli::parse().command {
        Command::Index(args) => run_index(args, &dirs),
        Command::BoardDetect(args) => run_board_detect(args),
        Command::BoardIndex(args) => run_board_index(args, &dirs),
        Command::Read(args) => run_read(args, &dirs),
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
fn run_index(args: IndexArgs, dirs: &cardsim_files::DataDirs) -> Result<(), String> {
    let IndexArgs {
        cards: cards_path,
        images: images_path,
        out: out_path,
    } = args;
    let cards_path = cards_path.unwrap_or_else(|| dirs.cards_json(cardsim_data::DataLang::Ja));
    let images_path = images_path.unwrap_or_else(|| dirs.images());
    let out_path = out_path.unwrap_or_else(|| dirs.eye_index());
    if !cards_path.exists() {
        return Err(format!("card catalog '{}' not found", cards_path.display()));
    }
    if !images_path.exists() {
        return Err(format!(
            "images directory '{}' not found",
            images_path.display()
        ));
    }

    let catalog = cardsim_vision::reader::open_catalog(
        &cards_path,
        dirs.catalog_dir(),
        &mut std::io::stderr(),
    )?;

    let t0 = std::time::Instant::now();
    let index = cardsim_vision::art::ArtIndex::build(&catalog, &images_path)?;
    index
        .save(&out_path)
        .map_err(|e| format!("failed to save index to '{}': {e}", out_path.display()))?;
    let elapsed = t0.elapsed();

    println!(
        "saved {} entries to {} (used {}, missing {}) in {:.2}s",
        index.entries.len(),
        out_path.display(),
        index.used,
        index.missing,
        elapsed.as_secs_f64()
    );
    Ok(())
}

/// フレーム内の盤面の枠を検出し、座標をJSONで出力する。
/// `--out` があれば検出枠を重ねた画像も保存する。
#[cfg(windows)]
fn run_board_detect(args: BoardDetectArgs) -> Result<(), String> {
    let BoardDetectArgs {
        png: png_path,
        out,
        json,
    } = args;
    let frame = image::open(&png_path)
        .map_err(|e| format!("failed to open image '{}': {e}", png_path.display()))?
        .into_rgba8();
    let cardsim_vision::board::BoardScan {
        slots,
        amulets,
        attacks,
        healths,
    } = cardsim_vision::board::scan_board(&frame);

    let body: Vec<String> = slots
        .iter()
        .map(|s| {
            format!(
                "{{\"side\":\"{}\",\"index\":{},\"rect\":[{:.1},{:.1},{:.1},{:.1}],\"attack\":[{:.1},{:.1}],\"health\":[{:.1},{:.1}]}}",
                s.side.name(),
                s.index,
                s.rect.x0,
                s.rect.y0,
                s.rect.x1,
                s.rect.y1,
                s.attack.cx,
                s.attack.cy,
                s.health.cx,
                s.health.cy
            )
        })
        .collect();
    let amulet_body: Vec<String> = amulets
        .iter()
        .map(|a| {
            format!(
                "{{\"side\":\"{}\",\"index\":{},\"rect\":[{:.1},{:.1},{:.1},{:.1}]}}",
                a.side.name(),
                a.index,
                a.rect.x0,
                a.rect.y0,
                a.rect.x1,
                a.rect.y1
            )
        })
        .collect();
    let doc = format!(
        "{{\"path\":\"{}\",\"width\":{},\"height\":{},\"slots\":[{}],\"amulets\":[{}],\"stat_badges\":{{\"attack\":[{}],\"health\":[{}]}}}}",
        json_escape(&normalize_path(&png_path)),
        frame.width(),
        frame.height(),
        body.join(","),
        amulet_body.join(","),
        stat_badge_json(&attacks),
        stat_badge_json(&healths),
    );
    if json {
        println!("{doc}");
    } else {
        println!(
            "{}: {} slots (me {}, enemy {})",
            normalize_path(&png_path),
            slots.len(),
            slots
                .iter()
                .filter(|s| s.side == cardsim_vision::board::Side::Me)
                .count(),
            slots
                .iter()
                .filter(|s| s.side == cardsim_vision::board::Side::Enemy)
                .count()
        );
        for s in &slots {
            println!(
                "  {} #{} rect [{:.0},{:.0}]-[{:.0},{:.0}] ({:.0}x{:.0})",
                s.side.name(),
                s.index,
                s.rect.x0,
                s.rect.y0,
                s.rect.x1,
                s.rect.y1,
                s.rect.width(),
                s.rect.height()
            );
        }
        println!("  {} amulets", amulets.len());
        for a in &amulets {
            println!(
                "  amulet {} #{} rect [{:.0},{:.0}]-[{:.0},{:.0}]",
                a.side.name(),
                a.index,
                a.rect.x0,
                a.rect.y0,
                a.rect.x1,
                a.rect.y1
            );
        }
    }
    if let Some(out) = out {
        let img = cardsim_vision::board::overlay(&frame, &slots);
        save_png(&out, img.as_raw(), img.width(), img.height())?;
        println!("saved {}", normalize_path(&out));
    }
    Ok(())
}

/// 攻撃力と体力のバッジの位置と大きさを `[cx, cy, w, h]` のJSONの配列にする。
#[cfg(windows)]
fn stat_badge_json(stat_badges: &[cardsim_vision::board::StatBadge]) -> String {
    stat_badges
        .iter()
        .map(|b| format!("[{:.1},{:.1},{:.1},{:.1}]", b.cx, b.cy, b.w, b.h))
        .collect::<Vec<_>>()
        .join(",")
}

/// 公式の画像から、合成した盤面の見本の索引を作る（決定的）。
#[cfg(windows)]
fn run_board_index(args: BoardIndexArgs, dirs: &cardsim_files::DataDirs) -> Result<(), String> {
    let BoardIndexArgs {
        cards: cards_path,
        images: images_path,
        out: out_path,
        scales,
        centers,
        mask,
        all: include_all,
    } = args;
    let cards_path = cards_path.unwrap_or_else(|| dirs.cards_json(cardsim_data::DataLang::Ja));
    let images_path = images_path.unwrap_or_else(|| dirs.images());
    let out_path = out_path.unwrap_or_else(|| dirs.eye_board());
    let scales = scales.unwrap_or_else(|| cardsim_vision::board::DEFAULT_LOOK_SCALES.to_vec());
    let centers = centers.unwrap_or_else(|| cardsim_vision::board::DEFAULT_LOOK_CENTERS.to_vec());
    let mask = mask.unwrap_or(cardsim_vision::board::DEFAULT_LOOK_MASK);
    if !cards_path.exists() {
        return Err(format!("card catalog '{}' not found", cards_path.display()));
    }
    if !images_path.exists() {
        return Err(format!(
            "images directory '{}' not found",
            images_path.display()
        ));
    }
    let catalog = cardsim_vision::reader::open_catalog(
        &cards_path,
        dirs.catalog_dir(),
        &mut std::io::stderr(),
    )?;

    let t0 = std::time::Instant::now();
    let index = cardsim_vision::board::BoardIndex::build(
        &catalog,
        &images_path,
        &scales,
        &centers,
        mask,
        include_all,
    );
    index
        .save(&out_path)
        .map_err(|e| format!("failed to save index to '{}': {e}", out_path.display()))?;
    let bytes = std::fs::read(&out_path)
        .map_err(|e| format!("failed to read back '{}': {e}", out_path.display()))?;
    // ビルド間の比較用フィンガープリントとしてFNV-1aを使う。暗号学的な用途には使わない。
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in &bytes {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    println!(
        "saved {} templates ({} specs: {}, mask {}, candidates {}) to {} in {:.2}s; {} bytes, fnv1a64 {:016x}",
        index.templates.len(),
        index.specs.len(),
        index
            .specs
            .iter()
            .map(cardsim_vision::board::LookSpec::label)
            .collect::<Vec<_>>()
            .join(", "),
        index.mask.name(),
        if include_all {
            "all cards"
        } else {
            "rotation+tokens"
        },
        out_path.display(),
        t0.elapsed().as_secs_f64(),
        bytes.len(),
        hash
    );
    Ok(())
}

#[cfg(windows)]
fn run_read(args: ReadArgs, dirs: &cardsim_files::DataDirs) -> Result<(), String> {
    let ReadArgs {
        png: png_path,
        digits,
        cards,
        images,
        deck,
        class,
        index,
        board_index,
        board_gate,
        no_hand,
        no_board,
        no_ncc,
    } = args;
    let image = image::open(&png_path)
        .map_err(|e| format!("failed to open image '{}': {e}", png_path.display()))?
        .into_rgba8();
    let (width, height) = image.dimensions();
    let frame = cardsim_vision::serve::Frame {
        width,
        height,
        rgba: image.into_raw(),
        time_ms: 0,
    };
    // 明示された索引が無ければエラーにする。
    // 既定（データディレクトリの索引）が無いときだけ、索引なしで読む。
    let index = cardsim_vision::art::choose_index(index.as_deref(), &dirs.eye_index())?;
    let built = cardsim_vision::reader::ReaderConfig {
        cards,
        images,
        index,
        board_index,
        digits,
        board_gate,
        deck,
        class,
        no_hand,
        no_board,
        no_ncc,
        // 計測と枠の測定値は、開発のときに環境変数で頼む。
        timing: std::env::var_os("CARDSIM_EYE_TIMING").is_some(),
        overlay: std::env::var_os("CARDSIM_EYE_OVERLAY").is_some(),
    }
    .build(dirs, Box::new(std::io::stderr()));
    // `read` は成果物の誤りで終える（`serve` は `missing_artifacts` にして読みを続ける）。
    if let Some(error) = built.error {
        return Err(error);
    }
    let mut reader = built.reader;
    let reading = cardsim_vision::serve::Reader::read(&mut *reader, &frame)?;
    let line = cardsim_nerve::write_event(
        cardsim_nerve::Envelope { seq: 0, time_ms: 0 },
        &cardsim_nerve::Event::Reading(reading),
    );
    print!("{line}");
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

    /// 一時のデータディレクトリ。
    fn temporary_data_dir(name: &str) -> (std::path::PathBuf, cardsim_files::DataDirs) {
        let root = std::env::temp_dir().join(format!(
            "cardsim-eye-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        std::fs::create_dir_all(&root).expect("the temporary directory");
        let dirs = cardsim_files::DataDirs::new(&root);
        (root, dirs)
    }

    /// 最小のカード一覧（1枚）。
    const CARDS_JSON: &str = r#"{
        "card_details": {
            "10921110": {
                "common": {
                    "card_id": 10921110,
                    "name": "Test Card",
                    "class": 2,
                    "type": 1,
                    "cost": 1,
                    "atk": 1,
                    "life": 1,
                    "tribes": [],
                    "is_token": false,
                    "is_include_rotation": true,
                    "skill_text": "",
                    "card_image_hash": "test-card",
                    "card_set_id": 10009
                },
                "evo": []
            }
        },
        "tribe_names": {}
    }"#;

    /// 目録と、絵の索引と数字の見本を置いたデータディレクトリ。欠けていない成果物の基準になる。
    fn data_dir_with_artifacts(name: &str) -> (std::path::PathBuf, cardsim_files::DataDirs) {
        let (root, dirs) = temporary_data_dir(name);
        let cards_path = root.join("cards.json");
        std::fs::write(&cards_path, CARDS_JSON).expect("the test card catalog");
        let catalog = cardsim_vision::reader::open_catalog(
            &cards_path,
            dirs.catalog_dir(),
            &mut std::io::sink(),
        )
        .expect("the test catalog opens");
        let images = root.join("images");
        std::fs::create_dir_all(&images).expect("the image directory");
        image::RgbaImage::from_pixel(4, 4, image::Rgba([200, 100, 50, 255]))
            .save(images.join("test-card.png"))
            .expect("the card image");
        cardsim_vision::art::ArtIndex::build(&catalog, &images)
            .expect("the test catalog has its image")
            .save(&dirs.eye_index())
            .expect("the art index is saved");
        let digits = cardsim_vision::glyph::Digits {
            samples: vec![cardsim_vision::glyph::Sample {
                font: cardsim_vision::glyph::Font::Serif,
                class: 0,
                feat: vec![0.0; cardsim_vision::glyph::FEAT_LEN],
            }],
        };
        std::fs::create_dir_all(dirs.recognition()).expect("the recognition directory");
        std::fs::write(dirs.recognition().join("digits.bin"), digits.to_bytes())
            .expect("the digit templates");
        (root, dirs)
    }

    /// 成果物を何も指定しない組み立て。数字の見本もデータディレクトリの既定を使う。
    fn plain_args(root: &std::path::Path) -> cardsim_vision::reader::ReaderConfig {
        cardsim_vision::reader::ReaderConfig {
            cards: Some(root.join("cards.json")),
            images: None,
            index: None,
            board_index: None,
            digits: None,
            board_gate: None,
            deck: None,
            class: None,
            no_hand: false,
            no_board: true,
            no_ncc: true,
            timing: false,
            overlay: false,
        }
    }

    /// 2x2 の PNG。
    fn test_png(root: &std::path::Path) -> std::path::PathBuf {
        let png = root.join("frame.png");
        image::RgbaImage::from_pixel(2, 2, image::Rgba([10, 20, 30, 255]))
            .save(&png)
            .expect("the frame is saved");
        png
    }

    /// 1枚を読むフレーム。HUDの探索の大きさが0にならない、画面と同じ縦横比にする。
    fn test_frame() -> cardsim_vision::serve::Frame {
        let image = image::RgbaImage::from_pixel(1920, 1080, image::Rgba([10, 20, 30, 255]));
        let (width, height) = image.dimensions();
        cardsim_vision::serve::Frame {
            width,
            height,
            rgba: image.into_raw(),
            time_ms: 0,
        }
    }

    /// 目録が無ければ `serve` は `catalog` を出し、`read` は手札を飛ばして読み続ける。
    #[test]
    fn a_missing_catalog_is_named_for_serve_and_read_continues() {
        let (root, dirs) = data_dir_with_artifacts("no-catalog");
        std::fs::remove_file(root.join("cards.json")).expect("the catalog is removed");

        let built = plain_args(&root).build(&dirs, Box::new(std::io::sink()));
        assert_eq!(
            cardsim_vision::serve::Reader::missing_artifacts(&*built.reader),
            vec![cardsim_nerve::Artifact::Catalog]
        );
        // 目録が無いだけなら `read` は終えない（手札を飛ばし、盤面も無ければ読む）。
        assert!(built.error.is_none(), "{:?}", built.error);
        let mut reader = built.reader;
        let reading = cardsim_vision::serve::Reader::read(&mut *reader, &test_frame())
            .expect("read continues without the catalog");
        assert!(reading.hand.is_none(), "{:?}", reading.hand);
        std::fs::remove_dir_all(&root).expect("the temporary directory is removed");
    }

    /// 既定の置き場に数字の見本が無ければ `serve` は `digits` を出し、読みは数字を読まずに続ける。
    #[test]
    fn a_missing_digit_file_is_named_for_serve_and_read_continues() {
        let (root, dirs) = data_dir_with_artifacts("no-digits");
        std::fs::remove_file(dirs.recognition().join("digits.bin"))
            .expect("the digits are removed");

        let mut args = plain_args(&root);
        args.no_hand = true;
        let built = args.build(&dirs, Box::new(std::io::sink()));
        assert_eq!(
            cardsim_vision::serve::Reader::missing_artifacts(&*built.reader),
            vec![cardsim_nerve::Artifact::Digits]
        );
        assert!(built.error.is_none(), "{:?}", built.error);
        // 数字を読めないので、HUDの値は null のまま。
        let mut reader = built.reader;
        let reading = cardsim_vision::serve::Reader::read(&mut *reader, &test_frame())
            .expect("read continues without the digits");
        assert_eq!(reading.hud, cardsim_nerve::Hud::default());

        let result = run_read(
            ReadArgs {
                png: test_png(&root),
                digits: None,
                cards: Some(root.join("cards.json")),
                images: None,
                deck: None,
                class: None,
                index: None,
                board_index: None,
                board_gate: None,
                no_hand: true,
                no_board: true,
                no_ncc: true,
            },
            &dirs,
        );
        result.expect("read continues without the digits");
        std::fs::remove_dir_all(&root).expect("the temporary directory is removed");
    }

    /// 絵の索引が壊れていれば `serve` は `index` を出し、`read` はエラーで終える。
    #[test]
    fn a_broken_art_index_is_named_for_serve_and_ends_read() {
        let (root, dirs) = data_dir_with_artifacts("broken-index");
        std::fs::write(dirs.eye_index(), b"not an index").expect("the broken art index");

        let built = plain_args(&root).build(&dirs, Box::new(std::io::sink()));
        assert_eq!(
            cardsim_vision::serve::Reader::missing_artifacts(&*built.reader),
            vec![cardsim_nerve::Artifact::Index]
        );
        assert!(built.error.is_some());
        std::fs::remove_dir_all(&root).expect("the temporary directory is removed");
    }

    /// 盤面の索引が壊れていれば `serve` は `index` を出し、`read` はエラーで終える。
    #[test]
    fn a_broken_board_index_is_named_for_serve_and_ends_read() {
        let (root, dirs) = data_dir_with_artifacts("broken-board");
        let board_index = root.join("board.bin");
        std::fs::write(&board_index, b"not an index").expect("the broken board index");

        let mut args = plain_args(&root);
        args.board_index = Some(board_index);
        args.no_board = false;
        let built = args.build(&dirs, Box::new(std::io::sink()));
        assert_eq!(
            cardsim_vision::serve::Reader::missing_artifacts(&*built.reader),
            vec![cardsim_nerve::Artifact::Index]
        );
        assert!(built.error.is_some());
        std::fs::remove_dir_all(&root).expect("the temporary directory is removed");
    }

    /// 有るがファイルでない成果物は、`read` のエラーになる（`is_file` で「無い」にしない）。
    #[test]
    fn a_directory_in_place_of_an_artifact_ends_read() {
        let (root, dirs) = data_dir_with_artifacts("directory-artifact");
        let png = test_png(&root);

        // 目録の場所がディレクトリ。
        std::fs::remove_file(root.join("cards.json")).expect("the catalog is removed");
        std::fs::create_dir(root.join("cards.json"))
            .expect("the directory in place of the catalog");
        let result = run_read(
            ReadArgs {
                png: png.clone(),
                digits: None,
                cards: Some(root.join("cards.json")),
                images: None,
                deck: None,
                class: None,
                index: None,
                board_index: None,
                board_gate: None,
                no_hand: false,
                no_board: true,
                no_ncc: true,
            },
            &dirs,
        );
        let error = result.expect_err("a directory in place of the catalog");
        assert!(error.contains("catalog"), "{error}");
        let built = plain_args(&root).build(&dirs, Box::new(std::io::sink()));
        assert_eq!(
            cardsim_vision::serve::Reader::missing_artifacts(&*built.reader),
            vec![cardsim_nerve::Artifact::Catalog]
        );
        assert!(built.error.is_some());

        // 目録は戻してから、盤面の索引の場所をディレクトリにする。
        std::fs::remove_dir(root.join("cards.json")).expect("the directory is removed");
        std::fs::write(root.join("cards.json"), CARDS_JSON).expect("the card catalog");
        let board_dir = root.join("board-index");
        std::fs::create_dir(&board_dir).expect("the directory in place of the board index");

        // 盤面の索引の場所がディレクトリ。
        let result = run_read(
            ReadArgs {
                png,
                digits: None,
                cards: Some(root.join("cards.json")),
                images: None,
                deck: None,
                class: None,
                index: None,
                board_index: Some(board_dir),
                board_gate: None,
                no_hand: false,
                no_board: false,
                no_ncc: true,
            },
            &dirs,
        );
        let error = result.expect_err("a directory in place of the board index");
        assert!(
            error.contains("magic") || error.contains("board"),
            "{error}"
        );
        std::fs::remove_dir_all(&root).expect("the temporary directory is removed");
    }
    /// カンマ区切りの各項目は前後の空白を捨てる（手で書いた値の解析）。
    #[test]
    fn comma_separated_items_are_trimmed() {
        let cli = Cli::try_parse_from([
            "eye",
            "board-index",
            "--cards",
            "no-such-cards.json",
            "--scales",
            "0.3, 0.4 ,0.5",
        ])
        .expect("the scales with spaces");
        let Command::BoardIndex(args) = cli.command else {
            panic!("expected board-index");
        };
        assert_eq!(args.scales, Some(vec![0.3, 0.4, 0.5]));
    }

    /// `--centers` の1組は `x,y` の2つ。要素が不足・過剰な組は断り、正しい組は読む（手で書いた値の解析）。
    #[test]
    fn centers_need_two_numbers() {
        for centers in ["0.5", "0.5,0.5,0.5"] {
            let error = Cli::try_parse_from(["eye", "board-index", "--centers", centers])
                .err()
                .expect(centers);
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::ValueValidation,
                "{centers}"
            );
        }
        let cli = Cli::try_parse_from([
            "eye",
            "board-index",
            "--cards",
            "no-such-cards.json",
            "--centers",
            "0.5,0.5;0.4,0.6",
            "--scales",
            "0.3,0.4",
        ])
        .expect("the valid centers");
        let Command::BoardIndex(args) = cli.command else {
            panic!("expected board-index");
        };
        assert_eq!(args.centers, Some(vec![(0.5, 0.5), (0.4, 0.6)]));
    }

    /// `--scales` の1項目は数（手で書いた値の解析）。読めない値は断る。
    #[test]
    fn a_scale_that_is_not_a_number_is_an_error() {
        let error = Cli::try_parse_from(["eye", "board-index", "--scales", "a,b"])
            .err()
            .expect("a scale that is not a number");
        assert_eq!(error.kind(), clap::error::ErrorKind::ValueValidation);
    }
}
