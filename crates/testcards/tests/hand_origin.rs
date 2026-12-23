//! プレイ・進化で公開される情報を使った手札の見張りの照合。

use cardsim_core::Timed;
use cardsim_core::effect::{Event, Target};
use cardsim_core::{
    Ability, Action, Actor, BoardLoss, CardDb, CardDef, CardId, CardKind, Class, Effect, Evolution,
    Game, Held, InstanceId, Keywords, Phase, ReserveCard, Seat, Tribes, Trigger, Unit, Watch, Zone,
};

fn test_id(n: u32) -> InstanceId {
    InstanceId((1 << 31) + n)
}

const ENHANCED_FOLLOWER: u32 = 520;
const REANIMATE_SPELL: u32 = 521;
const HAND_DEPARTED_ENTERS_WATCHER: u32 = 522;
const HAND_CLASS_ENTERS_WATCHER: u32 = 523;
const HAND_KEYWORD_ENTERS_WATCHER: u32 = 524;
const HAND_SUPER_EVOLVED_WATCHER: u32 = 525;
const HAND_DRAWN_COST_WATCHER_TWO: u32 = 526;
const HAND_DRAWN_COST_WATCHER_THREE: u32 = 527;
const HAND_PLAY_CLASS_KEYWORD_WATCHER: u32 = 528;
const DRAGON_RUSH_FOLLOWER: u32 = 529;
const WARD_FOLLOWER: u32 = 530;
const HAND_SUPER_EVOLVED_ENTERS_WATCHER: u32 = 531;
const COPY_ALLY_SPELL: u32 = 532;

