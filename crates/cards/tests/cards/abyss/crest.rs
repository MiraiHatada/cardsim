//! リーダーが持つクレスト。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use crate::common::test_id;
use cardsim_core::{Action, CardId, Evolution, Keywords, Seat};

/// 自分のフォロワーの【ファンファーレ】と【エンハンス】を止めるクレストは、フォロワーをプレイするときに判定する [rule:play.fanfare-enhance-suppressed]。
/// 通常のコストを払い、デメリットのファンファーレも働かない。
#[test]
fn milteo_luzon_crest_suppresses_fanfare_and_enhance() {
    let db = common::card_db();

    let mut g = setup(&db, &[NIGHT_OGRE, RELIEVE_WOLF], 6);
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![cardsim_core::Crest {
        id: test_id(800),
        card: CardId::new(MILTEO_LUZON_CREST),
        countdown: None,
        once_used: false,
        options_used: 0,
        seq_step: 0,
    }];

    // (card:10051120) のファンファーレは働かず、プレイしたフォロワーは進化する。
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.life, 20);
    assert_eq!(me.board[0].evolution, Evolution::Evolved);

    // (card:10551110) をPP 6でプレイしても通常コストで出て進化し、+0/+6はしない。
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    // 残りPPは6 - 3 - 2 = 1。
    assert_eq!(me.pp, 1);
    let wolf = &me.board[1];
    assert_eq!(wolf.card, CardId::new(RELIEVE_WOLF));
    assert_eq!(wolf.evolution, Evolution::Evolved);
    // 進化の+2/+2だけで、エンハンスの+0/+6は付かない。
    assert_eq!((wolf.atk, wolf.life), (4, 4));
    assert!(!wolf.keywords.contains(Keywords::BARRIER));
}

/// (card:10554112) を持ち、残り4PPで(card:10152110) をプレイする。
/// 【エンハンス_4】は働かず2PPを払う《カードQ&A:10554110》 《FAQ:5g_ce_zeqr7v》 [rule:play.fanfare-enhance-suppressed]。
#[test]
fn milteo_luzon_crest_suppresses_mino_enhance_and_its_cost() {
    let db = common::card_db();
    let mut g = setup(&db, &[10152110], 4);
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![cardsim_core::Crest {
        id: test_id(800),
        card: CardId::new(MILTEO_LUZON_CREST),
        countdown: None,
        once_used: false,
        options_used: 0,
        seq_step: 0,
    }];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.pp, 2, "pays the normal cost 2, not enhance 4");
    assert_eq!(me.board[0].card, CardId::new(10152110));
    assert_eq!(me.board[0].evolution, Evolution::Evolved);
    assert!(
        !me.board[0].keywords.contains(Keywords::RUSH)
            && !me.board[0].keywords.contains(Keywords::BANE),
        "the enhanced keywords do not apply"
    );
}

/// 《文面:10554112》
///
/// プレイしたフォロワーが解決前に場を離れてもパニックせず、次にプレイしたフォロワーは進化する [rule:play.follower-played-gone]。
#[test]
fn milteo_luzon_crest_handles_the_played_follower_leaving_the_board() {
    let db = common::db_with_leaving_follower();
    let mut g = setup(&db, &[common::LEAVING_FOLLOWER, QUICKBLADER], 2);
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![cardsim_core::Crest {
        id: test_id(800),
        card: CardId::new(MILTEO_LUZON_CREST),
        countdown: None,
        once_used: false,
        options_used: 0,
        seq_step: 0,
    }];
    let moments = g.step_recording(&db, Action::Play { hand: 0 }).unwrap();
    assert!(
        moments.iter().any(|m| matches!(
            m.event,
            cardsim_core::ViewEvent::AbilityFired { card, .. } if card == CardId::new(MILTEO_LUZON_CREST)
        )),
        "the crest works even though the played follower left"
    );
    assert!(
        g.player(Seat::First).board.is_empty(),
        "the played follower returned to hand"
    );
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let board = &g.player(Seat::First).board;
    assert_eq!(board.len(), 1);
    assert_eq!(board[0].card, CardId::new(QUICKBLADER));
    assert_eq!(
        board[0].evolution,
        Evolution::Evolved,
        "the crest still evolves the next played follower"
    );
}

