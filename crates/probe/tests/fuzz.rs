//! 短く回すルールの fuzz：ランダムなデッキと `Agent` で16局。
//! 長く回すのは `cargo run -p cardsim-probe --release --example fuzz`。

use cardsim_core::{
    Action, CardDb, Game, Moment, Phase, Rng, Seat, SeatSet, Stage, StageKind, StatsChange, Values,
    ViewEvent,
};
use cardsim_probe::fuzz::{self, Follow, FuzzOptions, Policy, Setup};

mod common;

/// `0..games` の seed を全コアで回し、手の数と貪欲法の席の数を返す。失敗があれば seed の小さい順に報告する。
fn run_all(db: &CardDb, games: u64, setup_of: fn(&CardDb, u64) -> Setup) -> (usize, usize) {
    let opts = FuzzOptions::default();
    let opts = &opts;
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZero::get) as u64;
    let results: Vec<(usize, usize, Vec<fuzz::Failure>)> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..workers)
            .map(|w| {
                s.spawn(move || {
                    let mut check = fuzz::ObservationCheck::new(db);
                    let (mut steps, mut greedy, mut failures) = (0, 0, Vec::new());
                    for seed in (w..games).step_by(workers as usize) {
                        let setup = setup_of(db, seed);
                        greedy += setup
                            .policies
                            .iter()
                            .filter(|&&p| p == Policy::Greedy)
                            .count();
                        match fuzz::run_catching(db, &setup, opts, &mut check) {
                            Ok(sum) => steps += sum.steps,
                            Err(failure) => failures.push(failure),
                        }
                    }
                    (steps, greedy, failures)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("worker"))
            .collect()
    });
    let steps = results.iter().map(|r| r.0).sum();
    let greedy = results.iter().map(|r| r.1).sum();
    let mut failures: Vec<fuzz::Failure> = results.into_iter().flat_map(|r| r.2).collect();
    failures.sort_by_key(|f| f.seed);
    if let Some(first) = failures.first() {
        panic!("{} failing games, the first: {first}", failures.len());
    }
    (steps, greedy)
}

#[test]
fn fuzz_short() {
    let db = common::card_db();
    let (steps, greedy) = run_all(&db, GAMES, Setup::from_seed);
    assert!(greedy > 0, "no greedy agent in the sample");
    println!("{GAMES} games, {steps} actions, {greedy} greedy seats");
}

#[test]
fn a_full_game_replays_with_its_random_values() {
    let db = common::card_db();
    let setup = Setup::from_seed(&db, 7);
    let values = |game: &Game| -> Vec<cardsim_core::RandomValue> {
        game.trace()
            .expect("the game is sealed")
            .events()
            .filter_map(|event| match event {
                cardsim_core::Event::Random { value, .. } => Some(value.truth.clone()),
                _ => None,
            })
            .collect()
    };
    let mut actual = Game::new(&db, setup.decks.clone(), setup.seed).expect("valid decks");
    let opening = values(&actual);
    let (_, replay) = Game::new_with(&db, setup.decks.clone(), Values::new(opening));
    let mut replay = replay.expect("the opening values replay");
    assert_eq!(replay.state_hash(), actual.state_hash(), "the opening");
    let mut rng = Rng::new(setup.seed ^ 0x5EED);
    let mut steps = 0;
    let mut random_steps = 0;
    for step in 0..800 {
        if actual.is_over() {
            break;
        }
        let legal = actual.legal_actions(&db);
        let action = legal[rng.below(legal.len())];
        let start = values(&actual).len();
        actual.step(&db, action).expect("a legal action");
        let step_values = values(&actual)[start..].to_vec();
        if !step_values.is_empty() {
            random_steps += 1;
        }
        steps += 1;
        let (answers, result) = replay.step_with_values(&db, action, step_values);
        result.unwrap_or_else(|error| {
            panic!(
                "the values replay the step: {error:?} {:?}",
                answers.failure()
            )
        });
        assert_eq!(
            replay.state_hash(),
            actual.state_hash(),
            "step {step}: {action:?}"
        );
    }
    assert!(steps > 20, "the game has {steps} moves");
    assert!(random_steps > 0, "the game draws random values");
}

#[test]
fn candidates_are_built_at_every_position_whatever_is_followed() {
    let db = common::card_db();
    let setup = Setup::from_seed(&db, 7);
    let followed = |follow| {
        let opts = FuzzOptions {
            check_illegal: false,
            check_replay: false,
            follow,
            ..FuzzOptions::default()
        };
        let mut check = fuzz::ObservationCheck::new(&db);
        fuzz::run_catching(&db, &setup, &opts, &mut check)
            .unwrap_or_else(|failure| panic!("{failure}"))
    };
    let (thinned, every) = (followed(Follow::Thinned), followed(Follow::Every));
    assert_eq!(every.candidates, thinned.candidates);
    // 毎手たどる設定なら、経歴をたどる局面数と候補を作ろうとする局面数が一致する。
    assert_eq!(every.follow.positions, every.candidates.attempted);
    assert!(every.follow.positions > thinned.follow.positions);
}

#[test]
fn fuzz_mcts_games_keep_the_invariants() {
    let db = common::card_db();
    run_all(&db, MCTS_GAMES, Setup::mcts_from_seed);
}

const GAMES: u64 = 16;
const MCTS_GAMES: u64 = 4;

