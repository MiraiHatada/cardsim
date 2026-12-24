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

/// 実行ファイルに埋め込む数字の見本（`assets/recognition/digits.bin`）。
#[cfg(windows)]
const EMBEDDED_DIGITS: &[u8] = include_bytes!("../../../assets/recognition/digits.bin");

/// 実行ファイルに埋め込む目印の見本（`assets/recognition/marks.bin`）。
#[cfg(windows)]
const EMBEDDED_MARKS: &[u8] = include_bytes!("../../../assets/recognition/marks.bin");

/// 実行ファイルに埋め込む盤面の並びの重み（`assets/recognition/board.bin`）。
#[cfg(windows)]
const EMBEDDED_BOARD: &[u8] = include_bytes!("../../../assets/recognition/board.bin");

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
    #[command(about = "Build the gallery of SIFT features of the official card art")]
    Gallery(GalleryArgs),
    #[command(about = "Print how each board card of frames matches the gallery")]
    Identify(IdentifyArgs),
    #[command(about = "Read the hand, the board and the numbers of frames")]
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
struct GalleryArgs {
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
        help = "Output path (default: cache/eye/gallery.bin under the data root)"
    )]
    out: Option<std::path::PathBuf>,
    #[arg(
        long,
        value_name = "IDS",
        value_delimiter = ',',
        help = "Comma-separated card ids to leave out (to check how an unknown card is answered)"
    )]
    without: Vec<u32>,
}

#[cfg(windows)]
#[derive(Args)]
struct IdentifyArgs {
    #[arg(
        value_name = "png",
        required_unless_present = "list",
        help = "Frames to match (PNG)"
    )]
    png: Vec<std::path::PathBuf>,
    #[arg(
        long,
        value_name = "PATH",
        conflicts_with = "png",
        help = "File listing the frames to match, one path per line"
    )]
    list: Option<std::path::PathBuf>,
    #[arg(
        long,
        value_name = "PATH",
        help = "Gallery path (default: cache/eye/gallery.bin under the data root)"
    )]
    gallery: Option<std::path::PathBuf>,
}

#[cfg(windows)]
#[derive(Args)]
struct ReadArgs {
    #[arg(
        value_name = "png",
        required_unless_present = "list",
        help = "Frames to read (PNG); one reading line is printed for each, in order"
    )]
    png: Vec<std::path::PathBuf>,
    #[arg(
        long,
        value_name = "PATH",
        conflicts_with = "png",
        help = "File listing the frames to read, one path per line"
    )]
    list: Option<std::path::PathBuf>,
    #[arg(
        long,
        value_name = "PATH",
        help = "Digit samples file (default: the samples embedded in the executable)"
    )]
    digits: Option<std::path::PathBuf>,
    #[arg(
        long,
        value_name = "PATH",
        help = "Board model file (default: the model embedded in the executable)"
    )]
    board_model: Option<std::path::PathBuf>,
    #[arg(
        long,
        value_name = "PATH",
        help = "Card catalog path (default: fetched/cards.json under the data root; if missing, hand is skipped)"
    )]
    cards: Option<std::path::PathBuf>,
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
        help = "Card gallery path (default: cache/eye/gallery.bin under the data root)"
    )]
    gallery: Option<std::path::PathBuf>,
    #[arg(long, help = "Skip hand reading")]
    no_hand: bool,
    #[arg(long, help = "Skip board reading")]
    no_board: bool,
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
    let dirs = cardsim_files::DataDirs::from_env(None)?;
    match Cli::parse().command {
        Command::Index(args) => run_index(args, &dirs),
        Command::Gallery(args) => run_gallery(args, &dirs),
        Command::Identify(args) => run_identify(args, &dirs),
        Command::Read(args) => run_read(args, &dirs),
    }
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
    let table = cardsim_cards::card_id_table();
    let index = cardsim_vision::art::ArtIndex::build(&catalog, &table, &images_path)?;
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

