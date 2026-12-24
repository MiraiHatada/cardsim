//! 経過の隠し方。
//!
//! 手札の秘密だけが違う2つの対局を作り、相手プレイヤーの `Visibility` で作った経過の並びが等しいこと、持ち主では違うことを確かめる。
//! 手札の能力は片方の対局でだけ働かせる。

use cardsim_app::{AttackTarget, Labels, MomentEvent, MomentView, StatsChange, Visibility};
use cardsim_core::Timed;
use cardsim_core::effect::{Event, Target as EffectTarget};
use cardsim_core::{
    Ability, Action, Actor, BoardLoss, CardDb, CardDef, CardId, CardKind, Class, Crest, Effect,
    Evolution, Game, Held, InstanceId, Keywords, Latent, Moment, Phase, ReserveCard, Seat, SeatSet,
    Target, Tribes, Trigger, Unit, ViewEvent, Watch, Zone,
};
use cardsim_data::CardCatalog;
use std::mem;

/// 何もしないフォロワー（秘密の能力を持たない手札）。
const FILLER: u32 = 1;
/// プレイするカード。
const PLAYED: u32 = 2;
/// 手札で働く能力を持ち、何も変えないカード。
const HAND_ABILITY: u32 = 3;
/// 手札で働く能力を持ち、自分を変身させるカード。
const HAND_TRANSFORM: u32 = 4;
/// 変身先のカード。
const TRANSFORMED: u32 = 5;
/// 手札で働く能力を持ち、自分のコストを下げるカード。
const HAND_COST: u32 = 6;
/// 出たターンに攻撃できるカード。
const STORM: u32 = 7;

/// テストが手で書くID。`Game` が振るIDと隠れた変身のIDより小さい。
const HAND_ID: u32 = 1_000;

fn card(id: u32, name: &str, cost: u8, atk: i32, life: i32, abilities: Vec<Ability>) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: name.to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost,
        atk,
        life,
        abilities,
        ..Default::default()
    }
}

fn db() -> CardDb {
    let mut db = CardDb::new();
    for def in [
        card(FILLER, "filler", 1, 1, 1, Vec::new()),
        card(PLAYED, "the card played", 1, 1, 1, Vec::new()),
        card(
            HAND_ABILITY,
            "the hand ability",
            3,
            1,
            1,
            vec![Ability::new(
                Watch::on(Event::Played).by(Actor::Ally).at(Zone::HAND),
                Effect::Seq(Vec::new()),
            )],
        ),
        card(
            HAND_TRANSFORM,
            "the hand transform",
            3,
            1,
            1,
            vec![Ability::new(
                Watch::on(Event::Played).by(Actor::Ally).at(Zone::HAND),
                Effect::Transform(EffectTarget::This, CardId::new(TRANSFORMED)),
            )],
        ),
        card(TRANSFORMED, "the transformed card", 2, 2, 2, Vec::new()),
        card(
            HAND_COST,
            "the hand cost",
            3,
            1,
            1,
            vec![Ability::new(
                Watch::on(Event::Played).by(Actor::Ally).at(Zone::HAND),
                Effect::ModifyCost(EffectTarget::This, -1),
            )],
        ),
        CardDef {
            keywords: Keywords::STORM,
            ..card(STORM, "the storm", 1, 2, 1, Vec::new())
        },
    ] {
        db.insert(def);
    }
    db
}

/// 名前を引くためのカタログ。対局のデータベースと同じIDを持つ。
fn catalog() -> CardCatalog {
    cardsim_testcards::catalog_of(&db())
}

/// 後攻のメインの段階まで進め、その手札を `secret` を2枚目にした2枚にする。
fn game(db: &CardDb, secret: u32, seed: u64) -> (Game, Vec<Moment>) {
    let decks = [vec![CardId::new(FILLER); 30], vec![CardId::new(FILLER); 30]];
    let mut game = Game::new(db, decks, seed).expect("the decks are valid");
    game.step(db, Action::Mulligan { swap: 0 })
        .expect("the first mulligan");
    game.step(db, Action::Mulligan { swap: 0 })
        .expect("the second mulligan");
    // 後攻のターンの開始で引いた経過（相手からは種類が見えない）。
    let drawn = game
        .step_recording(db, Action::EndTurn)
        .expect("the turn ends");
    assert_eq!(game.phase, Phase::Main(Seat::Second));
    let p = &mut game.players[Seat::Second.index()];
    p.hand = vec![
        ReserveCard::new(InstanceId(HAND_ID), CardId::new(PLAYED)),
        ReserveCard::new(InstanceId(HAND_ID + 1), CardId::new(secret)),
    ];
    (game, drawn)
}

