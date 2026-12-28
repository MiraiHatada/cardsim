//! クレストの獲得・カウントダウン・ターン終了時の効果。

use super::*;
use crate::common;
use cardsim_core::Evolution;
use cardsim_core::effect::{Effect, Target as EffectTarget};
use cardsim_core::state::Faith;

/// 《文面:10163130》
///
/// 《文面:10163132》
///
/// 破壊でクレストを持ち、カウント0で【疾走】つきで戻る。
#[test]
fn lapis_crest_summons_it_with_storm() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 600, LAPIS)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 10, 10)];
    attack(&mut g, &db, 0, cardsim_core::Target::Follower(0));
    let me = g.player(Seat::First);
    assert!(me.board.is_empty());
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(me.leader_area.crests[0].card, CardId::new(LAPIS_CREST));
    assert_eq!(me.leader_area.crests[0].countdown, Some(2));
    common::player_mut(&mut g, Seat::First).leader_area.crests[0].countdown = Some(1);
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    let me = g.player(Seat::First);
    assert!(me.leader_area.crests.is_empty(), "disappears at count 0");
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(LAPIS));
    assert!(
        me.board[0].keywords.contains(Keywords::STORM),
        "it gains storm"
    );
}

/// すでに(card:10163132) を持つとき、2つ目は持たない。《カードQ&A:10163130》
#[test]
fn lapis_does_not_stack_a_second_crest() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 600, LAPIS)];
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![crest(LAPIS_CREST, Some(2))];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 10, 10)];
    attack(&mut g, &db, 0, cardsim_core::Target::Follower(0));
    assert_eq!(
        g.player(Seat::First).leader_area.crests.len(),
        1,
        "does not gain a second crest"
    );
}

/// 《文面:10263310》
///
/// 《文面:10263312》
///
/// 10回復してクレストを持ち、カウント0で10ダメージ。
#[test]
fn grace_heals_ten_and_its_crest_damages_ten() {
    let db = common::card_db();
    let mut g = setup(&db, &[10263310], 4);
    common::player_mut(&mut g, Seat::First).life = 10;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).life, 20, "heals the leader by 10");
    let me = g.player(Seat::First);
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(me.leader_area.crests[0].card, CardId::new(GRACE_CREST));
    assert_eq!(me.leader_area.crests[0].countdown, Some(2));
    common::player_mut(&mut g, Seat::First).leader_area.crests[0].countdown = Some(1);
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    let me = g.player(Seat::First);
    assert!(me.leader_area.crests.is_empty());
    assert_eq!(me.life, 10, "deals 10 damage to the leader");
}

/// 《文面:10364110》
///
/// クレストを1つ持ち、超進化で相手のフォロワーの攻撃力を4にする。
#[test]
fn himeka_gains_the_crest_and_sets_enemy_attack_to_4() {
    let db = common::card_db();
    let mut g = setup(&db, &[HIMEKA], 10);
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 9), unit(701, QUICKBLADER, 6, 9)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        g.player(Seat::First).leader_area.crests.len(),
        1,
        "gains 1 crest"
    );
    assert_eq!(
        g.player(Seat::First).leader_area.crests[0].card,
        CardId::new(HIMEKA_CREST)
    );
    assert_eq!(
        g.player(Seat::First).leader_area.crests[0].countdown,
        Some(4)
    );

    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!((opp.board[0].atk, opp.board[1].atk), (4, 4), "becomes 4");
}

/// 《文面:10264122》
///
/// 進化でクレストを持ち、後から出した【守護】のフォロワーが+1/+2。
#[test]
fn wilbert_crest_buffs_an_entering_ward_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &[WILBERT, 10161120], 9);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(me.leader_area.crests[0].card, CardId::new(WILBERT_CREST));
    assert_eq!(
        me.leader_area.crests[0].countdown, None,
        "a permanent crest"
    );
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    let shielder = me
        .board
        .iter()
        .find(|u| u.card == CardId::new(10161120))
        .expect("saint shielder");
    assert_eq!(
        (shielder.atk, shielder.life),
        (3, 3),
        "saint shielder 2/1 gains +1/+2"
    );
}

