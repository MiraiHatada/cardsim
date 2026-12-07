//! 書き出すときの数値化に合わせたランダムな `CSAZ` のネットワークを作る。
//! Python 無しで計測するため。
//! `cargo run -p cardsim-probe --release --example make_random_az -- <out.bin> [embed] [h1] [h2]`。
//! 重みは固定の seed から ±1/sqrt(in_dim) の一様分布で引くので、ReLUは半分ほどが有効になる。
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the example prints its measurements"
)]

use clap::Parser;

use cardsim_core::ACTION_SPACE;
use cardsim_encode::{ENCODING_VERSION, Encoder};
use cardsim_eumenides::{AZ_NET_FORMAT_VERSION, AZ_NET_MAGIC};

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
    }
}

#[derive(Parser)]
#[command(
    about = "Makes a random `CSAZ` network that matches the encoding used on export (to measure without Python)"
)]
struct Cli {
    #[arg(value_name = "out.bin", help = "Output path")]
    out: String,
    #[arg(
        value_name = "embed",
        default_value_t = 16,
        help = "Width of the card embedding"
    )]
    embed: usize,
    #[arg(
        value_name = "h1",
        default_value_t = 256,
        help = "Width of the first hidden layer"
    )]
    h1: usize,
    #[arg(
        value_name = "h2",
        default_value_t = 128,
        help = "Width of the second hidden layer"
    )]
    h2: usize,
}

fn main() {
    let Cli { out, embed, h1, h2 } = Cli::parse();
    let out = &out;

    // `Cards` を持たない入口なので、ここで一度だけ読む。
    let table = cardsim_cards::card_id_table();
    let catalog = cardsim_files::load_catalog(
        &cardsim_files::DataDirs::from_env(None)
            .expect("the data root")
            .cards_json(cardsim_data::DataLang::Ja),
    )
    .unwrap();
    let mut db = cardsim_cards::card_db_at(None, &table).unwrap();
    catalog.overlay(&mut db);
    let enc = Encoder::new(&db);
    let spec = enc.spec();
    let ids = enc.vocab().ids();
    let mut rng = Lcg(12345);
    let mut b = Vec::new();
    let u32_ = |b: &mut Vec<u8>, v: usize| b.extend_from_slice(&(v as u32).to_le_bytes());
    let floats = |b: &mut Vec<u8>, n: usize, scale: f32, rng: &mut Lcg| {
        for _ in 0..n {
            b.extend_from_slice(&(rng.next() * scale).to_le_bytes());
        }
    };

    b.extend_from_slice(AZ_NET_MAGIC);
    u32_(&mut b, AZ_NET_FORMAT_VERSION as usize);
    u32_(&mut b, ENCODING_VERSION as usize);
    u32_(&mut b, spec.float_len);
    u32_(&mut b, spec.card_slots);
    u32_(&mut b, ids.len());
    for id in ids {
        u32_(&mut b, id.raw() as usize);
    }
    u32_(&mut b, embed);
    floats(&mut b, (ids.len() + 1) * embed, 1.0, &mut rng);

    let input = spec.float_len + spec.card_slots * embed;
    let dims = [input, h1, h2];
    u32_(&mut b, 2);
    let layer = |b: &mut Vec<u8>, i: usize, o: usize, rng: &mut Lcg| {
        u32_(b, i);
        u32_(b, o);
        floats(b, i * o, 1.0 / (i as f32).sqrt(), rng);
        floats(b, o, 0.1, rng);
    };
    layer(&mut b, dims[0], dims[1], &mut rng);
    layer(&mut b, dims[1], dims[2], &mut rng);
    layer(&mut b, h2, 1, &mut rng);
    layer(&mut b, h2, ACTION_SPACE, &mut rng);
    std::fs::write(out, b).unwrap();
    println!("wrote {out}: input {input} -> {h1} -> {h2}");
}
