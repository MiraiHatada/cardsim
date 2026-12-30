//! AlphaZero のMCTSが使う、方策と価値のMLPネットワークの推論（`CSAZ` 形式、版1）。純粋な Rust。

// SIMDのカーネルは、実行時にCPUを確かめてから `std::arch` の組み込みを呼ぶ。
#![expect(
    unsafe_code,
    reason = "the SIMD kernels call `std::arch` intrinsics after a runtime CPU check"
)]

use std::cell::RefCell;

use std::collections::HashMap;

use cardsim_core::{ACTION_SPACE, CardDb, CardId, Game, Seat};
use cardsim_encode::{ENCODING_VERSION, Encoder};

pub const AZ_NET_MAGIC: &[u8; 4] = b"CSAZ";
pub const AZ_NET_FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq)]
struct LinearLayer {
    in_dim: usize,
    out_dim: usize,
    /// 転置した重み `[in_dim, out_dim]`。有効な入力 `x[i]` ごとに `0..out_dim` を続けて足せる。
    weight_t: Vec<f32>,
    bias: Vec<f32>,
}

/// 0でない各 `x[i]` について `out[o] += x[i] * weight_t[i * out.len() + o]` を `i` の昇順に足し、丸めは項ごとに1度。
/// 直接ループで足したときとビット単位で同じになる。
/// 0でない入力を4つずつまとめるので、出力の読み書きは重みの4行につき1度で済む（最初の層は入力が最も多い）。
#[inline(always)]
pub(crate) fn accumulate(out: &mut [f32], x: &[f32], weight_t: &[f32]) {
    let n = out.len();
    let row = |i: usize| &weight_t[i * n..(i + 1) * n];
    let mut idx = [0usize; 4];
    let mut k = 0;
    for (i, &xi) in x.iter().enumerate() {
        if xi == 0.0 {
            continue;
        }
        idx[k] = i;
        k += 1;
        if k == 4 {
            k = 0;
            let [i0, i1, i2, i3] = idx;
            let (x0, x1, x2, x3) = (x[i0], x[i1], x[i2], x[i3]);
            let rows = row(i0).iter().zip(row(i1)).zip(row(i2)).zip(row(i3));
            for (o, (((&w0, &w1), &w2), &w3)) in out.iter_mut().zip(rows) {
                let mut acc = *o;
                acc += x0 * w0;
                acc += x1 * w1;
                acc += x2 * w2;
                acc += x3 * w3;
                *o = acc;
            }
        }
    }
    for &i in &idx[..k] {
        let xi = x[i];
        for (o, &w) in out.iter_mut().zip(row(i)) {
            *o += xi * w;
        }
    }
}

