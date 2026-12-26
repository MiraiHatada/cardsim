//! 場の個体に付いた変化の一覧。

use std::collections::BTreeSet;

use cardsim_app::{
    Cards, GameSetup, GrantEffect, GrantSource, GrantView, Labels, LogView, Session, Step,
    Visibility, unit_grants,
};
use cardsim_core::effect::{Event, Trigger, TurnSide};
use cardsim_core::{
    Ability, Action, BoardLoss, CardDb, CardDef, CardId, CardKind, Class, Effect, Evolution, Game,
    Held, InstanceId, KeywordChange, Keywords, Moment, ReserveCard, Seat, SeatSet, StatsChange,
    Unit, ViewEvent, Watch,
};
use cardsim_data::{CardCatalog, CardText};
use cardsim_eumenides::{Agent, GreedyAgent, RandomAgent};

mod common;

const PLAIN: u32 = 1;
const SHIELDED: u32 = 2;
const GIVER: u32 = 3;
const OTHER: u32 = 4;
/// 印刷の【ラストワード】と、ほかの能力を持つ。
const MOURNER: u32 = 5;
/// 印刷の【守護】を持ち、能力は【ラストワード】だけ。
const MOURNING_GUARD: u32 = 20;
/// 【ラストワード】の文章を与える。
const BEQUEATHER: u32 = 6;
/// 与える雛形は1つで、「」が2種類ある。
const TWO_QUOTES: u32 = 7;
/// 与える雛形が2つで、「」は1種類。
const TWO_TEMPLATES: u32 = 8;

fn card(id: u32, name: &str, keywords: Keywords, abilities: Vec<Ability>) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: name.to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 2,
        life: 2,
        keywords,
        abilities,
        ..Default::default()
    }
}

fn template(trigger: impl Into<Trigger>) -> Ability {
    Ability::granted(trigger, Effect::Seq(Vec::new()))
}

fn db() -> CardDb {
    let turn = || Watch::on(Event::TurnStart(TurnSide::Own));
    let mut db = CardDb::new();
    for def in [
        card(PLAIN, "素", Keywords::NONE, Vec::new()),
        card(
            SHIELDED,
            "盾",
            Keywords::WARD.union(Keywords::BARRIER),
            Vec::new(),
        ),
        card(GIVER, "授ける札", Keywords::NONE, vec![template(turn())]),
        card(OTHER, "別", Keywords::NONE, Vec::new()),
        card(
            MOURNER,
            "遺す者",
            Keywords::NONE,
            vec![
                Ability::new(Trigger::last_words(), Effect::Seq(Vec::new())),
                Ability::new(turn(), Effect::Seq(Vec::new())),
            ],
        ),
        card(
            MOURNING_GUARD,
            "遺す盾",
            Keywords::WARD,
            vec![Ability::new(Trigger::last_words(), Effect::Seq(Vec::new()))],
        ),
        card(
            BEQUEATHER,
            "託す札",
            Keywords::NONE,
            vec![template(Trigger::last_words())],
        ),
        card(
            TWO_QUOTES,
            "二文の札",
            Keywords::NONE,
            vec![template(turn())],
        ),
        card(
            TWO_TEMPLATES,
            "二型の札",
            Keywords::NONE,
            vec![template(turn()), template(turn())],
        ),
    ] {
        db.insert(def);
    }
    db
}

fn catalog(db: &CardDb) -> CardCatalog {
    let metas = db.iter().map(|def| {
        let mut meta = cardsim_testcards::meta(def);
        let text = match def.id.raw() {
            GIVER => Some("味方は「甲の文」を持つ。"),
            BEQUEATHER => Some("味方は「乙の文」を持つ。"),
            TWO_QUOTES => Some("味方は「丙の文」を持つ。敵は「丁の文」を持つ。"),
            TWO_TEMPLATES => Some("味方は「戊の文」を持つ。"),
            _ => None,
        };
        if let Some(text) = text {
            meta.text = CardText::plain_lines(text);
        }
        meta
    });
    CardCatalog::from_metas(1, metas).expect("the card ids are distinct")
}

