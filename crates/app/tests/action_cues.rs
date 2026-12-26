//! 手番プレイヤーのカードが取れる行動を示す印 [fact:screen.card-frames]。

use cardsim_app::{ActionCue, Visibility, Zone, action_cues};
use cardsim_core::{
    Ability, BoardLoss, CardDb, CardDef, CardId, CardKind, Cond, Effect, Evolution, Game, Held,
    InstanceId, Keywords, Phase, ReserveCard, Seat, Timed, Tribes, Trigger, Unit,
};
use cardsim_testcards::{ALT_FORM_BASE, SELF_RETURNING_FOLLOWER};

/// コスト2の【アクト】を持つアミュレット。
const ENGAGE_AMULET: CardId = CardId::new(990);
const ENGAGE_COST: u8 = 2;
/// PP最大値が3以上なら能力が働くスペル。コスト1。
const CONDITIONAL_SPELL: CardId = CardId::new(991);
/// 相手の手札を参照する条件を持つスペル。コスト1。
const COMPARING_SPELL: CardId = CardId::new(992);
/// `CONDITIONAL_SPELL` としてもプレイできるコスト8のフォロワー。
const CONDITIONAL_ALT_BASE: CardId = CardId::new(993);
/// テストで割り当てる個体IDの下限。エンジンが発行する範囲とは重ならない。
const TEST_ID_BASE: u32 = 1 << 31;
const ME: Seat = Seat::First;

fn test_db() -> CardDb {
    let mut db = cardsim_testcards::db();
    db.insert(CardDef {
        id: ENGAGE_AMULET,
        name: "engage amulet".to_string(),
        kind: CardKind::Amulet,
        cost: 1,
        abilities: vec![Ability::new(
            Trigger::Engage(ENGAGE_COST),
            Effect::Seq(vec![]),
        )],
        ..Default::default()
    });
    db.insert(conditional_spell(CONDITIONAL_SPELL, Cond::MaxPpAtLeast(3)));
    db.insert(conditional_spell(
        COMPARING_SPELL,
        Cond::HandTopOriginalCostsExceed(1),
    ));
    db.insert(CardDef {
        id: CONDITIONAL_ALT_BASE,
        name: "base of a conditional spell".to_string(),
        kind: CardKind::Follower,
        cost: 8,
        alt_forms: vec![CONDITIONAL_SPELL],
        ..Default::default()
    });
    db
}

fn conditional_spell(id: CardId, cond: Cond) -> CardDef {
    CardDef {
        id,
        name: "conditional spell".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::If(cond, Box::new(Effect::Seq(vec![]))),
        )],
        ..Default::default()
    }
}

/// `ME` のメインフェイズ。5ターン目で、両者の手札と場は空。
fn empty_turn(db: &CardDb, pp: u8) -> Game {
    let decks = cardsim_testcards::decks().map(|deck| deck.ids());
    let mut game = Game::new(db, decks, 1).expect("the test decks are valid");
    game.phase = Phase::Main(ME);
    game.turn = 5;
    for player in &mut game.players {
        player.hand.clear();
        player.board.clear();
        player.ep = 0;
        player.sep = 0;
    }
    let me = &mut game.players[ME.index()];
    me.max_pp = pp;
    me.pp = pp;
    game
}

fn hold(game: &mut Game, card: CardId) {
    let hand = &mut game.players[ME.index()].hand;
    let id = InstanceId(TEST_ID_BASE + 100 + hand.len() as u32);
    hand.push(ReserveCard::new(id, card));
}

fn put(game: &mut Game, db: &CardDb, seat: Seat, card: CardId, entered: u32, marks: Keywords) {
    let def = db.get(card);
    let board = &mut game.players[seat.index()].board;
    let id = InstanceId(TEST_ID_BASE + 10 * (seat.index() as u32 + 1) + board.len() as u32);
    board.push(Unit {
        id,
        card,
        kind: def.kind,
        atk: 1,
        life: 1,
        max_life: 1,
        keywords: marks,
        atk_parts: Timed::settled(1),
        keyword_parts: Timed::settled(marks),
        evolution: Evolution::None,
        entered_turn: entered,
        attacks: 0,
        destroyed: false,
        countdown: None,
        sigils: 0,
        fused_kinds: 0,
        engage_used: false,
        once_used: false,
        seq_step: 0,
        options_used: 0,
        granted: Vec::new(),
        held: Held::ALL,
        hand_granted: 0,
        board_loss: BoardLoss::None,
        copy_source: InstanceId::NONE,
        fused_public: false,
        tribes: Tribes::NONE,
    });
}

fn shown() -> Visibility {
    Visibility::for_seats([true, true], false)
}

#[test]
fn a_playable_hand_card_says_whether_it_is_played_in_another_form() {
    let db = test_db();
    // 元の形は3コスト、別の形は1コスト。
    for (pp, expected) in [
        (0, None),
        (1, Some(ActionCue::PlayAltForm)),
        (3, Some(ActionCue::Play)),
    ] {
        let mut game = empty_turn(&db, pp);
        hold(&mut game, ALT_FORM_BASE);
        let expected: Vec<_> = expected
            .map(|cue| (Zone::hand(ME, 0), cue))
            .into_iter()
            .collect();
        assert_eq!(action_cues(&game, &db, shown()), expected, "{pp} PP");
    }
}

