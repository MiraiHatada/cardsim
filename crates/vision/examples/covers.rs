//! 枠の一覧を読み込んで【守護】と【バリア】を判定する開発用コマンド。
//!
//! ```text
//! cargo run --release -p cardsim-vision --example covers -- <slots.tsv>
//! cargo run --release -p cardsim-vision --example covers -- <slots.tsv> --time
//! ```
//!
//! 一覧の1行は `画像のパス\t側(me/enemy)\t超進化(true/false)\tx0\ty0\tx1\ty1`。
//! 各行について `答え\tpoints\t帯` を `ward`・`barrier` の順に出力する。
//! `--time` は1440pの画像ごとに10枠を1枚の盤面とみなし、処理時間の中央値を出力する。10枠に足りない画像は、同じ枠を繰り返し読む。

#![allow(
    clippy::print_stdout,
    reason = "the command line entry point prints its output"
)]

use std::collections::BTreeMap;
use std::time::Instant;

use cardsim_vision::board::{Rect, Side};
use cardsim_vision::covers::{CoverModel, MarkRead};
use image::RgbaImage;

const EMBEDDED_COVERS: &[u8] = include_bytes!("../../../assets/recognition/covers.bin");
/// 時間を測る盤面の枠の数と、繰り返しの数。
const BOARD_SLOTS: usize = 10;
const REPEATS: usize = 21;

struct Slot {
    path: String,
    side: Side,
    super_evolved: bool,
    rect: Rect,
}

fn parse(line: &str) -> Result<Slot, String> {
    let bad = || format!("bad line: {line}");
    let fields: Vec<&str> = line.split('\t').collect();
    let [path, side, super_evolved, x0, y0, x1, y1] = fields.as_slice() else {
        return Err(bad());
    };
    let side = match *side {
        "me" => Side::Me,
        "enemy" => Side::Enemy,
        _ => return Err(bad()),
    };
    // 重みを作る道具と同じく、64ビットで読んでから32ビットに丸める。
    let number = |word: &str| word.parse::<f64>().map(|v| v as f32).map_err(|_| bad());
    Ok(Slot {
        path: (*path).to_owned(),
        side,
        super_evolved: super_evolved.parse().map_err(|_| bad())?,
        rect: Rect {
            x0: number(x0)?,
            y0: number(y0)?,
            x1: number(x1)?,
            y1: number(y1)?,
        },
    })
}

fn word(mark: MarkRead) -> String {
    let answer = match mark.answer {
        Some(true) => "yes",
        Some(false) => "no",
        None => "unknown",
    };
    format!("{answer}\t{}\t{}", mark.points, mark.band)
}

fn open(path: &str) -> Result<RgbaImage, String> {
    image::open(path)
        .map(image::DynamicImage::into_rgba8)
        .map_err(|error| format!("{path}: {error}"))
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (list, time) = match args.as_slice() {
        [list] => (list, false),
        [list, flag] if flag == "--time" => (list, true),
        _ => return Err("usage: covers <slots.tsv> [--time]".to_owned()),
    };
    let model = CoverModel::from_bytes(EMBEDDED_COVERS)?;
    let slots = std::fs::read_to_string(list)
        .map_err(|error| format!("{list}: {error}"))?
        .lines()
        .map(parse)
        .collect::<Result<Vec<_>, _>>()?;
    if time {
        return print_time(&model, &slots);
    }
    let mut last: Option<(String, RgbaImage)> = None;
    for slot in &slots {
        if last.as_ref().is_none_or(|(path, _)| *path != slot.path) {
            last = Some((slot.path.clone(), open(&slot.path)?));
        }
        let Some((_, image)) = &last else { continue };
        let read = model.read(image, &slot.rect, slot.side, slot.super_evolved);
        println!("{}\t{}", word(read.ward), word(read.barrier));
    }
    Ok(())
}

fn print_time(model: &CoverModel, slots: &[Slot]) -> Result<(), String> {
    let mut boards: BTreeMap<&str, Vec<&Slot>> = BTreeMap::new();
    for slot in slots {
        boards.entry(&slot.path).or_default().push(slot);
    }
    let mut times = Vec::new();
    for (path, slots) in boards {
        let image = open(path)?;
        if (image.width(), image.height()) != (2560, 1440) {
            continue;
        }
        let mut each: Vec<f64> = (0..REPEATS)
            .map(|_| {
                let started = Instant::now();
                for slot in slots.iter().cycle().take(BOARD_SLOTS) {
                    let read = model.read(&image, &slot.rect, slot.side, slot.super_evolved);
                    std::hint::black_box(read);
                }
                started.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        each.sort_by(f64::total_cmp);
        times.push(each[REPEATS / 2]);
    }
    times.sort_by(f64::total_cmp);
    let Some(&worst) = times.last() else {
        return Err("no 1440p frame in the list".to_owned());
    };
    println!(
        "{} boards of {BOARD_SLOTS} slots at 1440p: median {:.3} ms, worst {worst:.3} ms",
        times.len(),
        times[times.len() / 2],
    );
    Ok(())
}
