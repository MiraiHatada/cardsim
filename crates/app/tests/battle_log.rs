//! 対戦ログの見出し、効果の段、行の文。

use cardsim_app::{
    Labels, LogPart, LogSection, LogView, Session, Step, TimelineEntry, TimelineView, Visibility,
};
use cardsim_core::effect::{Event, Target as EffectTarget, TurnSide};
use cardsim_core::{
    Ability, Action, Actor, CardDb, CardDef, CardId, CardKind, Class, Effect, Game, InstanceId,
    KeywordChange, Keywords, Latent, LeaderMarkChange, LeaderMarks, Moment, ReserveCard, Seat,
    SeatSet, StatsChange, Value, ViewEvent, Watch, Zone,
};
use cardsim_data::{CardCatalog, CardText};
use cardsim_eumenides::GreedyAgent;

mod common;

const FILLER: u32 = 1;
const UNIT: u32 = 2;
const OTHER: u32 = 3;
const CREST: u32 = 4;
/// 「甲の文」を与えるカード。
const GRANTER: u32 = 5;
/// プレイするカード。
const PLAYED: u32 = 6;
/// 手札で働いて味方を強化するカード。
const IN_HAND: u32 = 7;

fn card(id: u32, name: &str, abilities: Vec<Ability>) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: name.to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 2,
        life: 2,
        abilities,
        ..Default::default()
    }
}

fn db() -> CardDb {
    let mut db = CardDb::new();
    for def in [
        card(FILLER, "札", Vec::new()),
        card(UNIT, "甲", Vec::new()),
        card(OTHER, "乙", Vec::new()),
        CardDef {
            kind: CardKind::Crest,
            ..card(
                CREST,
                "紋",
                vec![Ability::new(
                    Watch::on(Event::TurnStart(TurnSide::Own)),
                    Effect::Damage(EffectTarget::EnemyLeader, Value::Const(1)),
                )],
            )
        },
        card(
            GRANTER,
            "授ける札",
            vec![Ability::granted(
                Watch::on(Event::TurnStart(TurnSide::Own)),
                Effect::Seq(Vec::new()),
            )],
        ),
        card(PLAYED, "出す札", Vec::new()),
        card(
            IN_HAND,
            "手の内",
            vec![Ability::new(
                Watch::on(Event::Played).by(Actor::Ally).at(Zone::HAND),
                Effect::Buff(EffectTarget::AllyFollowers, 1, 1),
            )],
        ),
    ] {
        db.insert(def);
    }
    db
}

fn catalog(db: &CardDb) -> CardCatalog {
    let metas = db.iter().map(|def| {
        let mut meta = cardsim_testcards::meta(def);
        if def.id == CardId::new(GRANTER) {
            meta.text = CardText::plain_lines("味方は「甲の文」を持つ。");
        }
        meta
    });
    CardCatalog::from_metas(1, metas).expect("the card ids are distinct")
}

fn started(db: &CardDb) -> Game {
    let decks = [vec![CardId::new(FILLER); 30], vec![CardId::new(FILLER); 30]];
    let mut game = Game::new(db, decks, 7).expect("the decks are valid");
    game.step(db, Action::Mulligan { swap: 0 })
        .expect("the first mulligan");
    game.step(db, Action::Mulligan { swap: 0 })
        .expect("the second mulligan");
    game
}

/// 先攻の場に「甲」を1体置いた盤面。
fn with_unit(db: &CardDb) -> (Game, InstanceId) {
    let mut game = started(db);
    let p = &mut game.players[Seat::First.index()];
    p.hand = vec![ReserveCard::new(InstanceId(900), CardId::new(UNIT))];
    p.pp = 10;
    game.step(db, Action::Play { hand: 0 })
        .expect("the play is legal");
    let unit = game.players[Seat::First.index()].board[0].id;
    (game, unit)
}

