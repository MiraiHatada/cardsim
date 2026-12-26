//! 出来事を起こしたカードが解決前に場や手札を離れても、見張りは出来事の時点の値で照合する。

use cardsim_core::Timed;
use cardsim_core::effect::{Event, Target as EffectTarget};
use cardsim_core::{
    Ability, Action, Actor, BoardLoss, CardDb, CardDef, CardId, CardKind, Class, Crest, Effect,
    Evolution, Game, Held, InstanceId, Keywords, Phase, ReserveCard, Seat, Trigger, Unit, Watch,
    Zone,
};

fn test_id(n: u32) -> InstanceId {
    InstanceId((1 << 31) + n)
}

const FILTER_SUBJECT: u32 = 620;
const FILTER_OTHER: u32 = 621;
const NAMED_WATCH: u32 = 622;
const CLASS_WATCH: u32 = 623;
const KEYWORD_WATCH: u32 = 624;
const SUPER_WATCH: u32 = 625;
const COST_WATCH: u32 = 626;
const SUMMON_SUBJECT_RETURN: u32 = 627;
const SUMMON_OTHER_RETURN: u32 = 628;
const DRAWN_COST_TWO: u32 = 629;
const DRAWN_COST_THREE: u32 = 630;
const LOCAL_DRAW_SPELL: u32 = 631;
const ATTACK_LEAVER: u32 = 632;
const SUPER_ENTER_WATCH: u32 = 633;
const COPY_ALLY_SPELL: u32 = 634;

fn watch_crest(id: u32, ability: Ability) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: format!("filter watch crest {id}"),
        class: Class::Neutral,
        kind: CardKind::Crest,
        abilities: vec![ability],
        ..Default::default()
    }
}

fn db() -> CardDb {
    let mut db = cardsim_testcards::db();
    db.insert(CardDef {
        id: CardId::new(FILTER_SUBJECT),
        name: "filter subject follower".to_string(),
        class: Class::Dragon,
        kind: CardKind::Follower,
        cost: 2,
        atk: 2,
        life: 2,
        keywords: Keywords::WARD,
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(FILTER_OTHER),
        name: "filter other follower".to_string(),
        class: Class::Forest,
        kind: CardKind::Follower,
        cost: 2,
        atk: 2,
        life: 2,
        ..Default::default()
    });
    db.insert(watch_crest(
        NAMED_WATCH,
        Ability::new(
            Watch::on(Event::Entered)
                .by(Actor::OtherAlly)
                .kind(CardKind::Follower)
                .card(CardId::new(FILTER_SUBJECT)),
            Effect::Heal(EffectTarget::OwnLeader, 1.into()),
        ),
    ));
    db.insert(watch_crest(
        CLASS_WATCH,
        Ability::new(
            Watch::on(Event::Entered)
                .by(Actor::OtherAlly)
                .kind(CardKind::Follower)
                .class(Class::Dragon),
            Effect::Heal(EffectTarget::OwnLeader, 1.into()),
        ),
    ));
    db.insert(watch_crest(
        KEYWORD_WATCH,
        Ability::new(
            Watch::on(Event::Entered)
                .by(Actor::OtherAlly)
                .kind(CardKind::Follower)
                .keyword(Keywords::WARD),
            Effect::Heal(EffectTarget::OwnLeader, 1.into()),
        ),
    ));
    db.insert(watch_crest(
        SUPER_WATCH,
        Ability::new(
            Watch::on(Event::Attacked {
                target: cardsim_core::AttackTargetKind::Follower,
            })
            .by(Actor::Ally)
            .kind(CardKind::Follower)
            .super_evolved(),
            Effect::Heal(EffectTarget::OwnLeader, 1.into()),
        ),
    ));
    db.insert(watch_crest(
        COST_WATCH,
        Ability::new(
            Watch::on(Event::Drawn).by(Actor::Ally).cost_in(1 << 2),
            Effect::Heal(EffectTarget::OwnLeader, 1.into()),
        ),
    ));
    db.insert(watch_crest(
        SUPER_ENTER_WATCH,
        Ability::new(
            Watch::on(Event::Entered)
                .by(Actor::OtherAlly)
                .kind(CardKind::Follower)
                .super_evolved(),
            Effect::Heal(EffectTarget::OwnLeader, 1.into()),
        ),
    ));
    for (id, card) in [
        (SUMMON_SUBJECT_RETURN, FILTER_SUBJECT),
        (SUMMON_OTHER_RETURN, FILTER_OTHER),
    ] {
        db.insert(CardDef {
            id: CardId::new(id),
            name: format!("filter summon spell {id}"),
            class: Class::Neutral,
            kind: CardKind::Spell,
            cost: 0,
            abilities: vec![Ability::new(
                Trigger::Spell,
                Effect::Seq(vec![
                    Effect::Summon(CardId::new(card), 1.into()),
                    Effect::ReturnToHand(EffectTarget::Summoned),
                ]),
            )],
            ..Default::default()
        });
    }
    for (id, cost) in [(DRAWN_COST_TWO, 2), (DRAWN_COST_THREE, 3)] {
        db.insert(CardDef {
            id: CardId::new(id),
            name: format!("filter drawn follower {id}"),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(
                Watch::on(Event::Drawn).at(Zone::HAND),
                Effect::DiscardHand,
            )],
            ..Default::default()
        });
    }
    db.insert(CardDef {
        id: CardId::new(LOCAL_DRAW_SPELL),
        name: "filter draw spell".to_string(),
        class: Class::Neutral,
        kind: CardKind::Spell,
        cost: 0,
        abilities: vec![Ability::new(Trigger::Spell, Effect::Draw(1.into()))],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(ATTACK_LEAVER),
        name: "filter attack leaver".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 0,
        life: 5,
        abilities: vec![Ability::new(
            Watch::on(Event::Attacked {
                target: cardsim_core::AttackTargetKind::Follower,
            }),
            Effect::ReturnToHand(EffectTarget::This),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(COPY_ALLY_SPELL),
        name: "filter copy ally spell".to_string(),
        class: Class::Neutral,
        kind: CardKind::Spell,
        cost: 0,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::CopyToBoard(EffectTarget::RandomAllyFollowers(1), 1.into()),
        )],
        ..Default::default()
    });
    db
}