/// 先攻の場に `card` を1体出した盤面。
fn with_unit(db: &CardDb, card: u32) -> (Game, InstanceId) {
    let decks = [vec![CardId::new(PLAIN); 30], vec![CardId::new(PLAIN); 30]];
    let mut game = Game::new(db, decks, 7).expect("the decks are valid");
    game.step(db, Action::Mulligan { swap: 0 })
        .expect("the first mulligan");
    game.step(db, Action::Mulligan { swap: 0 })
        .expect("the second mulligan");
    let p = &mut game.players[Seat::First.index()];
    p.hand = vec![ReserveCard::new(InstanceId(900), CardId::new(card))];
    p.pp = 10;
    game.step(db, Action::Play { hand: 0 })
        .expect("the play is legal");
    let unit = game.players[Seat::First.index()].board[0].id;
    (game, unit)
}

/// `game` から1手で `after` に進む履歴。`events` の各出来事の直後の盤面にも `after` を使う。
fn history(game: &Game, after: &Game, events: &[(ViewEvent, SeatSet)]) -> [Step; 2] {
    let step = |game: &Game, action, moments| Step {
        game: game.clone(),
        action,
        next_seed: None,
        thought: None,
        moments,
    };
    let moments = events
        .iter()
        .map(|&(event, known_to)| Moment {
            event,
            stage: None,
            known_to,
            game: after.clone(),
        })
        .collect();
    [
        step(game, None, Vec::new()),
        step(after, Some(Action::EndTurn), moments),
    ]
}

fn list(
    db: &CardDb,
    steps: &[Step],
    unit: InstanceId,
    visibility: Visibility,
    viewer: Seat,
) -> Vec<GrantView> {
    let catalog = catalog(db);
    let view = LogView {
        db,
        catalog: &catalog,
        visibility,
        viewer,
        labels: Labels::JA,
    };
    unit_grants(steps, 1, None, unit, view)
}

/// 両者の手札を表にして先攻から見た一覧を `(与えたカード, 中身, 期限)` にする。
fn lines(
    db: &CardDb,
    game: &Game,
    unit: InstanceId,
    events: &[ViewEvent],
) -> Vec<(Option<String>, String, Option<String>)> {
    let events: Vec<(ViewEvent, SeatSet)> =
        events.iter().map(|&event| (event, SeatSet::ALL)).collect();
    let steps = history(game, game, &events);
    let visibility = Visibility::for_seats([true; 2], false);
    list(db, &steps, unit, visibility, Seat::First)
        .into_iter()
        .map(|found| {
            (
                found.from.map(|from| from.name),
                found.content,
                found.expiry,
            )
        })
        .collect()
}

fn line(
    from: Option<&str>,
    content: &str,
    expiry: Option<&str>,
) -> (Option<String>, String, Option<String>) {
    (
        from.map(str::to_string),
        content.to_string(),
        expiry.map(str::to_string),
    )
}

fn fired(card: u32) -> ViewEvent {
    ViewEvent::AbilityFired {
        seat: Seat::First,
        source: None,
        card: CardId::new(card),
    }
}

fn ended(card: u32) -> ViewEvent {
    ViewEvent::AbilityEnded {
        seat: Seat::First,
        card: CardId::new(card),
    }
}

fn added(unit: InstanceId, atk: i32, life: i32, until: Option<Seat>) -> ViewEvent {
    ViewEvent::StatsChanged {
        unit,
        change: StatsChange::Added { atk, life, until },
    }
}

fn keywords(unit: InstanceId, change: KeywordChange) -> ViewEvent {
    ViewEvent::KeywordsChanged { unit, change }
}

fn gained(unit: InstanceId, words: Keywords, until: Option<Seat>) -> ViewEvent {
    keywords(
        unit,
        KeywordChange::Gained {
            keywords: words,
            until,
        },
    )
}