fn step(game: &Game, action: Option<Action>, moments: Vec<Moment>) -> Step {
    Step {
        game: game.clone(),
        action,
        next_seed: None,
        thought: None,
        moments,
    }
}

fn timeline(
    db: &CardDb,
    before: &Game,
    action: Action,
    after: &Game,
    moments: Vec<Moment>,
    viewer: Seat,
    visibility: Visibility,
) -> TimelineView {
    let steps = [
        step(before, None, Vec::new()),
        step(after, Some(action), moments),
    ];
    let catalog = catalog(db);
    let view = LogView {
        db,
        catalog: &catalog,
        visibility,
        viewer,
        labels: Labels::JA,
    };
    TimelineView::of_steps(&steps, 1, view)
}

fn everything() -> Visibility {
    Visibility::for_seats([true; 2], false)
}

fn rows(timeline: &TimelineView) -> Vec<String> {
    timeline
        .entries
        .iter()
        .map(|entry| Labels::JA.log_row(entry))
        .collect()
}

/// 手で並べた出来事の行。見出しと手の行は除き、字下げを外す。
fn event_rows(db: &CardDb, game: &Game, events: &[ViewEvent], viewer: Seat) -> Vec<String> {
    event_entries(db, game, events, viewer, everything())
        .iter()
        .map(|entry| Labels::JA.log_row(entry).trim_start().to_string())
        .collect()
}

fn event_entries(
    db: &CardDb,
    game: &Game,
    events: &[ViewEvent],
    viewer: Seat,
    visibility: Visibility,
) -> Vec<TimelineEntry> {
    let moments = events
        .iter()
        .map(|&event| Moment {
            event,
            stage: None,
            known_to: SeatSet::ALL,
            game: game.clone(),
        })
        .collect();
    timeline(db, game, Action::EndTurn, game, moments, viewer, visibility)
        .entries
        .into_iter()
        .filter(|entry| {
            matches!(
                entry,
                TimelineEntry::Effect { .. } | TimelineEntry::Moment { .. }
            )
        })
        .collect()
}

#[test]
fn the_turn_start_of_the_opponent_runs_under_its_heading() {
    let db = db();
    let mut before = started(&db);
    before.players[Seat::Second.index()]
        .leader_area
        .crests
        .push(cardsim_core::Crest {
            id: InstanceId(800),
            card: CardId::new(CREST),
            countdown: None,
            once_used: false,
            options_used: 0,
            seq_step: 0,
        });
    let mut after = before.clone();
    let moments = after
        .step_recording(&db, Action::EndTurn)
        .expect("the turn ends");
    let log = timeline(
        &db,
        &before,
        Action::EndTurn,
        &after,
        moments,
        Seat::First,
        Visibility::for_seats([true, false], false),
    );
    // クレストの能力はドローより先に働く [rule:turn-start.crests-first]。
    assert_eq!(
        rows(&log),
        [
            "── ターン 1（先攻） ──",
            "0: 対戦開始",
            "1: [先攻] ターン終了",
            "── ターン 1（後攻） ──",
            "  紋の効果",
            "  自分のリーダーに1ダメージ",
            "  1枚引いた",
        ]
    );
    let Some(TimelineEntry::Effect { section, at, .. }) = log
        .entries
        .iter()
        .find(|entry| matches!(entry, TimelineEntry::Effect { .. }))
    else {
        panic!("the crest has a section");
    };
    assert_eq!(
        *section,
        LogSection {
            seat: Seat::Second,
            card: CardId::new(CREST),
            depth: 1,
        }
    );
    assert_eq!(at.step, 1);
}

