//! runner が記録した対局は、同じビルドで再生すると各手の盤面のハッシュが一致する。
//!
//! 再生の一致は、全クラスのスクリプトを使う統合テストとしてカードIDテーブルのカードで確かめる。

use cardsim_core::{CardDb, Class, Game, Rng};
use cardsim_eumenides::{Agent, GreedyAgent, MctsAgent, MctsConfig, RandomAgent};
use cardsim_kamo::{Record, Row};
use cardsim_loadout::Environment;
use cardsim_probe::fuzz;
use cardsim_record::{Format, Recorder, SeatInput, move_count, replay};

mod common;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Random,
    Greedy,
    Mcts,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Random => "random",
            Kind::Greedy => "greedy",
            Kind::Mcts => "mcts",
        }
    }

    fn agent(self, seed: u64) -> Box<dyn Agent> {
        match self {
            Kind::Random => Box::new(RandomAgent::new(seed)),
            Kind::Greedy => Box::new(GreedyAgent::new(seed)),
            // 小さな探索。再生を確かめられて、`cargo test` に間に合う程度。
            Kind::Mcts => Box::new(MctsAgent::new(
                seed,
                MctsConfig {
                    iterations: 8,
                    candidates: 2,
                    horizon_turns: 0,
                    ..MctsConfig::default()
                },
            )),
        }
    }
}

/// ローテーションのすべてのクラス。seed を回すとどのデッキも混ざる。
const CLASSES: [Class; 7] = [
    Class::Sword,
    Class::Dragon,
    Class::Forest,
    Class::Portal,
    Class::Haven,
    Class::Abyss,
    Class::Rune,
];

/// fuzz と同じ形の準備（スクリプトのあるカードのランダムなデッキ）。
/// クラスは7つを順に回し、両方の席に置く。
/// デッキはカードIDの昇順にする [arch:record-format.deck-order]。
fn setup(db: &CardDb, seed: u64) -> fuzz::Setup {
    let mut rng = Rng::new(seed ^ 0x5EED_5EED);
    let classes = [
        CLASSES[(seed as usize) % CLASSES.len()],
        CLASSES[(seed as usize / CLASSES.len()) % CLASSES.len()],
    ];
    let mut decks =
        classes.map(|class| fuzz::random_deck(db, &fuzz::card_pool(db, class), &mut rng));
    for deck in &mut decks {
        deck.sort_unstable();
    }
    fuzz::Setup {
        seed,
        classes,
        decks,
        policies: [fuzz::Policy::Random; 2],
    }
}

/// `kinds` の `Agent` で1局プレイし、runner と同じ形で記録する。
fn play_and_record(db: &CardDb, setup: &fuzz::Setup, kinds: [Kind; 2]) -> Record {
    let seed = setup.seed;
    let mut game = Game::new(db, setup.decks.clone(), seed).expect("valid decks");
    let [first, second] = setup.decks.clone();
    let mut recorder = Recorder::new(
        &game,
        [
            SeatInput {
                deck: first,
                name: None,
                class: setup.classes[0],
                agent: kinds[0].name().to_string(),
            },
            SeatInput {
                deck: second,
                name: None,
                class: setup.classes[1],
                agent: kinds[1].name().to_string(),
            },
        ],
        Format::rotation(Environment::new(9, 1)),
    )
    .expect("the new game is sealed");
    let mut agents = [
        kinds[0].agent(seed.wrapping_mul(2)),
        kinds[1].agent(seed.wrapping_mul(2).wrapping_add(1)),
    ];
    for _ in 0..20_000 {
        if game.is_over() {
            break;
        }
        let seat = game.deciding_seat().expect("the game is not over");
        let action = agents[seat.index()].act(db, &game);
        let note = cardsim_record::note(&game, action);
        game.step(db, action).expect("legal action");
        recorder
            .record_with(&note, action, &game)
            .expect("the game is sealed");
    }
    assert!(game.is_over(), "seed {seed}: the game did not finish");
    recorder.finish(&game)
}

#[test]
fn recorded_games_replay_exactly() {
    let db = common::card_db();

    // random・greedy・mcts の席の組み合わせ。
    let pairs = [
        (Kind::Random, Kind::Random),
        (Kind::Random, Kind::Greedy),
        (Kind::Greedy, Kind::Greedy),
        (Kind::Greedy, Kind::Mcts),
        (Kind::Mcts, Kind::Mcts),
    ];
    let mut seen_classes: Vec<Class> = Vec::new();
    let mut games = 0;
    for (pair_index, (first, second)) in pairs.into_iter().enumerate() {
        for offset in 0..6u64 {
            let setup = setup(&db, pair_index as u64 * 100 + offset);
            seen_classes.extend(setup.classes);
            let mut record = play_and_record(&db, &setup, [first, second]);
            cardsim_record::refresh_annotations(&mut record, &|id| {
                db.contains(id).then(|| db.get(id).name.as_str())
            });
            games += 1;

            let replayed = replay(&db, &record).expect("replay");
            assert!(
                replayed.initial_hash_matches,
                "seed {}: the initial board already differs",
                setup.seed
            );
            assert_eq!(
                replayed.first_card_mismatch, None,
                "seed {}: the card at step {:?} differs",
                setup.seed, replayed.first_card_mismatch
            );
            assert_eq!(
                replayed.first_hash_mismatch, None,
                "seed {}: step {:?} drifted",
                setup.seed, replayed.first_hash_mismatch
            );
            assert_eq!(replayed.stop(), None, "seed {}", setup.seed);
            assert!(
                replayed.result_matches,
                "seed {}: the result does not match the header",
                setup.seed
            );
            assert!(replayed.agrees());
            assert_eq!(replayed.games.len(), move_count(&record) + 1);
            // `end` と `result` のハッシュは16桁の小文字の16進。
            for line in &record.body {
                if let Row::End(end) = &line.row {
                    let hash = end.hash.expect("an end row has a hash").to_string();
                    assert_eq!(hash.len(), 16);
                    assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
                }
            }
            let hash = record
                .result
                .value
                .hash
                .expect("a reproducible record has the last hash")
                .to_string();
            assert_eq!(hash.len(), 16);
        }
    }
    assert_eq!(games, 30);
    for class in CLASSES {
        assert!(
            seen_classes.contains(&class),
            "the games should mix every rotation class"
        );
    }
}
