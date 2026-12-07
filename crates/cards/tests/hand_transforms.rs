//! `Effect::nested` がスクリプトの入れ子をすべてたどること。隠れた変身の候補がこの関数に頼る。

use cardsim_core::Effect;

mod common;

fn count(effect: &Effect, is_hit: &impl Fn(&Effect) -> bool) -> usize {
    usize::from(is_hit(effect))
        + effect
            .nested()
            .into_iter()
            .map(|inner| count(inner, is_hit))
            .sum::<usize>()
}

#[test]
fn nested_reaches_every_transform_in_the_scripts() {
    let db = common::card_db();
    let mut reached = 0;
    for def in db.iter() {
        for ability in &def.abilities {
            let printed = format!("{:?}", ability.effect);
            assert_eq!(
                count(&ability.effect, &|e| matches!(
                    e,
                    Effect::TransformInHand(_)
                )),
                printed.matches("TransformInHand(").count(),
                "card {}",
                def.id.raw()
            );
            assert_eq!(
                count(&ability.effect, &|e| matches!(e, Effect::Transform(..))),
                printed.matches(" Transform(").count()
                    + printed.matches("(Transform(").count()
                    + usize::from(printed.starts_with("Transform(")),
                "card {}",
                def.id.raw()
            );
            reached += count(&ability.effect, &|e| {
                matches!(e, Effect::TransformInHand(_))
            });
        }
    }
    assert!(reached > 0, "the scripts transform cards in hand");
}