#[test]
fn a_change_names_the_card_that_gave_it_and_its_end() {
    let db = db();
    let (game, unit) = with_unit(&db, PLAIN);
    let found = lines(
        &db,
        &game,
        unit,
        &[
            added(unit, 0, 1, None),
            fired(OTHER),
            added(unit, 2, 0, Some(Seat::First)),
            fired(GIVER),
            gained(unit, Keywords::BANE, None),
            ViewEvent::TextGranted {
                unit,
                card: CardId::new(GIVER),
                ability: 0,
            },
            ended(GIVER),
            gained(unit, Keywords::RUSH, Some(Seat::Second)),
            ended(OTHER),
        ],
    );
    assert_eq!(
        found,
        [
            line(None, "+0/+1", None),
            line(Some("別"), "+2/+0", Some("自分のターン終了まで")),
            line(Some("授ける札"), "【必殺】", None),
            line(Some("授ける札"), "「甲の文」", None),
            line(Some("別"), "【突進】", Some("相手のターン終了まで")),
        ]
    );
}

/// 指定したプレイヤーのターンが終わると期限が切れる [rule:grant.expiry-seat] [rule:stats.until-turn-end]。
#[test]
fn a_change_that_has_ended_leaves_the_list() {
    let db = db();
    let (game, unit) = with_unit(&db, PLAIN);
    let given = [
        added(unit, 2, 0, Some(Seat::First)),
        gained(unit, Keywords::RUSH, Some(Seat::First)),
        added(unit, 1, 1, None),
    ];
    let rest = [line(None, "+1/+1", None)];
    // 期限の切れたことを知らせる出来事がある場合。
    for expired in [
        ViewEvent::StatsChanged {
            unit,
            change: StatsChange::Expired {
                seat: Seat::First,
                atk: 2,
            },
        },
        keywords(
            unit,
            KeywordChange::Expired {
                seat: Seat::First,
                keywords: Keywords::RUSH,
            },
        ),
    ] {
        let events = [given.as_slice(), &[expired]].concat();
        assert_eq!(lines(&db, &game, unit, &events), rest, "{expired:?}");
    }
    // 増減が打ち消し合うなどして期限切れの出来事が無い場合も、次のターンの開始時に一覧から消える。
    let turns = [
        ViewEvent::TurnEnded { seat: Seat::First },
        ViewEvent::TurnStarted { seat: Seat::Second },
    ];
    let events = [given.as_slice(), &turns].concat();
    assert_eq!(lines(&db, &game, unit, &events), rest);
    // 次のターンの開始までは残る。
    let events = [given.as_slice(), &turns[..1]].concat();
    assert_eq!(lines(&db, &game, unit, &events).len(), 3);
}

/// 攻撃力・体力の変化は残る [rule:silence.keeps-buffs]。
#[test]
fn losing_every_ability_keeps_only_the_stats() {
    let db = db();
    let (game, unit) = with_unit(&db, PLAIN);
    let found = lines(
        &db,
        &game,
        unit,
        &[
            added(unit, 1, 1, None),
            gained(unit, Keywords::WARD, None),
            ViewEvent::TextGranted {
                unit,
                card: CardId::new(GIVER),
                ability: 0,
            },
            fired(OTHER),
            keywords(unit, KeywordChange::AllAbilitiesLost),
            ended(OTHER),
        ],
    );
    assert_eq!(
        found,
        [
            line(None, "+1/+1", None),
            line(Some("別"), "能力すべてを失った", None),
        ]
    );
}

/// 指定より前の変更は上書きされる [rule:stats.set-overrides]。
#[test]
fn setting_a_stat_drops_the_earlier_changes_of_that_stat() {
    let db = db();
    let (game, unit) = with_unit(&db, PLAIN);
    let found = lines(
        &db,
        &game,
        unit,
        &[
            added(unit, 2, 3, None),
            added(unit, 1, 0, Some(Seat::First)),
            ViewEvent::StatsChanged {
                unit,
                change: StatsChange::Set {
                    atk: Some(1),
                    life: None,
                },
            },
            added(unit, 1, 0, None),
        ],
    );
    assert_eq!(
        found,
        [
            line(None, "+0/+3", None),
            line(None, "攻撃力が1になった", None),
            line(None, "+1/+0", None),
        ]
    );
}