#[test]
fn a_game_that_ends_during_the_turn_start_keeps_the_last_heading() {
    let db = db();
    let mut before = started(&db);
    before.players[Seat::First.index()].life = 1;
    before.players[Seat::Second.index()]
        .leader_area
        .crests
        .push(cardsim_core::Crest {
            id: InstanceId(800),
            card: CardId::new(CREST),
            countdown: None,
            once_used: false,
            options_used: 0,
            seq_step: 0,
        });
    let mut after = before.clone();
    let moments = after
        .step_recording(&db, Action::EndTurn)
        .expect("the turn ends");
    assert!(
        after.deciding_seat().is_none(),
        "the crest damage ends the game"
    );
    let log = timeline(
        &db,
        &before,
        Action::EndTurn,
        &after,
        moments,
        Seat::First,
        everything(),
    );
    assert_eq!(
        rows(&log)[3..],
        [
            "── ターン 1（後攻） ──",
            "  紋の効果",
            "  自分のリーダーに1ダメージ",
        ]
    );
}

#[test]
fn every_turn_of_a_game_has_one_heading() {
    let cards = common::test_cards();
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let setup = cardsim_app::GameSetup::new(
        5,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [
            cardsim_app::deck_player(&sword, "human"),
            cardsim_app::deck_player(&dragon, "human"),
        ],
    );
    let mut session = Session::start(&cards, setup).expect("the decks are valid");
    let mut agent = GreedyAgent::new(5);
    while session.step_agent(&cards, &mut agent).is_some() {}
    let log = cards.timeline(&session, everything(), Seat::First, Labels::JA);
    let headings: Vec<(u32, Seat)> = log
        .entries
        .iter()
        .filter_map(|entry| match entry {
            TimelineEntry::Turn { turn, seat, .. } => Some((*turn, *seat)),
            _ => None,
        })
        .collect();
    let mut distinct = headings.clone();
    distinct.dedup();
    assert_eq!(headings, distinct);
    assert_eq!(headings[0], (1, Seat::First));
    assert_eq!(headings[1], (1, Seat::Second));
    let last = session.steps().last().expect("the game has steps");
    let seats: usize = [Seat::First, Seat::Second]
        .into_iter()
        .map(|seat| last.game.player(seat).turns_taken as usize)
        .sum();
    assert_eq!(headings.len(), seats, "one heading for every turn taken");
}