/// (card:10264122) は出来事の時点のキーワードで照合する [rule:resolve.subject-filter-at-event]。
/// フォロワーが場に出た時点で【守護】を持っていれば、解決前に失っても+1/+2する。
#[test]
fn wilbert_crest_checks_the_ward_at_the_enter_event() {
    const SAINT_SHIELDER: u32 = 10161120;
    let db = common::db_with_spell(Effect::Seq(vec![
        Effect::Summon(CardId::new(SAINT_SHIELDER), 1.into()),
        Effect::Lose(EffectTarget::Summoned, Keywords::WARD),
    ]));
    let mut g = setup(&db, &[common::TEST_SPELL], 0);
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![crest(WILBERT_CREST, None)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let shielder = g
        .player(Seat::First)
        .board
        .iter()
        .find(|u| u.card == CardId::new(SAINT_SHIELDER))
        .expect("saint shielder");
    assert!(!shielder.keywords.contains(Keywords::WARD));
    assert_eq!(
        (shielder.atk, shielder.life),
        (3, 3),
        "the crest saw ward when the follower entered"
    );

    let db = common::db_with_spell(Effect::Summon(CardId::new(QUICKBLADER), 1.into()));
    let mut g = setup(&db, &[common::TEST_SPELL], 0);
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![crest(WILBERT_CREST, None)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let quickblader = &g.player(Seat::First).board[0];
    assert_eq!(
        (quickblader.atk, quickblader.life),
        (1, 1),
        "a follower without ward is not buffed"
    );
}

/// 《文面:10361110》
///
/// クレストを持ち、カウントダウンは4。
#[test]
fn affirmer_fanfare_gains_the_crest() {
    let db = common::card_db();
    let mut g = setup(&db, &[AFFIRMER], 2);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(me.leader_area.crests[0].card, CardId::new(AFFIRM_CREST));
    assert_eq!(me.leader_area.crests[0].countdown, Some(4));
}

/// 《文面:10361112》
///
/// 攻撃していなければ、同じ1枚が-2/-0と【守護】を受ける。
#[test]
fn affirm_crest_buffs_a_follower_at_turn_end() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![crest(AFFIRM_CREST, Some(4))];
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];
    g.step(&db, Action::EndTurn).unwrap();
    let u = &g.player(Seat::First).board[0];
    assert_eq!(u.atk, -1, "attack becomes -1 after -2/-0");
    assert_eq!(u.life, 1);
    assert!(u.keywords.contains(Keywords::WARD), "gains ward");
}

/// (card:10361112)。フォロワーが攻撃したターンは働かない。
#[test]
fn affirm_crest_does_nothing_after_an_attack() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![crest(AFFIRM_CREST, Some(4))];
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];
    attack(&mut g, &db, 0, cardsim_core::Target::Leader);
    g.step(&db, Action::EndTurn).unwrap();
    let u = &g.player(Seat::First).board[0];
    assert_eq!((u.atk, u.life), (1, 1));
    assert!(
        !u.keywords.contains(Keywords::WARD),
        "the no-attack condition is not met"
    );
}

/// 《文面:10362110》
///
/// クレストを持ち、カウントダウンは4。
#[test]
fn prayer_fanfare_gains_the_crest() {
    let db = common::card_db();
    let mut g = setup(&db, &[PRAYER], 3);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(me.leader_area.crests[0].card, CardId::new(PRAYER_CREST));
    assert_eq!(me.leader_area.crests[0].countdown, Some(4));
    assert!(me.board[0].keywords.contains(Keywords::WARD));
}

/// 《文面:10362112》
///
/// 攻撃していなければ1回復。
#[test]
fn prayer_crest_heals_at_turn_end() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).life = 15;
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![crest(PRAYER_CREST, Some(4))];
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(g.player(Seat::First).life, 16);
}