#[test]
fn a_spent_barrier_leaves_the_list_or_shows_the_loss() {
    let db = db();
    let (game, unit) = with_unit(&db, PLAIN);
    let spent = keywords(unit, KeywordChange::BarrierSpent);
    assert_eq!(
        lines(
            &db,
            &game,
            unit,
            &[gained(unit, Keywords::BARRIER, None), spent]
        ),
        []
    );
    // 印刷の【バリア】は、失ったことを1件にする。
    let (game, unit) = with_unit(&db, SHIELDED);
    let spent = keywords(unit, KeywordChange::BarrierSpent);
    let found = lines(&db, &game, unit, &[spent]);
    let effects: Vec<&str> = found.iter().map(|(_, content, _)| &**content).collect();
    assert_eq!(effects, ["【バリア】を失った"]);
    // 付け直した分を消費しても、印刷の分を失ったことは1件のまま。
    let again = [spent, gained(unit, Keywords::BARRIER, None), spent];
    assert_eq!(
        lines(&db, &game, unit, &again),
        [line(None, "【バリア】を失った", None)]
    );
    // 能力すべてを失った後に付いた【バリア】を消費しても、「【バリア】を失った」は追加しない。
    let silenced = [
        keywords(unit, KeywordChange::AllAbilitiesLost),
        gained(unit, Keywords::BARRIER, None),
        spent,
    ];
    assert_eq!(
        lines(&db, &game, unit, &silenced),
        [line(None, "能力すべてを失った", None)]
    );
}

/// 印刷の分も、付いていた分も失う [rule:grant.lose-lastword]。
#[test]
fn losing_last_words_shows_the_loss_and_drops_the_given_text() {
    let db = db();
    let given = |unit| ViewEvent::TextGranted {
        unit,
        card: CardId::new(BEQUEATHER),
        ability: 0,
    };
    let lost = |unit| ViewEvent::LastWordsLost { unit };
    let shown = [line(None, "【ラストワード】を失った", None)];
    let (game, unit) = with_unit(&db, MOURNER);
    assert_eq!(lines(&db, &game, unit, &[given(unit), lost(unit)]), shown);
    // 付け直した分をもう一度失っても、印刷の分を失ったことは1件のまま。
    let again = [lost(unit), given(unit), lost(unit)];
    assert_eq!(lines(&db, &game, unit, &again), shown);
    // 印刷の【ラストワード】が無ければ、付いた分が消えるだけ。
    let (game, unit) = with_unit(&db, PLAIN);
    assert_eq!(lines(&db, &game, unit, &[given(unit), lost(unit)]), []);
}

#[test]
fn a_change_says_which_side_gave_it() {
    let db = db();
    let (game, unit) = with_unit(&db, PLAIN);
    let card = CardId::new(OTHER);
    let events = [
        ViewEvent::AbilityFired {
            seat: Seat::Second,
            source: None,
            card,
        },
        added(unit, 1, 0, None),
        ViewEvent::AbilityEnded {
            seat: Seat::Second,
            card,
        },
    ]
    .map(|event| (event, SeatSet::ALL));
    let steps = history(&game, &game, &events);
    let visibility = Visibility::for_seats([true; 2], false);
    for (viewer, mine) in [(Seat::First, false), (Seat::Second, true)] {
        let found = list(&db, &steps, unit, visibility, viewer);
        assert_eq!(
            found[0].from.as_ref().map(|from| from.mine),
            Some(mine),
            "{viewer:?}"
        );
    }
}