/// 1局を行動ごとに区切り、各区切りの前後の盤面と経過を返す。どの区切りも `check_moments` を通る。
fn recorded_steps(db: &CardDb) -> Vec<(Game, Game, Vec<Moment>)> {
    // この検査に要る出来事がすべて出る seed。
    let setup = Setup::from_seed(db, 7);
    let mut game = Game::new(db, setup.decks.clone(), setup.seed).expect("the decks are valid");
    let mut rng = Rng::new(setup.seed ^ 0xC0FF_EE01);
    let mut steps: Vec<(Game, Game, Vec<Moment>)> = Vec::new();
    let mut boundary: Option<(Game, Vec<Moment>)> = None;
    for _ in 0..800 {
        if game.is_over() {
            break;
        }
        let legal = game.legal_actions(db);
        let action: Action = legal[rng.below(legal.len())];
        let (before, mut moments) = boundary
            .take()
            .unwrap_or_else(|| (game.clone(), Vec::new()));
        let step_moments = game.step_recording(db, action).expect("a legal action");
        moments.extend(step_moments);
        if matches!(game.phase, Phase::Choosing(_)) || game.is_over() {
            // 対局が終わった区切りはループの後で検査する。
            boundary = Some((before, moments));
            continue;
        }
        // 正しい列は通る。
        fuzz::check_moments(&before, &game, &moments).expect("the recorded moments pass");
        steps.push((before, game.clone(), moments));
    }
    // 対局が終わってループを抜けた時に選択の区切りが残っていれば、その区切りも検査する。
    if let Some((before, moments)) = boundary.take() {
        fuzz::check_moments(&before, &game, &moments).expect("the recorded moments pass");
        steps.push((before, game.clone(), moments));
    }
    steps
}