/// 公式画像から盤面のカードを照合する見本を作る。同じ入力からは同じ見本を作る。
#[cfg(windows)]
fn run_gallery(args: GalleryArgs, dirs: &cardsim_files::DataDirs) -> Result<(), String> {
    let GalleryArgs {
        cards: cards_path,
        images: images_path,
        out: out_path,
        without,
    } = args;
    let cards_path = cards_path.unwrap_or_else(|| dirs.cards_json(cardsim_data::DataLang::Ja));
    let images_path = images_path.unwrap_or_else(|| dirs.images());
    let out_path = out_path.unwrap_or_else(|| dirs.eye_gallery());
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
    let table = cardsim_cards::card_id_table();

    let t0 = std::time::Instant::now();
    let built = cardsim_vision::gallery::Gallery::build(
        &catalog,
        &table,
        |id| table.contains(id) && !without.contains(&id.raw()),
        &images_path,
    )?;
    built.gallery.save(&out_path)?;
    let elapsed = t0.elapsed();
    let bytes = std::fs::read(&out_path)
        .map_err(|e| format!("failed to read back '{}': {e}", out_path.display()))?;
    // ビルド間の比較用フィンガープリントとしてFNV-1aを使う。暗号学的な用途には使わない。
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in &bytes {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    println!(
        "saved {} looks (missing {}, skipped {} with the same art) to {} in {:.2}s; {} bytes, fnv1a64 {:016x}",
        built.gallery.len(),
        built.missing,
        built.same_art,
        out_path.display(),
        elapsed.as_secs_f64(),
        bytes.len(),
        hash
    );
    Ok(())
}

/// 場面を判定せずに盤面の位置を検出し、カードごとに照合結果を1行出す。
#[cfg(windows)]
fn run_identify(args: IdentifyArgs, dirs: &cardsim_files::DataDirs) -> Result<(), String> {
    let IdentifyArgs { png, list, gallery } = args;
    let paths = frame_paths(png, list)?;
    let gallery = gallery.unwrap_or_else(|| dirs.eye_gallery());
    let started = std::time::Instant::now();
    let gallery = cardsim_vision::gallery::Gallery::load(&gallery)?;
    eprintln!(
        "loaded the gallery in {:.2}s",
        started.elapsed().as_secs_f64()
    );
    let model = cardsim_vision::board_read::BoardModel::from_bytes(EMBEDDED_BOARD)?;
    let cards = cardsim_cards::card_id_table();
    let digits = cardsim_vision::digits::Digits::from_bytes(EMBEDDED_DIGITS)?;
    println!(
        "frame\tside\tindex\trect\tkind\tsuper\tanswer\tinliers\tcard\tlook\tsample\tscale\trotation\tdx\tdy\tms"
    );
    for path in &paths {
        let image = image::open(path)
            .map_err(|e| format!("failed to open image '{}': {e}", path.display()))?
            .into_rgba8();
        let screen = cardsim_vision::layout::Place::new(image.width(), image.height()).scale;
        let layout = cardsim_vision::board_read::read_layout(&image, &model, Some(&digits));
        for seen in layout.cards {
            let started = std::time::Instant::now();
            let (identity, matched) = cardsim_vision::board::identify_card_with_match(
                &image,
                &seen.rect,
                seen.kind,
                seen.super_evolved,
                &gallery,
                &cards,
            );
            let elapsed = started.elapsed().as_secs_f64() * 1000.0;
            let answer = match identity.card {
                Ok(answered) => answered.id.raw().to_string(),
                Err(reason) => reason.name().to_string(),
            };
            let (rect_x, rect_y) = seen.rect.center();
            // 拡大率は1080pに換算し、絵の中心のずれは表示領域の幅と高さに対する比で出す。
            let placement = matched.map_or_else(
                || "-\t-\t-\t-\t-\t-\t-".to_string(),
                |m| {
                    format!(
                        "{}\t{}\t{}\t{:.3}\t{:.2}\t{:.3}\t{:.3}",
                        m.card.raw(),
                        m.look.name(),
                        m.sample,
                        m.scale / screen,
                        m.rotation,
                        (m.center[0] - rect_x) / seen.rect.width(),
                        (m.center[1] - rect_y) / seen.rect.height()
                    )
                },
            );
            println!(
                "{}\t{}\t{}\t{:.0},{:.0},{:.0},{:.0}\t{}\t{}\t{answer}\t{}\t{placement}\t{elapsed:.1}",
                path.display(),
                seen.side.name(),
                seen.index
                    .map_or_else(|| "-".to_string(), |i| i.to_string()),
                seen.rect.x0,
                seen.rect.y0,
                seen.rect.x1,
                seen.rect.y1,
                seen.kind.map_or("-", cardsim_nerve::BoardKind::name),
                seen.super_evolved,
                identity.inliers,
            );
        }
    }
    Ok(())
}

/// 画像のパスを位置引数または一覧ファイルから得る。
#[cfg(windows)]
fn frame_paths(
    png: Vec<std::path::PathBuf>,
    list: Option<std::path::PathBuf>,
) -> Result<Vec<std::path::PathBuf>, String> {
    Ok(match list {
        Some(list) => std::fs::read_to_string(&list)
            .map_err(|e| format!("failed to read the list '{}': {e}", list.display()))?
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(std::path::PathBuf::from)
            .collect(),
        None => png,
    })
}

#[cfg(windows)]
fn run_read(args: ReadArgs, dirs: &cardsim_files::DataDirs) -> Result<(), String> {
    let ReadArgs {
        png,
        list,
        digits,
        board_model,
        cards,
        deck,
        class,
        index,
        gallery,
        no_hand,
        no_board,
    } = args;
    let paths = frame_paths(png, list)?;
    let digits = digit_samples(digits.as_deref())?;
    let board_model = match board_model {
        Some(path) => std::borrow::Cow::Owned(std::fs::read(&path).map_err(|error| {
            format!("failed to read board model '{}': {error}", path.display())
        })?),
        None => std::borrow::Cow::Borrowed(EMBEDDED_BOARD),
    };
    // 明示された索引が無ければエラーにする。
    // 既定（データディレクトリの索引）が無いときだけ、索引なしで読む。
    let index = cardsim_vision::art::choose_index(index.as_deref(), &dirs.eye_index())?;
    let built = cardsim_vision::reader::ReaderConfig {
        cards,
        index,
        gallery,
        digits: Some(digits),
        board_model: Some(board_model),
        marks: Some(std::borrow::Cow::Borrowed(EMBEDDED_MARKS)),
        deck,
        class,
        no_hand,
        no_board,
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
    for (seq, path) in paths.iter().enumerate() {
        let image = image::open(path)
            .map_err(|e| format!("failed to open image '{}': {e}", path.display()))?
            .into_rgba8();
        let (width, height) = image.dimensions();
        let frame = cardsim_vision::serve::Frame {
            width,
            height,
            rgba: image.into_raw(),
            time_ms: 0,
        };
        let reading = cardsim_vision::serve::Reader::read(&mut *reader, &frame)?;
        let line = cardsim_nerve::write_event(
            cardsim_nerve::Envelope {
                seq: seq as u64,
                time_ms: 0,
            },
            &cardsim_nerve::Event::Reading(reading),
        );
        print!("{line}");
    }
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

    /// 目録と絵の索引を置いたデータディレクトリ。欠けていない成果物の基準になる。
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
        cardsim_vision::art::ArtIndex::build(&catalog, &cardsim_cards::card_id_table(), &images)
            .expect("the test catalog has its image")
            .save(&dirs.eye_index())
            .expect("the art index is saved");
        (root, dirs)
    }

    /// 成果物のパスを何も指定しない組み立て。数字の見本だけは中身を渡す。
    fn plain_args(root: &std::path::Path) -> cardsim_vision::reader::ReaderConfig {
        cardsim_vision::reader::ReaderConfig {
            cards: Some(root.join("cards.json")),
            index: None,
            gallery: None,
            digits: Some(std::borrow::Cow::Borrowed(EMBEDDED_DIGITS)),
            board_model: Some(std::borrow::Cow::Borrowed(EMBEDDED_BOARD)),
            marks: Some(std::borrow::Cow::Borrowed(EMBEDDED_MARKS)),
            deck: None,
            class: None,
            no_hand: false,
            no_board: true,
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

    /// 見本が壊れていれば `serve` は `index` を出し、`read` は作り直すコマンドを添えたエラーで終える。
    #[test]
    fn a_broken_gallery_is_named_for_serve_and_ends_read() {
        let (root, dirs) = data_dir_with_artifacts("broken-gallery");
        let gallery = root.join("gallery.bin");
        std::fs::write(&gallery, b"not a gallery").expect("the broken gallery");

        let mut args = plain_args(&root);
        args.gallery = Some(gallery);
        args.no_board = false;
        let built = args.build(&dirs, Box::new(std::io::sink()));
        assert_eq!(
            cardsim_vision::serve::Reader::missing_artifacts(&*built.reader),
            vec![cardsim_nerve::Artifact::Index]
        );
        let error = built.error.expect("the broken gallery is an error");
        assert!(
            error.contains(cardsim_vision::gallery::REBUILD_COMMAND),
            "{error}"
        );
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
                png: vec![png.clone()],
                list: None,
                digits: None,
                board_model: None,
                cards: Some(root.join("cards.json")),
                deck: None,
                class: None,
                index: None,
                gallery: None,
                no_hand: false,
                no_board: true,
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

        // 目録を元に戻し、見本のパスにディレクトリを作る。
        std::fs::remove_dir(root.join("cards.json")).expect("the directory is removed");
        std::fs::write(root.join("cards.json"), CARDS_JSON).expect("the card catalog");
        let gallery_dir = root.join("gallery-directory");
        std::fs::create_dir(&gallery_dir).expect("the directory in place of the gallery");

        let result = run_read(
            ReadArgs {
                png: vec![png],
                list: None,
                digits: None,
                board_model: None,
                cards: Some(root.join("cards.json")),
                deck: None,
                class: None,
                index: None,
                gallery: Some(gallery_dir),
                no_hand: false,
                no_board: false,
            },
            &dirs,
        );
        let error = result.expect_err("a directory in place of the gallery");
        assert!(error.contains("card gallery"), "{error}");
        std::fs::remove_dir_all(&root).expect("the temporary directory is removed");
    }
}