/// 後攻が手札の先頭をプレイして、その手の経過を返す。
fn play_the_first_card(db: &CardDb, game: &mut Game) -> Vec<Moment> {
    game.step_recording(db, Action::Play { hand: 0 })
        .expect("the play is legal")
}

/// `moments` の説明文のうち、`visibility` の見る側に出るもの。
fn descriptions(
    moments: &[Moment],
    db: &CardDb,
    catalog: &CardCatalog,
    visibility: Visibility,
) -> Vec<String> {
    moments
        .iter()
        .filter_map(|moment| MomentView::build(moment, db, catalog, visibility, Labels::JA))
        .filter_map(|view| view.description)
        .collect()
}

/// `moments` のうち、`visibility` の見る側に出るもの。
fn views(
    moments: &[Moment],
    db: &CardDb,
    catalog: &CardCatalog,
    visibility: Visibility,
) -> Vec<MomentView> {
    moments
        .iter()
        .filter_map(|moment| MomentView::build(moment, db, catalog, visibility, Labels::JA))
        .collect()
}

/// 見る側（先攻）と持ち主（後攻）の `Visibility`。
const VIEWER: [bool; 2] = [true, false];
const OWNER: [bool; 2] = [false, true];

fn visibilities() -> (Visibility, Visibility) {
    (
        Visibility::for_seats(VIEWER, false),
        Visibility::for_seats(OWNER, false),
    )
}

/// 片方の対局でだけ、手札の能力が働く：手札の秘密だけが違う2局を比べる。
fn only_one_fires(secret: u32, seed: u64) -> (Vec<Moment>, Vec<Moment>, CardDb, CardCatalog) {
    let db = db();
    let catalog = catalog();
    let (mut fired, _) = game(&db, secret, seed);
    let (mut plain, _) = game(&db, FILLER, seed);
    let fired = play_the_first_card(&db, &mut fired);
    let plain = play_the_first_card(&db, &mut plain);
    (fired, plain, db, catalog)
}

/// 手札で働く能力は、片方の対局でだけ働き、相手の経過には出ない。
#[test]
fn the_view_of_the_opponent_hides_a_hand_ability() {
    let (fired, plain, db, catalog) = only_one_fires(HAND_ABILITY, 11);
    assert!(
        fired.iter().any(|moment| matches!(
            moment.event,
            ViewEvent::AbilityFired {
                seat: Seat::Second,
                ..
            }
        )),
        "the hand ability fires in one game"
    );
    assert!(
        !plain.iter().any(|moment| matches!(
            moment.event,
            ViewEvent::AbilityFired {
                seat: Seat::Second,
                ..
            }
        )),
        "the other game has no hand ability"
    );
    let (viewer, owner) = visibilities();
    assert_eq!(
        descriptions(&fired, &db, &catalog, viewer),
        descriptions(&plain, &db, &catalog, viewer),
        "the view of the opponent has the same lines"
    );
    let mine = descriptions(&fired, &db, &catalog, owner);
    assert_ne!(
        mine,
        descriptions(&plain, &db, &catalog, owner),
        "the owner sees which ability worked"
    );
    assert!(
        mine.iter().any(|line| line.contains("the hand ability")),
        "the owner sees the card name: {mine:?}"
    );
}