/// 経過の検査が働くこと：正しい列は通り、わざと誤らせた列は落ちる。
/// 誤らせ方は次の7通り。
/// 破壊の出来事を抜く・リーダーへのダメージの量を1増やす・ドローの出来事を抜く・手札の値の出来事を抜く。
/// `Entered` の盤面を前の盤面に差し替える・カウントダウンの出来事を抜く・`HandReduced` の枚数を1増やす。
#[test]
fn check_moments_catches_missing_events() {
    let db = common::card_db();
    let steps = recorded_steps(&db);

    // 破壊の出来事を1つ抜く：手の前に場にいたユニットの破壊を選ぶ。
    let (before, after, moments) = steps
        .iter()
        .find(|(before, _, moments)| {
            moments.iter().any(|m| match m.event {
                ViewEvent::Destroyed { unit, .. } => before.find_unit(unit).is_some(),
                _ => false,
            })
        })
        .expect("a step destroys a unit that was on the board");
    let mut broken: Vec<Moment> = moments
        .iter()
        .filter(|m| {
            !matches!(m.event, ViewEvent::Destroyed { unit, .. } if before.find_unit(unit).is_some())
        })
        .cloned()
        .collect();
    assert!(
        broken.len() < moments.len(),
        "a Destroyed moment is removed"
    );
    assert!(
        fuzz::check_moments(before, after, &broken).is_err(),
        "a missing Destroyed moment is reported"
    );
    broken.clear();

    // リーダーへのダメージの量を1増やす：その後に体力を直接書き換える出来事が無いものを選ぶ。
    let (before, after, moments, at) = steps
        .iter()
        .find_map(|(before, after, moments)| {
            moments.iter().enumerate().find_map(|(index, moment)| {
                let ViewEvent::LeaderDamaged { seat, .. } = moment.event else {
                    return None;
                };
                let overwritten = moments[index + 1..].iter().any(|later| {
                    matches!(later.event, ViewEvent::LeaderLifeSet { seat: s, .. } if s == seat)
                });
                (!overwritten).then_some((before, after, moments, index))
            })
        })
        .expect("a step damages a leader");
    let mut broken: Vec<Moment> = moments.clone();
    let ViewEvent::LeaderDamaged { seat, amount } = broken[at].event else {
        unreachable!("the moment at `at` is the leader damage found above");
    };
    broken[at].event = ViewEvent::LeaderDamaged {
        seat,
        amount: amount + 1,
    };
    assert!(
        fuzz::check_moments(before, after, &broken).is_err(),
        "a wrong leader damage is reported"
    );
    broken.clear();

    // ドローの出来事を1つ抜く。
    let (before, after, moments) = steps
        .iter()
        .find(|(_, _, moments)| {
            moments
                .iter()
                .any(|m| matches!(m.event, ViewEvent::Drawn { .. }))
        })
        .expect("a step draws a card");
    let broken: Vec<Moment> = moments
        .iter()
        .filter(|m| !matches!(m.event, ViewEvent::Drawn { .. }))
        .cloned()
        .collect();
    assert!(broken.len() < moments.len(), "a Drawn moment is removed");
    assert!(
        fuzz::check_moments(before, after, &broken).is_err(),
        "a missing Drawn moment is reported"
    );

    // 手の前後で値の変わったユニットの、値の出来事を1つ抜く。
    let (before, after, moments) = steps
        .iter()
        .find(|(before, after, moments)| {
            moments.iter().any(|moment| {
                let ViewEvent::StatsChanged { unit, .. } = moment.event else {
                    return false;
                };
                let (Some((was_seat, was_at)), Some((seat, at))) =
                    (before.find_unit(unit), after.find_unit(unit))
                else {
                    return false;
                };
                let was = &before.player(was_seat).board[was_at];
                let now = &after.player(seat).board[at];
                if (was.atk, was.life, was.keywords) == (now.atk, now.life, now.keywords) {
                    return false;
                }
                count_events(moments, unit) == 1
            })
        })
        .expect("a step changes a unit's stats with one moment");
    let broken: Vec<Moment> = moments
        .iter()
        .filter(|m| !matches!(m.event, ViewEvent::StatsChanged { .. }))
        .cloned()
        .collect();
    assert!(
        broken.len() < moments.len(),
        "a StatsChanged moment is removed"
    );
    assert!(
        fuzz::check_moments(before, after, &broken).is_err(),
        "a missing StatsChanged moment is reported"
    );

    // `Entered` の盤面を、直前の盤面に差し替える。
    let (before, after, moments) = steps
        .iter()
        .find(|(_, _, moments)| {
            moments
                .iter()
                .any(|m| matches!(m.event, ViewEvent::Entered { .. }))
        })
        .expect("a step enters a unit");
    let at = moments
        .iter()
        .position(|m| matches!(m.event, ViewEvent::Entered { .. }))
        .expect("the Entered moment");
    let mut broken: Vec<Moment> = moments.clone();
    broken[at].game = if at == 0 {
        before.clone()
    } else {
        broken[at - 1].game.clone()
    };
    assert!(
        fuzz::check_moments(before, after, &broken).is_err(),
        "an Entered moment with the previous board is reported"
    );

    // カウントダウンの出来事を1つ抜く：手の前後で値の変わるユニットを選ぶ。
    let (before, after, moments) = steps
        .iter()
        .find(|(before, after, moments)| {
            moments.iter().any(|moment| {
                let ViewEvent::CountdownChanged { unit, .. } = moment.event else {
                    return false;
                };
                let (Some((was_seat, was_at)), Some((seat, at))) =
                    (before.find_unit(unit), after.find_unit(unit))
                else {
                    return false;
                };
                before.player(was_seat).board[was_at].countdown
                    != after.player(seat).board[at].countdown
                    && moments
                        .iter()
                        .filter(|m| matches!(m.event, ViewEvent::CountdownChanged { unit: id, .. } if id == unit))
                        .count()
                        == 1
            })
        })
        .expect("a step changes a countdown");
    let broken: Vec<Moment> = moments
        .iter()
        .filter(|m| !matches!(m.event, ViewEvent::CountdownChanged { .. }))
        .cloned()
        .collect();
    assert!(
        broken.len() < moments.len(),
        "a CountdownChanged moment is removed"
    );
    assert!(
        fuzz::check_moments(before, after, &broken).is_err(),
        "a missing CountdownChanged moment is reported"
    );

    // `HandReduced` の枚数を1増やす。
    let (before, after, moments) = steps
        .iter()
        .find(|(_, _, moments)| {
            moments
                .iter()
                .any(|m| matches!(m.event, ViewEvent::HandReduced { .. }))
        })
        .expect("a step shrinks the hand");
    let at = moments
        .iter()
        .position(|m| matches!(m.event, ViewEvent::HandReduced { .. }))
        .expect("the HandReduced moment");
    let mut broken: Vec<Moment> = moments.clone();
    let ViewEvent::HandReduced { seat, count } = broken[at].event else {
        unreachable!("the moment at `at` is the hand reduction found above");
    };
    broken[at].event = ViewEvent::HandReduced {
        seat,
        count: count + 1,
    };
    assert!(
        fuzz::check_moments(before, after, &broken).is_err(),
        "a wrong HandReduced count is reported"
    );

    // ターン開始の盤面に、使った攻撃の回数を残す。
    let (before, after, moments) = steps
        .iter()
        .find(|(_, _, moments)| {
            moments.iter().any(|m| match m.event {
                ViewEvent::TurnStarted { seat } => !m.game.player(seat).board.is_empty(),
                _ => false,
            })
        })
        .expect("a turn starts with units on the board");
    let at = moments
        .iter()
        .position(|m| match m.event {
            ViewEvent::TurnStarted { seat } => !m.game.player(seat).board.is_empty(),
            _ => false,
        })
        .expect("the TurnStarted moment");
    let mut broken: Vec<Moment> = moments.clone();
    let ViewEvent::TurnStarted { seat } = broken[at].event else {
        unreachable!("the moment at `at` is the turn start found above");
    };
    broken[at].game.players[seat.index()].board[0].attacks = 1;
    let error = fuzz::check_moments(before, after, &broken).expect_err("spent attacks");
    assert!(error.contains("spent attacks"), "{error}");

    // 土の印の数を、手の後の盤面でだけ変える。
    let (before, after, moments) = steps
        .iter()
        .find(|(before, after, _)| {
            after
                .player(Seat::First)
                .board
                .iter()
                .any(|u| before.find_unit(u.id).is_some())
        })
        .expect("a unit stays on the board through a step");
    let at = after
        .player(Seat::First)
        .board
        .iter()
        .position(|u| before.find_unit(u.id).is_some())
        .expect("the unit found above");
    let mut broken = after.clone();
    broken.players[Seat::First.index()].board[at].sigils += 1;
    let error = fuzz::check_moments(before, &broken, moments).expect_err("the sigils");
    assert!(error.contains("sigils"), "{error}");

    // 能力の出来事に、手札の個体を書く。
    let (before, after, moments, at, hidden) = steps
        .iter()
        .find_map(|(before, after, moments)| {
            moments.iter().enumerate().find_map(|(at, m)| {
                let ViewEvent::AbilityFired { seat, .. } = m.event else {
                    return None;
                };
                let public = m.known_to.contains(Seat::First) && m.known_to.contains(Seat::Second);
                let hand = m.game.player(seat).hand.first()?;
                public.then_some((before, after, moments, at, hand.id))
            })
        })
        .expect("a public ability fires with a card in hand");
    let mut broken: Vec<Moment> = moments.clone();
    let ViewEvent::AbilityFired { seat, card, .. } = broken[at].event else {
        unreachable!("the moment at `at` is the ability found above");
    };
    broken[at].event = ViewEvent::AbilityFired {
        seat,
        source: Some(hidden),
        card,
    };
    let error = fuzz::check_moments(before, after, &broken).expect_err("the hidden source");
    assert!(error.contains("hidden card"), "{error}");

    // 行動で直接働いた能力の始まりでも同じ。
    let (before, after, moments, at, hidden) = steps
        .iter()
        .find_map(|(before, after, moments)| {
            moments.iter().enumerate().find_map(|(at, m)| {
                let ViewEvent::DirectAbilityStarted { seat, .. } = m.event else {
                    return None;
                };
                let hand = m.game.player(seat).hand.first()?;
                Some((before, after, moments, at, hand.id))
            })
        })
        .expect("a direct ability starts with a card in hand");
    let mut broken: Vec<Moment> = moments.clone();
    let ViewEvent::DirectAbilityStarted { seat, card, .. } = broken[at].event else {
        unreachable!("the moment at `at` is the start found above");
    };
    broken[at].event = ViewEvent::DirectAbilityStarted {
        seat,
        source: Some(hidden),
        card,
    };
    let error = fuzz::check_moments(before, after, &broken).expect_err("the hidden source");
    assert!(error.contains("hidden card"), "{error}");
}

