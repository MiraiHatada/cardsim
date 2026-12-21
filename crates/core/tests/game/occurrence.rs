//! 起きたことを書き込む1か所（`Game::commit`）。

use crate::common::*;
use cardsim_core::{CardId, Game, Rng};

/// 封も経過の記録もしていない対局と、両方している対局は、同じ手を進めると同じ盤面と数になる。
#[test]
fn committing_an_occurrence_writes_the_record_and_the_replay_without_changing_the_state() {
    let db = db();
    let mut deck = Vec::with_capacity(40);
    for &id in &[1, 2, 3, 4, 5, 6, 7, 8, 9, 11] {
        for _ in 0..4 {
            deck.push(CardId::new(id));
        }
    }
    for seed in 1..=8u64 {
        let base = Game::new(&db, [deck.clone(), deck.clone()], seed).expect("valid decks");
        let mut plain = base;
        plain.detach_with_seed(seed);
        let mut recorded = plain.clone();
        recorded
            .seal_setup(&db)
            .expect("the starting hand and deck seal");
        // 封の時点で初期の履歴が入るので、手を進めた分だけ増えることを見る。
        let sealed_len = recorded.trace().map_or(0, cardsim_core::Trace::len);
        let mut rng = Rng::new(seed ^ 0x9E37_79B9_7F4A_7C15);
        let mut moments_seen = 0;
        for step in 0..120 {
            if plain.is_over() {
                break;
            }
            let legal = plain.legal_actions(&db);
            assert!(!legal.is_empty(), "seed {seed} step {step}: no action");
            let action = legal[rng.below(legal.len())];
            plain
                .step(&db, action)
                .unwrap_or_else(|e| panic!("seed {seed} step {step}: {e:?}"));
            let moments = recorded
                .step_recording(&db, action)
                .unwrap_or_else(|e| panic!("seed {seed} step {step}: {e:?}"));
            moments_seen += moments.len();
            assert_eq!(
                recorded.players, plain.players,
                "seed {seed} step {step} action {action:?}: the counted values differ"
            );
            assert_eq!(
                recorded, plain,
                "seed {seed} step {step} action {action:?}: the state differs"
            );
        }
        assert!(
            moments_seen > 0,
            "seed {seed}: the replay recorded no moment"
        );
        assert!(
            recorded
                .trace()
                .is_some_and(|trace| trace.len() > sealed_len),
            "seed {seed}: the knowledge recorded nothing after the setup"
        );
    }
}
