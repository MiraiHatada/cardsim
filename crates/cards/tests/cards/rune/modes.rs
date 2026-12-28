//! 【モード】：選んだモードだけが働く効果と、モードの選択。

use super::*;
use crate::common;

// 【モード】の選択肢は、能力の条件を満たさなくても選べる [rule:mode.unmet-selectable] 《カードQ&A:10031110》。
// 条件の部分だけ働かない。
// (card:10031110) の（2）は【土の秘術_1】なので、印0でも選べる。
#[test]
fn the_mode_with_a_sigil_ritual_can_be_picked_without_sigils() {
    let db = common::card_db();

    // 印0: モードは選べるが、+2/+2も【守護】も働かない。
    let mut g = setup(&db, &Setup::main(vec![FLASH], 10));
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Mode(1)));
    let flash = board_unit(&g, Seat::First, FLASH).expect("flash sword mage");
    assert_eq!((flash.atk, flash.life), (2, 2));
    assert!(!flash.keywords.contains(Keywords::WARD));

    // 印1: 4/4と【守護】になり、(card:10031210) は破壊される（2/2 + 2/2）。
    let mut g = setup(&db, &Setup::main(vec![FLASH], 10));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 1)];
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Mode(1)));
    let flash = board_unit(&g, Seat::First, FLASH).expect("flash sword mage");
    assert_eq!((flash.atk, flash.life), (4, 4));
    assert!(flash.keywords.contains(Keywords::WARD));
    assert!(board_unit(&g, Seat::First, CAULDRON).is_none());
}

// 《文面:10031110》
// （1）を選ぶと手札が2回ブーストされる。
#[test]
fn flash_sword_mage_boosts_the_hand_twice() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![FLASH, BLAZE], 10));
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Mode(0))); // （1）を選ぶ。手札は2回ブーストされる
    let blaze = hand_card(&g, BLAZE);
    assert_eq!(blaze.state().spellboosts, 2);
    assert_eq!(blaze.cost(db.get(blaze.card())), 8);
}

// 《文面:10432310》
// （1）で1枚引いて4ダメージ、（2）で2枚引いて4ダメージを2枚に与え、自分も2ダメージ。
#[test]
fn unleash_mode_one_draws_and_damages_one() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![UNLEASH], 4, 7));
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 5]);
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(501, QUICKBLADER, 1, 4, Keywords::NONE, 0)];

    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Mode(0)));

    let me = g.player(Seat::First);
    let opp = g.player(Seat::Second);
    assert_eq!(me.hand.len(), 1);
    assert_eq!(me.life, 20);
    assert_eq!(opp.board.len(), 0);
}

// (card:10432310) の（2）：2枚引いて4ダメージを2枚に与え、自分も2ダメージ。
#[test]
fn unleash_mode_two_draws_two_and_hits_two() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![UNLEASH], 4, 7));
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 5]);
    let opp = common::player_mut(&mut g, Seat::Second);
    opp.board
        .push(unit(501, QUICKBLADER, 1, 4, Keywords::NONE, 0));
    opp.board
        .push(unit(502, QUICKBLADER, 1, 4, Keywords::NONE, 0));

    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Mode(1)));

    let me = g.player(Seat::First);
    let opp = g.player(Seat::Second);
    assert_eq!(me.hand.len(), 2);
    assert_eq!(me.life, 18);
    assert_eq!(opp.board.len(), 0);
}

// (card:10633310) の（1）：(card:10631110) 1体を出し、+1/+0と【疾走】を与える。
#[test]
fn celestial_love_mode_one_summons_one_with_storm() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![CELESTIAL_LOVE], 4, 7));
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Mode(0)));

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(CELESTIAL_HAND));
    assert_eq!((me.board[0].atk, me.board[0].life), (2, 1));
    assert!(me.board[0].keywords.contains(Keywords::STORM));
}

// (card:10633310) の（2）：(card:10631110) 2体を出し、+1/+0を与える。
#[test]
fn celestial_love_mode_two_summons_two() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![CELESTIAL_LOVE], 4, 7));
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Mode(1)));

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2);
    assert_eq!((me.board[0].atk, me.board[0].life), (2, 1));
    assert_eq!((me.board[1].atk, me.board[1].life), (2, 1));
    assert!(!me.board[0].keywords.contains(Keywords::STORM));
}

// (card:10633310) の【エンハンス_6】：すべてのモードが働き、(card:10631110) が計3体出る。
#[test]
fn celestial_love_enhance_six_summons_three() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![CELESTIAL_LOVE], 6, 7));
    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 3);
    assert_eq!((me.board[0].atk, me.board[0].life), (2, 1));
    assert!(me.board[0].keywords.contains(Keywords::STORM));
    assert_eq!((me.board[1].atk, me.board[1].life), (2, 1));
    assert_eq!((me.board[2].atk, me.board[2].life), (2, 1));
}

// 《文面:11031120》
// （1）は土の印を1使って2ダメージ。
#[test]
fn trick_witch_mode_one_spends_a_sigil_and_deals_two() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![TRICK_WITCH], 2));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 1)];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 4, Keywords::NONE, 0)];

    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Mode(0)));

    assert_eq!(g.player(Seat::Second).board[0].life, 2, "2 damage");
    assert!(
        board_unit(&g, Seat::First, CAULDRON).is_none(),
        "the last sigil is spent"
    );
}