#[test]
fn each_row_reads_from_the_viewer_seat() {
    let db = db();
    let (game, unit) = with_unit(&db);
    let other = CardId::new(OTHER);
    let shown = Latent::public(other);
    let stats = |change| ViewEvent::StatsChanged { unit, change };
    let keywords = |change| ViewEvent::KeywordsChanged { unit, change };
    let marks = |seat, change| ViewEvent::LeaderMarksChanged { seat, change };
    let added = |atk, life| {
        stats(StatsChange::Added {
            atk,
            life,
            until: None,
        })
    };
    // (出来事, 先攻から見た行, 後攻から見た行)。ターンの持ち主は先攻。
    let cases = [
        (
            ViewEvent::Drawn {
                seat: Seat::First,
                card: shown,
            },
            "引いた：乙",
            "引いた：乙",
        ),
        (
            ViewEvent::Drawn {
                seat: Seat::Second,
                card: shown,
            },
            "相手が引いた：乙",
            "自分が引いた：乙",
        ),
        (
            ViewEvent::AddedToHand {
                seat: Seat::Second,
                card: shown,
            },
            "相手の手札に加えた：乙",
            "自分の手札に加えた：乙",
        ),
        (
            ViewEvent::Burned {
                seat: Seat::First,
                card: shown,
                from_deck: true,
            },
            "燃えた：乙",
            "燃えた：乙",
        ),
        (
            ViewEvent::Discarded {
                seat: Seat::Second,
                card: shown,
            },
            "相手が捨てた：乙",
            "自分が捨てた：乙",
        ),
        (
            ViewEvent::UnitDamaged { unit, amount: 2 },
            "甲に2ダメージ",
            "甲に2ダメージ",
        ),
        (
            ViewEvent::LeaderDamaged {
                seat: Seat::Second,
                amount: 1,
            },
            "相手のリーダーに1ダメージ",
            "自分のリーダーに1ダメージ",
        ),
        (
            ViewEvent::LeaderHealed {
                seat: Seat::First,
                amount: 2,
            },
            "自分のリーダーが2回復",
            "相手のリーダーが2回復",
        ),
        (
            stats(StatsChange::Healed { amount: 2 }),
            "甲が2回復",
            "甲が2回復",
        ),
        (added(1, 0), "甲が+1/+0された", "甲が+1/+0された"),
        (added(-2, 0), "甲が-2/-0された", "甲が-2/-0された"),
        (
            stats(StatsChange::Set {
                atk: Some(1),
                life: None,
            }),
            "甲の攻撃力が1になった",
            "甲の攻撃力が1になった",
        ),
        (
            stats(StatsChange::Set {
                atk: Some(1),
                life: Some(1),
            }),
            "甲の攻撃力が1、体力が1になった",
            "甲の攻撃力が1、体力が1になった",
        ),
        (
            stats(StatsChange::Expired {
                seat: Seat::First,
                atk: 2,
            }),
            "甲の+2/+0が切れた",
            "甲の+2/+0が切れた",
        ),
        (
            keywords(KeywordChange::Gained {
                keywords: Keywords::RUSH,
                until: None,
            }),
            "甲が【突進】を持った",
            "甲が【突進】を持った",
        ),
        (
            keywords(KeywordChange::Lost {
                keywords: Keywords::WARD,
            }),
            "甲が【守護】を失った",
            "甲が【守護】を失った",
        ),
        (
            keywords(KeywordChange::BarrierSpent),
            "甲が【バリア】を失った",
            "甲が【バリア】を失った",
        ),
        (
            keywords(KeywordChange::AllAbilitiesLost),
            "甲が能力すべてを失った",
            "甲が能力すべてを失った",
        ),
        (
            keywords(KeywordChange::Expired {
                seat: Seat::First,
                keywords: Keywords::RUSH,
            }),
            "甲の【突進】が切れた",
            "甲の【突進】が切れた",
        ),
        (
            ViewEvent::LastWordsLost { unit },
            "甲が【ラストワード】を失った",
            "甲が【ラストワード】を失った",
        ),
        (
            ViewEvent::TextGranted {
                unit,
                card: CardId::new(GRANTER),
                ability: 0,
            },
            "甲が「甲の文」を持った",
            "甲が「甲の文」を持った",
        ),
        (
            ViewEvent::TextGranted {
                unit,
                card: CardId::new(GRANTER),
                ability: 1,
            },
            "甲が能力を持った",
            "甲が能力を持った",
        ),
        (
            ViewEvent::CountdownChanged { unit, countdown: 2 },
            "甲のカウントダウンが2になった",
            "甲のカウントダウンが2になった",
        ),
        (
            ViewEvent::Entered {
                seat: Seat::Second,
                unit,
                card: CardId::new(UNIT),
            },
            "甲が相手の場に出た",
            "甲が自分の場に出た",
        ),
        (
            ViewEvent::CrestGained {
                seat: Seat::Second,
                card: CardId::new(CREST),
            },
            "相手が紋を得た",
            "自分が紋を得た",
        ),
        (
            marks(
                Seat::First,
                LeaderMarkChange::Gained {
                    marks: LeaderMarks::BARRIER,
                    until: None,
                },
            ),
            "自分のリーダーが【バリア】を持った",
            "相手のリーダーが【バリア】を持った",
        ),
        (
            marks(
                Seat::Second,
                LeaderMarkChange::Gained {
                    marks: LeaderMarks::DAMAGE_CAP_0,
                    until: Some(Seat::Second),
                },
            ),
            "相手のリーダーがダメージを0にする能力を持った",
            "自分のリーダーがダメージを0にする能力を持った",
        ),
        (
            marks(Seat::First, LeaderMarkChange::DamageTakenPlus { amount: 1 }),
            "自分のリーダーの受けるダメージが+1された",
            "相手のリーダーの受けるダメージが+1された",
        ),
        (
            marks(Seat::Second, LeaderMarkChange::BarrierSpent),
            "相手のリーダーが【バリア】を失った",
            "自分のリーダーが【バリア】を失った",
        ),
        (
            marks(
                Seat::First,
                LeaderMarkChange::Expired {
                    seat: Seat::Second,
                    marks: LeaderMarks::DAMAGE_CAP_0,
                },
            ),
            "自分のリーダーのダメージを0にする能力が切れた",
            "相手のリーダーのダメージを0にする能力が切れた",
        ),
        (
            marks(
                Seat::Second,
                LeaderMarkChange::Expired {
                    seat: Seat::First,
                    marks: LeaderMarks::BARRIER | LeaderMarks::DAMAGE_CAP_0,
                },
            ),
            "相手のリーダーの【バリア】とダメージを0にする能力が切れた",
            "自分のリーダーの【バリア】とダメージを0にする能力が切れた",
        ),
    ];
    for (event, first, second) in cases {
        for (viewer, expected) in [(Seat::First, first), (Seat::Second, second)] {
            assert_eq!(
                event_rows(&db, &game, &[event], viewer),
                [expected],
                "{event:?} seen by {viewer:?}"
            );
        }
    }
}