/// 経過の番号は、見る側に出す経過だけを数える。
#[test]
fn the_list_stops_at_the_given_moment() {
    let db = db();
    let (game, unit) = with_unit(&db, PLAIN);
    let events = [
        (added(unit, 1, 0, None), SeatSet::of(Seat::First)),
        (added(unit, 2, 0, None), SeatSet::ALL),
        (added(unit, 3, 0, None), SeatSet::ALL),
    ];
    let steps = history(&game, &game, &events);
    let catalog = catalog(&db);
    let at = |visibility, viewer, moment| {
        let view = LogView {
            db: &db,
            catalog: &catalog,
            visibility,
            viewer,
            labels: Labels::JA,
        };
        unit_grants(&steps, 1, moment, unit, view)
            .into_iter()
            .map(|found| found.content)
            .collect::<Vec<_>>()
    };
    let all = Visibility::for_seats([true; 2], false);
    assert_eq!(at(all, Seat::First, Some(0)), ["+1/+0"]);
    assert_eq!(at(all, Seat::First, Some(1)), ["+1/+0", "+2/+0"]);
    assert_eq!(at(all, Seat::First, None), ["+1/+0", "+2/+0", "+3/+0"]);
    // 先攻だけが知る経過は、後攻の番号に数えない。
    let opponent = Visibility::for_seats([false, true], false);
    assert_eq!(at(opponent, Seat::Second, Some(0)), ["+1/+0", "+2/+0"]);
}

#[test]
fn a_moment_before_the_card_enters_lists_nothing() {
    let db = db();
    // 場に出た時点で、印刷の値との差がある。
    let (mut game, unit) = with_unit(&db, PLAIN);
    game.players[Seat::First.index()].board[0].add_atk(1);
    let mut before = game.clone();
    before.players[Seat::First.index()].board.clear();
    let events = [
        ViewEvent::TurnStarted { seat: Seat::First },
        ViewEvent::Entered {
            seat: Seat::First,
            unit,
            card: CardId::new(PLAIN),
        },
        added(unit, 1, 0, None),
    ]
    .map(|event| (event, SeatSet::ALL));
    let steps = history(&before, &game, &events);
    let catalog = catalog(&db);
    let view = LogView {
        db: &db,
        catalog: &catalog,
        visibility: Visibility::for_seats([true; 2], false),
        viewer: Seat::First,
        labels: Labels::JA,
    };
    let count = |moment| unit_grants(&steps, 1, Some(moment), unit, view).len();
    assert_eq!([count(0), count(1), count(2)], [0, 1, 2]);
}

/// 場に出た時点で付いていた期限つきの分も出し、期限が来たら消す [rule:grant.expiry-seat]。
#[test]
fn a_card_that_entered_with_timed_changes_lists_their_end() {
    let db = db();
    let (mut game, unit) = with_unit(&db, PLAIN);
    let found = &mut game.players[Seat::First.index()].board[0];
    found.atk_parts.grant(Seat::First, 2, 0);
    found.refresh_atk();
    found
        .keyword_parts
        .grant(Seat::Second, Keywords::RUSH, Keywords::NONE);
    found.refresh_keywords();
    assert_eq!(
        lines(&db, &game, unit, &[]),
        [
            line(None, "+2/+0", Some("自分のターン終了まで")),
            line(None, "【突進】", Some("相手のターン終了まで")),
        ]
    );
    let ended = [
        ViewEvent::TurnEnded { seat: Seat::First },
        ViewEvent::TurnStarted { seat: Seat::Second },
    ];
    assert_eq!(
        lines(&db, &game, unit, &ended),
        [line(None, "【突進】", Some("相手のターン終了まで"))]
    );
}