/// (card:10362112)。攻撃したターンは回復しない。
#[test]
fn prayer_crest_does_not_heal_after_an_attack() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).life = 15;
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![crest(PRAYER_CREST, Some(4))];
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];
    attack(&mut g, &db, 0, cardsim_core::Target::Leader);
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(g.player(Seat::First).life, 15);
}

/// 《文面:10362210》
///
/// クレスト2つならカウントが4 → 2。
#[test]
fn temple_engage_uses_the_crest_count() {
    let db = common::card_db();
    let mut g = setup(&db, &[TEMPLE], 3);
    common::player_mut(&mut g, Seat::First).leader_area.crests =
        vec![crest(AFFIRM_CREST, Some(4)), crest(PRAYER_CREST, Some(4))];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).board[0].countdown, Some(4));
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    assert_eq!(
        g.player(Seat::First).board[0].countdown,
        Some(2),
        "X = 2 crests"
    );
}

/// クレストの数を数えるとき【信仰】は含めない。《カードQ&A:10362210》
#[test]
fn temple_engage_does_not_count_faith() {
    let db = common::card_db();
    let mut g = setup(&db, &[TEMPLE], 3);
    let me = common::player_mut(&mut g, Seat::First);
    me.leader_area.crests = vec![crest(AFFIRM_CREST, Some(4))];
    me.leader_area.faiths = vec![Faith {
        source: CardId::new(10664120), // (card:10664120) 【信仰】
        value: 3,
        granted: Vec::new(),
    }];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    assert_eq!(
        g.player(Seat::First).board[0].countdown,
        Some(3),
        "4 minus 1 crest (faith 3 is not counted)"
    );
}

/// 《文面:10363110》
///
/// 破壊してから進化でクレスト。
#[test]
fn unifier_fanfare_and_evolve_crest() {
    let db = common::card_db();
    let mut g = setup(&db, &[UNIFIER], 5);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 5, 5)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert!(g.player(Seat::Second).board.is_empty());
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(me.leader_area.crests[0].card, CardId::new(UNITY_CREST));
    assert_eq!(me.leader_area.crests[0].countdown, Some(4));
}

/// 《文面:10363112》
///
/// 体力4のフォロワーだけを引く。
#[test]
fn unity_crest_draws_a_four_life_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![crest(UNITY_CREST, Some(4))];
    let mut deck = common::deck_cards(&mut g, QUICKBLADER, 2); // 1/1
    deck.extend(common::deck_cards(&mut g, AFFIRMER, 2)); // 0/4
    common::player_mut(&mut g, Seat::First).deck = deck.into();
    g.step(&db, Action::EndTurn).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 1);
    assert_eq!(
        me.hand[0].card(),
        CardId::new(AFFIRMER),
        "a follower with 4 life"
    );
}

/// 《文面:10363210》
///
/// クレスト2つでカウントが4 → 2。
#[test]
fn radiant_disappointment_engage_uses_the_crest_count() {
    let db = common::card_db();
    let mut g = setup(&db, &[RADIANT_DISAPPOINTMENT], 4);
    common::player_mut(&mut g, Seat::First).leader_area.crests =
        vec![crest(AFFIRM_CREST, Some(4)), crest(PRAYER_CREST, Some(4))];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).board[0].countdown, Some(2));
}

/// (card:10363210) の【アクト】で数えるクレストに【信仰】は含まれない《カードQ&A:10363210》。
#[test]
fn radiant_disappointment_engage_does_not_count_faith() {
    let db = common::card_db();
    let mut g = setup(&db, &[RADIANT_DISAPPOINTMENT], 4);
    let me = common::player_mut(&mut g, Seat::First);
    me.leader_area.crests = vec![crest(AFFIRM_CREST, Some(4))];
    me.leader_area.faiths = vec![Faith {
        source: CardId::new(10664120),
        value: 3,
        granted: Vec::new(),
    }];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    assert_eq!(
        g.player(Seat::First).board[0].countdown,
        Some(3),
        "4 minus 1 crest; faith 3 is not counted"
    );
}

