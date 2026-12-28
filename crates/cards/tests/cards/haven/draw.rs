//! カードを引く効果と、引いたときに働く効果。

use super::*;
use crate::common;
use cardsim_core::Effect;

#[test]
fn apostle_of_knots_rush_and_cornered_maiden_damage_on_draw() {
    let db = common::card_db();
    let mut g = setup(&db, &[CORNERED_MAIDEN], 5);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, APOSTLE_OF_KNOTS, 1, 1)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 3)];

    g.step(&db, Action::Play { hand: 0 }).unwrap();

    let me = g.player(Seat::First);
    assert!(
        me.board[0].keywords.contains(Keywords::RUSH),
        "apostle gained rush"
    );
    let opp = g.player(Seat::Second);
    assert_eq!(
        opp.board[0].life, 2,
        "cornered maiden dealt 1 damage to enemy follower"
    );
}

#[test]
fn wrath_of_the_mist_hand_to_deck_and_draw() {
    let db = common::card_db();
    let mut g = setup(&db, &[WRATH_OF_THE_MIST, QUICKBLADER, QUICKBLADER], 3);
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 10]);

    g.step(&db, Action::Play { hand: 0 }).unwrap();

    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 4);
    assert_eq!(me.deck.len(), 8);
}

/// 《文面:10161110》
///
/// アミュレットを引いてから手札のアミュレット1枚だけのコストを下げる。
#[test]
fn prism_priest_draws_an_amulet_and_cheapens_one() {
    let db = common::card_db();
    let mut g = setup(&db, &[10161110, GENTLE_CHURCH], 5);
    common::set_deck(&mut g, Seat::First, &[GENTLE_CHURCH; 5]);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 2, "the amulet in hand and the drawn amulet");
    assert!(
        me.hand
            .iter()
            .all(|h| h.card() == CardId::new(GENTLE_CHURCH))
    );
    let church = db.get(CardId::new(GENTLE_CHURCH));
    assert_eq!(me.hand[0].cost(church), 1);
    assert_eq!(me.hand[1].cost(church), 1);
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.hand[0].cost(church), 0, "its cost is reduced by 1");
    assert_eq!(me.hand[1].cost(church), 1, "the other card keeps its cost");
}

/// 《文面:10161130》
///
/// 2枚引いてリーダーを2回復。
#[test]
fn radiance_angel_draws_two_and_heals() {
    let db = common::card_db();
    let mut g = setup(&db, &[10161130], 5);
    common::player_mut(&mut g, Seat::First).life = 15;
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 5]);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 2);
    assert_eq!(me.life, 17);
}

/// 同じ効果で2枚引いても、ドローに反応する能力は手札に加わったカードごとに働く [rule:draw.ally-drew]。
/// (card:10562120) は相手のフォロワーすべてに1ダメージを2回与える。
#[test]
fn drawing_two_cards_triggers_the_draw_watch_twice() {
    let db = common::card_db();
    let mut g = setup(&db, &[10161130], 5);
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 5]);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, CORNERED_MAIDEN, 1, 3)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 5)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1);
    assert_eq!(
        opp.board[0].life, 3,
        "two drawn cards trigger the 1 damage twice: 5 - 2"
    );
}

/// 《文面:10361310》
///
/// 基本の3ダメージに加えて、3枚引いて3回復。
#[test]
fn saint_flash_enhanced_draws_and_heals() {
    let db = common::card_db();
    let mut g = setup(&db, &[10361310], 8);
    common::player_mut(&mut g, Seat::First).life = 15;
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 10]);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 5)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        2,
        "the base 3 damage also works"
    );
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 3);
    assert_eq!(me.life, 18);
}

/// 《文面:10564122》
/// 引いた時点の手札でのコストで照合する [rule:resolve.subject-filter-at-event]。
/// (card:10522110) は引いたときの能力でコスト6から3になる。
/// クレストは引いた時点のコスト6で判定し、相手の場にトークンを出す。
#[test]
fn kukishiro_crest_checks_the_drawn_cards_cost_at_the_draw_event() {
    const SWIFT_STAFFMASTER: u32 = 10522110;
    for (drawn, own_tokens) in [(SWIFT_STAFFMASTER, 0), (common::FOREST_MYSTERY, 0)] {
        let db = common::db_with_spell(Effect::Draw(1.into()));
        let mut g = setup(&db, &[common::TEST_SPELL], 1);
        common::player_mut(&mut g, Seat::First).leader_area.crests =
            vec![crest(KUKISHIRO_CREST, None)];
        common::set_deck(&mut g, Seat::First, &[drawn]);
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        let me = g.player(Seat::First);
        let opp = g.player(Seat::Second);
        if drawn == SWIFT_STAFFMASTER {
            assert_eq!(
                me.hand[0].cost(db.get(CardId::new(drawn))),
                3,
                "the drawn card's cost changed before the crest resolved"
            );
            assert_eq!(me.board.len(), own_tokens);
            assert_eq!(
                opp.board.len(),
                1,
                "the cost 6 draw summons for the opponent"
            );
            assert!(matches!(
                opp.board[0].card,
                c if c == CardId::new(PURE_WHITE_FOX) || c == CardId::new(HOLY_FALCON)
            ));
        } else {
            assert_eq!(
                me.board.len(),
                0,
                "a cost outside the lists does not summon"
            );
            assert_eq!(
                opp.board.len(),
                0,
                "a cost outside the lists does not summon"
            );
        }
    }
}