#[test]
fn a_card_whose_name_is_hidden_shows_only_the_count() {
    let db = db();
    let game = started(&db);
    let secret = Latent::new(CardId::new(OTHER), SeatSet::of(Seat::Second));
    let events = [
        ViewEvent::Drawn {
            seat: Seat::Second,
            card: secret,
        },
        ViewEvent::AddedToHand {
            seat: Seat::Second,
            card: secret,
        },
        ViewEvent::Burned {
            seat: Seat::Second,
            card: secret,
            from_deck: true,
        },
        ViewEvent::Discarded {
            seat: Seat::Second,
            card: secret,
        },
    ];
    let visibility = Visibility::for_seats([true, false], false);
    let found: Vec<String> = event_entries(&db, &game, &events, Seat::First, visibility)
        .iter()
        .map(|entry| Labels::JA.log_row(entry).trim_start().to_string())
        .collect();
    assert_eq!(
        found,
        [
            "相手が1枚引いた",
            "相手の手札に1枚加えた",
            "相手のカードが1枚燃えた",
            "相手が1枚捨てた",
        ]
    );
}

#[test]
fn damage_and_healing_come_as_separate_parts() {
    let db = db();
    let (game, unit) = with_unit(&db);
    let parts: Vec<Vec<LogPart>> = event_entries(
        &db,
        &game,
        &[
            ViewEvent::UnitDamaged { unit, amount: 2 },
            ViewEvent::LeaderHealed {
                seat: Seat::First,
                amount: 3,
            },
        ],
        Seat::First,
        everything(),
    )
    .into_iter()
    .filter_map(|entry| match entry {
        TimelineEntry::Moment { parts, .. } => Some(parts),
        _ => None,
    })
    .collect();
    let plain = |text: &str| LogPart::Plain(text.to_string());
    assert_eq!(
        parts,
        [
            vec![plain("甲に"), LogPart::Damage("2ダメージ".to_string())],
            vec![
                plain("自分のリーダーが"),
                LogPart::Heal("3回復".to_string())
            ],
        ]
    );
}

#[test]
fn rows_that_repeat_the_action_row_are_left_out() {
    let db = db();
    let (game, unit) = with_unit(&db);
    let card = CardId::new(UNIT);
    let events = [
        ViewEvent::TurnEnded { seat: Seat::First },
        ViewEvent::Played {
            seat: Seat::First,
            card,
        },
        ViewEvent::Attacked {
            attacker: unit,
            target: cardsim_core::AttackTarget::Leader,
        },
        ViewEvent::Evolved {
            unit,
            super_evolve: false,
        },
        ViewEvent::PutInCemetery {
            seat: Seat::First,
            card,
        },
    ];
    assert_eq!(
        event_rows(&db, &game, &events, Seat::First),
        Vec::<String>::new()
    );
}