/// 《文面:10553312》
/// 引いたカードも枚数に数える [rule:resolve.afterwards]。
/// 同じコストのカードを数えるときは、手札でのコスト変更も反映する [rule:cond.hand-same-cost]。
#[test]
fn harsh_okubahana_crest_counts_the_drawn_card() {
    let db = common::card_db();
    for (in_hand, skeleton) in [(3, true), (2, false)] {
        let mut g = setup(&db, &vec![QUICKBLADER; in_hand], 1);
        common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 10]);
        let me = common::player_mut(&mut g, Seat::First);
        me.leader_area.crests.push(cardsim_core::Crest {
            id: test_id(800),
            card: CardId::new(HARSH_OKUBAHANA_CREST),
            countdown: Some(2),
            once_used: false,
            options_used: 0,
            seq_step: 0,
        });
        g.step(&db, Action::EndTurn).unwrap();
        let board = &g.player(Seat::First).board;
        assert_eq!(
            board.iter().any(|u| u.card == CardId::new(SKELETON)),
            skeleton,
            "{in_hand} in hand"
        );
    }
}

/// 同じコストのカードが4枚あるかは、手札でのコスト変更を反映して判定する [rule:cond.hand-same-cost]。
#[test]
fn harsh_okubahana_crest_uses_current_hand_costs() {
    let db = common::card_db();
    // 元のコスト2のカード2枚を1に下げ、元のコスト1のカード2枚と揃える。
    // コスト1のカードを引くと、元のコストが1のカードは3枚、現在のコストが1のカードは5枚になる。
    let mut g = setup(&db, &[QUICKBLADER, QUICKBLADER, 10001110, 10001110], 1);
    for h in &mut common::player_mut(&mut g, Seat::First).hand[2..] {
        h.state_mut().cost = cardsim_core::Timed::settled(-1);
    }
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 10]);
    common::player_mut(&mut g, Seat::First)
        .leader_area
        .crests
        .push(cardsim_core::Crest {
            id: test_id(800),
            card: CardId::new(HARSH_OKUBAHANA_CREST),
            countdown: Some(2),
            once_used: false,
            options_used: 0,
            seq_step: 0,
        });
    g.step(&db, Action::EndTurn).unwrap();
    let board = &g.player(Seat::First).board;
    assert!(
        board.iter().any(|u| u.card == CardId::new(SKELETON)),
        "four cost-1 cards after the draw, counting the reduced cost-2 cards"
    );
}

/// 手札が4枚以上あっても、同じコストが4枚そろっていなければ条件を満たさない [rule:cond.hand-same-cost]。
#[test]
fn harsh_okubahana_crest_needs_four_cards_of_the_same_cost() {
    let db = common::card_db();
    // コスト1が2枚とコスト2が2枚の手札に、コスト1を1枚引く。5枚あるが同じコストは3枚まで。
    let mut g = setup(&db, &[QUICKBLADER, QUICKBLADER, 10001110, 10001110], 1);
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 10]);
    common::player_mut(&mut g, Seat::First)
        .leader_area
        .crests
        .push(cardsim_core::Crest {
            id: test_id(800),
            card: CardId::new(HARSH_OKUBAHANA_CREST),
            countdown: Some(2),
            once_used: false,
            options_used: 0,
            seq_step: 0,
        });
    g.step(&db, Action::EndTurn).unwrap();
    let board = &g.player(Seat::First).board;
    assert!(
        !board.iter().any(|u| u.card == CardId::new(SKELETON)),
        "five cards in hand but only three share a cost"
    );
}