/// 《文面:10364120》
///
/// トークンを手札に加え、進化で永続のクレストを持つ。
#[test]
fn marwyn_fanfare_adds_the_torrent_and_evolve_gains_the_crest() {
    let db = common::card_db();
    let mut g = setup(&db, &[MARWYN], 4);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 1);
    assert_eq!(me.hand[0].card(), CardId::new(DESPAIR_TORRENT));
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(me.leader_area.crests[0].card, CardId::new(MARWYN_CREST));
    assert_eq!(me.leader_area.crests[0].countdown, None);
}

/// 《文面:90064310》
///
/// 消滅させ（墓場には行かない）、クレストのカウントを1増やす。永続のクレストは変わらない。
#[test]
fn despair_torrent_banishes_and_raises_crest_countdowns() {
    let db = common::card_db();
    let mut g = setup(&db, &[DESPAIR_TORRENT], 2);
    common::player_mut(&mut g, Seat::First).leader_area.crests =
        vec![crest(MARWYN_CREST, None), crest(AFFIRM_CREST, Some(4))];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 5, 5)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(
        me.leader_area.crests[0].countdown, None,
        "the permanent crest does not change"
    );
    assert_eq!(
        me.leader_area.crests[1].countdown,
        Some(5),
        "raises the countdown by 1"
    );
    let opp = g.player(Seat::Second);
    assert!(opp.board.is_empty());
    assert_eq!(opp.cemetery, 0, "banished");
}

/// 《文面:10364122》
///
/// X = クレスト2。余りはリーダーに与える。
#[test]
fn marwyn_crest_splits_crest_count_damage_at_turn_end() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).leader_area.crests =
        vec![crest(MARWYN_CREST, None), crest(AFFIRM_CREST, Some(4))];
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 1)];
    g.step(&db, Action::EndTurn).unwrap();
    let opp = g.player(Seat::Second);
    assert!(
        opp.board.is_empty(),
        "the 1-life follower takes 1 damage and is destroyed"
    );
    assert_eq!(opp.life, 19, "the remaining 1 goes to the leader");
}

/// 自分が持つクレストの数には、その数を参照するクレスト自身も含める [rule:crest.count-includes-self]。
#[test]
fn marwyn_crest_counts_itself_in_the_crest_count() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![crest(MARWYN_CREST, None)];
    g.step(&db, Action::EndTurn).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.life, 19, "X = 1 with only the triggering crest itself");
}

/// (card:10364122) のXを求めるとき、【信仰】は数えない《カードQ&A:10364120》。
#[test]
fn marwyn_crest_does_not_count_faith() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    let me = common::player_mut(&mut g, Seat::First);
    me.leader_area.crests = vec![crest(MARWYN_CREST, None), crest(AFFIRM_CREST, Some(4))];
    me.leader_area.faiths = vec![Faith {
        source: CardId::new(10664120),
        value: 3,
        granted: Vec::new(),
    }];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 5)];
    g.step(&db, Action::EndTurn).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1);
    assert_eq!(opp.board[0].life, 3, "X = 2 crests, not 5 with faith");
    assert_eq!(opp.life, 20, "no leftover damage to the leader");
}

/// 《文面:11063312》
#[test]
fn barren_testimony_crest_heals_and_adds_evidence_at_turn_start() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).life = 15;
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![crest(11063312, Some(2))];

    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap();

    let me = g.player(Seat::First);
    assert_eq!(me.life, 16, "1 healed");
    assert!(
        me.hand.iter().any(|h| h.card() == CardId::new(90001210)),
        "one evidence"
    );
}