// (card:11031120) の（2）：土の印が無ければ(card:90031210) を出して、その印を2にする [rule:earth-sigil.add]。
#[test]
fn trick_witch_mode_two_adds_two_sigils() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![TRICK_WITCH], 2));
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Mode(1)));

    let token = board_unit(&g, Seat::First, SIGIL_SHARD).expect("the sigil shard");
    assert_eq!(token.sigils, 2);
}

/// (card:10732310)。
const HAPHAZARD_SNACKING: u32 = 10732310;
/// (card:10234110)。
const LILANTHIM: u32 = 10234110;

/// 先攻が(card:10354110) の信仰で【モード】を2つ選べるようにする。
fn grant_an_extra_mode(g: &mut Game) {
    use cardsim_core::{Faith, Gained, Rewrite};
    common::player_mut(g, Seat::First)
        .leader_area
        .faiths
        .push(Faith {
            source: CardId::new(10354110),
            value: 0,
            granted: vec![Gained::Rewrite(Rewrite::ModeCountPlus(1))],
        });
}

/// 《文面:10732310》
///
/// 選択肢ごとに別の能力として働くので、（1）で増えた土の印で（2）の【土の秘術】を払える [rule:mode.options-separate]。
/// 実機では土の印1でこの2つが働くと、+4、-2の順に変わって3になり、2ダメージが入った。
#[test]
fn a_later_mode_pays_with_the_sigils_an_earlier_mode_added() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![HAPHAZARD_SNACKING], 10));
    grant_an_extra_mode(&mut g);
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 1)];
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(501, QUICKBLADER, 1, 5, Keywords::NONE, 0),
        unit(502, QUICKBLADER, 1, 5, Keywords::NONE, 0),
    ];

    // 選択肢が2つしかないので、選択を求めずに両方が働く。
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(g.phase, Phase::Main(Seat::First));

    let cauldron = board_unit(&g, Seat::First, CAULDRON).expect("sigils are left");
    assert_eq!(cauldron.sigils, 3, "1 + 4 - 2");
    let lives: Vec<i32> = g
        .player(Seat::Second)
        .board
        .iter()
        .map(|u| u.life)
        .collect();
    assert_eq!(lives, vec![3, 3]);
}

/// 《文面:10432310》
/// 《文面:10234110》
///
/// （1）で破壊されたフォロワーの【ラストワード】は、選んだすべての選択肢の後ろに並ぶ [rule:mode.options-separate]。
/// 【ラストワード】で出るフォロワーは（2）の処理が終わってから場に出るので、4ダメージを受けない。
#[test]
fn an_ability_triggered_by_a_mode_waits_for_the_remaining_modes() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![UNLEASH], 4, 7));
    grant_an_extra_mode(&mut g);
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 5]);
    let mut lilanthim = unit_from_db(&db, 501, LILANTHIM);
    lilanthim.life = 4;
    let old_id = lilanthim.id;
    common::player_mut(&mut g, Seat::Second).board = vec![lilanthim, earth_sigil_amulet(502, 2)];

    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(g.phase, Phase::Main(Seat::First));

    let new = board_unit(&g, Seat::Second, LILANTHIM).expect("summoned by the last words");
    assert_ne!(new.id, old_id);
    assert_eq!((new.atk, new.life), (5, 5));
    assert!(
        board_unit(&g, Seat::Second, CAULDRON).is_none(),
        "2 sigils are paid"
    );
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 3, "1 card by (1) and 2 by (2)");
    assert_eq!(me.life, 18, "(2) damaged my leader");
}

/// 土の印が2以下でも（3）を選べるが、【土の秘術_3】は働かない 《カードQ&A:10132310》。
#[test]
fn sagelight_teachings_offers_the_rite_mode_without_enough_sigils() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![10132310], 10));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 2)];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(7001, QUICKBLADER, 1, 5, Keywords::NONE, 1)];
    step(&mut g, &db, Action::Play { hand: 0 });
    assert!(
        g.legal_actions(&db)
            .contains(&Action::Choose(Pick::Mode(2)))
    );
    step(&mut g, &db, Action::Choose(Pick::Mode(2)));
    assert_eq!(g.player(Seat::Second).board[0].life, 5);
    assert_eq!(board_unit(&g, Seat::First, CAULDRON).unwrap().sigils, 2);
    assert!(g.player(Seat::First).hand.is_empty());
}

/// 【進化時】に【ファンファーレ】と同じ能力が働くときも、【モード】を改めて選べる 《カードQ&A:10234120》 [rule:mode.choose-again]。
#[test]
fn norman_chooses_a_mode_again_on_evolve() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![10234120], 6, 10));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 2)];
    common::player_mut(&mut g, Seat::First).life = 10;
    common::set_deck(&mut g, Seat::First, &[WISDOM; 5]);
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Mode(2)));
    assert_eq!(g.player(Seat::First).life, 14);
    step(&mut g, &db, Action::Evolve { unit: 1 });
    step(&mut g, &db, Action::Choose(Pick::Mode(1)));
    assert_eq!(hand_ids(&g, Seat::First), vec![WISDOM; 3]);
    assert!(
        board_unit(&g, Seat::First, CAULDRON).is_none(),
        "1 + 1 sigils"
    );
}