/// 能力の終わりを1つ抜くか、終わりのカードを替えると落ちる。
#[test]
fn a_section_that_does_not_close_is_reported() {
    let db = common::card_db();
    let steps = recorded_steps(&db);
    let (moments, at) = steps
        .iter()
        .find_map(|(_, _, moments)| {
            fuzz::check_sections(moments).expect("the recorded sections pass");
            let at = moments
                .iter()
                .position(|m| matches!(m.event, ViewEvent::AbilityEnded { .. }))?;
            Some((moments, at))
        })
        .expect("an ability ends");

    let mut broken = moments.clone();
    broken.remove(at);
    fuzz::check_sections(&broken).expect_err("a missing end");

    let mut broken = moments.clone();
    let ViewEvent::AbilityEnded { seat, .. } = broken[at].event else {
        unreachable!("the moment at `at` is the end found above");
    };
    broken[at].event = ViewEvent::AbilityEnded {
        seat,
        card: cardsim_core::CardId::new(1),
    };
    fuzz::check_sections(&broken).expect_err("an end of another card");
}

/// 体力の増加量を変えると、作り直した値が手の後の盤面と一致しない。
#[test]
fn a_wrong_amount_of_a_change_is_reported() {
    let db = common::card_db();
    let steps = recorded_steps(&db);
    let (before, after, moments, at) = steps
        .iter()
        .find_map(|(before, after, moments)| {
            fuzz::check_rebuild(&db, before, after, moments).expect("the recorded changes pass");
            let at = moments.iter().position(|m| {
                matches!(
                    m.event,
                    ViewEvent::StatsChanged {
                        unit,
                        change: StatsChange::Added { .. },
                    } if after.find_unit(unit).is_some()
                )
            })?;
            Some((before, after, moments, at))
        })
        .expect("a unit that stays on the board is buffed");
    let mut broken = moments.clone();
    let ViewEvent::StatsChanged {
        unit,
        change: StatsChange::Added { atk, life, until },
    } = broken[at].event
    else {
        unreachable!("the moment at `at` is the change found above");
    };
    broken[at].event = ViewEvent::StatsChanged {
        unit,
        change: StatsChange::Added {
            atk,
            life: life + 1,
            until,
        },
    };
    let error = fuzz::check_rebuild(&db, before, after, &broken).expect_err("the wrong amount");
    assert!(error.contains("rebuilt"), "{error}");
}

/// 段の印や段に含める経過を変え、不変条件の違反を検出できるか確かめる。
#[test]
fn broken_stage_marks_are_reported() {
    let db = common::card_db();
    let steps = recorded_steps(&db);
    let broken_message = |before: &Game, after: &Game, moments: &[Moment]| {
        fuzz::check_moments(before, after, moments).expect_err("the broken stage is reported")
    };

    // 手の先頭か段の外の経過の直後で、段の先頭の印を外す。
    let (before, after, moments, at) = steps
        .iter()
        .find_map(|(before, after, moments)| {
            let at = (0..moments.len()).find(|&at| {
                moments[at].stage.is_some_and(|stage| stage.first)
                    && (at == 0 || moments[at - 1].stage.is_none())
            })?;
            Some((before, after, moments, at))
        })
        .expect("a step starts a stage after a moment outside one");
    let mut broken = moments.clone();
    broken[at].stage = broken[at].stage.map(|stage| Stage {
        first: false,
        ..stage
    });
    let message = broken_message(before, after, &broken);
    assert!(message.contains("continues no stage"), "{message}");

    // 同じ段に同じ個体へのダメージをもう1回入れる。
    let (before, after, moments, at) = steps
        .iter()
        .find_map(|(before, after, moments)| {
            let at = moments.iter().position(|m| {
                m.stage.is_some() && matches!(m.event, ViewEvent::UnitDamaged { .. })
            })?;
            Some((before, after, moments, at))
        })
        .expect("a step damages a unit in a stage");
    let mut broken = moments.clone();
    let mut again = broken[at].clone();
    again.stage = again.stage.map(|stage| Stage {
        first: false,
        ..stage
    });
    broken.insert(at + 1, again);
    let message = broken_message(before, after, &broken);
    assert!(message.contains("damaged twice"), "{message}");

    // 場を離れる経過を段から外す。
    let (before, after, moments, at) = steps
        .iter()
        .find_map(|(before, after, moments)| {
            let at = moments
                .iter()
                .position(|m| matches!(m.event, ViewEvent::Destroyed { .. }))?;
            Some((before, after, moments, at))
        })
        .expect("a step destroys a unit");
    let mut broken = moments.clone();
    broken[at].stage = None;
    let message = broken_message(before, after, &broken);
    assert!(message.contains("outside a leave stage"), "{message}");

    // 能力の始まりを段に入れる。
    let (before, after, moments, at) = steps
        .iter()
        .find_map(|(before, after, moments)| {
            let at = moments
                .iter()
                .position(|m| matches!(m.event, ViewEvent::AbilityFired { .. }))?;
            Some((before, after, moments, at))
        })
        .expect("a step fires an ability");
    let mut broken = moments.clone();
    broken[at].stage = Some(Stage {
        kind: StageKind::Damage,
        first: true,
    });
    let message = broken_message(before, after, &broken);
    assert!(message.contains("starts or ends"), "{message}");
}

