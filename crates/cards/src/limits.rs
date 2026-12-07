//! 禁止・制限の一覧。カードの数値の調整（`PATCHES`）とは別の連番を持つ。
//!
//! 版は、カード定義のIDごとの「デッキに入れてよい枚数の上限」の並び（禁止は0）。
//! 連番0は「一覧が1つも出ていない」ことを表し、中身は空。
//!
//! `limits` は仮の語。初めて禁止・制限が出たら英語版の用語を確かめて合わせる。

use cardsim_core::CardId;
use cardsim_loadout::LimitId;

/// 版ごとの禁止・制限。
#[derive(Clone, Copy, Debug)]
pub struct Limit {
    pub id: LimitId,
    /// 適用した日。並べ替えと表示に使う。
    pub applied_on: &'static str,
    /// カード定義のIDごとの上限（禁止は0）。ここに無いカードは3枚まで。
    pub caps: &'static [(CardId, u8)],
}

/// すべての禁止・制限の一覧。古い順。
pub static LIMITS: &[Limit] = &[];

/// `limits` の最新の連番。一覧が無ければ0。
pub fn newest_serial(limits: &[Limit]) -> LimitId {
    limits
        .iter()
        .map(|limit| limit.id)
        .max()
        .unwrap_or(LimitId::new(0))
}

/// `id` の版の上限。連番0は空。無ければ `None`。
pub fn caps(limits: &[Limit], id: LimitId) -> Option<&[(CardId, u8)]> {
    if id.serial == 0 {
        return Some(&[]);
    }
    limits
        .iter()
        .find(|limit| limit.id == id)
        .map(|limit| limit.caps)
}