/// 《文面:10153140》
/// 《文面:10153142》
/// 自分のターン終了時に両方のリーダーが1ダメージを受け、次の自分のターン開始時にカウントが1減る。
#[test]
fn baruto_crest_damages_all_leaders_at_turn_end() {
    let db = common::card_db();
    let mut g = setup(&db, &[10153140], 3);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(me.leader_area.crests[0].card, CardId::new(BOUNTY_CREST));
    assert_eq!(me.leader_area.crests[0].countdown, Some(4));
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(g.player(Seat::First).life, 19);
    assert_eq!(g.player(Seat::Second).life, 19);
    // クレストのカウントダウンもアミュレットと同じく、自分のターン開始時に1減る [rule:crest.countdown]。
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        g.player(Seat::First).leader_area.crests[0].countdown,
        Some(3)
    );
}

/// 《文面:10254122》
/// 自分のターンが始まるとリアニメイトが働く。
#[test]
fn karon_crest_reanimates_at_turn_start() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    let me = common::player_mut(&mut g, Seat::First);
    me.tally.destroyed_followers = vec![CardId::new(ALMEIDA)];
    me.leader_area.crests = vec![cardsim_core::Crest {
        id: test_id(800),
        card: CardId::new(KARON_CREST),
        countdown: Some(2),
        once_used: false,
        options_used: 0,
        seq_step: 0,
    }];
    g.step(&db, Action::EndTurn).unwrap(); // 自分のターン終了
    g.step(&db, Action::EndTurn).unwrap(); // 相手のターン終了 → 自分のターン開始
    let me = g.player(Seat::First);
    assert!(
        me.board.iter().any(|u| u.card == CardId::new(ALMEIDA)),
        "reanimate 3 at turn start"
    );
}

/// カウントダウンが0になるターンにも、そのクレストの「自分のターン開始時」は働く [rule:crest.countdown]。
#[test]
fn karon_crest_reanimates_on_the_turn_its_countdown_reaches_zero() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    let me = common::player_mut(&mut g, Seat::First);
    me.tally.destroyed_followers = vec![CardId::new(ALMEIDA)];
    me.leader_area.crests = vec![cardsim_core::Crest {
        id: test_id(800),
        card: CardId::new(KARON_CREST),
        countdown: Some(1),
        once_used: false,
        options_used: 0,
        seq_step: 0,
    }];
    g.step(&db, Action::EndTurn).unwrap(); // 自分のターン終了
    g.step(&db, Action::EndTurn).unwrap(); // 相手のターン終了 → 自分のターン開始
    let me = g.player(Seat::First);
    assert!(
        me.leader_area.crests.is_empty(),
        "countdown 0 loses the crest"
    );
    assert!(
        me.board.iter().any(|u| u.card == CardId::new(ALMEIDA)),
        "reanimate 3 on the last turn"
    );
}

/// 《文面:11054120》
///
/// 【守護】を持ち、【進化時】でクレストを得る。
#[test]
fn doomsday_change_gremory_has_ward_and_gains_the_crest() {
    let db = common::card_db();
    assert!(
        db.get(CardId::new(11054120))
            .keywords
            .contains(Keywords::WARD)
    );

    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![card_on_board(&db, 600, 11054120)];
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(
        g.player(Seat::First).leader_area.crests[0].card,
        CardId::new(11054122)
    );
}

/// 《文面:11054122》
#[test]
fn doomsday_change_crest_adds_two_to_the_cemetery_at_turn_end() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First)
        .leader_area
        .crests
        .push(cardsim_core::Crest {
            id: common::test_id(700),
            card: CardId::new(11054122),
            countdown: None,
            once_used: false,
            options_used: 0,
            seq_step: 0,
        });

    g.step(&db, Action::EndTurn).unwrap();

    assert_eq!(g.player(Seat::First).cemetery, 2);
}