/// 期限つきの後に期限なしで付いた印は、期限が来ても残る [rule:grant.until-opponent-turn-end-own]。
#[test]
fn a_permanent_grant_replaces_the_timed_one() {
    let db = db();
    let (game, unit) = with_unit(&db, PLAIN);
    let events = [
        gained(
            unit,
            Keywords::RUSH.union(Keywords::BANE),
            Some(Seat::First),
        ),
        gained(unit, Keywords::RUSH, None),
        ViewEvent::TurnEnded { seat: Seat::First },
        ViewEvent::TurnStarted { seat: Seat::Second },
    ];
    assert_eq!(
        lines(&db, &game, unit, &events[..2]),
        [
            line(None, "【必殺】", Some("自分のターン終了まで")),
            line(None, "【突進】", None),
        ]
    );
    assert_eq!(
        lines(&db, &game, unit, &events),
        [line(None, "【突進】", None)]
    );
}

/// 途中の盤面から始めても、能力すべてを失った後に付いたキーワードは残る [rule:silence.later-grants]。
#[test]
fn a_board_that_lost_all_abilities_keeps_later_keywords() {
    let db = db();
    let (game, unit) = with_unit(&db, MOURNING_GUARD);
    let lost = |loss| {
        let mut game = game.clone();
        let found = &mut game.players[Seat::First.index()].board[0];
        found.held = Held::NONE;
        found.board_loss = loss;
        lines(&db, &game, unit, &[])
    };
    assert_eq!(
        lost(BoardLoss::All),
        [
            line(None, "能力すべてを失った", None),
            line(None, "【守護】", None),
        ]
    );
    // 【ラストワード】だけを失ったなら、【守護】は印刷のまま。
    assert_eq!(
        lost(BoardLoss::LastWords),
        [line(None, "【ラストワード】を失った", None)]
    );
}

/// 手札で失った能力は、その手札を裏にした側に出さない [rule:visible.hand-events]。
/// 手札で与えられた文章は、場に出れば与えたカードと一緒に出す [rule:copy.steal-reveals]。
#[test]
fn only_losses_in_a_hidden_hand_are_not_listed() {
    let db = db();
    let all = Visibility::for_seats([true; 2], false);
    let opponent = Visibility::for_seats([false, true], false);
    let hidden_and_known = |game: &Game, unit: InstanceId| {
        let steps = history(game, game, &[]);
        let contents = |visibility, viewer| {
            list(&db, &steps, unit, visibility, viewer)
                .into_iter()
                .map(|found| (found.from, found.content))
                .collect::<Vec<_>>()
        };
        (contents(opponent, Seat::Second), contents(all, Seat::First))
    };

    // 手札で与えた文章。
    let (mut game, unit) = with_unit(&db, PLAIN);
    let found = &mut game.players[Seat::First.index()].board[0];
    found.granted = vec![(CardId::new(GIVER), 0)];
    found.hand_granted = 1;
    let (hidden, known) = hidden_and_known(&game, unit);
    let given = |mine| {
        let from = GrantSource {
            name: "授ける札".to_string(),
            mine,
        };
        [(Some(from), "「甲の文」".to_string())]
    };
    assert_eq!(hidden, given(false));
    assert_eq!(known, given(true));

    // 手札で能力すべてを失った形と、【ラストワード】だけを失った形。
    let printed = Held::of(db.get(CardId::new(MOURNER)));
    for (held, shown) in [
        (Held::NONE, "能力すべてを失った"),
        (printed.without(Held::bit(0)), "【ラストワード】を失った"),
    ] {
        let (mut game, unit) = with_unit(&db, MOURNER);
        game.players[Seat::First.index()].board[0].held = held;
        let (hidden, known) = hidden_and_known(&game, unit);
        assert_eq!(hidden, [], "{shown}");
        assert_eq!(known, [(None, shown.to_string())]);
    }
}

/// 与えた文章は、雛形と「」の対応が1つに決まるときだけ出す。
#[test]
fn a_given_text_that_cannot_be_told_apart_is_not_quoted() {
    let db = db();
    let (game, unit) = with_unit(&db, PLAIN);
    for (card, ability) in [(TWO_QUOTES, 0), (TWO_TEMPLATES, 0), (TWO_TEMPLATES, 1)] {
        let event = ViewEvent::TextGranted {
            unit,
            card: CardId::new(card),
            ability,
        };
        assert_eq!(
            lines(&db, &game, unit, &[event]),
            [line(None, "能力を持った", None)],
            "card {card} ability {ability}"
        );
    }
}

