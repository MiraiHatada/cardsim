//! 場に出る [rule:enter.after-fanfare] ほか。

use crate::cards::ordering::*;
use cardsim_core::effect::Target;
use cardsim_core::{CardId, Effect, Rewrite, Seat};

// ----- 場に出たとき ---------------------------------------------------------

/// 効果で場に出たカードの「これが場に出たとき」は、能力全体を待つ [rule:enter.after-fanfare]。
#[test]
fn this_enters_waits_for_the_rest_of_the_ability() {
    let db = order_db(Effect::Seq(vec![
        Effect::Summon(CardId::new(ENTER_DESTROYER), 1.into()),
        Effect::Grant(
            Target::EnemyFollowers,
            Rewrite::IndestructibleByAbilities.into(),
        ),
    ]));
    let mut g = setup(&db);
    enemy(&mut g, &[2]);
    cast(&mut g, &db);
    assert_eq!(
        g.player(Seat::Second).board.len(),
        1,
        "indestructible was granted by the later step, so the entering trigger found no target"
    );
}