// (card:11154112) は、自分のターン中にリーダーがダメージを受けると【突進】つきの(card:90051120) を出す。
// 【ファンファーレ】でクレストを得た直後のダメージにも反応する [rule:damage.leader-damaged-trigger]。
#[test]
fn vania_crest_summons_a_rushing_bat_for_damage_on_the_own_turn() {
    let db = common::card_db();
    let mut g = setup(&db, &[VANIA], 5);
    let own = g.player(Seat::First).life;
    let enemy = g.player(Seat::Second).life;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).life, own - 1);
    assert_eq!(g.player(Seat::Second).life, enemy - 1);
    let me = g.player(Seat::First);
    assert_eq!(me.leader_area.crests[0].card, CardId::new(VANIA_CREST));
    assert_eq!(me.leader_area.crests[0].countdown, Some(3));
    assert_eq!(me.board.len(), 2);
    assert_eq!(me.board[1].card, CardId::new(BAT));
    assert!(me.board[1].keywords.contains(Keywords::RUSH));
}

#[test]
fn vania_crest_is_silent_for_damage_on_the_opponents_turn() {
    let db = common::card_db();
    let mut g = setup(&db, &[VANIA], 5);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    common::player_mut(&mut g, Seat::First).board.clear();
    common::player_mut(&mut g, Seat::Second).board = vec![unit(950, QUICKBLADER, 2, 2)];
    g.step(&db, Action::EndTurn).unwrap();
    let own = g.player(Seat::First).life;
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Leader,
        },
    )
    .unwrap();
    assert_eq!(g.player(Seat::First).life, own - 2);
    assert!(g.player(Seat::First).board.is_empty());
}

// 実機：クレスト1つとカウント1の(card:10362210) を持ち、【アクト】で割ってリーダーが【バリア】を持つ。
// 続けて(card:11154110)、(card:11153310) の順にプレイする。
// 【バリア】で0になったダメージでも(card:90051120) が出て、雪遊びは(card:90001140) を出す [rule:damage.leader-damaged-zero]。
#[test]
fn a_barriered_leader_still_gets_the_bat_and_the_wild_snowman_from_vanias_damage() {
    const TEMPLE: u32 = 10362210; // (card:10362210)
    const SNACK_CREST: u32 = 11103312; // (card:11103312)
    let db = common::card_db();
    let mut g = setup(&db, &[VANIA, SNOW_DAY], 7);
    let me = common::player_mut(&mut g, Seat::First);
    me.life = 10;
    let mut temple = card_on_board(&db, 600, TEMPLE);
    temple.countdown = Some(1);
    me.board = vec![temple];
    me.leader_area.crests = vec![cardsim_core::Crest {
        id: test_id(800),
        card: CardId::new(SNACK_CREST),
        countdown: Some(4),
        once_used: false,
        options_used: 0,
        seq_step: 0,
    }];
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).life, 12, "the temple heals 2");

    let moments = g
        .step_recording(&db, Action::Play { hand: 0 })
        .expect("vania is played");
    assert_eq!(
        common::event_trace(&moments),
        vec![
            format!("played First {VANIA}"),
            format!("entered First {VANIA}"),
            format!("crest gained First {VANIA_CREST}"),
            "leader damaged First 0".to_string(),
            "leader damaged Second 1".to_string(),
            format!("fired First {VANIA_CREST}"),
            format!("entered First {BAT}"),
            format!("keywords changed {BAT}"),
        ],
        "the damage absorbed by the barrier still fires the crest"
    );
    assert_eq!(g.player(Seat::First).life, 12);

    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let board: Vec<u32> = g
        .player(Seat::First)
        .board
        .iter()
        .map(|u| u.card.raw())
        .collect();
    assert_eq!(board, vec![VANIA, BAT, WILD_SNOWMAN]);
}

/// 《文面:10153142》
/// 両方のリーダーの体力が1で持ち主がターンを終えると、相手の勝ち 《カードQ&A:10153140》。
#[test]
fn baruto_crest_at_one_life_each_gives_the_opponent_the_win() {
    let db = common::card_db();
    let mut g = setup(&db, &[10153140], 3);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    common::player_mut(&mut g, Seat::First).life = 1;
    common::player_mut(&mut g, Seat::Second).life = 1;
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        g.phase,
        cardsim_core::Phase::Over(cardsim_core::Outcome::Win(Seat::Second))
    );
}
