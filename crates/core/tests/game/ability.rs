//! 能力が働く場所（`AbilityHome`）。

use cardsim_core::effect::Event;
use cardsim_core::{Ability, AbilityHome, Effect, Trigger, TurnSide, Watch};

/// 能力の置き場はコンストラクターで決まる。
/// `Ability::granted` は `Granted`、`Ability::faith` は `Faith`、`Ability::new` は `Card`。
#[test]
fn the_constructor_decides_where_the_ability_works() {
    let empty = || Effect::Seq(Vec::new());
    assert_eq!(
        Ability::new(Trigger::Fanfare, empty()).home,
        AbilityHome::Card
    );
    assert_eq!(
        Ability::new(Trigger::last_words(), empty()).home,
        AbilityHome::Card
    );
    for trigger in [
        Trigger::last_words(),
        Watch::on(Event::TurnEnd(TurnSide::Own)).into(),
        Watch::on(Event::TurnEnd(TurnSide::Opponent)).into(),
        Watch::on(Event::TurnEnd(TurnSide::Either)).into(),
    ] {
        assert_eq!(
            Ability::granted(trigger, empty()).home,
            AbilityHome::Granted,
            "{trigger:?}"
        );
    }
    assert_eq!(
        Ability::faith(Watch::on(Event::TurnEnd(TurnSide::Own)), empty()).home,
        AbilityHome::Faith
    );
}