/// 変身は元の状態を引き継がない [rule:transform.state-not-kept]。
#[test]
fn a_transformed_card_starts_with_nothing() {
    let db = db();
    let (game, unit) = with_unit(&db, PLAIN);
    let next = InstanceId(901);
    let mut after = game.clone();
    let found = &mut after.players[Seat::First.index()].board[0];
    found.id = next;
    found.card = CardId::new(OTHER);
    let events = [
        (added(unit, 3, 3, None), SeatSet::ALL),
        (
            ViewEvent::Transformed {
                from: unit,
                to: next,
                card: CardId::new(OTHER),
            },
            SeatSet::ALL,
        ),
    ];
    let steps = history(&game, &after, &events);
    let visibility = Visibility::for_seats([true; 2], false);
    for found in [unit, next] {
        assert_eq!(list(&db, &steps, found, visibility, Seat::First), []);
    }
}

/// 見る側が知らない経過で付いた変化は、名前と期限を出さない [rule:visible.hand-events]。
#[test]
fn a_change_from_a_hidden_moment_has_no_name() {
    let db = db();
    let (game, unit) = with_unit(&db, SHIELDED);
    let owner = SeatSet::of(Seat::First);
    let events = [
        (fired(OTHER), owner),
        (added(unit, 2, 0, Some(Seat::First)), owner),
        // 持っている【守護】の付け直しは、盤面に差が出ないので一覧にも出ない。
        (gained(unit, Keywords::WARD, None), owner),
        (ended(OTHER), owner),
    ];
    let steps = history(&game, &game, &events);
    let opponent = Visibility::for_seats([false, true], false);
    let found = list(&db, &steps, unit, opponent, Seat::Second);
    assert_eq!(
        found,
        [GrantView {
            from: None,
            effect: GrantEffect::Stats { atk: 2, life: 0 },
            content: "+2/+0".to_string(),
            expiry: None,
        }]
    );
}

#[test]
fn a_card_that_entered_changed_lists_the_difference_first() {
    let db = db();
    let (mut game, unit) = with_unit(&db, PLAIN);
    let found = &mut game.players[Seat::First.index()].board[0];
    found.add_atk(1);
    found.life += 2;
    found.max_life += 2;
    let found = lines(&db, &game, unit, &[added(unit, 1, 0, None)]);
    assert_eq!(
        found,
        [line(None, "+1/+2", None), line(None, "+1/+0", None)]
    );
}

/// 場のユニットの印刷の値に進化の分と一覧の変化を反映した値
/// [rule:evolve.bonus] [rule:evolve.super-bonus] [rule:stats.set-overrides]。
fn summed(db: &CardDb, unit: &Unit, evolved_after_set: [bool; 2], list: &[GrantView]) -> String {
    let def = db.get(unit.card);
    let bonus = match unit.evolution {
        Evolution::None => 0,
        Evolution::Evolved => 2,
        Evolution::SuperEvolved => 3,
    };
    let (mut set_atk, mut set_life) = (None, None);
    let (mut atk, mut life) = (0, 0);
    let mut words = def.marks();
    for found in list {
        match found.effect {
            GrantEffect::Stats { atk: a, life: l } => {
                atk += a;
                life += l;
            }
            GrantEffect::Set { atk: a, life: l } => {
                set_atk = a.or(set_atk);
                set_life = l.or(set_life);
            }
            GrantEffect::Keywords(more) => words = words.union(more),
            GrantEffect::LostKeywords(lost) => words = words.without(lost),
            GrantEffect::LostAllAbilities => words = Keywords::NONE,
            GrantEffect::Text { .. } | GrantEffect::LostLastWords => {}
        }
    }
    // 指定は進化の分も上書きする。指定の後の進化は、その分を足す。
    let stat = |set: Option<i32>, printed: i32, evolved_after: bool| match set {
        Some(set) if evolved_after => set + bonus,
        Some(set) => set,
        None => printed + bonus,
    };
    format!(
        "{}/{} {words:?}",
        stat(set_atk, def.atk, evolved_after_set[0]) + atk,
        stat(set_life, def.life, evolved_after_set[1]) + life,
    )
}

