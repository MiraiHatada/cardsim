//! スクリプトが参照するカードはそれ自身もスクリプトに登録されていること。
//!
//! 性質（キーワード・カウントダウンなど）を持つトークンのスクリプトが無いと、その性質が黙って消える。
//! 能力の中のカードIDは `Debug` 出力から拾う。
//! 種類ごとに `match` を書くと、新しい `Effect` のケースを足したときに拾い忘れる余地が残る（`Debug` はすべての欄を出す）。

use std::collections::{BTreeMap, BTreeSet};

use cardsim_core::CardId;

mod common;

#[test]
fn every_card_referenced_by_a_script_is_scripted() {
    let db = common::card_db();
    let scripted: BTreeSet<u32> = cardsim_cards::scripted().iter().map(|c| c.raw()).collect();

    // 参照先のカードIDから、参照元のスクリプトのカードIDへの対応。
    let mut missing: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for def in db.iter() {
        if !scripted.contains(&def.id.raw()) {
            continue;
        }
        for id in card_ids(&format!("{:?}", def.abilities)) {
            if !scripted.contains(&id) {
                missing.entry(id).or_default().insert(def.id.raw());
            }
        }
    }

    if !missing.is_empty() {
        let lines: Vec<String> = missing
            .iter()
            .map(|(id, from)| {
                let name = if db.contains(CardId::new(*id)) {
                    db.get(CardId::new(*id)).name.clone()
                } else {
                    "<not in the card ID table>".to_string()
                };
                let from: Vec<String> = from.iter().map(u32::to_string).collect();
                format!("{id} {name} <- {}", from.join(", "))
            })
            .collect();
        panic!(
            "cards referenced by scripts but not scripted:\n{}",
            lines.join("\n")
        );
    }
}

/// `format!("{:?}", …)` の中の `CardId(n)` をすべて拾う。
fn card_ids(debug: &str) -> Vec<u32> {
    let mut out = Vec::new();
    let mut rest = debug;
    while let Some(start) = rest.find("CardId(") {
        rest = &rest[start + "CardId(".len()..];
        let Some(end) = rest.find(')') else { break };
        if let Ok(id) = rest[..end].parse() {
            out.push(id);
        }
        rest = &rest[end..];
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// 同じカードを2回登録すると後の登録で上書きされるため、重複を検査する。
#[test]
fn no_card_is_scripted_twice() {
    let mut seen = BTreeSet::new();
    let twice: Vec<u32> = cardsim_cards::scripted()
        .iter()
        .map(|c| c.raw())
        .filter(|&id| !seen.insert(id))
        .collect();
    assert_eq!(twice, Vec::<u32>::new());
}