fn db() -> CardDb {
    let mut db = cardsim_testcards::db();
    db.insert(CardDef {
        id: CardId::new(ENHANCED_FOLLOWER),
        name: "enhanced test follower".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 2,
        atk: 2,
        life: 2,
        enhance: vec![4],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(REANIMATE_SPELL),
        name: "reanimate test spell".to_string(),
        class: Class::Neutral,
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(Trigger::Spell, Effect::Reanimate(3))],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(HAND_DEPARTED_ENTERS_WATCHER),
        name: "hand departed enters watch".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(Event::Entered)
                .by(Actor::Ally)
                .at(Zone::HAND)
                .kind(CardKind::Follower)
                .tribe(Tribes::DEPARTED),
            Effect::Buff(Target::This, 1, 1),
        )],
        ..Default::default()
    });
    for (id, name, ability) in [
        (
            HAND_CLASS_ENTERS_WATCHER,
            "hand class enters watch",
            Watch::on(Event::Entered)
                .by(Actor::Ally)
                .at(Zone::HAND)
                .kind(CardKind::Follower)
                .class(Class::Dragon),
        ),
        (
            HAND_KEYWORD_ENTERS_WATCHER,
            "hand keyword enters watch",
            Watch::on(Event::Entered)
                .by(Actor::Ally)
                .at(Zone::HAND)
                .kind(CardKind::Follower)
                .keyword(Keywords::WARD),
        ),
        (
            HAND_SUPER_EVOLVED_WATCHER,
            "hand super evolved watch",
            Watch::on(Event::Evolved {
                kind: cardsim_core::EvolutionKind::Either,
                method: cardsim_core::EvolutionMethod::Either,
            })
            .by(Actor::Ally)
            .at(Zone::HAND)
            .kind(CardKind::Follower)
            .super_evolved(),
        ),
        (
            HAND_PLAY_CLASS_KEYWORD_WATCHER,
            "hand play class keyword watch",
            Watch::on(Event::Played)
                .by(Actor::Ally)
                .at(Zone::HAND)
                .kind(CardKind::Follower)
                .class(Class::Dragon)
                .keyword(Keywords::RUSH),
        ),
        (
            HAND_SUPER_EVOLVED_ENTERS_WATCHER,
            "hand super evolved enters watch",
            Watch::on(Event::Entered)
                .by(Actor::Ally)
                .at(Zone::HAND)
                .kind(CardKind::Follower)
                .super_evolved(),
        ),
    ] {
        db.insert(CardDef {
            id: CardId::new(id),
            name: name.to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(ability, Effect::Buff(Target::This, 1, 1))],
            ..Default::default()
        });
    }
    for (id, cost) in [
        (HAND_DRAWN_COST_WATCHER_TWO, 2),
        (HAND_DRAWN_COST_WATCHER_THREE, 3),
    ] {
        db.insert(CardDef {
            id: CardId::new(id),
            name: format!("hand drawn cost watch {cost}"),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(
                Watch::on(Event::Drawn).at(Zone::HAND).cost_in(1 << 2),
                Effect::Buff(Target::This, 1, 1),
            )],
            ..Default::default()
        });
    }
    db.insert(CardDef {
        id: CardId::new(DRAGON_RUSH_FOLLOWER),
        name: "dragon rush follower".to_string(),
        class: Class::Dragon,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        keywords: Keywords::RUSH,
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(WARD_FOLLOWER),
        name: "ward follower".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        keywords: Keywords::WARD,
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(COPY_ALLY_SPELL),
        name: "copy ally spell".to_string(),
        class: Class::Neutral,
        kind: CardKind::Spell,
        cost: 0,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::CopyToBoard(Target::RandomAllyFollowers(1), 1.into()),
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

fn unit(db: &CardDb, id: u32, card: u32) -> Unit {
    let def = db.get(CardId::new(card));
    Unit {
        id: test_id(id),
        card: CardId::new(card),
        kind: def.kind,
        atk: def.atk,
        life: def.life,
        max_life: def.life,
        keywords: Keywords::NONE,
        atk_parts: Timed::settled(def.atk),
        keyword_parts: Timed::settled(Keywords::NONE),
        evolution: Evolution::None,
        entered_turn: 0,
        destroyed: false,
        attacks: 0,
        countdown: None,
        sigils: 0,
        fused_kinds: 0,
        engage_used: false,
        once_used: false,
        options_used: 0,
        seq_step: 0,
        granted: Vec::new(),
        held: Held::ALL,
        hand_granted: 0,
        fused_public: false,
        copy_source: InstanceId::NONE,
        board_loss: BoardLoss::None,
        tribes: def.tribes,
    }
}

fn hand_buff(game: &Game, card: CardId) -> (i32, i32) {
    let card = game.players[Seat::First.index()]
        .hand
        .iter()
        .find(|h| h.card() == card)
        .expect("the hand card is still in hand");
    (card.state().atk_mod, card.state().life_mod)
}

/// プレイしたフォロワーが場に残る場合も、手札の見張りは働く。
#[test]
fn a_hand_follower_watch_works_when_a_follower_is_played() {
    let db = db();
    let mut game = started_game(
        &db,
        1,
        &[101, cardsim_testcards::HAND_FOLLOWER_WATCHER.raw()],
    );
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.players[Seat::First.index()].board.len(), 1);
    assert_eq!(
        game.players[Seat::First.index()].board[0].card,
        CardId::new(101)
    );
    assert_eq!(
        hand_buff(&game, cardsim_testcards::HAND_FOLLOWER_WATCHER),
        (1, 1)
    );
}

/// プレイしたフォロワーが手札の能力の解決より先に場を離れても、手札の見張りは働く。
#[test]
fn a_hand_follower_watch_works_after_the_played_follower_leaves() {
    let db = db();
    let mut game = started_game(
        &db,
        1,
        &[
            cardsim_testcards::SELF_RETURNING_FOLLOWER.raw(),
            cardsim_testcards::HAND_FOLLOWER_WATCHER.raw(),
        ],
    );
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(
        game.players[Seat::First.index()].board.is_empty(),
        "the played follower left before the hand group resolved"
    );
    assert!(
        game.players[Seat::First.index()]
            .hand
            .iter()
            .any(|h| h.card() == cardsim_testcards::SELF_RETURNING_FOLLOWER),
        "the played follower returned to hand"
    );
    assert_eq!(
        hand_buff(&game, cardsim_testcards::HAND_FOLLOWER_WATCHER),
        (1, 1)
    );
}

/// スペルをプレイしても、フォロワーのプレイを見張る手札の能力は働かない。
#[test]
fn a_hand_follower_watch_does_not_work_for_a_spell() {
    let db = db();
    let mut game = started_game(
        &db,
        1,
        &[
            cardsim_testcards::DRAW_SPELL.raw(),
            cardsim_testcards::HAND_FOLLOWER_WATCHER.raw(),
        ],
    );
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        hand_buff(&game, cardsim_testcards::HAND_FOLLOWER_WATCHER),
        (0, 0)
    );
}

