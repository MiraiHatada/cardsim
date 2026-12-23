//! アミュレットの【カウントダウン】と【アクト】。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use crate::common::card_db;
use cardsim_core::{Action, CardId, CardKind, Keywords, Pick, Seat, SigilKind};

/// (card:10601110)。
const TURBID_PEOPLE: u32 = 10601110;
/// (card:10702110)。
const GODS_REPORTER: u32 = 10702110;
/// (card:10134120)。
const ANN_AND_GREA: u32 = 10134120;
/// (card:90034130)。
const ANN_GREAT_SPIRIT: u32 = 90034130;

// (card:11003210) と(card:90001210) は証拠のアミュレットで、タイプID 21 [rule:evidence.type] と場に出たときの規則 [rule:sigil.enter] で数と合算が決まる。
#[test]
fn the_evidence_cards_are_clue_amulets() {
    let db = card_db();
    for id in [NACREHEIM, DIVINE_EVIDENCE] {
        let def = db.get(CardId::new(id));
        assert_eq!(def.kind, CardKind::Amulet, "{id}");
        assert_eq!(def.sigil_kind(), Some(SigilKind::Clue), "{id}");
        assert_eq!(def.engage_cost(), Some(1), "{id}");
    }
}

// 証拠の2枚目が場に出ると1枚目を消滅させて合算し、消滅した1枚目の「場で消滅したとき」が働く《カードQ&A:11003210》 [rule:leave.banished-trigger]。
#[test]
fn the_evidence_amulet_heals_when_a_second_evidence_banishes_it() {
    let db = card_db();
    let mut game = common::init_game(&db);
    common::player_mut(&mut game, Seat::First).life = 18;
    play(&db, &mut game, NACREHEIM, 2);
    assert_eq!(game.player(Seat::First).board[0].sigils, 1);
    assert_eq!(game.player(Seat::First).life, 18);

    play(&db, &mut game, DIVINE_EVIDENCE, 2);
    let me = game.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(DIVINE_EVIDENCE));
    assert_eq!(me.board[0].sigils, 2, "1 + 1");
    assert!(me.banished.contains(&CardId::new(NACREHEIM)));
    assert_eq!(me.life, 20, "the banished amulet healed the leader");
}

// 【アクト】はデッキから1枚引いてから証拠を1減らす。
// 0になると破壊され、墓場が増え、「場で消滅したとき」は働かない《カードQ&A:11003210#2》 [rule:evidence.subtract]。
#[test]
fn the_evidence_act_draws_then_destroys_the_amulet_at_zero() {
    let db = card_db();
    let mut game = common::init_game(&db);
    play(&db, &mut game, NACREHEIM, 2);
    common::set_deck(&mut game, Seat::First, &[QUICKBLADER]);
    common::player_mut(&mut game, Seat::First).life = 18;
    let hand = game.player(Seat::First).hand.len();
    assert!(engages(&db, &game).contains(&0));

    game.step(&db, Action::Engage { unit: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.hand.len(), hand + 1, "the draw comes first");
    assert!(me.board.is_empty(), "evidence 1 - 1 = 0 destroys it");
    assert_eq!(
        me.tally.destroyed_amulets,
        vec![CardId::new(NACREHEIM)],
        "the destroyed amulet"
    );
    assert_eq!(me.cemetery, 1, "the destroyed amulet");
    assert_eq!(
        me.life, 18,
        "destruction does not work the banished ability"
    );
}

// (card:90001210) は親の「場で消滅したとき」を持たない。消滅しても回復しない。
#[test]
fn divine_evidence_has_no_banished_ability() {
    let db = card_db();
    let mut game = common::init_game(&db);
    common::player_mut(&mut game, Seat::First).life = 18;
    play(&db, &mut game, DIVINE_EVIDENCE, 2);
    play(&db, &mut game, DIVINE_EVIDENCE, 2);
    let me = game.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].sigils, 2);
    assert!(me.banished.contains(&CardId::new(DIVINE_EVIDENCE)));
    assert_eq!(me.life, 18);
}

#[test]
fn countdowns_are_read_from_the_text() {
    let db = card_db();
    assert_eq!(db.get(CardId::new(CROWN)).countdown, Some(4));
    assert_eq!(db.get(CardId::new(SCORN)).countdown, Some(4));
    assert_eq!(db.get(CardId::new(LOUPE)).countdown, None);
    assert_eq!(db.get(CardId::new(SCORN)).engage_cost(), Some(1));
    assert_eq!(db.get(CardId::new(LOUPE)).engage_cost(), Some(0));
}

