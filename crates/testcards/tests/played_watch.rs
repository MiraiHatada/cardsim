//! プレイしたカードを対象に取る見張り。

use cardsim_core::effect::{Event, FaithDef, FaithGain, Target};
use cardsim_core::{
    Ability, Action, Actor, CardDb, CardDef, CardId, CardKind, Class, Crest, Effect, Faith, Gained,
    Game, InstanceId, Keywords, Phase, ReserveCard, Seat, Watch, Zone,
};

fn test_id(n: u32) -> InstanceId {
    InstanceId((1 << 31) + n)
}

const ENHANCED_FOLLOWER: u32 = 410;
const PLAY_AMULET: u32 = 420;
const AMULET_PLAY_CREST: u32 = 421;
const HAND_PLAY_WATCHER: u32 = 430;
const FAITH_PLAY_WATCHER: u32 = 440;

fn watch_db() -> CardDb {
    let mut db = cardsim_testcards::db();
    db.insert(CardDef {
        id: CardId::new(ENHANCED_FOLLOWER),
        name: "試験の強化兵".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 2,
        atk: 2,
        life: 2,
        enhance: vec![4],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(PLAY_AMULET),
        name: "試験の守りの護符".to_string(),
        class: Class::Neutral,
        kind: CardKind::Amulet,
        cost: 1,
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(AMULET_PLAY_CREST),
        name: "クレスト：試験の守りの号令".to_string(),
        class: Class::Neutral,
        kind: CardKind::Crest,
        abilities: vec![Ability::new(
            Watch::on(Event::Played)
                .by(Actor::Ally)
                .kind(CardKind::Amulet),
            Effect::Grant(Target::Entering, Keywords::WARD.into()),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(HAND_PLAY_WATCHER),
        name: "試験の手札の見張り".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(Event::Played).by(Actor::Ally).at(Zone::HAND),
            Effect::Buff(Target::Entering, 1, 1),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(FAITH_PLAY_WATCHER),
        name: "試験の信仰の見張り".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        faith: Some(FaithDef {
            start: 0,
            gain: FaithGain::EnhancedPlay,
        }),
        abilities: vec![Ability::faith(
            Watch::on(Event::Played).by(Actor::Ally).enhanced(),
            Effect::Buff(Target::Entering, 1, 1),
        )],
        ..Default::default()
    });
    db
}

fn started_game(db: &CardDb, pp: u8, hand: &[u32]) -> Game {
    let [sword, _] = cardsim_testcards::decks();
    let deck = sword.ids();
    let mut game = Game::new(db, [deck.clone(), deck], 1).expect("valid decks");
    game.step(db, Action::Mulligan { swap: 0 })
        .expect("first mulligan");
    game.step(db, Action::Mulligan { swap: 0 })
        .expect("second mulligan");
    assert_eq!(game.phase, Phase::Main(Seat::First));
    let me = &mut game.players[Seat::First.index()];
    me.pp = pp;
    me.max_pp = 10;
    me.hand = hand
        .iter()
        .enumerate()
        .map(|(i, &card)| ReserveCard::new(test_id(i as u32 + 1), CardId::new(card)))
        .collect();
    game
}

fn add_crest(game: &mut Game, card: u32) {
    game.players[Seat::First.index()].leader_area.crests = vec![Crest {
        id: test_id(100),
        card: CardId::new(card),
        countdown: None,
        once_used: false,
        options_used: 0,
        seq_step: 0,
    }];
}

fn game_with_enhanced_play_crest(db: &CardDb, pp: u8) -> Game {
    let mut game = started_game(db, pp, &[ENHANCED_FOLLOWER]);
    add_crest(&mut game, cardsim_testcards::ENHANCED_PLAY_CREST.raw());
    game
}

/// 【エンハンス】でプレイしたフォロワーが+1/+1を受ける。
#[test]
fn an_enhanced_played_follower_gets_the_buff() {
    let db = watch_db();
    let mut game = game_with_enhanced_play_crest(&db, 10);
    game.step(&db, Action::Play { hand: 0 })
        .expect("play enhanced follower");
    let me = &game.players[Seat::First.index()];
    assert_eq!(me.pp, 6, "paid the enhance cost 4");
    assert_eq!(me.board.len(), 1);
    let follower = &me.board[0];
    assert_eq!(
        (follower.atk, follower.life, follower.max_life),
        (3, 3, 3),
        "the played follower is the subject and gets +1/+1"
    );
}

/// 【エンハンス】なしでプレイしたフォロワーは+1/+1を受けない。
#[test]
fn a_plain_played_follower_does_not_get_the_buff() {
    let db = watch_db();
    let mut game = game_with_enhanced_play_crest(&db, 2);
    game.step(&db, Action::Play { hand: 0 })
        .expect("play follower without enhance");
    let me = &game.players[Seat::First.index()];
    assert_eq!(me.pp, 0, "paid the normal cost 2");
    assert_eq!(me.board.len(), 1);
    let follower = &me.board[0];
    assert_eq!(
        (follower.atk, follower.life, follower.max_life),
        (2, 2, 2),
        "a plain play does not match the enhance filter"
    );
}

/// 場の見張りは、プレイしたアミュレットを本人として受け取る。
#[test]
fn a_played_amulet_is_the_subject_of_a_field_watch() {
    let db = watch_db();
    let mut game = started_game(&db, 1, &[PLAY_AMULET]);
    add_crest(&mut game, AMULET_PLAY_CREST);
    game.step(&db, Action::Play { hand: 0 })
        .expect("play amulet");
    let me = &game.players[Seat::First.index()];
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(PLAY_AMULET));
    assert!(
        me.board[0].keywords.contains(Keywords::WARD),
        "the played amulet is the subject and gets the keyword"
    );
}

/// 手札の見張りは、プレイしたフォロワーを本人として受け取る。
#[test]
fn a_played_follower_is_the_subject_of_a_hand_watch() {
    let db = watch_db();
    let mut game = started_game(&db, 2, &[ENHANCED_FOLLOWER, HAND_PLAY_WATCHER]);
    game.step(&db, Action::Play { hand: 0 })
        .expect("play follower");
    let me = &game.players[Seat::First.index()];
    assert_eq!(me.board.len(), 1);
    let follower = &me.board[0];
    assert_eq!(
        (follower.atk, follower.life, follower.max_life),
        (3, 3, 3),
        "the played follower is the subject and gets +1/+1"
    );
    assert_eq!(me.hand.len(), 1, "the hand watcher stays in hand");
    assert_eq!(me.hand[0].card(), CardId::new(HAND_PLAY_WATCHER));
}

/// 信仰の見張りは、【エンハンス】でプレイしたフォロワーを本人として受け取る。
#[test]
fn an_enhanced_played_follower_is_the_subject_of_a_faith_watch() {
    let db = watch_db();
    let mut game = started_game(&db, 10, &[ENHANCED_FOLLOWER]);
    game.players[Seat::First.index()].leader_area.faiths = vec![Faith {
        source: CardId::new(FAITH_PLAY_WATCHER),
        value: 0,
        granted: vec![Gained::Text(CardId::new(FAITH_PLAY_WATCHER), 0)],
    }];
    game.step(&db, Action::Play { hand: 0 })
        .expect("play enhanced follower");
    let me = &game.players[Seat::First.index()];
    assert_eq!(me.pp, 6, "paid the enhance cost 4");
    assert_eq!(me.board.len(), 1);
    let follower = &me.board[0];
    assert_eq!(
        (follower.atk, follower.life, follower.max_life),
        (3, 3, 3),
        "the played follower is the subject and gets +1/+1"
    );
}