/// `unit` が値の指定より後に進化したかを攻撃力と体力で別々に調べる。
fn evolved_after_set(steps: &[Step], unit: InstanceId) -> [bool; 2] {
    let mut after = [false; 2];
    for moment in steps.iter().flat_map(|step| &step.moments) {
        match moment.event {
            ViewEvent::Evolved { unit: id, .. } if id == unit => after = [true; 2],
            ViewEvent::StatsChanged {
                unit: id,
                change: StatsChange::Set { atk, life },
            } if id == unit => {
                after[0] &= atk.is_none();
                after[1] &= life.is_none();
            }
            _ => {}
        }
    }
    after
}

/// 毎手、場の全ユニットについて、印刷の値に進化の分と一覧の変化を反映した値が盤面と一致する。
#[test]
fn the_lists_add_up_to_the_board_in_real_games() {
    let cards = Cards::from_table(None).expect("the card table is built in");
    let decks = [
        "abyss_shakdoh",
        "dragon_ramp",
        "forest_thestae",
        "haven_azvaldt",
        "portal_artifact",
        "rune_sephie",
        "sword_rally",
        "sword_pirate",
    ]
    .map(|name| common::require_deck(&format!("env10/r1/{name}")));
    let mut wrong = BTreeSet::new();
    let mut listed = 0;
    for (n, first) in decks.iter().enumerate() {
        let second = &decks[(n + 1) % decks.len()];
        let seed = n as u64 + 1;
        let setup = GameSetup::new(
            seed,
            [first.deck_list().expand(), second.deck_list().expand()],
            [
                cardsim_app::deck_player(first, "human"),
                cardsim_app::deck_player(second, "human"),
            ],
        );
        let mut session = Session::start(&cards, setup).expect("the decks are valid");
        let mut agent: Box<dyn Agent> = if n % 4 == 3 {
            Box::new(RandomAgent::new(seed))
        } else {
            Box::new(GreedyAgent::new(seed))
        };
        while session.step_agent(&cards, agent.as_mut()).is_some() {}
        listed += check(&cards, session.steps(), n, &mut wrong);
    }
    assert!(listed > 100, "the games give changes to check: {listed}");
    assert!(
        wrong.is_empty(),
        "{}",
        wrong.into_iter().collect::<Vec<_>>().join("\n")
    );
}

/// 合わない個体を `wrong` に集め、一覧の件数の合計を返す。
fn check(cards: &Cards, steps: &[Step], n: usize, wrong: &mut BTreeSet<String>) -> usize {
    let db = cards.db();
    let view = LogView {
        db,
        catalog: cards.catalog(),
        visibility: Visibility::for_seats([true; 2], false),
        viewer: Seat::First,
        labels: Labels::JA,
    };
    let mut listed = 0;
    for (index, step) in steps.iter().enumerate() {
        for seat in [Seat::First, Seat::Second] {
            for unit in &step.game.player(seat).board {
                let list = unit_grants(steps, index, None, unit.id, view);
                listed += list.len();
                let evolved = evolved_after_set(&steps[..=index], unit.id);
                let found = summed(db, unit, evolved, &list);
                let board = format!("{}/{} {:?}", unit.atk, unit.max_life, unit.keywords);
                if found != board {
                    wrong.insert(format!(
                        "game {n} step {index} {:?} card {}: list {found}, board {board}, {list:?}",
                        unit.id,
                        unit.card.raw()
                    ));
                }
            }
        }
    }
    listed
}