/// 手札の見張りはプレイした形のカードIDと種類、および【エンハンス】の有無で照合する。
#[test]
fn a_played_alternate_form_uses_the_played_form_facts() {
    let base_db = db();
    let mut game = started_game(
        &base_db,
        1,
        &[
            cardsim_testcards::HAND_FORM_WATCHER.raw(),
            cardsim_testcards::HAND_FOLLOWER_WATCHER.raw(),
            cardsim_testcards::ALT_FORM_BASE.raw(),
        ],
    );
    game.step(&base_db, Action::Play { hand: 2 }).unwrap();
    assert_eq!(
        hand_buff(&game, cardsim_testcards::HAND_FORM_WATCHER),
        (1, 1),
        "the event carries the played spell form's card id"
    );
    assert_eq!(
        hand_buff(&game, cardsim_testcards::HAND_FOLLOWER_WATCHER),
        (0, 0),
        "the event's kind is the played spell form"
    );

    let db = db();
    for (pp, expected) in [(4, (1, 1)), (2, (0, 0))] {
        let mut game = started_game(
            &db,
            pp,
            &[
                cardsim_testcards::HAND_ENHANCED_WATCHER.raw(),
                ENHANCED_FOLLOWER,
            ],
        );
        game.step(&db, Action::Play { hand: 1 }).unwrap();
        assert_eq!(
            hand_buff(&game, cardsim_testcards::HAND_ENHANCED_WATCHER),
            expected,
            "enhance={}",
            pp == 4
        );
    }
}

/// 手札の見張りは進化したカードのタイプと元のコストで照合する。
#[test]
fn a_hand_evolution_watch_checks_the_evolved_cards_tribe_and_original_cost() {
    let db = db();
    for (card, expect_tribe, expect_cost) in [
        // 104と203は元のコスト3。104と102はタイプID 1を持つ。
        (104, true, true),
        (203, false, true),
        (102, true, false),
    ] {
        let mut game = started_game(
            &db,
            1,
            &[
                cardsim_testcards::HAND_TRIBE_EVOLUTION_WATCHER.raw(),
                cardsim_testcards::HAND_COST_EVOLUTION_WATCHER.raw(),
            ],
        );
        let me = &mut game.players[Seat::First.index()];
        me.turns_taken = 8;
        me.ep = 1;
        me.board = vec![unit(&db, 100, card)];
        game.step(&db, Action::Evolve { unit: 0 }).unwrap();
        let expected = |works| if works { (1, 1) } else { (0, 0) };
        assert_eq!(
            hand_buff(&game, cardsim_testcards::HAND_TRIBE_EVOLUTION_WATCHER),
            expected(expect_tribe),
            "tribe watch for card {card}"
        );
        assert_eq!(
            hand_buff(&game, cardsim_testcards::HAND_COST_EVOLUTION_WATCHER),
            expected(expect_cost),
            "original cost watch for card {card}"
        );
    }
}

/// 進化時点で付与されていたタイプで絞る見張りは、場でも手札でも働く。
#[test]
fn a_hand_evolution_watch_uses_the_granted_tribe_at_the_event() {
    let db = db();
    let mut game = started_game(
        &db,
        1,
        &[cardsim_testcards::HAND_TRIBE_EVOLUTION_WATCHER.raw()],
    );
    let me = &mut game.players[Seat::First.index()];
    me.turns_taken = 8;
    me.ep = 1;
    // 101はカード定義のタイプを持たない。付与されたタイプID 1で絞った見張りに合う。
    let mut granted = unit(&db, 100, 101);
    granted.tribes = Tribes::from_id(1);
    me.board = vec![
        granted,
        unit(
            &db,
            101,
            cardsim_testcards::FIELD_TRIBE_EVOLUTION_WATCHER.raw(),
        ),
    ];
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(
        hand_buff(&game, cardsim_testcards::HAND_TRIBE_EVOLUTION_WATCHER),
        (1, 1),
        "the hand watch sees the granted tribe"
    );
    let field = &game.players[Seat::First.index()].board[1];
    assert_eq!(
        (field.atk, field.life),
        (2, 2),
        "the field watch sees the same granted tribe"
    );
}