/// 手札で働く能力の段も、その中の変化も、手札を裏にした側には見えない [rule:visible.hand-events]。
#[test]
fn the_section_of_a_hand_ability_is_hidden_from_the_opponent() {
    let mut db = db();
    db.insert(card(
        HAND_ABILITY,
        "the hand ability",
        3,
        1,
        1,
        vec![Ability::new(
            Watch::on(Event::Played).by(Actor::Ally).at(Zone::HAND),
            Effect::Buff(EffectTarget::AllyFollowers, 1, 1),
        )],
    ));
    let catalog = catalog();
    let (mut fired, _) = game(&db, HAND_ABILITY, 43);
    let fired = play_the_first_card(&db, &mut fired);
    let unit = fired
        .iter()
        .find_map(|moment| match moment.event {
            ViewEvent::Entered { unit, .. } => Some(unit),
            _ => None,
        })
        .expect("the played card enters");
    let (viewer, owner) = visibilities();
    let in_section = |view: &MomentView| {
        matches!(
            view.event,
            MomentEvent::AbilityFired { .. }
                | MomentEvent::DirectAbilityStarted { .. }
                | MomentEvent::AbilityEnded { .. }
                | MomentEvent::StatsChanged { .. }
        )
    };
    let theirs: Vec<MomentEvent> = views(&fired, &db, &catalog, viewer)
        .iter()
        .filter(|view| in_section(view))
        .map(|view| view.event)
        .collect();
    assert_eq!(theirs, Vec::new(), "nothing of the hand ability is shown");
    let mine: Vec<MomentEvent> = views(&fired, &db, &catalog, owner)
        .iter()
        .filter(|view| in_section(view))
        .map(|view| view.event)
        .collect();
    let card = CardId::new(HAND_ABILITY);
    assert_eq!(
        mine,
        vec![
            MomentEvent::AbilityFired {
                seat: Seat::Second,
                source: None,
                card,
            },
            MomentEvent::StatsChanged {
                unit,
                change: StatsChange::Added {
                    atk: 1,
                    life: 1,
                    until: None,
                },
            },
            MomentEvent::AbilityEnded {
                seat: Seat::Second,
                card,
            },
        ]
    );
}

/// 手札で下げたコストは持ち主だけが知る。
#[test]
fn a_hand_cost_change_stays_hidden_from_the_opponent() {
    let catalog = catalog();
    let db = db();
    let (mut fired, _) = game(&db, HAND_COST, 13);
    let (mut plain, _) = game(&db, FILLER, 13);
    let fired_moments = play_the_first_card(&db, &mut fired);
    let plain_moments = play_the_first_card(&db, &mut plain);
    let def = db.get(CardId::new(HAND_COST));
    let cost = |game: &Game| {
        game.player(Seat::Second)
            .hand
            .iter()
            .find(|card| card.card() == CardId::new(HAND_COST))
            .map(|card| card.cost(def))
    };
    assert_eq!(cost(&fired), Some(def.cost - 1), "the cost went down");
    let (viewer, owner) = visibilities();
    assert_eq!(
        descriptions(&fired_moments, &db, &catalog, viewer),
        descriptions(&plain_moments, &db, &catalog, viewer)
    );
    assert_ne!(
        descriptions(&fired_moments, &db, &catalog, owner),
        descriptions(&plain_moments, &db, &catalog, owner)
    );
}

/// 手札の変身は持ち主だけが知る。変身した後も手札の枚数は変わらない。
#[test]
fn a_hand_transform_stays_hidden_from_the_opponent() {
    let db = db();
    let catalog = catalog();
    let (mut transformed, _) = game(&db, HAND_TRANSFORM, 17);
    let (mut plain, _) = game(&db, FILLER, 17);
    let transformed_moments = play_the_first_card(&db, &mut transformed);
    let plain_moments = play_the_first_card(&db, &mut plain);
    assert!(
        transformed
            .player(Seat::Second)
            .hand
            .iter()
            .any(|card| card.card() == CardId::new(TRANSFORMED)),
        "the card transformed in the hand"
    );
    let (viewer, owner) = visibilities();
    assert_eq!(
        descriptions(&transformed_moments, &db, &catalog, viewer),
        descriptions(&plain_moments, &db, &catalog, viewer)
    );
    assert_ne!(
        descriptions(&transformed_moments, &db, &catalog, owner),
        descriptions(&plain_moments, &db, &catalog, owner)
    );
}

/// 引いたカードの種類は、その手札を見せてよいときだけ出す。見せないときは枚数だけを出す。
#[test]
fn a_hidden_draw_shows_only_the_count() {
    let db = db();
    let catalog = catalog();
    let (_, drawn) = game(&db, HAND_ABILITY, 12);
    let viewer = Visibility::for_seats(VIEWER, false);
    let seen = descriptions(&drawn, &db, &catalog, viewer);
    let draw = seen
        .iter()
        .find(|line| line.contains("引いた"))
        .unwrap_or_else(|| panic!("the draw is in the lines: {seen:?}"));
    assert_eq!(draw, "[後攻] 1枚引いた");
    let owner = Visibility::for_seats(OWNER, false);
    let mine = descriptions(&drawn, &db, &catalog, owner);
    assert!(
        mine.iter().any(|line| line == "[後攻] 1枚引いた: filler"),
        "the owner sees the drawn card: {mine:?}"
    );
}