#[test]
fn a_section_holds_its_owner_and_nests() {
    let db = db();
    let (game, unit) = with_unit(&db);
    let crest = CardId::new(CREST);
    let inner = CardId::new(UNIT);
    let drawn = ViewEvent::Drawn {
        seat: Seat::Second,
        card: Latent::public(CardId::new(OTHER)),
    };
    let fired = |seat, card| ViewEvent::AbilityFired {
        seat,
        source: Some(unit),
        card,
    };
    let ended = |seat, card| ViewEvent::AbilityEnded { seat, card };
    let entries = event_entries(
        &db,
        &game,
        &[
            fired(Seat::Second, crest),
            drawn,
            fired(Seat::First, inner),
            drawn,
            ViewEvent::Played {
                seat: Seat::First,
                card: CardId::new(OTHER),
            },
            ViewEvent::Evolved {
                unit,
                super_evolve: false,
            },
            ended(Seat::First, inner),
            drawn,
            ended(Seat::Second, crest),
            // 中に出す行が無い段は、頭も出ない。
            fired(Seat::First, inner),
            ViewEvent::PutInCemetery {
                seat: Seat::First,
                card: inner,
            },
            ended(Seat::First, inner),
        ],
        Seat::First,
        everything(),
    );
    let outer = Some(LogSection {
        seat: Seat::Second,
        card: crest,
        depth: 1,
    });
    let nested = Some(LogSection {
        seat: Seat::First,
        card: inner,
        depth: 2,
    });
    let found: Vec<(String, Option<LogSection>)> = entries
        .iter()
        .map(|entry| {
            let section = match entry {
                TimelineEntry::Effect { section, .. } => Some(*section),
                TimelineEntry::Moment { section, .. } => *section,
                _ => None,
            };
            (Labels::JA.log_row(entry).trim_start().to_string(), section)
        })
        .collect();
    let row = |text: &str, section| (text.to_string(), section);
    assert_eq!(
        found,
        [
            row("紋の効果", outer),
            row("引いた：乙", outer),
            row("甲の効果", nested),
            row("相手が引いた：乙", nested),
            row("乙をプレイした", nested),
            row("甲が進化した", nested),
            row("引いた：乙", outer),
        ]
    );
}

/// 手札の秘密だけが違う2つの対局で、ログ全体が同じになる [rule:visible.hand-events]。
#[test]
fn an_ability_working_in_a_hidden_hand_leaves_no_trace() {
    let db = db();
    let log = |secret: u32, viewer: Seat, visibility| {
        let (mut before, _) = with_unit(&db);
        let p = &mut before.players[Seat::First.index()];
        p.hand = vec![
            ReserveCard::new(InstanceId(901), CardId::new(PLAYED)),
            ReserveCard::new(InstanceId(902), CardId::new(secret)),
        ];
        p.pp = 10;
        let mut after = before.clone();
        let action = Action::Play { hand: 0 };
        let moments = after
            .step_recording(&db, action)
            .expect("the play is legal");
        timeline(&db, &before, action, &after, moments, viewer, visibility)
    };
    let opponent = Visibility::for_seats([false, true], false);
    let hidden = log(IN_HAND, Seat::Second, opponent);
    let plain = log(FILLER, Seat::Second, opponent);
    assert_eq!(hidden.entries, plain.entries);
    let owner = log(
        IN_HAND,
        Seat::First,
        Visibility::for_seats([true, false], false),
    );
    assert!(
        rows(&owner).contains(&"  手の内の効果".to_string())
            && rows(&owner).contains(&"  甲が+1/+1された".to_string()),
        "the owner sees the section: {:?}",
        rows(&owner)
    );
}