/// 手札の「場に出たとき」の見張りは、登場時点で付与されていたタイプも照合に使う。
#[test]
fn a_hand_enter_watch_uses_the_granted_tribe_at_the_event() {
    let db = db();
    let mut game = started_game(&db, 1, &[REANIMATE_SPELL, HAND_DEPARTED_ENTERS_WATCHER]);
    game.players[Seat::First.index()].tally.destroyed_followers = vec![CardId::new(101)];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert!(me.board[0].tribes.matches(Tribes::DEPARTED));
    assert_eq!(
        hand_buff(&game, CardId::new(HAND_DEPARTED_ENTERS_WATCHER)),
        (1, 1),
        "the hand enter watch sees the granted tribe"
    );
}

/// 相手の超進化を見張る手札の能力は、超進化時点で付与されていたタイプも照合に使う。
#[test]
fn a_hand_enemy_tribe_evolution_watch_uses_the_granted_tribe_at_the_event() {
    let db = db();
    let mut game = started_game(
        &db,
        0,
        &[cardsim_testcards::HAND_ENEMY_TRIBE_EVOLUTION_WATCHER.raw()],
    );
    game.turn = 8;
    game.phase = Phase::Main(Seat::Second);
    let second = &mut game.players[Seat::Second.index()];
    second.turns_taken = 8;
    second.sep = 1;
    // 101はカード定義のタイプを持たない。付与されたタイプID 1で絞った見張りに合う。
    let mut granted = unit(&db, 200, 101);
    granted.tribes = Tribes::from_id(1);
    second.board = vec![granted];
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert_eq!(
        hand_buff(&game, cardsim_testcards::HAND_ENEMY_TRIBE_EVOLUTION_WATCHER),
        (1, 1)
    );
}

/// 手札の登場の見張りも、出来事の時点のクラスとキーワードで照合する。
#[test]
fn a_hand_enter_watch_checks_the_class_and_keyword_at_the_event() {
    let db = db();
    for (entered, class_works, keyword_works) in [(WARD_FOLLOWER, false, true), (201, true, false)]
    {
        let mut game = started_game(
            &db,
            3,
            &[
                entered,
                HAND_CLASS_ENTERS_WATCHER,
                HAND_KEYWORD_ENTERS_WATCHER,
            ],
        );
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let expected = |works| if works { (1, 1) } else { (0, 0) };
        assert_eq!(
            hand_buff(&game, CardId::new(HAND_CLASS_ENTERS_WATCHER)),
            expected(class_works),
            "class watch for card {entered}"
        );
        assert_eq!(
            hand_buff(&game, CardId::new(HAND_KEYWORD_ENTERS_WATCHER)),
            expected(keyword_works),
            "keyword watch for card {entered}"
        );
    }
}

/// 手札のプレイの見張りも、出来事の時点のクラスとキーワードで照合する。
#[test]
fn a_hand_play_watch_checks_the_class_and_keyword_at_the_event() {
    let db = db();
    for (played, expected) in [(DRAGON_RUSH_FOLLOWER, (1, 1)), (201, (0, 0))] {
        let mut game = started_game(&db, 1, &[played, HAND_PLAY_CLASS_KEYWORD_WATCHER]);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(
            hand_buff(&game, CardId::new(HAND_PLAY_CLASS_KEYWORD_WATCHER)),
            expected,
            "play watch for card {played}"
        );
    }
}

