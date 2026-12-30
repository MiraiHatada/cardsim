//! 大会のデッキでも、知識だけから作った候補の数値化は真の盤面の数値化と全欄で等しい。

use std::path::PathBuf;

use cardsim_belief::{GenerateError, KnownList, PlayerKnowledge, generate, open_decklist};
use cardsim_cards::{CardIdTable, card_id_table};
use cardsim_core::{BoardLoss, CardDb, CardId, Class, Game, Rng, Seat};
use cardsim_data::CardCatalog;
use cardsim_deckcheck::card_definition_ids;
use cardsim_encode::Encoder;
use cardsim_files::{deck_display_name, list_decks};
use cardsim_probe::fuzz::{card_pool, random_deck};

mod common;

/// 第4弾環境のカードIDテーブルと、その環境の大会のデッキ。`forest_rhinoceus` は除く。
fn environment_four() -> (CardDb, CardIdTable, Vec<(PathBuf, Vec<CardId>)>) {
    let environment = cardsim_probe::parse_environment("4").expect("environment 4");
    let table = card_id_table();
    let db = cardsim_probe::card_db(&CardCatalog::default(), &table, Some(environment))
        .expect("the card ID table of environment 4");
    let dir = common::root().join("fixtures/decks/env04/r2");
    let decks = list_decks(&dir)
        .unwrap_or_else(|err| panic!("{}: {err}", dir.display()))
        .into_iter()
        .filter(|(path, _)| {
            path.file_stem().and_then(|stem| stem.to_str()) != Some("forest_rhinoceus")
        })
        .map(|(path, deck)| {
            let name = deck_display_name(&deck, &path);
            let ids = card_definition_ids(&deck.deck_list(), &table)
                .unwrap_or_else(|err| panic!("{}: deck \"{name}\": {err}", path.display()));
            (path, ids)
        })
        .collect();
    (db, table, decks)
}

/// `viewer` の相手の手札が、観測者に見えない状態を持つか。
fn opponent_hand_has_hidden_state(game: &Game, viewer: Seat) -> bool {
    game.player(viewer.other()).hand.iter().any(|h| {
        h.state().cost != cardsim_core::Timed::new()
            || h.state().spellboosts > 0
            || h.state().evolutions_seen > 0
    })
}

/// `viewer` の相手の場のユニットのうち、手札で付与を受けたものと、場で付与か喪失を受けたものの数。
fn opponent_unit_changes(game: &Game, viewer: Seat) -> (usize, usize) {
    let board = &game.player(viewer.other()).board;
    let hand = board.iter().filter(|u| u.hand_granted > 0).count();
    let public = board
        .iter()
        .filter(|u| !u.board_granted().is_empty() || u.board_loss != BoardLoss::None)
        .count();
    (hand, public)
}

/// `game` の観測者 `viewer` について、同じ知識から作った候補の数値化が真の盤面の数値化と全欄で等しいことを確かめる。
/// 相手が選択中で観測できない決定点と、上限に達して候補を作れない乱数シードは比較から外す。1件でも比較したら真。
fn assert_candidate_observation_equals(
    enc: &Encoder,
    db: &CardDb,
    game: &Game,
    viewer: Seat,
) -> bool {
    let spec = enc.spec();
    let Ok(knowledge) = PlayerKnowledge::observe(game, viewer) else {
        return false;
    };
    let prior = KnownList::new(open_decklist(game, viewer).expect("a sealed game"));
    let mut base_floats = vec![0.0f32; spec.float_len];
    let mut base_cards = vec![0i32; spec.card_slots];
    enc.encode_into(db, game, viewer, &mut base_floats, &mut base_cards);
    // 候補は知識と seed から作る。
    // seed を変えると乱数が変わり、2つ目でだけ現れる誤りもあるので、位置と視点ごとに2つの候補で確かめる。
    let mut compared = false;
    for seed in [1u64, 2] {
        let candidate = match generate(db, &knowledge, &prior, seed) {
            Ok(candidate) => candidate,
            Err(GenerateError::LimitReached) => continue,
            Err(e) => panic!("viewer {viewer:?} seed {seed}: {e}"),
        };
        let mut floats = vec![0.0f32; spec.float_len];
        let mut cards = vec![0i32; spec.card_slots];
        enc.encode_into(db, &candidate.game, viewer, &mut floats, &mut cards);
        assert_eq!(
            base_cards, cards,
            "card slots differ for viewer {viewer:?} seed {seed}"
        );
        assert_eq!(
            base_floats, floats,
            "viewer {viewer:?} seed {seed}: the candidate's observation differs from the truth's"
        );
        compared = true;
    }
    compared
}

const SEEDS: [u64; 2] = [7, 8];
const TOURNAMENT_GAMES: usize = 8;
const GRANT_GAMES: u64 = 30;

type PairFailure = (usize, String);
type WorkerResult = (usize, usize, Vec<PairFailure>);
type SeedFailure = (u64, String);
type SeedWorkerResult = (usize, Vec<SeedFailure>);

/// 捕捉したパニックのメッセージ。
fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| {
            payload
                .downcast_ref::<&str>()
                .map(|text| (*text).to_string())
        })
        .unwrap_or_else(|| "unknown panic".to_string())
}