// 実機：進化前の(card:10961110) とカウント1の(card:10161210) が場にあり、そのターンに(card:11063310) でクレストを得る。
// 次の自分のターン開始時に、クレストで1回復し(card:90001210) を手札に加えてからカウントを減らす。
// 次に教会が破壊され、構成員が進化してから教会の【ラストワード】で2枚引く [rule:turn-start.order] [rule:resolve.queue-order]。
#[test]
fn barren_testimony_crest_heals_before_the_countdowns_and_member_evolves_before_the_church_draws() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.life = 15;
        me.board = vec![
            unit(600, ORDINANCE_MEMBER, 2, 2),
            amulet(601, GENTLE_CHURCH, Some(1)),
        ];
        me.leader_area.crests = vec![crest(11063312, Some(2))];
    }
    g.step(&db, Action::EndTurn).expect("the first turn ends");
    let moments = g
        .step_recording(&db, Action::EndTurn)
        .expect("the next own turn starts");
    assert_eq!(
        common::event_trace(&moments),
        vec![
            "turn ended Second".to_string(),
            "turn started First".to_string(),
            "fired First 11063312".to_string(),
            "healed First 1".to_string(),
            format!("added First {}", 90001210),
            format!("countdown changed {}", 11063312),
            format!("countdown changed {GENTLE_CHURCH}"),
            format!("destroyed First {GENTLE_CHURCH}"),
            format!("fired First {ORDINANCE_MEMBER}"),
            format!("evolved {ORDINANCE_MEMBER} super=false"),
            format!("fired First {GENTLE_CHURCH}"),
            format!("drawn First {QUICKBLADER}"),
            format!("drawn First {QUICKBLADER}"),
            format!("drawn First {QUICKBLADER}"),
        ],
        "the crest heals and adds first, then countdowns break the church, the member evolves, and the church draws"
    );
    let me = g.player(Seat::First);
    assert_eq!(me.life, 16);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(ORDINANCE_MEMBER));
    assert_eq!(me.board[0].evolution, Evolution::Evolved);
    assert!(
        me.hand.iter().any(|h| h.card() == CardId::new(90001210)),
        "the evidence is in the hand"
    );
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(me.leader_area.crests[0].countdown, Some(1));
}

/// 《文面:11064110》
#[test]
fn rapid_hat_banishes_and_gains_its_crest_with_a_longer_countdown() {
    let db = common::card_db();
    let mut g = setup(&db, &[11064110], 6);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 9, 9)];

    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    let opp = g.player(Seat::Second);
    assert!(opp.board.is_empty(), "the chosen follower is banished");
    assert!(
        g.player(Seat::First)
            .board
            .iter()
            .any(|u| u.card == CardId::new(90061140)),
        "the rabbit is summoned"
    );

    // 【超進化時】は【進化時】のクレストのカウント1に+1する。
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let crest = &g.player(Seat::First).leader_area.crests[0];
    assert_eq!(crest.card, CardId::new(11064112));
    assert_eq!(crest.countdown, Some(2), "countdown 1 plus 1");
}

/// 《文面:11064112》
#[test]
fn rapid_hat_crest_summons_a_rabbit_at_turn_start() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![crest(11064112, Some(1))];

    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap();

    let me = g.player(Seat::First);
    assert!(
        me.board.iter().any(|u| u.card == CardId::new(90061140)),
        "the rabbit is summoned"
    );
    assert!(
        me.leader_area.crests.is_empty(),
        "the countdown 1 crest is gone"
    );
}

/// (card:10864112) は超進化後のフォロワーの攻撃でだけ働き、進化しただけのフォロワーが攻撃しても働かない。
#[test]
fn verdilia_castel_crest_ignores_an_evolved_attacker() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    let mut attacker = common::make_unit(
        600,
        QUICKBLADER,
        CardKind::Follower,
        1,
        5,
        Keywords::NONE,
        0,
    );
    attacker.evolution = Evolution::Evolved;
    let me = common::player_mut(&mut g, Seat::First);
    me.board = vec![attacker];
    me.leader_area.crests = vec![crest(10864112, None)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 0, 5)];
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    )
    .unwrap();
    let attacker = &g.player(Seat::First).board[0];
    assert!(
        !attacker.keywords.contains(Keywords::DOUBLE_ATTACK),
        "ordinary evolution does not fire the crest"
    );
}