impl LinearLayer {
    fn read(cursor: &mut ByteReader<'_>, expected_in: usize, label: &str) -> Result<Self, String> {
        let in_dim = cursor.read_u32()? as usize;
        let out_dim = cursor.read_u32()? as usize;
        if in_dim != expected_in {
            return Err(format!(
                "{label} in_dim mismatch: got {in_dim}, expected {expected_in}"
            ));
        }
        if out_dim == 0 {
            return Err(format!("{label} out_dim must be >= 1"));
        }

        let weight_count = out_dim
            .checked_mul(in_dim)
            .ok_or_else(|| format!("{label} weight size overflow"))?;
        let weight = cursor.read_f32_vec(weight_count)?;
        let bias = cursor.read_f32_vec(out_dim)?;

        let mut weight_t = vec![0.0f32; in_dim * out_dim];
        for o in 0..out_dim {
            let row = &weight[o * in_dim..(o + 1) * in_dim];
            for (i, &w) in row.iter().enumerate() {
                weight_t[i * out_dim + o] = w;
            }
        }

        Ok(Self {
            in_dim,
            out_dim,
            weight_t,
            bias,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PolicyValueNet {
    float_len: usize,
    card_slots: usize,
    embed_dim: usize,
    vocab_len: usize,
    /// 読み込み時の `Encoder` の語彙に並べ直した埋め込み表。長さは `(vocab_len + 1) * embed_dim`。
    embedding: Vec<f32>,
    trunk: Vec<LinearLayer>,
    value_head: LinearLayer,
    policy_head: LinearLayer,
    max_width: usize,
}

#[derive(Default)]
struct Scratch {
    floats: Vec<f32>,
    cards: Vec<i32>,
    buf_a: Vec<f32>,
    buf_b: Vec<f32>,
}

thread_local! {
    static AZ_EVAL_SCRATCH: RefCell<Scratch> = RefCell::new(Scratch::default());
}

impl PolicyValueNet {
    pub fn from_bytes(bytes: &[u8], encoder: &Encoder) -> Result<Self, String> {
        let mut cursor = ByteReader::new(bytes);

        let magic = cursor.read_bytes(4)?;
        if magic != AZ_NET_MAGIC {
            return Err(format!("invalid magic {magic:?}, expected b\"CSAZ\""));
        }

        let format_version = cursor.read_u32()?;
        if format_version != AZ_NET_FORMAT_VERSION {
            return Err(format!(
                "unsupported format_version {format_version}, expected {AZ_NET_FORMAT_VERSION}"
            ));
        }

        let encoding_version = cursor.read_u32()?;
        if encoding_version != ENCODING_VERSION {
            return Err(format!(
                "encoding_version mismatch: file has {encoding_version}, runtime has {ENCODING_VERSION}"
            ));
        }

        let spec = encoder.spec();
        let float_len = cursor.read_u32()? as usize;
        if float_len != spec.float_len {
            return Err(format!(
                "float_len mismatch: file has {float_len}, encoder has {}",
                spec.float_len
            ));
        }

        let card_slots = cursor.read_u32()? as usize;
        if card_slots != spec.card_slots {
            return Err(format!(
                "card_slots mismatch: file has {card_slots}, encoder has {}",
                spec.card_slots
            ));
        }

        let file_vocab_len = cursor.read_u32()? as usize;
        let mut file_id_to_row = HashMap::with_capacity(file_vocab_len);
        for k in 0..file_vocab_len {
            let id = CardId::new(cursor.read_u32()?);
            file_id_to_row.insert(id, k + 1);
        }

        let embed_dim = cursor.read_u32()? as usize;
        let file_embed_count = (file_vocab_len + 1)
            .checked_mul(embed_dim)
            .ok_or_else(|| "embedding size overflow".to_string())?;
        let file_embedding = cursor.read_f32_vec(file_embed_count)?;

        let enc_ids = encoder.vocab().ids();
        let vocab_len = enc_ids.len();
        let mut embedding = vec![0.0f32; (vocab_len + 1) * embed_dim];
        if embed_dim > 0 {
            embedding[0..embed_dim].copy_from_slice(&file_embedding[0..embed_dim]);
            for (i, &card_id) in enc_ids.iter().enumerate() {
                if let Some(&file_row) = file_id_to_row.get(&card_id) {
                    let src = &file_embedding[file_row * embed_dim..(file_row + 1) * embed_dim];
                    let dst = &mut embedding[(i + 1) * embed_dim..(i + 2) * embed_dim];
                    dst.copy_from_slice(src);
                }
            }
        }

        let n_trunk_layers = cursor.read_u32()? as usize;
        if n_trunk_layers == 0 {
            return Err("n_trunk_layers must be >= 1".to_string());
        }

        let input_dim = float_len + card_slots * embed_dim;
        let mut expected_in = input_dim;
        let mut max_width = input_dim;
        let mut trunk = Vec::with_capacity(n_trunk_layers);

        for layer_idx in 0..n_trunk_layers {
            let label = format!("trunk layer {layer_idx}");
            let layer = LinearLayer::read(&mut cursor, expected_in, &label)?;
            expected_in = layer.out_dim;
            max_width = max_width.max(layer.out_dim);
            trunk.push(layer);
        }

        let value_head = LinearLayer::read(&mut cursor, expected_in, "value_head")?;
        if value_head.out_dim != 1 {
            return Err(format!(
                "value_head out_dim must be 1, got {}",
                value_head.out_dim
            ));
        }

        let policy_head = LinearLayer::read(&mut cursor, expected_in, "policy_head")?;
        if policy_head.out_dim != ACTION_SPACE {
            return Err(format!(
                "policy_head out_dim must be {ACTION_SPACE}, got {}",
                policy_head.out_dim
            ));
        }

        if !cursor.is_empty() {
            return Err(format!(
                "unexpected trailing bytes: {} bytes remaining",
                cursor.remaining()
            ));
        }

        Ok(Self {
            float_len,
            card_slots,
            embed_dim,
            vocab_len,
            embedding,
            trunk,
            value_head,
            policy_head,
            max_width,
        })
    }

    pub fn eval(
        &self,
        db: &CardDb,
        encoder: &Encoder,
        game: &Game,
        viewer: Seat,
    ) -> (f32, [f32; ACTION_SPACE]) {
        AZ_EVAL_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            self.eval_with_scratch(db, encoder, game, viewer, &mut scratch)
        })
    }

    fn eval_with_scratch(
        &self,
        db: &CardDb,
        encoder: &Encoder,
        game: &Game,
        viewer: Seat,
        scratch: &mut Scratch,
    ) -> (f32, [f32; ACTION_SPACE]) {
        scratch.floats.resize(self.float_len, 0.0);
        scratch.cards.resize(self.card_slots, 0);
        encoder.encode_into(db, game, viewer, &mut scratch.floats, &mut scratch.cards);
        self.forward_from_encoded(
            &scratch.floats,
            &scratch.cards,
            &mut scratch.buf_a,
            &mut scratch.buf_b,
        )
    }

    pub fn forward_encoded(&self, floats: &[f32], cards: &[i32]) -> (f32, [f32; ACTION_SPACE]) {
        AZ_EVAL_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let Scratch {
                ref mut buf_a,
                ref mut buf_b,
                ..
            } = *scratch;
            self.forward_from_encoded(floats, cards, buf_a, buf_b)
        })
    }