/// (card:10564122) を持って(card:10504110) の（2）を選ぶ。
/// 引いた(card:10864120) と(card:11062310)（どちらもコスト5）は、同じ能力でコスト0になってからクレストが働く。
/// クレストは引いた時点のコスト5で判定し、自分の場にトークンを2枚出す [rule:resolve.subject-filter-at-event] [rule:resolve.queue-order]。
#[test]
fn kukishiro_crest_uses_the_cost_before_getenou_lowers_it() {
    const GETENOU: u32 = 10504110;
    const LITUEL: u32 = 10864120;
    const BARREN_BREEDING: u32 = 11062310;
    let db = common::card_db();
    let mut g = setup(&db, &[GETENOU], 8);
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![crest(KUKISHIRO_CREST, None)];
    common::set_deck(&mut g, Seat::First, &[LITUEL, BARREN_BREEDING]);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    let me = g.player(Seat::First);
    let mut costs: Vec<_> = me
        .hand
        .iter()
        .map(|card| (card.card().raw(), card.cost(db.get(card.card()))))
        .collect();
    costs.sort_unstable();
    assert_eq!(
        costs,
        vec![(LITUEL, 0), (BARREN_BREEDING, 0)],
        "both drawn cards cost 0 when the crest resolves"
    );
    let tokens = me
        .board
        .iter()
        .filter(|u| u.card == CardId::new(PURE_WHITE_FOX) || u.card == CardId::new(HOLY_FALCON))
        .count();
    assert_eq!(tokens, 2, "the two cost 5 draws summon on the own board");
    assert!(g.player(Seat::Second).board.is_empty());
}
/// 手札9枚の状態で(card:10562120) を進化させると、引いたカードは手札の上限で燃え、「自分がカードを引いたとき」は働かない《カードQ&A:10562120》。
#[test]
fn cornered_maiden_does_not_damage_when_the_draw_burns_at_nine_cards() {
    let db = common::card_db();
    let mut g = setup(&db, &[QUICKBLADER; 9], 0);
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 10]);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, CORNERED_MAIDEN, 1, 3)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 5)];
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 9, "the drawn card burns");
    assert_eq!(me.cemetery, 1, "the burned card is in the cemetery");
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1);
    assert_eq!(opp.board[0].life, 5, "no 1 damage on the burned draw");
}

// (card:11164120) が引くのはコスト5以上のフォロワーだけ。
// コスト4のフォロワーも、コスト5以上のスペルも引かない。
#[test]
fn aether_snow_white_draws_a_follower_of_cost_5_or_more() {
    let db = common::card_db();
    let mut g = setup(&db, &[AETHER_SNOW], 3);
    common::set_deck(&mut g, Seat::First, &[10061130, 11142310, 90041120]);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let hand: Vec<u32> = g
        .player(Seat::First)
        .hand
        .iter()
        .map(|h| h.card().raw())
        .collect();
    assert_eq!(hand, vec![90041120]);
}

/// 手札9枚で(card:10562120) を進化させて引いたカードは燃えるので、(card:10564122) は働かない 《カードQ&A:10564120》。
#[test]
fn kukishiro_crest_ignores_a_burned_draw() {
    let db = common::card_db();
    for (held, summoned) in [(9, 0), (8, 1)] {
        let mut g = setup(&db, &[QUICKBLADER; 9][..held], 0);
        common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 10]);
        common::player_mut(&mut g, Seat::First).leader_area.crests = vec![crest(10564122, None)];
        common::player_mut(&mut g, Seat::First).board = vec![unit(600, CORNERED_MAIDEN, 1, 3)];
        g.step(&db, Action::Evolve { unit: 0 }).unwrap();
        assert_eq!(g.player(Seat::First).board.len(), 1 + summoned);
    }
}