/// 伏せたドローの出来事はカードの種類を持たない。持ち主の見え方では持つ。
#[test]
fn a_hidden_draw_event_has_no_card() {
    let db = db();
    let catalog = catalog();
    let (_, drawn) = game(&db, FILLER, 12);
    let (viewer, owner) = visibilities();
    let draw = |visibility| {
        views(&drawn, &db, &catalog, visibility)
            .into_iter()
            .find_map(|view| match view.event {
                MomentEvent::Drawn { seat, card } => Some((seat, card)),
                _ => None,
            })
    };
    assert_eq!(draw(viewer), Some((Seat::Second, None)));
    assert_eq!(draw(owner), Some((Seat::Second, Some(CardId::new(FILLER)))));
}

/// 手札の秘密だけが違う2局で、相手プレイヤーに渡す経過は盤面と個体まで等しい。
#[test]
fn the_views_of_the_opponent_do_not_depend_on_the_hidden_hand() {
    for (secret, seed) in [(HAND_ABILITY, 29), (HAND_TRANSFORM, 31), (HAND_COST, 37)] {
        let (fired, plain, db, catalog) = only_one_fires(secret, seed);
        let (viewer, _) = visibilities();
        assert_eq!(
            views(&fired, &db, &catalog, viewer),
            views(&plain, &db, &catalog, viewer),
            "the hidden card {secret} changes nothing the opponent receives"
        );
    }
}

/// 経過の盤面は出来事の直後の盤面で、出来事が指す個体を盤面のカードと突き合わせられる。
#[test]
fn a_moment_carries_the_board_right_after_its_event() {
    let db = db();
    let catalog = catalog();
    let (mut game, _) = game(&db, FILLER, 41);
    let held = &mut game.players[Seat::Second.index()].hand[0];
    *held = ReserveCard::with_state(held.id, CardId::new(STORM), mem::take(held.state_mut()));
    game.step(&db, Action::Play { hand: 0 })
        .expect("the play is legal");
    let life_before = game.player(Seat::First).life;
    let attack = game
        .step_recording(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Leader,
            },
        )
        .expect("the attack is legal");
    let (viewer, _) = visibilities();
    let views = views(&attack, &db, &catalog, viewer);

    let attacked = views
        .iter()
        .find(|view| {
            matches!(
                view.event,
                MomentEvent::Attacked {
                    target: AttackTarget::Leader,
                    ..
                }
            )
        })
        .expect("the attack is a moment");
    let MomentEvent::Attacked { attacker, .. } = attacked.event else {
        unreachable!("the event was matched above");
    };
    let card = attacked
        .board
        .seat(Seat::Second)
        .board_card(0)
        .expect("the attacker is on the board");
    assert_eq!(
        card.instance, attacker,
        "the event names the card on the board"
    );
    assert_eq!(
        attacked.board.seats[Seat::First.index()].life,
        life_before,
        "the attack has not dealt its damage yet"
    );

    let damaged = views
        .iter()
        .find(|view| matches!(view.event, MomentEvent::LeaderDamaged { .. }))
        .expect("the damage is a moment");
    let MomentEvent::LeaderDamaged { seat, amount } = damaged.event else {
        unreachable!("the event was matched above");
    };
    assert_eq!((seat, amount), (Seat::First, 2));
    assert_eq!(
        damaged.board.seats[Seat::First.index()].life,
        life_before - amount
    );

    // クレストを指す出来事も、盤面のクレストの `instance` と突き合わせられる。
    let crest_id = InstanceId(7_777);
    let mut with_crest = game.clone();
    with_crest.players[Seat::First.index()]
        .leader_area
        .crests
        .push(Crest {
            id: crest_id,
            card: CardId::new(FILLER),
            countdown: Some(2),
            once_used: false,
            options_used: 0,
        });
    let crest_moment = Moment {
        event: ViewEvent::CountdownChanged {
            unit: crest_id,
            countdown: 1,
        },
        known_to: SeatSet::ALL,
        game: with_crest,
    };
    let crest_view = MomentView::build(&crest_moment, &db, &catalog, viewer, Labels::JA)
        .expect("the crest moment is visible");
    assert_eq!(
        crest_view.board.seats[Seat::First.index()].crests[0].instance,
        crest_id,
        "the event names the crest on the board"
    );
}