/// デッキ切れの経過に終局前の盤面を記録すると検査に失敗する [rule:zones.deck-out]。
#[test]
fn a_deck_out_whose_board_goes_on_is_reported() {
    let db = common::card_db();
    let setup = Setup::from_seed(&db, 7);
    let mut game = Game::new(&db, setup.decks.clone(), setup.seed).expect("the decks are valid");
    for _ in 0..2 {
        game.step(&db, Action::Mulligan { swap: 0 })
            .expect("the mulligan");
    }
    game.players[Seat::Second.index()].deck.clear();
    let before = game.clone();
    let moments = game
        .step_recording(&db, Action::EndTurn)
        .expect("the turn ends");
    fuzz::check_moments(&before, &game, &moments).expect("the recorded moments pass");

    let at = moments
        .iter()
        .position(|m| matches!(m.event, ViewEvent::DeckOut { .. }))
        .expect("the deck out is recorded");
    let mut broken = moments.clone();
    broken[at].game.phase = before.phase;
    let message =
        fuzz::check_moments(&before, &game, &broken).expect_err("the running board is reported");
    assert!(message.contains("goes on"), "{message}");
}

/// 手の前後でこのIDの値の変化を説明できる出来事の数。
fn count_events(moments: &[Moment], unit: cardsim_core::InstanceId) -> usize {
    moments
        .iter()
        .filter(|moment| {
            matches!(
                moment.event,
                cardsim_core::ViewEvent::StatsChanged { unit: id, .. }
                    | cardsim_core::ViewEvent::KeywordsChanged { unit: id, .. }
                    | cardsim_core::ViewEvent::UnitDamaged { unit: id, .. }
                    | cardsim_core::ViewEvent::Evolved { unit: id, .. }
                    if id == unit
            )
        })
        .count()
}

/// 手札からの消滅の出来事を抜くと、手札の枚数が合わなくなるので落ちる [rule:leave.banish-hand-hidden]。
#[test]
fn a_missing_banished_from_hand_moment_is_reported() {
    let db = common::card_db();
    let deck = vec![cardsim_core::CardId::new(10021110); 40];
    let mut game = Game::new(&db, [deck.clone(), deck], 5).expect("the decks are valid");
    game.phase = cardsim_core::Phase::Main(Seat::First);
    game.turn = 1;
    game.players[0].max_pp = 10;
    game.players[0].pp = 10;
    game.players[0].turns_taken = 1;
    // 手札：(card:90061140)（2コスト）と、1コストの(card:10021110)。
    let rabbit =
        cardsim_core::ReserveCard::new(game.alloc_id(), cardsim_core::CardId::new(90061140));
    let cheap =
        cardsim_core::ReserveCard::new(game.alloc_id(), cardsim_core::CardId::new(10021110));
    game.players[0].hand = vec![rabbit, cheap];

    let before = game.clone();
    let moments = game
        .step_recording(&db, Action::Play { hand: 0 })
        .expect("the rabbit is playable");
    fuzz::check_moments(&before, &game, &moments).expect("the recorded moments pass");

    let at = moments
        .iter()
        .position(|moment| matches!(moment.event, ViewEvent::BanishedFromHand { .. }))
        .expect("the hand card is banished");
    let broken: Vec<Moment> = moments
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != at)
        .map(|(_, moment)| moment.clone())
        .collect();
    assert!(
        broken.len() < moments.len(),
        "a BanishedFromHand moment is removed"
    );
    assert!(
        fuzz::check_moments(&before, &game, &broken).is_err(),
        "a missing BanishedFromHand moment is reported"
    );
}

/// 場を離れる出来事の席が、直前の盤面でその個体がいた側と違えば落ちる。
#[test]
fn a_leave_moment_on_the_wrong_side_is_reported() {
    let db = common::card_db();
    // 場を離れる出来事が出る seed。
    let setup = Setup::from_seed(&db, 7);
    let mut game = Game::new(&db, setup.decks.clone(), setup.seed).expect("the decks are valid");
    let mut rng = Rng::new(setup.seed ^ 0xC0FF_EE01);
    for _ in 0..800 {
        if game.is_over() {
            break;
        }
        let legal = game.legal_actions(&db);
        let action: Action = legal[rng.below(legal.len())];
        let before = game.clone();
        let moments = game.step_recording(&db, action).expect("a legal action");
        let Some(at) = moments.iter().position(|moment| {
            matches!(
                moment.event,
                ViewEvent::Destroyed { .. }
                    | ViewEvent::Banished { .. }
                    | ViewEvent::ReturnedToHand { .. }
                    | ViewEvent::SentToCemetery { .. }
            )
        }) else {
            continue;
        };
        fuzz::check_moments(&before, &game, &moments).expect("the recorded moments pass");
        let mut broken = moments.clone();
        broken[at].event = on_the_other_side(broken[at].event);
        let error = fuzz::check_moments(&before, &game, &broken)
            .expect_err("a leave moment on the wrong side");
        assert!(error.contains("was not on"), "{error}");
        return;
    }
    panic!("no step makes a unit leave the board");
}

