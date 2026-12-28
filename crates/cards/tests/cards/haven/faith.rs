//! 【信仰】の値の支払い。

use super::*;
use crate::common;
use cardsim_core::state::Faith;

/// (card:10664120)。
const RIANTOSE: u32 = 10664120;
/// (card:90064320)。
const ABYSS_OF_HEAVENLY_SCRIPTURE: u32 = 90064320;
/// (card:10703210)。
const BABELON_CITY: u32 = 10703210;

/// 手札のカードのIDの並び。
fn hand_ids(game: &Game, seat: Seat) -> Vec<u32> {
    game.player(seat)
        .hand
        .iter()
        .map(|h| h.card().raw())
        .collect()
}

/// 《文面:10664120》
///
/// ターン終了時の「信仰値を-10して」は、その能力の番が来た時点の信仰値で払えるかが決まる [rule:resolve.payment-at-start]。
/// (card:10703210) が（3）で自身を破壊すると、信仰値の+1は処理待ちの能力の後ろに並ぶ [rule:faith.amulet-gain-queued]。
/// 支払う能力の番が来たときは信仰値がまだ9なので、(card:90064320) は加わらない。
/// 実機では信仰値9のこの盤面で、押すと信仰値は10になったが(card:90064320) は加わらなかった [rule:faith.increase]。
#[test]
fn riantose_does_not_pay_faith_that_reaches_ten_at_the_turn_end() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).leader_area.faiths = vec![Faith {
        source: CardId::new(RIANTOSE),
        value: 9,
        granted: Vec::new(),
    }];
    // 場は古い順に働く。(card:10703210) が先で、次の自分のターン終了時に（3）が働く。
    let mut city = amulet(600, BABELON_CITY, Some(1));
    city.seq_step = 2;
    common::player_mut(&mut g, Seat::First).board = vec![city, board_card(&db, 601, RIANTOSE)];

    g.step(&db, Action::EndTurn).unwrap();

    let me = g.player(Seat::First);
    assert_eq!(
        me.leader_area.faiths[0].value, 10,
        "the city's (3) destroyed itself and the faith value rose by 1"
    );
    assert!(
        !hand_ids(&g, Seat::First).contains(&ABYSS_OF_HEAVENLY_SCRIPTURE),
        "faith was 9 when the turn ended, so no abyss is added"
    );
    assert!(
        !board_ids(&g, Seat::First).contains(&BABELON_CITY),
        "the city destroyed itself"
    );
}

/// アミュレットの破壊の+1は、もう待っているターン終了時の能力の後ろに積む [rule:faith.amulet-gain-queued]。
/// ターン終了時に自壊したアミュレットでも信仰値は1増える [rule:faith.own-amulet-destroyed]。
/// 場は古い順に(card:10664120)、(card:10703210)（次は（3））、同じカードの2体目。
/// 信仰値19で押すと、1体目の番では19で払えるが、2体目の番では9で払えない [rule:resolve.payment-at-start]。
/// 手で数えた流れ：1体目が10払って9（(card:90064320) が1枚）→ アミュレットが自身を破壊し、+1を末尾に積む → 2体目は9で払えない → +1で10。
#[test]
fn a_second_riantose_does_not_wait_for_the_amulet_faith_gain() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).leader_area.faiths = vec![Faith {
        source: CardId::new(RIANTOSE),
        value: 19,
        granted: Vec::new(),
    }];
    let mut city = amulet(601, BABELON_CITY, Some(1));
    city.seq_step = 2;
    common::player_mut(&mut g, Seat::First).board = vec![
        board_card(&db, 600, RIANTOSE),
        city,
        board_card(&db, 602, RIANTOSE),
    ];

    g.step(&db, Action::EndTurn).unwrap();

    let me = g.player(Seat::First);
    assert!(
        !board_ids(&g, Seat::First).contains(&BABELON_CITY),
        "the city destroyed itself"
    );
    assert_eq!(
        hand_ids(&g, Seat::First)
            .iter()
            .filter(|&&c| c == ABYSS_OF_HEAVENLY_SCRIPTURE)
            .count(),
        1,
        "only the first Riantose pays"
    );
    assert_eq!(
        me.leader_area.faiths[0].value, 10,
        "19 - 10 = 9, the second cannot pay, then the city's +1"
    );
}

/// 押した時点で信仰値が10なら、ターン終了時に10払って(card:90064320) が加わる [rule:faith.spend]。
#[test]
fn riantose_pays_ten_faith_at_its_turn_end() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).leader_area.faiths = vec![Faith {
        source: CardId::new(RIANTOSE),
        value: 10,
        granted: Vec::new(),
    }];
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 600, RIANTOSE)];

    g.step(&db, Action::EndTurn).unwrap();

    let me = g.player(Seat::First);
    assert_eq!(
        me.leader_area.faiths[0].value, 0,
        "the faith value is spent by 10"
    );
    assert!(
        hand_ids(&g, Seat::First).contains(&ABYSS_OF_HEAVENLY_SCRIPTURE),
        "the abyss is added"
    );
}