/// デッキから燃えたカードの種類は、相手の経過には出ず、持ち主の経過には出る。
#[test]
fn a_burned_deck_card_is_hidden_from_the_opponent() {
    let db = db();
    let catalog = catalog();
    let (mut first, _) = game(&db, FILLER, 19);
    let mut second = first.clone();
    for (game, secret) in [(&mut first, HAND_ABILITY), (&mut second, HAND_TRANSFORM)] {
        let player = &mut game.players[Seat::First.index()];
        player.hand = (0..cardsim_core::state::MAX_HAND)
            .map(|i| ReserveCard::new(InstanceId(HAND_ID + 10 + i as u32), CardId::new(FILLER)))
            .collect();
        player.deck = vec![ReserveCard::new(
            InstanceId(HAND_ID + 99),
            CardId::new(secret),
        )]
        .into();
    }
    let first = first
        .step_recording(&db, Action::EndTurn)
        .expect("the turn ends");
    let second = second
        .step_recording(&db, Action::EndTurn)
        .expect("the turn ends");
    let opponent = Visibility::for_seats([false, true], false);
    assert_eq!(
        descriptions(&first, &db, &catalog, opponent),
        descriptions(&second, &db, &catalog, opponent)
    );
    let owner = Visibility::for_seats([true, false], false);
    assert_ne!(
        descriptions(&first, &db, &catalog, owner),
        descriptions(&second, &db, &catalog, owner),
        "the owner sees which card burned"
    );
}

/// 手札の能力による変化のない操作は、相手の経過に出ない。
#[test]
fn an_opponent_cannot_detect_a_hidden_hand_ability_from_a_noop_buff() {
    let mut db = db();
    db.insert(card(
        HAND_ABILITY,
        "the hand ability",
        3,
        1,
        1,
        vec![Ability::new(
            Watch::on(Event::Played).by(Actor::Ally).at(Zone::HAND),
            Effect::Buff(EffectTarget::AllyFollowers, 0, 0),
        )],
    ));
    let catalog = catalog();
    let (mut fired, _) = game(&db, HAND_ABILITY, 23);
    let (mut plain, _) = game(&db, FILLER, 23);
    let fired = fired
        .step_recording(&db, Action::Play { hand: 0 })
        .expect("the play is legal");
    let plain = plain
        .step_recording(&db, Action::Play { hand: 0 })
        .expect("the play is legal");
    let viewer = Visibility::for_seats(VIEWER, false);
    assert_eq!(
        descriptions(&fired, &db, &catalog, viewer),
        descriptions(&plain, &db, &catalog, viewer)
    );
}

/// 手札から捨てたカードの能力は公開の経過に出るが、隠れていた個体のIDは出ない。
#[test]
fn a_discarded_ability_does_not_reveal_the_hidden_hand_instance() {
    let mut db = db();
    db.insert(card(
        PLAYED,
        "the card played",
        1,
        1,
        1,
        vec![Ability::new(Trigger::Fanfare, Effect::DiscardHand)],
    ));
    db.insert(card(
        FILLER,
        "filler",
        1,
        1,
        1,
        vec![Ability::new(
            Watch::on(Event::Discarded).at(Zone::HAND),
            Effect::Seq(Vec::new()),
        )],
    ));
    let (mut first, _) = game(&db, FILLER, 42);
    let mut second = first.clone();
    second.players[Seat::Second.index()].hand[1].id = InstanceId(HAND_ID + 2);
    let first = play_the_first_card(&db, &mut first);
    let second = play_the_first_card(&db, &mut second);
    assert!(first.iter().any(|m| matches!(
        m.event,
        ViewEvent::AbilityFired { card, .. } if card == CardId::new(FILLER)
    )));
    let (viewer, _) = visibilities();
    assert_eq!(
        views(&first, &db, &catalog(), viewer),
        views(&second, &db, &catalog(), viewer)
    );
}

/// 経過の説明が印の種類を出すためのカード。テストのカードとIDが重ならない範囲にする。
const CLUE_AMULET: u32 = 900;
const EARTH_SIGIL_AMULET: u32 = 901;
const SIGIL_UNIT: u32 = 1_100;