/// 確定の `Choose` で対局が終わっても、その区切りの経過がループの後の検査へ渡る。
#[test]
fn a_boundary_that_ends_the_game_on_its_confirming_choose_is_checked() {
    use cardsim_core::effect::Target as EffectTarget;
    use cardsim_core::{
        Ability, CardDef, CardId, CardKind, ChoiceFilter, Effect, Pick, ReserveCard, Trigger,
    };

    const SPELL: u32 = 1;
    const FOLLOWER: u32 = 2;
    let mut db = CardDb::new();
    db.insert(CardDef {
        id: CardId::new(SPELL),
        name: "lethal spell".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![
            Ability::new(
                Trigger::Spell,
                Effect::Damage(EffectTarget::Chosen(0), 5.into()),
            )
            .choose(ChoiceFilter::EnemyFollowerOrLeader, 1),
        ],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(FOLLOWER),
        name: "follower".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        ..Default::default()
    });
    let mut game = Game::new(
        &db,
        [
            vec![CardId::new(SPELL); 40],
            vec![CardId::new(FOLLOWER); 40],
        ],
        5,
    )
    .expect("the decks are valid");
    game.step(&db, Action::Mulligan { swap: 0 })
        .expect("mulligan");
    game.step(&db, Action::Mulligan { swap: 0 })
        .expect("mulligan");
    assert_eq!(game.phase, Phase::Main(Seat::First));
    let id = game.alloc_id();
    game.players[Seat::First.index()].max_pp = 10;
    game.players[Seat::First.index()].pp = 10;
    game.players[Seat::First.index()].hand = vec![ReserveCard::new(id, CardId::new(SPELL))];
    game.players[Seat::Second.index()].life = 2;

    // fuzz のループと同じく、選択の区切りをまとめ、終局の区切りはループの後へ残す。
    let mut boundary = fuzz::MomentBoundary::new();
    let before = game.clone();
    let moments = game
        .step_recording(&db, Action::Play { hand: 0 })
        .expect("the declaration");
    assert!(matches!(game.phase, Phase::Choosing(Seat::First)));
    assert!(moments.is_empty());
    boundary
        .push(&db, before.clone(), &game, moments)
        .expect("the choosing declaration is deferred");
    assert!(
        boundary.is_pending(),
        "the declaration waits for the confirmation"
    );
    let step_moments = game
        .step_recording(&db, Action::Choose(Pick::EnemyLeader))
        .expect("the confirming choose");
    assert_eq!(
        game.phase,
        cardsim_core::Phase::Over(cardsim_core::Outcome::Win(Seat::First))
    );
    assert_eq!(
        step_moments
            .iter()
            .map(|moment| match &moment.event {
                ViewEvent::Played { seat, card, .. } => format!("played {seat:?} {}", card.raw()),
                ViewEvent::LeaderDamaged { seat, amount } => {
                    format!("leader damaged {seat:?} {amount}")
                }
                ViewEvent::PutInCemetery { seat, card } => {
                    format!("cemetery {seat:?} {}", card.raw())
                }
                ViewEvent::DirectAbilityStarted {
                    seat,
                    source: None,
                    card,
                } => format!("ability starts {seat:?} {}", card.raw()),
                ViewEvent::AbilityEnded { seat, card } => {
                    format!("ability ends {seat:?} {}", card.raw())
                }
                other => format!("{other:?}"),
            })
            .collect::<Vec<_>>(),
        vec![
            format!("played First {SPELL}"),
            format!("ability starts First {SPELL}"),
            "leader damaged Second 5".to_string(),
            format!("cemetery First {SPELL}"),
            format!("ability ends First {SPELL}"),
        ],
        "the confirmation holds the declaration, the spell's section and the damage in order"
    );
    boundary
        .push(&db, before.clone(), &game, step_moments.clone())
        .expect("the game-ending boundary is deferred");
    assert!(
        boundary.is_pending(),
        "the final boundary waits for the flush after the loop"
    );
    boundary
        .finish(&db, &game)
        .expect("the final boundary passes the check");
    assert!(!boundary.is_pending());
    // 確定の手の検査が働くこと：リーダーへのダメージの量を1増やすと落ちる。
    let mut broken = step_moments;
    let at = broken
        .iter()
        .position(|moment| matches!(moment.event, ViewEvent::LeaderDamaged { .. }))
        .expect("the leader damage");
    let ViewEvent::LeaderDamaged { seat, amount } = broken[at].event else {
        unreachable!("the leader damage");
    };
    broken[at].event = ViewEvent::LeaderDamaged {
        seat,
        amount: amount + 1,
    };
    assert!(
        fuzz::check_moments(&before, &game, &broken).is_err(),
        "a wrong leader damage in the final boundary is reported"
    );
}