/// 裏向きの手札にプレイできるカードがあっても、相手には印を表示しない。
#[test]
fn the_opponent_does_not_see_that_a_hidden_hand_is_playable() {
    let db = test_db();
    let opponent = Visibility::for_seats([false, true], false);
    for (pp, card) in [
        (1, ALT_FORM_BASE),
        (3, ALT_FORM_BASE),
        (3, CONDITIONAL_SPELL),
    ] {
        let mut game = empty_turn(&db, pp);
        hold(&mut game, card);
        assert_eq!(action_cues(&game, &db, shown()).len(), 1, "{pp} PP");
        assert!(
            action_cues(&game, &db, opponent).is_empty(),
            "{pp} PP: the opponent sees a cue"
        );
    }
}

#[test]
fn a_hand_card_that_would_meet_its_condition_is_told_apart() {
    let db = test_db();
    for (pp, expected) in [(2, ActionCue::Play), (3, ActionCue::PlayMeetsCondition)] {
        let mut game = empty_turn(&db, pp);
        hold(&mut game, CONDITIONAL_SPELL);
        assert_eq!(
            action_cues(&game, &db, shown()),
            [(Zone::hand(ME, 0), expected)],
            "{pp} PP"
        );
    }
}

#[test]
fn another_form_keeps_its_cue_even_if_it_would_meet_its_condition() {
    let db = test_db();
    let mut game = empty_turn(&db, 3);
    hold(&mut game, CONDITIONAL_ALT_BASE);
    assert_eq!(
        action_cues(&game, &db, shown()),
        [(Zone::hand(ME, 0), ActionCue::PlayAltForm)]
    );
}

#[test]
fn a_condition_that_cannot_be_decided_looks_like_a_plain_play() {
    let db = test_db();
    let mut game = empty_turn(&db, 3);
    hold(&mut game, COMPARING_SPELL);
    hold(&mut game, CONDITIONAL_ALT_BASE);
    game.players[ME.other().index()].hand.push(ReserveCard::new(
        InstanceId(TEST_ID_BASE + 500),
        CONDITIONAL_SPELL,
    ));
    assert_eq!(
        action_cues(&game, &db, shown())[0],
        (Zone::hand(ME, 0), ActionCue::Play)
    );
}

#[test]
fn an_attacker_says_whether_it_reaches_the_leader() {
    let db = test_db();
    let foe = ME.other();
    let mut game = empty_turn(&db, 0);
    put(
        &mut game,
        &db,
        ME,
        SELF_RETURNING_FOLLOWER,
        1,
        Keywords::NONE,
    );
    put(
        &mut game,
        &db,
        ME,
        SELF_RETURNING_FOLLOWER,
        5,
        Keywords::RUSH,
    );
    put(
        &mut game,
        &db,
        ME,
        SELF_RETURNING_FOLLOWER,
        5,
        Keywords::NONE,
    );
    put(
        &mut game,
        &db,
        foe,
        SELF_RETURNING_FOLLOWER,
        1,
        Keywords::NONE,
    );
    assert_eq!(
        action_cues(&game, &db, Visibility::hidden()),
        [
            (Zone::board(ME, 0), ActionCue::AttackLeader),
            (Zone::board(ME, 1), ActionCue::AttackFollowers),
        ]
    );

    // 攻撃回数を使い切ったフォロワーの印は消える。
    game.players[ME.index()].board[0].attacks = 1;
    assert_eq!(
        action_cues(&game, &db, shown()),
        [(Zone::board(ME, 1), ActionCue::AttackFollowers)]
    );
}

#[test]
fn a_ward_keeps_an_attacker_from_reaching_the_leader() {
    let db = test_db();
    let mut game = empty_turn(&db, 0);
    put(
        &mut game,
        &db,
        ME,
        SELF_RETURNING_FOLLOWER,
        1,
        Keywords::NONE,
    );
    put(
        &mut game,
        &db,
        ME.other(),
        SELF_RETURNING_FOLLOWER,
        1,
        Keywords::WARD,
    );
    assert_eq!(
        action_cues(&game, &db, shown()),
        [(Zone::board(ME, 0), ActionCue::AttackFollowers)]
    );
}

#[test]
fn an_amulet_that_can_act_has_a_cue_until_it_acts() {
    let db = test_db();
    let mut game = empty_turn(&db, ENGAGE_COST);
    put(&mut game, &db, ME, ENGAGE_AMULET, 1, Keywords::NONE);
    assert_eq!(
        action_cues(&game, &db, shown()),
        [(Zone::board(ME, 0), ActionCue::Engage)]
    );
    game.players[ME.index()].board[0].engage_used = true;
    assert!(action_cues(&game, &db, shown()).is_empty());
}

/// 有効化したエクストラPPが必要な【アクト】の印は持ち主にだけ見える [rule:extra-pp.arm-hidden]。
#[test]
fn an_armed_extra_pp_does_not_show_through_an_amulet() {
    let db = test_db();
    let mut game = empty_turn(&db, ENGAGE_COST - 1);
    put(&mut game, &db, ME, ENGAGE_AMULET, 1, Keywords::NONE);
    let me = &mut game.players[ME.index()];
    me.extra_pp = true;
    me.extra_pp_armed = true;
    assert_eq!(
        action_cues(&game, &db, shown()),
        [(Zone::board(ME, 0), ActionCue::Engage)]
    );
    assert!(action_cues(&game, &db, Visibility::hidden()).is_empty());
}

#[test]
fn nothing_has_a_cue_outside_the_main_phase() {
    let db = test_db();
    let decks = cardsim_testcards::decks().map(|deck| deck.ids());
    let game = Game::new(&db, decks, 1).expect("the test decks are valid");
    assert!(matches!(game.phase, Phase::Mulligan(_)));
    assert!(action_cues(&game, &db, shown()).is_empty());
}
