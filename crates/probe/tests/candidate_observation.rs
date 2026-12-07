//! 大会のデッキでも、知識だけから作った候補の数値化は真の盤面の数値化と全欄で等しい [arch:belief.search]。

use std::path::PathBuf;

use cardsim_belief::{KnownList, PlayerKnowledge, generate, open_decklist};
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
    let environment = cardsim_runner::parse_environment("4").expect("environment 4");
    let table = card_id_table();
    let db = cardsim_runner::card_db(&CardCatalog::default(), &table, Some(environment))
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
        h.state.cost_mod != 0
            || h.state.temp_cost_mod != 0
            || h.state.spellboosts > 0
            || h.state.evolutions_seen > 0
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
/// 観測できない決定点（相手が選択中）は比べない。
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
    for seed in [1u64, 2] {
        let candidate = generate(db, &knowledge, &prior, seed).expect("a candidate");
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
    }
    true
}

const SEEDS: [u64; 2] = [7, 8];
const GRANT_GAMES: u64 = 300;

#[test]
fn the_candidate_observation_equals_the_truth_on_the_tournament_decks() {
    let (db, _table, decks) = environment_four();
    assert!(decks.len() >= 8, "only {} decks", decks.len());
    let db = &db;
    let enc = Encoder::new(db);

    let mut compared = 0usize;
    let mut hidden_seen = 0usize;
    // デッキの組をすべて最後まで打つ。
    for (i, a) in decks.iter().enumerate() {
        for b in &decks[i + 1..] {
            for seed in SEEDS {
                let mut game =
                    Game::new(db, [a.1.clone(), b.1.clone()], seed).expect("valid decks");
                let mut rng = Rng::new(seed);
                for _ in 0..400 {
                    if game.is_over() {
                        break;
                    }
                    for viewer in [Seat::First, Seat::Second] {
                        if !assert_candidate_observation_equals(&enc, db, &game, viewer) {
                            continue;
                        }
                        compared += 1;
                        if opponent_hand_has_hidden_state(&game, viewer) {
                            hidden_seen += 1;
                        }
                    }
                    let legal = game.legal_actions(db);
                    let action = legal[rng.below(legal.len())];
                    game.step(db, action).expect("legal action must succeed");
                }
            }
        }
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
        cardsim_runner::card_db(&CardCatalog::default(), &table, None).expect("the card ID table");
    let db = &db;
    let enc = Encoder::new(db);
    const CLASSES: [Class; 7] = [
        Class::Forest,
        Class::Sword,
        Class::Rune,
        Class::Dragon,
        Class::Abyss,
        Class::Haven,
        Class::Portal,
    ];
    let mut compared = 0usize;
    for seed in 0..GRANT_GAMES {
        let mut rng = Rng::new(seed);
        let class_at = |shift: u64| CLASSES[((seed + shift) % CLASSES.len() as u64) as usize];
        let decks = [class_at(0), class_at(seed / 7 + 1)]
            .map(|class| random_deck(db, &card_pool(db, class), &mut rng));
        let mut game = Game::new(db, decks, seed).expect("valid decks");
        for _ in 0..400 {
            if game.is_over() {
                break;
            }
            for viewer in [Seat::First, Seat::Second] {
                let (hand, public) = opponent_unit_changes(&game, viewer);
                if hand + public > 0 && assert_candidate_observation_equals(&enc, db, &game, viewer)
                {
                    compared += 1;
                }
            }
            let legal = game.legal_actions(db);
            let action = legal[rng.below(legal.len())];
            game.step(db, action).expect("legal action must succeed");
        }
    }
    assert!(
        compared >= 100,
        "only {compared} boards had a grant or a loss on an opponent's unit"
    );
}
