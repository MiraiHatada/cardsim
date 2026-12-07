//! 【融合】の素材の宣言。

use crate::parse::cursor::Cur;
use crate::parse::{CardKind, Ctx, FusionFilter, Tribes};

/// 「【融合】アーティファクト・アミュレット」：カードの【融合】の素材の宣言（`FusionFilter`。文ではなく印刷された性質）。
/// 語は「（クラス・）（タイプ・）カード／フォロワー／アミュレット／スペル」で、宣言はそれだけの行（行の後に何も続かない）。
pub(in crate::parse) fn take_fusion_material(cur: &mut Cur<'_>, ctx: &Ctx) -> Option<FusionFilter> {
    let mut probe = *cur;
    probe.skip_ws();
    // 「『X』や『Y』」：名指しの2枚（(card:90073110)）。
    let mut named = probe;
    if let Some(first) = ctx.names.take_card(&mut named)
        && named.eat("や")
        && let Some(second) = ctx.names.take_card(&mut named)
    {
        let rest = named.rest();
        if rest.is_empty() || rest.starts_with('\n') {
            *cur = named;
            return Some(FusionFilter::Names(first, second));
        }
    }
    let mut class = None;
    let mut tribe = Tribes::NONE;
    if let Some(c) = ctx.names.take_class(&mut probe) {
        class = Some(c);
        probe.eat("・");
    }
    if let Some(t) = ctx.names.take_tribe(&mut probe) {
        tribe = t;
    }
    let kind = if probe.eat("カード") {
        None
    } else if probe.eat("フォロワー") {
        Some(CardKind::Follower)
    } else if probe.eat("アミュレット") {
        Some(CardKind::Amulet)
    } else if probe.eat("スペル") {
        Some(CardKind::Spell)
    } else {
        return None;
    };
    // 宣言はそれだけの行。
    let rest = probe.rest();
    if !(rest.is_empty() || rest.starts_with('\n')) {
        return None;
    }
    *cur = probe;
    Some(FusionFilter::Kind { kind, class, tribe })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parts::*;
    use crate::parse::test_support::*;
    use crate::parse::*;
    use std::collections::HashMap;

    #[test]
    fn a_fusion_of_two_named_cards_transforms_by_the_kinds() {
        let names = Names {
            cards: HashMap::from([
                ("試験用のβ".to_string(), CardId::new(5550012)),
                ("試験用のγ".to_string(), CardId::new(5550013)),
                ("試験用のΩ".to_string(), CardId::new(5550014)),
            ]),
            ..Default::default()
        };
        let kinds = [
            "これに",
            FUSED,
            "とき、",
            "これに",
            FUSED,
            "種類が",
            "3",
            "なら、",
            "これは",
            "『試験用のΩ』",
            "に変身する。",
        ]
        .concat();
        let text = format!("【融合】『試験用のβ』や『試験用のγ』\n{kinds}");
        let card = card_abilities(&text, &names, CardKind::Follower);
        assert_eq!(card.len(), 1, "{card:?}");
        assert_eq!(
            card[0].choices[0].filter,
            ChoiceFilter::FusionMaterial(FusionFilter::Names(
                CardId::new(5550012),
                CardId::new(5550013)
            ))
        );
        assert_eq!(
            card[0].effect,
            Effect::If(
                Cond::FusedKindsAtLeast(3),
                Box::new(Effect::TransformInHand(CardId::new(5550014))),
            )
        );
        // 似ているが「と」でつないだ素材の宣言は読まない（2枚の名前は「や」）。
        let ctx = Ctx::new(&names, CardKind::Follower);
        let mut cur = Cur::new("『試験用のβ』と『試験用のγ』");
        assert!(take_fusion_material(&mut cur, &ctx).is_none());
        // 似ているが、融合した枚数（種類ではない）の条件は読まない。
        assert!(
            card_abilities(
                &format!(
                    "【融合】『試験用のβ』や『試験用のγ』\n{}",
                    [
                        "これに",
                        FUSED,
                        "とき、",
                        "これに",
                        FUSED,
                        "枚数が",
                        "2",
                        "なら、",
                        "これは",
                        "『試験用のΩ』",
                        "に変身する。",
                    ]
                    .concat()
                ),
                &names,
                CardKind::Follower,
            )
            .is_empty()
        );
    }
}