/// 手札の進化の見張りは、出来事の時点で超進化しているかを照合する。
#[test]
fn a_hand_evolution_watch_checks_super_evolution_at_the_event() {
    let db = db();
    for (super_evolve, expected) in [(false, (0, 0)), (true, (1, 1))] {
        let mut game = started_game(&db, 1, &[HAND_SUPER_EVOLVED_WATCHER]);
        let me = &mut game.players[Seat::First.index()];
        me.turns_taken = 8;
        me.ep = 1;
        me.sep = 1;
        me.board = vec![unit(&db, 100, 104)];
        let action = if super_evolve {
            Action::SuperEvolve { unit: 0 }
        } else {
            Action::Evolve { unit: 0 }
        };
        game.step(&db, action).unwrap();
        assert_eq!(
            hand_buff(&game, CardId::new(HAND_SUPER_EVOLVED_WATCHER)),
            expected,
            "super evolve={super_evolve}"
        );
    }
}

/// 手札の登場の見張りも、出来事の時点で超進化しているかを照合する。
#[test]
fn a_hand_enter_watch_checks_super_evolution_at_the_event() {
    let db = db();
    for (evolution, expected) in [
        (Evolution::SuperEvolved, (1, 1)),
        (Evolution::Evolved, (0, 0)),
    ] {
        let mut game = started_game(
            &db,
            1,
            &[COPY_ALLY_SPELL, HAND_SUPER_EVOLVED_ENTERS_WATCHER],
        );
        let mut original = unit(&db, 100, 101);
        original.evolution = evolution;
        game.players[Seat::First.index()].board = vec![original];
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let me = game.player(Seat::First);
        assert_eq!(me.board.len(), 2, "the copy entered");
        assert_eq!(
            me.board[1].evolution, evolution,
            "the copy keeps the evolution state"
        );
        assert_eq!(
            hand_buff(&game, CardId::new(HAND_SUPER_EVOLVED_ENTERS_WATCHER)),
            expected,
            "super evolve={}",
            evolution == Evolution::SuperEvolved
        );
    }
}

/// 手札の「引いたとき」の見張りは、出来事の時点の手札でのコストで照合する。
#[test]
fn a_hand_drawn_watch_checks_the_drawn_cost_at_the_event() {
    let db = db();
    for (drawn, expected) in [
        (HAND_DRAWN_COST_WATCHER_TWO, (1, 1)),
        (HAND_DRAWN_COST_WATCHER_THREE, (0, 0)),
    ] {
        let mut game = started_game(&db, 1, &[cardsim_testcards::DRAW_SPELL.raw()]);
        let card = ReserveCard::new(test_id(drawn), CardId::new(drawn));
        game.players[Seat::First.index()].deck = vec![card].into();
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(
            hand_buff(&game, CardId::new(drawn)),
            expected,
            "drawn cost watch for card {drawn}"
        );
    }
}

/// 相手の超進化を見張る手札の能力も、進化したカードの元のコストで判定する。
#[test]
fn a_hand_enemy_evolution_watch_checks_the_evolved_cards_original_cost() {
    let db = db();
    let mut game = started_game(
        &db,
        0,
        &[cardsim_testcards::HAND_ENEMY_EVOLUTION_WATCHER.raw()],
    );
    game.turn = 8;
    game.phase = Phase::Main(Seat::Second);
    let second = &mut game.players[Seat::Second.index()];
    second.turns_taken = 8;
    second.sep = 1;
    second.board = vec![unit(&db, 200, 102)];
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert_eq!(
        hand_buff(&game, cardsim_testcards::HAND_ENEMY_EVOLUTION_WATCHER),
        (1, 1)
    );

    let mut game = started_game(
        &db,
        0,
        &[cardsim_testcards::HAND_ENEMY_EVOLUTION_WATCHER.raw()],
    );
    game.turn = 8;
    game.phase = Phase::Main(Seat::Second);
    let second = &mut game.players[Seat::Second.index()];
    second.turns_taken = 8;
    second.sep = 1;
    second.board = vec![unit(&db, 200, 104)];
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert_eq!(
        hand_buff(&game, cardsim_testcards::HAND_ENEMY_EVOLUTION_WATCHER),
        (0, 0),
        "cost 3 does not match the cost 2 watch"
    );
}