fn started_game(db: &CardDb, hand: &[u32]) -> Game {
    let [sword, _] = cardsim_testcards::decks();
    let deck = sword.ids();
    let mut game = Game::new(db, [deck.clone(), deck], 1).expect("valid decks");
    game.step(db, Action::Mulligan { swap: 0 })
        .expect("first mulligan");
    game.step(db, Action::Mulligan { swap: 0 })
        .expect("second mulligan");
    assert_eq!(game.phase, Phase::Main(Seat::First));
    let me = &mut game.players[Seat::First.index()];
    me.pp = 10;
    me.max_pp = 10;
    me.life = 10;
    me.hand = hand
        .iter()
        .enumerate()
        .map(|(i, &card)| ReserveCard::new(test_id(i as u32 + 1), CardId::new(card)))
        .collect();
    game
}

fn give_crest(game: &mut Game, card: u32) {
    game.players[Seat::First.index()]
        .leader_area
        .crests
        .push(Crest {
            id: test_id(card),
            card: CardId::new(card),
            countdown: None,
            once_used: false,
            options_used: 0,
            seq_step: 0,
        });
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
        keywords: def.marks(),
        atk_parts: Timed::settled(def.atk),
        keyword_parts: Timed::settled(def.marks()),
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

#[test]
fn a_named_enter_watch_works_after_the_entering_follower_leaves() {
    let db = db();
    for (spell, expect) in [(SUMMON_SUBJECT_RETURN, 11), (SUMMON_OTHER_RETURN, 10)] {
        let mut game = started_game(&db, &[spell]);
        give_crest(&mut game, NAMED_WATCH);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert!(game.player(Seat::First).board.is_empty());
        assert_eq!(
            game.player(Seat::First).life,
            expect,
            "the named watch checks the event card"
        );
    }
}

#[test]
fn a_class_enter_watch_works_after_the_entering_follower_leaves() {
    let db = db();
    for (spell, expect) in [(SUMMON_SUBJECT_RETURN, 11), (SUMMON_OTHER_RETURN, 10)] {
        let mut game = started_game(&db, &[spell]);
        give_crest(&mut game, CLASS_WATCH);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert!(game.player(Seat::First).board.is_empty());
        assert_eq!(
            game.player(Seat::First).life,
            expect,
            "the class watch checks the event card"
        );
    }
}

#[test]
fn a_keyword_enter_watch_works_after_the_entering_follower_leaves() {
    let db = db();
    for (spell, expect) in [(SUMMON_SUBJECT_RETURN, 11), (SUMMON_OTHER_RETURN, 10)] {
        let mut game = started_game(&db, &[spell]);
        give_crest(&mut game, KEYWORD_WATCH);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert!(game.player(Seat::First).board.is_empty());
        assert_eq!(
            game.player(Seat::First).life,
            expect,
            "the keyword watch checks the event card"
        );
    }
}

#[test]
fn a_cost_drawn_watch_works_after_the_drawn_card_leaves_the_hand() {
    let db = db();
    for (drawn, expect) in [(DRAWN_COST_TWO, 11), (DRAWN_COST_THREE, 10)] {
        let mut game = started_game(&db, &[LOCAL_DRAW_SPELL]);
        give_crest(&mut game, COST_WATCH);
        let drawn = ReserveCard::new(test_id(drawn), CardId::new(drawn));
        game.players[Seat::First.index()].deck = vec![drawn].into();
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert!(game.player(Seat::First).hand.is_empty());
        assert_eq!(
            game.player(Seat::First).life,
            expect,
            "the cost watch checks the cost at the draw event"
        );
    }
}

#[test]
fn a_super_evolved_enter_watch_checks_a_copy_at_the_event() {
    let db = db();
    for (evolution, expect) in [(Evolution::SuperEvolved, 11), (Evolution::Evolved, 10)] {
        let mut game = started_game(&db, &[COPY_ALLY_SPELL]);
        give_crest(&mut game, SUPER_ENTER_WATCH);
        let mut original = unit(&db, 700, FILTER_SUBJECT);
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
            me.life, expect,
            "the enter watch checks the evolution state at the event"
        );
    }
}

#[test]
fn a_super_evolved_attack_watch_works_after_the_attacker_leaves() {
    let db = db();
    for (evolution, expect) in [(Evolution::SuperEvolved, 11), (Evolution::Evolved, 10)] {
        let mut game = started_game(&db, &[]);
        give_crest(&mut game, SUPER_WATCH);
        let mut attacker = unit(&db, 700, ATTACK_LEAVER);
        attacker.evolution = evolution;
        game.players[Seat::First.index()].board = vec![attacker];
        game.players[Seat::Second.index()].board = vec![unit(&db, 800, ATTACK_LEAVER)];
        game.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: cardsim_core::Target::Follower(0),
            },
        )
        .unwrap();
        assert!(game.player(Seat::First).board.is_empty());
        assert_eq!(
            game.player(Seat::First).life,
            expect,
            "the attack watch checks the evolution at the event"
        );
    }
}