    /// そのCPUで使えるSIMDのうち最も広いもの向けにコンパイルした順伝播へ振り分ける。
    /// SIMDで複数の出力を並列に計算するが、各出力の加重和を足し込む順序は変えない。
    /// 積と和をFMAにまとめる最適化も行わないため、SIMD幅によらず結果はビット単位で一致する。
    fn forward_from_encoded(
        &self,
        floats: &[f32],
        cards: &[i32],
        buf_a: &mut Vec<f32>,
        buf_b: &mut Vec<f32>,
    ) -> (f32, [f32; ACTION_SPACE]) {
        #[cfg(target_arch = "x86_64")]
        {
            if std::arch::is_x86_feature_detected!("avx512f") {
                // SAFETY: CPUがAVX-512Fに対応している（直前で確かめた）。
                return unsafe { self.forward_avx512(floats, cards, buf_a, buf_b) };
            }
            if std::arch::is_x86_feature_detected!("avx2") {
                // SAFETY: CPUがAVX2に対応している（直前で確かめた）。
                return unsafe { self.forward_avx2(floats, cards, buf_a, buf_b) };
            }
        }
        self.forward_impl(floats, cards, buf_a, buf_b)
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx512f")]
    fn forward_avx512(
        &self,
        floats: &[f32],
        cards: &[i32],
        buf_a: &mut Vec<f32>,
        buf_b: &mut Vec<f32>,
    ) -> (f32, [f32; ACTION_SPACE]) {
        self.forward_impl(floats, cards, buf_a, buf_b)
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    fn forward_avx2(
        &self,
        floats: &[f32],
        cards: &[i32],
        buf_a: &mut Vec<f32>,
        buf_b: &mut Vec<f32>,
    ) -> (f32, [f32; ACTION_SPACE]) {
        self.forward_impl(floats, cards, buf_a, buf_b)
    }

    #[inline(always)]
    fn forward_impl(
        &self,
        floats: &[f32],
        cards: &[i32],
        buf_a: &mut Vec<f32>,
        buf_b: &mut Vec<f32>,
    ) -> (f32, [f32; ACTION_SPACE]) {
        assert_eq!(floats.len(), self.float_len);
        assert_eq!(cards.len(), self.card_slots);

        buf_a.resize(self.max_width, 0.0);
        buf_b.resize(self.max_width, 0.0);

        buf_a[0..self.float_len].copy_from_slice(floats);
        for (slot, &c) in cards.iter().enumerate() {
            let dst_start = self.float_len + slot * self.embed_dim;
            let dst = &mut buf_a[dst_start..dst_start + self.embed_dim];
            if c >= 0 && (c as usize) <= self.vocab_len {
                let row = c as usize;
                let src = &self.embedding[row * self.embed_dim..(row + 1) * self.embed_dim];
                dst.copy_from_slice(src);
            } else {
                dst.fill(0.0);
            }
        }

        for layer in &self.trunk {
            let in_slice = &buf_a[0..layer.in_dim];
            let out_slice = &mut buf_b[0..layer.out_dim];
            out_slice.copy_from_slice(&layer.bias);
            accumulate(out_slice, in_slice, &layer.weight_t);

            for y in out_slice.iter_mut() {
                *y = y.max(0.0);
            }

            std::mem::swap(buf_a, buf_b);
        }

        let trunk_out = self.value_head.in_dim;
        let h = &buf_a[0..trunk_out];

        let mut val = self.value_head.bias[0];
        for (i, &hi) in h.iter().enumerate() {
            val += hi * self.value_head.weight_t[i];
        }
        let value = val.tanh();

        let mut logits = [0.0f32; ACTION_SPACE];
        logits.copy_from_slice(&self.policy_head.bias);
        accumulate(&mut logits, h, &self.policy_head.weight_t);

        (value, logits)
    }
}

#[derive(Clone, Debug)]
pub struct AzNet {
    pub net: PolicyValueNet,
    pub encoder: Encoder,
}

impl AzNet {
    pub fn new(net: PolicyValueNet, encoder: Encoder) -> Self {
        Self { net, encoder }
    }

    /// ファイルの中身から作る。ファイルの読み込みは shell の仕事。
    pub fn from_bytes(bytes: &[u8], db: &CardDb) -> Result<Self, String> {
        let encoder = Encoder::new(db);
        let net = PolicyValueNet::from_bytes(bytes, &encoder)?;
        Ok(Self { net, encoder })
    }

    pub fn eval(&self, db: &CardDb, game: &Game, viewer: Seat) -> (f32, [f32; ACTION_SPACE]) {
        self.net.eval(db, &self.encoder, game, viewer)
    }
}

impl PartialEq for AzNet {
    fn eq(&self, other: &Self) -> bool {
        self.net == other.net
            && self.encoder.spec() == other.encoder.spec()
            && self.encoder.vocab() == other.encoder.vocab()
    }
}

#[cfg(test)]
impl AzNet {
    /// 盤面に応じて価値と方策が変わるよう、重みを乱数で初期化した小さなネット。
    pub(crate) fn random(db: &CardDb, seed: u64) -> Self {
        let encoder = Encoder::new(db);
        let spec = encoder.spec();
        let (float_len, card_slots) = (spec.float_len, spec.card_slots);
        let vocab_len = encoder.vocab().ids().len();
        let embed_dim = 2;
        let mut rng = cardsim_core::Rng::new(seed);
        let mut weights = |n: usize| -> Vec<f32> {
            (0..n)
                .map(|_| (rng.below(2001) as f32 - 1000.0) / 1000.0)
                .collect()
        };
        let mut layer = |in_dim: usize, out_dim: usize| LinearLayer {
            in_dim,
            out_dim,
            weight_t: weights(in_dim * out_dim),
            bias: weights(out_dim),
        };
        let input_dim = float_len + card_slots * embed_dim;
        let hidden = 4;
        let trunk = vec![layer(input_dim, hidden)];
        let value_head = layer(hidden, 1);
        let policy_head = layer(hidden, ACTION_SPACE);
        let net = PolicyValueNet {
            float_len,
            card_slots,
            embed_dim,
            vocab_len,
            embedding: weights((vocab_len + 1) * embed_dim),
            trunk,
            value_head,
            policy_head,
            max_width: input_dim.max(hidden),
        };
        Self { net, encoder }
    }
}

struct ByteReader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> ByteReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    fn is_empty(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], String> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| "byte offset overflow".to_string())?;
        if end > self.bytes.len() {
            return Err(format!(
                "unexpected EOF at byte {}: needed {len} bytes, {} remaining",
                self.pos,
                self.remaining()
            ));
        }
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_u32(&mut self) -> Result<u32, String> {
        let b = self.read_bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_f32_vec(&mut self, count: usize) -> Result<Vec<f32>, String> {
        let byte_len = count
            .checked_mul(4)
            .ok_or_else(|| "f32 slice byte length overflow".to_string())?;
        let raw = self.read_bytes(byte_len)?;
        let mut out = Vec::with_capacity(count);
        for &chunk in raw.as_chunks::<4>().0 {
            out.push(f32::from_le_bytes(chunk));
        }
        Ok(out)
    }
}
