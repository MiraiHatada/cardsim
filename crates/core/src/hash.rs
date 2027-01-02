//! 盤面のフィンガープリント：探索とテストが盤面を比べるための、[`Game`] のハッシュ。
//!
//! 記録の `opening`・`end`・`result` の `hash` はこの値ではなく、`cardsim_kamo` が作る盤面の文字列の FNV-1a 64 [kamo:hash]。
//! こちらは内部の連番と乱数の状態を除いた盤面の値で、探索の計画のキーと、2つの盤面が同じかの検査に使う。ゲームを進める処理そのものでは計算しない。
//!
//! [`Game::state_hash`] は、Rust の版でアルゴリズムが変わりうる `DefaultHasher` ではなく、整数をリトルエンディアンで書くFNV-1a 64を使う。
//! それでも値は Rust の版・欄の順・足した欄で変わる（版で変わってよい値として扱う）。

use core::hash::{Hash, Hasher};

use crate::state::Game;

/// FNV-1a 64（offset basis と prime はFNVの仕様から）。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Fnv1a64(u64);

impl Default for Fnv1a64 {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Hasher for Fnv1a64 {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    // 既定の実装は機械のバイト順で書く。上書きするとエンディアンの違う機械の間でも記録を読める。
    fn write_u8(&mut self, i: u8) {
        self.write(&[i]);
    }

    fn write_u16(&mut self, i: u16) {
        self.write(&i.to_le_bytes());
    }

    fn write_u32(&mut self, i: u32) {
        self.write(&i.to_le_bytes());
    }

    fn write_u64(&mut self, i: u64) {
        self.write(&i.to_le_bytes());
    }

    fn write_usize(&mut self, i: usize) {
        self.write(&(i as u64).to_le_bytes());
    }

    fn write_i8(&mut self, i: i8) {
        self.write(&[i as u8]);
    }

    fn write_i16(&mut self, i: i16) {
        self.write(&i.to_le_bytes());
    }

    fn write_i32(&mut self, i: i32) {
        self.write(&i.to_le_bytes());
    }

    fn write_i64(&mut self, i: i64) {
        self.write(&i.to_le_bytes());
    }

    fn write_isize(&mut self, i: isize) {
        self.write(&(i as i64).to_le_bytes());
    }
}

impl Game {
    /// ゲームの盤面のフィンガープリント：両方のプレイヤー・段階・働かせている途中のもの・トリガーの処理待ち。
    /// 山札は順の無い集まりとして入れる。
    ///
    /// 記録の再生時にも同じ盤面を照合できるよう、内部の連番、乱数の状態、記録と経過は含めない。
    /// 乱数で進めた対局と、その結果を順に与えて再生した対局では、盤面が同じならハッシュも等しい。
    /// 記録の `hash` には使わない（`cardsim_kamo::board_hash` が盤面の文字列から求める）。
    ///
    /// ハッシュが等しくてもゲームが等しいとは限らない（64ビット）。ハッシュが違えばゲームは違う。
    pub fn state_hash(&self) -> u64 {
        let mut hasher = Fnv1a64::default();
        self.hash(&mut hasher);
        hasher.finish()
    }

    /// 盤面のハッシュに、記録から作り直せない内部の状態（乱数の状態・次の個体ID）も混ぜたハッシュ。
    ///
    /// 探索の計画のキーが使う。
    /// 乱数で流す `Game::step` の結果は、盤面・乱数の状態・次の個体IDで決まるので、これらが同じなら以後の流れも同じになり、まとめてよい。
    /// 盤面が同じでも乱数の状態が違えば引くカードやランダムな対象が変わり、次の個体IDが違えば後で出る個体のIDが変わるので、別の状態として扱う。
    /// 乱数の種を持つかどうかは区別しない。種を持つ対局どうしで比べる。
    /// 記録の `hash` には [`Game::state_hash`] もこの関数も使わない（`cardsim_kamo::board_hash`）。
    pub fn state_hash_with_internals(&self) -> u64 {
        let mut hasher = Fnv1a64::default();
        self.hash(&mut hasher);
        self.rng.hash(&mut hasher);
        self.next_id.hash(&mut hasher);
        self.next_hidden_id.hash(&mut hasher);
        hasher.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::Fnv1a64;
    use core::hash::Hasher;

    #[test]
    fn fnv1a64_matches_published_examples() {
        let mut h = Fnv1a64::default();
        h.write(b"");
        assert_eq!(h.finish(), 0xcbf2_9ce4_8422_2325);

        let mut h = Fnv1a64::default();
        h.write(b"a");
        assert_eq!(h.finish(), 0xaf63_dc4c_8601_ec8c);

        let mut h = Fnv1a64::default();
        h.write(b"foobar");
        assert_eq!(h.finish(), 0x8594_4171_f739_67e8);
    }
}