fn sigil_unit(card: u32) -> Unit {
    let tribes = match card {
        CLUE_AMULET => Tribes::CLUE,
        EARTH_SIGIL_AMULET => Tribes::EARTH_SIGIL,
        _ => Tribes::NONE,
    };
    Unit {
        id: InstanceId(SIGIL_UNIT),
        card: CardId::new(card),
        kind: CardKind::Amulet,
        atk: 0,
        life: 0,
        max_life: 0,
        keywords: Keywords::NONE,
        atk_parts: Timed::settled(0),
        keyword_parts: Timed::settled(Keywords::NONE),
        evolution: Evolution::None,
        entered_turn: 1,
        attacks: 0,
        destroyed: false,
        countdown: None,
        sigils: 2,
        fused_kinds: 0,
        engage_used: false,
        once_used: false,
        seq_step: 0,
        options_used: 0,
        granted: Vec::new(),
        held: Held::ALL,
        hand_granted: 0,
        fused_public: false,
        copy_source: InstanceId::NONE,
        board_loss: BoardLoss::None,
        tribes,
    }
}

/// 印の種類を見分けるためのカードを入れたDB。
fn sigil_db() -> CardDb {
    let mut db = db();
    for (id, name, tribe) in [
        (CLUE_AMULET, "clue amulet", Tribes::CLUE),
        (
            EARTH_SIGIL_AMULET,
            "earth sigil amulet",
            Tribes::EARTH_SIGIL,
        ),
    ] {
        db.insert(CardDef {
            id: CardId::new(id),
            name: name.to_string(),
            kind: CardKind::Amulet,
            tribes: tribe,
            ..Default::default()
        });
    }
    db
}

fn sigil_game(db: &CardDb, card: u32) -> Game {
    let decks = [vec![CardId::new(FILLER); 30], vec![CardId::new(FILLER); 30]];
    let mut game = Game::new(db, decks, 7).expect("the decks are valid");
    game.step(db, Action::Mulligan { swap: 0 })
        .expect("the first mulligan");
    game.step(db, Action::Mulligan { swap: 0 })
        .expect("the second mulligan");
    game.players[Seat::First.index()].board = vec![sigil_unit(card)];
    game
}

/// `SigilsChanged` の説明が、盤面のカードの印の種類で変わる。
#[test]
fn the_sigils_changed_description_names_the_kind_of_sigil() {
    let db = sigil_db();
    let catalog = cardsim_testcards::catalog_of(&db);
    let visibility = Visibility::for_seats([true, true], false);
    for (card, expected) in [
        (CLUE_AMULET, "clue amuletの証拠が変わった"),
        (EARTH_SIGIL_AMULET, "earth sigil amuletの土の印が変わった"),
    ] {
        let moment = Moment {
            event: ViewEvent::SigilsChanged {
                unit: InstanceId(SIGIL_UNIT),
            },
            known_to: SeatSet::ALL,
            game: sigil_game(&db, card),
        };
        let view = MomentView::build(&moment, &db, &catalog, visibility, Labels::JA)
            .expect("the moment is visible");
        assert_eq!(view.description.as_deref(), Some(expected));
    }
}

/// 誰も知らないカードの種類は、どの席が見る経過にも出さない。
#[test]
fn a_kind_that_nobody_knows_is_hidden_from_everyone() {
    let db = db();
    let catalog = catalog();
    let (game, _) = game(&db, FILLER, 7);
    let moment = Moment {
        event: ViewEvent::Drawn {
            seat: Seat::Second,
            card: Latent::secret(CardId::new(FILLER)),
        },
        known_to: SeatSet::ALL,
        game,
    };
    for seats in [[true, true], [false, false], VIEWER, OWNER] {
        let views = views(
            std::slice::from_ref(&moment),
            &db,
            &catalog,
            Visibility::for_seats(seats, false),
        );
        let view = views.first().expect("the moment is visible");
        match view.event {
            MomentEvent::Drawn { card, .. } => {
                assert_eq!(card, None, "a kind nobody knows is not shown");
            }
            _ => panic!("the moment is a draw"),
        }
        let description = view.description.as_deref().expect("a draw has a log line");
        assert!(
            !description.contains("filler"),
            "the description does not name the card: {description}"
        );
    }
}