/// (card:10864112) を持つ状態で超進化後の(card:10654110) がフォロワーを攻撃する。
/// クレストが働いても攻撃回数の上限は3のまま [rule:combat.attack-limit] 《カードQ&A:10864110》。
#[test]
fn verdilia_castel_crest_keeps_armes_at_three_attacks() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    let mut armes = common::make_unit(
        600,
        10654110,
        CardKind::Follower,
        13,
        13,
        db.get(CardId::new(10654110)).marks() | Keywords::TRIPLE_ATTACK,
        0,
    );
    armes.evolution = Evolution::SuperEvolved;
    let me = common::player_mut(&mut g, Seat::First);
    me.board = vec![armes];
    me.leader_area.crests = vec![crest(10864112, None)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 10)];
    common::player_mut(&mut g, Seat::Second).life = 100;

    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    )
    .unwrap();
    assert_eq!(
        g.player(Seat::Second).board.len(),
        0,
        "Armes destroys its combat opponent"
    );
    let armes = &g.player(Seat::First).board[0];
    assert!(
        armes.keywords.contains(Keywords::DOUBLE_ATTACK),
        "the crest grants two attacks on top of three"
    );
    for _ in 0..2 {
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Leader,
            },
        )
        .unwrap();
    }
    let opp = g.player(Seat::Second);
    assert_eq!(
        opp.life, 73,
        "1 knockout damage and two leader attacks of 13"
    );
    assert!(g.player(Seat::First).board[0].out_of_attacks());
    assert!(
        !g.legal_actions(&db)
            .iter()
            .any(|a| matches!(a, Action::Attack { attacker: 0, .. })),
        "three attacks, not four"
    );
}

// (card:11163310) は手札をデッキに戻してクレストを得る。
// クレストは自分のターン終了時にドローと回復を行う。
// 選べる手札が無ければプレイできない [rule:hand-to-deck.choose]。
#[test]
fn refined_baking_returns_a_card_and_grants_the_crest() {
    let db = common::card_db();
    let g = setup(&db, &[REFINED_BAKING], 3);
    assert!(!g.legal_actions(&db).contains(&Action::Play { hand: 0 }));

    let mut g = setup(&db, &[REFINED_BAKING, QUICKBLADER], 3);
    common::player_mut(&mut g, Seat::First).life = 10;
    let deck = g.player(Seat::First).deck.len();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    let me = g.player(Seat::First);
    assert!(me.hand.is_empty());
    assert_eq!(me.deck.len(), deck + 1);
    assert_eq!(
        me.leader_area.crests[0].card,
        CardId::new(REFINED_BAKING_CREST)
    );
    assert_eq!(me.leader_area.crests[0].countdown, Some(3));
    g.step(&db, Action::EndTurn).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 1);
    assert_eq!(me.life, 11);
}

/// 表示上の攻撃力が0でも内部では負の値を保つので、+1してもダメージを与えられないことがある 《FAQ:ub1zurgoiqz3》 [rule:stats.negative-attack]。
/// (card:10361110) が(card:10361112) で-2/-0された後に(card:10162210) を使う。
#[test]
fn a_negative_attack_stays_at_zero_after_one_buff() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 4);
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![crest(AFFIRM_CREST, Some(4))];
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, 10361110, 0, 4)];
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    let me = common::player_mut(&mut g, Seat::First);
    me.hand = vec![common::make_hand_card(900, SECRET_HOLY_LAND)];
    me.pp = 4;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Engage { unit: 1 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    let u = &g.player(Seat::First).board[0];
    assert_eq!((u.atk, u.life), (-1, 5));
    attack(&mut g, &db, 0, cardsim_core::Target::Leader);
    assert_eq!(g.player(Seat::Second).life, 20);
}
