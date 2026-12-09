//! 能力が働く場所（`AbilityHome`）。

use cardsim_core::{Ability, AbilityHome, Effect, Trigger};

/// 能力が働く場所は、作り方とトリガーで決まる。
/// 与えるテキストのトリガーは `Granted`、`Ability::faith` で作る【信仰】の雛形は `Faith`、ほかは `Card`。
#[test]
fn the_constructor_and_the_trigger_decide_where_the_ability_works() {
    let empty = || Effect::Seq(Vec::new());
    assert_eq!(
        Ability::new(Trigger::Fanfare, empty()).home,
        AbilityHome::Card
    );
    for trigger in [
        Trigger::Granted,
        Trigger::GrantedOwnTurnEnd,
        Trigger::GrantedOpponentTurnEnd,
        Trigger::GrantedTurnEnd,
    ] {
        assert_eq!(
            Ability::new(trigger, empty()).home,
            AbilityHome::Granted,
            "{trigger:?}"
        );
    }
    assert_eq!(
        Ability::faith(Trigger::OwnTurnEnd, empty()).home,
        AbilityHome::Faith
    );
}