#[test]
fn the_candidate_observation_equals_the_truth_on_the_tournament_decks() {
    let (db, _table, decks) = environment_four();
    assert!(decks.len() >= 8, "only {} decks", decks.len());
    let db = &db;
    // デッキの組と seed の組み合わせから等間隔に8局を選ぶ。
    let mut tasks = Vec::new();
    for i in 0..decks.len() {
        for j in i + 1..decks.len() {
            for seed in SEEDS {
                tasks.push((i, j, seed));
            }
        }
    }
    let stride = tasks.len().div_ceil(TOURNAMENT_GAMES);
    let tasks: Vec<_> = tasks
        .into_iter()
        .step_by(stride)
        .take(TOURNAMENT_GAMES)
        .collect();
    assert_eq!(tasks.len(), TOURNAMENT_GAMES);
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let results: Vec<WorkerResult> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..workers)
            .map(|w| {
                let decks = &decks;
                let tasks = &tasks;
                s.spawn(move || {
                    let enc = Encoder::new(db);
                    let (mut compared, mut hidden_seen) = (0, 0);
                    let mut failures = Vec::new();
                    for (position, &(i, j, seed)) in
                        tasks.iter().enumerate().skip(w).step_by(workers)
                    {
                        let (a, b) = (&decks[i], &decks[j]);
                        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            let mut compared = 0usize;
                            let mut hidden_seen = 0usize;
                            let mut game = Game::new(db, [a.1.clone(), b.1.clone()], seed)
                                .expect("valid decks");
                            let mut rng = Rng::new(seed);
                            for step in 0..400 {
                                if game.is_over() {
                                    break;
                                }
                                if step % 8 == 0 {
                                    for viewer in [Seat::First, Seat::Second] {
                                        if !assert_candidate_observation_equals(
                                            &enc, db, &game, viewer,
                                        ) {
                                            continue;
                                        }
                                        compared += 1;
                                        if opponent_hand_has_hidden_state(&game, viewer) {
                                            hidden_seen += 1;
                                        }
                                    }
                                }
                                let legal = game.legal_actions(db);
                                let action = legal[rng.below(legal.len())];
                                game.step(db, action).expect("legal action must succeed");
                            }
                            (compared, hidden_seen)
                        }));
                        match run {
                            Ok((c, h)) => {
                                compared += c;
                                hidden_seen += h;
                            }
                            Err(payload) => failures.push((
                                position,
                                format!(
                                    "{} vs {} seed {seed}: {}",
                                    a.0.display(),
                                    b.0.display(),
                                    panic_text(payload.as_ref())
                                ),
                            )),
                        }
                    }
                    (compared, hidden_seen, failures)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("worker"))
            .collect()
    });
    let compared: usize = results.iter().map(|result| result.0).sum();
    let hidden_seen: usize = results.iter().map(|result| result.1).sum();
    let mut failures: Vec<PairFailure> = results.into_iter().flat_map(|result| result.2).collect();
    failures.sort_by_key(|failure| failure.0);
    if let Some((_, first)) = failures.first() {
        panic!(
            "{} failing deck pairs or seeds, the first: {first}",
            failures.len()
        );
    }
    assert!(compared >= 200, "only {compared} candidates were compared");
    assert!(
        hidden_seen > 0,
        "no compared board had a hidden state in the opponent's hand"
    );
}

/// 大会のデッキは付与と喪失のカードをほとんど持たないので、スクリプトのあるカードのランダムなデッキで、実際のカードが相手のユニットに付与や喪失を起こした盤面だけを比べる。
/// 手札で受ける付与は稀なので、小さなカードの盤面でも確かめる。
#[test]
fn the_candidate_observation_equals_the_truth_with_grants_and_losses() {
    let table = card_id_table();
    let db =
        cardsim_probe::card_db(&CardCatalog::default(), &table, None).expect("the card ID table");
    let db = &db;
    const CLASSES: [Class; 7] = [
        Class::Forest,
        Class::Sword,
        Class::Rune,
        Class::Dragon,
        Class::Abyss,
        Class::Haven,
        Class::Portal,
    ];
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let results: Vec<SeedWorkerResult> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..workers)
            .map(|w| {
                s.spawn(move || {
                    let enc = Encoder::new(db);
                    let mut compared = 0usize;
                    let mut failures = Vec::new();
                    for seed in (w as u64..GRANT_GAMES).step_by(workers) {
                        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            let mut compared = 0usize;
                            let mut rng = Rng::new(seed);
                            let class_at = |shift: u64| {
                                CLASSES[((seed + shift) % CLASSES.len() as u64) as usize]
                            };
                            let decks = [class_at(0), class_at(seed / 7 + 1)]
                                .map(|class| random_deck(db, &card_pool(db, class), &mut rng));
                            let mut game = Game::new(db, decks, seed).expect("valid decks");
                            for _ in 0..400 {
                                if game.is_over() {
                                    break;
                                }
                                for viewer in [Seat::First, Seat::Second] {
                                    let (hand, public) = opponent_unit_changes(&game, viewer);
                                    if hand + public > 0
                                        && assert_candidate_observation_equals(
                                            &enc, db, &game, viewer,
                                        )
                                    {
                                        compared += 1;
                                    }
                                }
                                let legal = game.legal_actions(db);
                                let action = legal[rng.below(legal.len())];
                                game.step(db, action).expect("legal action must succeed");
                            }
                            compared
                        }));
                        match run {
                            Ok(count) => compared += count,
                            Err(payload) => {
                                failures.push((seed, panic_text(payload.as_ref())));
                            }
                        }
                    }
                    (compared, failures)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("worker"))
            .collect()
    });
    let compared: usize = results.iter().map(|result| result.0).sum();
    let mut failures: Vec<SeedFailure> = results.into_iter().flat_map(|result| result.1).collect();
    failures.sort_by_key(|failure| failure.0);
    if let Some((seed, first)) = failures.first() {
        panic!(
            "{} failing seeds, the first: seed {seed}: {first}",
            failures.len()
        );
    }
    assert!(
        compared >= 100,
        "only {compared} boards had a grant or a loss on an opponent's unit"
    );
}