/// 場を離れる出来事の席を反対の側にしたもの。ほかの出来事はそのまま返す。
fn on_the_other_side(event: ViewEvent) -> ViewEvent {
    match event {
        ViewEvent::Destroyed { seat, unit, card } => ViewEvent::Destroyed {
            seat: seat.other(),
            unit,
            card,
        },
        ViewEvent::Banished { seat, unit, card } => ViewEvent::Banished {
            seat: seat.other(),
            unit,
            card,
        },
        ViewEvent::ReturnedToHand { seat, unit, card } => ViewEvent::ReturnedToHand {
            seat: seat.other(),
            unit,
            card,
        },
        ViewEvent::SentToCemetery { seat, unit, card } => ViewEvent::SentToCemetery {
            seat: seat.other(),
            unit,
            card,
        },
        event => event,
    }
}

/// リーダーの印に関する記録の抜け、期限の席の取り違え、順序の誤りを検出する。
#[test]
fn check_moments_catches_wrong_leader_mark_events() {
    use cardsim_core::effect::{Rewrite, Target as EffectTarget, Until};
    use cardsim_core::{
        Ability, CardDef, CardId, CardKind, Effect, Keywords, LeaderMarkChange, ReserveCard,
        Trigger, Value,
    };
    const BARRIER: u32 = 900_001;
    const SHIELD: u32 = 900_002;
    const HURT_SELF: u32 = 900_003;
    let mut db = common::card_db();
    for (id, effect) in [
        (
            BARRIER,
            Effect::Grant(EffectTarget::OwnLeader, Keywords::BARRIER.into()),
        ),
        (
            SHIELD,
            Effect::Grant(
                EffectTarget::OwnLeader,
                Rewrite::DamageCap { at_least: 1, to: 0 }.until(Until::OpponentTurnEnd),
            ),
        ),
        (
            HURT_SELF,
            Effect::Damage(EffectTarget::OwnLeader, Value::Const(1)),
        ),
    ] {
        db.insert(CardDef {
            id: CardId::new(id),
            name: format!("card-{id}"),
            kind: CardKind::Spell,
            cost: 0,
            abilities: vec![Ability::new(Trigger::Spell, effect)],
            ..Default::default()
        });
    }
    let setup = Setup::from_seed(&db, 7);
    let mut game = Game::new(&db, setup.decks.clone(), setup.seed).expect("the decks are valid");
    for _ in 0..2 {
        game.step(&db, Action::Mulligan { swap: 0 })
            .expect("the mulligan");
    }
    let hand: Vec<ReserveCard> = [BARRIER, SHIELD, HURT_SELF]
        .into_iter()
        .map(|card| ReserveCard::new(game.alloc_id(), CardId::new(card)))
        .collect();
    game.players[Seat::First.index()].hand = hand;

    let step = |game: &mut Game, action: Action| {
        let before = game.clone();
        let moments = game.step_recording(&db, action).expect("a legal action");
        fuzz::check_moments(&before, game, &moments).expect("the recorded moments pass");
        (before, game.clone(), moments)
    };
    let gained = step(&mut game, Action::Play { hand: 0 });
    step(&mut game, Action::Play { hand: 0 });
    let spent = step(&mut game, Action::Play { hand: 0 });
    step(&mut game, Action::EndTurn);
    let expired = step(&mut game, Action::EndTurn);

    let at = |moments: &[Moment], wanted: fn(&LeaderMarkChange) -> bool| {
        moments
            .iter()
            .position(|m| {
                matches!(&m.event, ViewEvent::LeaderMarksChanged { change, .. } if wanted(change))
            })
            .expect("the leader mark event is recorded")
    };
    let reported = |(before, after, _): &(Game, Game, Vec<Moment>), broken: &[Moment]| {
        fuzz::check_moments(before, after, broken).expect_err("the broken list is reported")
    };
    // 段の先頭を記録し忘れた場合を再現するため、次の出来事を段の先頭にする。
    let without = |moments: &[Moment], removed: usize| {
        let mut broken = moments.to_vec();
        let gone = broken.remove(removed);
        if gone.stage.is_some_and(|stage| stage.first)
            && let Some(stage) = broken.get_mut(removed).and_then(|m| m.stage.as_mut())
        {
            stage.first = true;
        }
        broken
    };

    // 獲得を抜く。
    let i = at(&gained.2, |c| matches!(c, LeaderMarkChange::Gained { .. }));
    let message = reported(&gained, &without(&gained.2, i));
    assert!(message.contains("leader marks"), "{message}");

    // 【バリア】の消費を抜く。
    let i = at(&spent.2, |c| matches!(c, LeaderMarkChange::BarrierSpent));
    let message = reported(&spent, &without(&spent.2, i));
    assert!(message.contains("leader marks"), "{message}");

    // 【バリア】の消費とダメージの順を入れ替える。盤面の順は変えない。
    let mut broken = spent.2.clone();
    let damaged = broken
        .iter()
        .position(|m| matches!(m.event, ViewEvent::LeaderDamaged { .. }))
        .expect("the leader is damaged");
    assert_eq!(damaged, i + 1);
    let (first, second) = (broken[i].event, broken[damaged].event);
    broken[i].event = second;
    broken[damaged].event = first;
    reported(&spent, &broken);

    // 期限の席を逆にする。
    let i = at(&expired.2, |c| {
        matches!(c, LeaderMarkChange::Expired { .. })
    });
    let mut broken = expired.2.clone();
    let ViewEvent::LeaderMarksChanged {
        seat,
        change: LeaderMarkChange::Expired {
            seat: expiry,
            marks,
        },
    } = broken[i].event
    else {
        unreachable!("the moment at `i` is the expiry found above");
    };
    broken[i].event = ViewEvent::LeaderMarksChanged {
        seat,
        change: LeaderMarkChange::Expired {
            seat: expiry.other(),
            marks,
        },
    };
    let message = reported(&expired, &broken);
    assert!(message.contains("does not match"), "{message}");
}