// (card:10001210) の【アクト】は自身を破壊し、相手のフォロワーの【守護】を失わせる。
#[test]
fn loupe_strips_ward() {
    let db = card_db();
    let mut game = common::init_game(&db);
    play(&db, &mut game, LOUPE, 2);
    enemy_ward(&mut game);
    assert_eq!(
        engages(&db, &game),
        vec![0],
        "usable on the turn it was played"
    );
    game.step(&db, Action::Engage { unit: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert!(game.player(Seat::First).board.is_empty());
    let enemy = &game.player(Seat::Second).board[0];
    assert!(!enemy.keywords.contains(Keywords::WARD));
}

// 相手のフォロワーがいなくても【アクト】は働き、選ぶ段階だけ飛ばす [rule:amulet.act-choose-empty] 《カードQ&A:10001210》。
#[test]
fn loupe_engages_without_a_target() {
    let db = card_db();
    let mut game = common::init_game(&db);
    play(&db, &mut game, LOUPE, 2);
    assert_eq!(engages(&db, &game), vec![0]);
    game.step(&db, Action::Engage { unit: 0 }).unwrap();
    assert!(
        game.player(Seat::First).board.is_empty(),
        "destroyed itself"
    );
}

// 自分の場にフォロワーがいなくても【アクト】でき、自身は破壊される [rule:amulet.act-choose-empty] 《カードQ&A:10002210》。
#[test]
fn guild_engages_without_an_own_follower() {
    let db = card_db();
    let mut game = common::init_game(&db);
    play(&db, &mut game, GUILD, 3);
    assert_eq!(game.player(Seat::First).board.len(), 1);
    assert_eq!(engages(&db, &game), vec![0]);
    game.step(&db, Action::Engage { unit: 0 }).unwrap();
    assert!(
        game.player(Seat::First).board.is_empty(),
        "destroyed itself"
    );
}

// (card:10002210) の【ファンファーレ】はフォロワーを1枚引き、【アクト】は【突進】を与える。
#[test]
fn guild_draws_and_grants_rush() {
    let db = card_db();
    let mut game = common::init_game(&db);
    common::set_deck(&mut game, Seat::First, &[QUICKBLADER, LOUPE]);
    play(&db, &mut game, GUILD, 3);
    assert_eq!(game.player(Seat::First).hand.len(), 1);
    assert_eq!(
        game.player(Seat::First).hand[0].card(),
        CardId::new(QUICKBLADER)
    );
    let turn = game.turn;
    common::player_mut(&mut game, Seat::First)
        .board
        .push(common::make_unit(
            2,
            QUICKBLADER,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            turn,
        ));
    game.step(&db, Action::Engage { unit: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Ally(1))).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert!(me.board[0].keywords.contains(Keywords::RUSH));
}

/// 「場の（タイプ）でないフォロワーすべて」は、自分と相手の両方の場が対象 [rule:choose.non-type-all-both-sides]。
#[test]
fn dark_dimension_spares_assailants() {
    let db = card_db();
    assert_eq!(db.get(CardId::new(DARK_DIMENSION)).countdown, Some(2));
    let mut game = common::init_game(&db);
    common::player_mut(&mut game, Seat::First).board = vec![
        common::make_unit(1, DARK_DIMENSION, CardKind::Amulet, 0, 0, Keywords::NONE, 0),
        unit(2, QUICKBLADER, 1, 3, Keywords::NONE),
        unit_with_tribes(
            3,
            ASSAILANT,
            1,
            1,
            Keywords::NONE,
            cardsim_core::Tribes::ENCROACHER,
        ),
    ];
    common::player_mut(&mut game, Seat::Second).board = vec![
        unit(900, QUICKBLADER, 1, 2, Keywords::NONE),
        unit_with_tribes(
            901,
            ASSAILANT,
            1,
            1,
            Keywords::NONE,
            cardsim_core::Tribes::ENCROACHER,
        ),
    ];
    game.step(&db, Action::EndTurn).unwrap();

    let me = &game.player(Seat::First).board;
    assert_eq!(me.len(), 3);
    assert_eq!(me[1].life, 1, "non-assailant took 2");
    assert_eq!(me[2].life, 1, "assailant untouched");
    let enemy = &game.player(Seat::Second).board;
    assert_eq!(enemy.len(), 1, "enemy 2-life follower died");
    assert_eq!(enemy[0].card, CardId::new(ASSAILANT));
}

// 実機：相手の場は古い順に(card:10702110) 2体、(card:10134120)、(card:90034130)。
// 自分は(card:10603210) と(card:10601110) を場に出してターンを終える。
// (card:10603210) の2ダメージで民とレポーター2体が破壊される。
// 大英霊が自壊した後、民の【ラストワード】で1ダメージを与え、レポーターの【ラストワード】で1枚ずつ2回引く [rule:turn-end.order] [rule:resolve.queue-order]。
#[test]
fn dark_dimension_turn_end_queues_the_opponents_self_destroy_before_the_last_words() {
    let db = card_db();
    let mut game = setup(&db, &[], 0);
    {
        let me = common::player_mut(&mut game, Seat::First);
        let mut dimension = board_card(&db, 600, DARK_DIMENSION);
        dimension.countdown = Some(2);
        me.board = vec![dimension, unit(601, TURBID_PEOPLE, 2, 1, Keywords::NONE)];
    }
    common::player_mut(&mut game, Seat::Second).board = vec![
        board_card(&db, 700, GODS_REPORTER),
        board_card(&db, 701, GODS_REPORTER),
        board_card(&db, 702, ANN_AND_GREA),
        board_card(&db, 703, ANN_GREAT_SPIRIT),
    ];
    let moments = game
        .step_recording(&db, Action::EndTurn)
        .expect("the turn ends");
    assert_eq!(
        common::event_trace(&moments),
        vec![
            "turn ended First".to_string(),
            format!("fired First {DARK_DIMENSION}"),
            format!("damaged {TURBID_PEOPLE} 2"),
            format!("damaged {GODS_REPORTER} 2"),
            format!("damaged {GODS_REPORTER} 2"),
            format!("damaged {ANN_AND_GREA} 2"),
            format!("damaged {ANN_GREAT_SPIRIT} 2"),
            format!("destroyed First {TURBID_PEOPLE}"),
            format!("destroyed Second {GODS_REPORTER}"),
            format!("destroyed Second {GODS_REPORTER}"),
            format!("fired Second {ANN_GREAT_SPIRIT}"),
            format!("destroyed Second {ANN_GREAT_SPIRIT}"),
            format!("fired First {TURBID_PEOPLE}"),
            "leader damaged Second 1".to_string(),
            format!("fired Second {GODS_REPORTER}"),
            format!("drawn Second {QUICKBLADER}"),
            format!("fired Second {GODS_REPORTER}"),
            format!("drawn Second {QUICKBLADER}"),
            "turn started Second".to_string(),
            format!("drawn Second {QUICKBLADER}"),
        ],
        "the opponent's self-destroy resolves before the destroyed own followers' last words"
    );
    let second = game.player(Seat::Second);
    assert_eq!(second.life, 19);
    assert_eq!(second.board.len(), 1);
    assert_eq!(second.board[0].card, CardId::new(ANN_AND_GREA));
    assert_eq!(second.board[0].life, 2);
}

// (card:10703210) は自分のターン終了ごとに能力を1つずつ順に働かせ、3つ目で自身を破壊する [rule:amulet.sequential]。
#[test]
fn babelon_city_runs_its_options_in_order() {
    let db = card_db();
    assert_eq!(db.get(CardId::new(BABELON)).countdown, Some(1));
    let mut game = common::init_game(&db);
    let mut city = common::make_unit(1, BABELON, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
    city.countdown = Some(9); // テストの間、破壊されないようカウントを残す。
    common::player_mut(&mut game, Seat::First).board = vec![city];
    common::player_mut(&mut game, Seat::First).life = 10;
    common::player_mut(&mut game, Seat::Second).board =
        vec![unit(900, QUICKBLADER, 1, 2, Keywords::NONE)];
    let enemy_life = game.player(Seat::Second).life;

    game.step(&db, Action::EndTurn).unwrap();
    assert!(game.player(Seat::Second).board.is_empty(), "(1) 2 damage");
    assert_eq!(
        game.player(Seat::First).life,
        10,
        "(2) has not healed yet on the first turn end"
    );
    assert_eq!(
        game.player(Seat::Second).life,
        enemy_life,
        "(3) has not damaged the leader yet on the first turn end"
    );
    assert_eq!(
        game.player(Seat::First).board.len(),
        1,
        "the city has not destroyed itself yet"
    );
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::First).life, 12, "(2) heal 2");
    assert_eq!(
        game.player(Seat::Second).life,
        enemy_life,
        "(3) still has not damaged the leader"
    );
    assert_eq!(
        game.player(Seat::First).board.len(),
        1,
        "the third turn end has not run yet"
    );
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        game.player(Seat::Second).life,
        enemy_life - 2,
        "(3) leader 2"
    );
    assert!(game.player(Seat::First).board.is_empty(), "destroyed");
}

#[test]
fn babelon_city_engage_discards_and_adds_a_count() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    let mut city = common::make_unit(1, BABELON, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
    city.countdown = Some(1);
    p1.board = vec![city];
    p1.pp = 1;
    p1.hand = vec![common::make_hand_card(100, QUICKBLADER)];
    game.step(&db, Action::Engage { unit: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    let p1 = game.player(Seat::First);
    assert!(p1.hand.is_empty());
    assert_eq!(p1.board[0].countdown, Some(2));
}

/// 《文面:10303210》
#[test]
fn trial_slab_dedupes_the_deck_and_draws_for_one_pp() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    common::set_deck(
        &mut game,
        Seat::First,
        &[common::QUICKBLADER, common::QUICKBLADER, common::FAIRY],
    );
    play(&db, &mut game, 10303210, 5);
    assert_eq!(game.player(Seat::First).deck.len(), 2);
    let pp = game.player(Seat::First).pp;
    game.step(&db, Action::Engage { unit: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.pp, pp - 1);
    assert_eq!(me.hand.len(), 1);
}