/// スペルのプレイと素材1枚の【融合】について、それぞれ前後の盤面と途中の経過を返す。
/// スペルは場を埋めて1枚あふれさせてから、デッキのカードをすべて消滅させる。
fn banishing_steps() -> (CardDb, [(Game, Game, Vec<Moment>); 2]) {
    use cardsim_core::{
        Ability, CardDef, CardFilter, CardId, CardKind, ChoiceFilter, Effect, FusionFilter, Pick,
        ReserveCard, Tribes, Trigger,
    };

    const SPELL: u32 = 1;
    const FOLLOWER: u32 = 2;
    const FUSER: u32 = 3;
    let mut db = CardDb::new();
    db.insert(CardDef {
        id: CardId::new(SPELL),
        name: "fill the board and banish the deck".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::Summon(CardId::new(FOLLOWER), 6.into()),
                Effect::BanishDeck(CardFilter::ANY),
            ]),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(FOLLOWER),
        name: "follower".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(FUSER),
        name: "fuser".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![
            Ability::new(Trigger::Fused, Effect::Seq(Vec::new())).choose(
                ChoiceFilter::FusionMaterial(FusionFilter::Kind {
                    kind: None,
                    class: None,
                    tribe: Tribes::NONE,
                }),
                9,
            ),
        ],
        ..Default::default()
    });
    let decks = [
        vec![CardId::new(FOLLOWER); 40],
        vec![CardId::new(FOLLOWER); 40],
    ];
    let step = |hand: &[u32], actions: &[Action]| {
        let mut game = Game::new(&db, decks.clone(), 5).expect("the decks are valid");
        game.step(&db, Action::Mulligan { swap: 0 })
            .expect("mulligan");
        game.step(&db, Action::Mulligan { swap: 0 })
            .expect("mulligan");
        let hand = hand
            .iter()
            .map(|&card| ReserveCard::new(game.alloc_id(), CardId::new(card)))
            .collect();
        let me = &mut game.players[Seat::First.index()];
        me.hand = hand;
        me.max_pp = 10;
        me.pp = 10;
        let before = game.clone();
        let moments = actions
            .iter()
            .flat_map(|&action| game.step_recording(&db, action).expect("a legal action"))
            .collect();
        (before, game, moments)
    };
    let spell = step(&[SPELL], &[Action::Play { hand: 0 }]);
    let fusion = step(
        &[FUSER, FOLLOWER],
        &[Action::Fuse { hand: 0 }, Action::Choose(Pick::Hand(1))],
    );
    (db, [spell, fusion])
}

/// 消滅枚数、デッキの枚数、出来事の公開範囲の誤りを検出する。
#[test]
fn check_moments_catches_unaccounted_banishes_deck_changes_and_private_events() {
    let (_, [spell, fusion]) = banishing_steps();
    for (before, after, moments) in [&spell, &fusion] {
        fuzz::check_moments(before, after, moments).expect("the recorded moments are right");
    }
    let without = |moments: &[Moment], wanted: fn(&ViewEvent) -> bool| {
        let mut broken = moments.to_vec();
        let at = broken
            .iter()
            .position(|moment| wanted(&moment.event))
            .expect("the event is recorded");
        broken.remove(at);
        broken
    };
    let error = |(before, after, _): &(Game, Game, Vec<Moment>), broken: &[Moment]| {
        fuzz::check_moments(before, after, broken).expect_err("the broken moments are reported")
    };

    let broken = without(&spell.2, |e| matches!(e, ViewEvent::Vanished { .. }));
    let found = error(&spell, &broken);
    assert!(found.contains("banished in the step"), "{found}");

    let broken = without(&spell.2, |e| {
        matches!(e, ViewEvent::DeckCountChanged { .. })
    });
    let found = error(&spell, &broken);
    assert!(found.contains("the deck changed by"), "{found}");

    error(
        &fusion,
        &without(&fusion.2, |e| matches!(e, ViewEvent::Fused { .. })),
    );

    // 最後の出来事の後でデッキを1枚減らす。
    let (before, after, moments) = &fusion;
    let mut shorter = after.clone();
    shorter.players[Seat::Second.index()].deck.remove(0);
    let found = fuzz::check_moments(before, &shorter, moments).expect_err("the deck shrank");
    assert!(found.contains("the deck changed by -1"), "{found}");

    // すぐ消滅したカードの公開範囲を持ち主だけに変える。
    let mut broken = spell.2.clone();
    let at = broken
        .iter()
        .position(|m| matches!(m.event, ViewEvent::Vanished { .. }))
        .expect("the vanished card");
    broken[at].known_to = SeatSet::of(Seat::First);
    let found = error(&spell, &broken);
    assert!(found.contains("known to one seat alone"), "{found}");
}

#[test]
fn check_is_legal_catches_a_disagreement() {
    let listed = [Action::EndTurn];
    let agrees = |action| action == Action::EndTurn;
    assert_eq!(fuzz::check_is_legal(&listed, agrees), Ok(()));
    for lie in [Action::Play { hand: 0 }, Action::EndTurn] {
        let error = fuzz::check_is_legal(&listed, |action| agrees(action) != (action == lie))
            .expect_err("one action disagrees");
        assert!(error.contains(&format!("{lie:?}")), "{error}");
    }
}
