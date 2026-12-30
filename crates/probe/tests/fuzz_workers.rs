//! fuzz の対局をワーカーにどう割り当てるかを確かめる。

use std::sync::Mutex;
use std::sync::mpsc;
use std::time::Duration;

use cardsim_probe::fuzz::deal_games;

/// デッドロックを検出するための待ち時間の上限。
const GUARD: Duration = Duration::from_secs(60);

#[test]
fn every_game_number_is_dealt_exactly_once() {
    let per_worker = deal_games(1000, 7, |played: &mut Vec<u64>, game| played.push(game));
    assert_eq!(per_worker.len(), 7);
    let mut played: Vec<u64> = per_worker.into_iter().flatten().collect();
    played.sort_unstable();
    assert_eq!(played, (0..1000).collect::<Vec<_>>());
}

#[test]
fn a_long_game_leaves_the_remaining_games_to_the_other_workers() {
    let games = 10;
    let (done, finished) = mpsc::channel();
    let finished = Mutex::new(finished);
    let per_worker = deal_games(games, 3, |played: &mut Vec<u64>, game| {
        if game == 0 {
            // 最初の局を担当するワーカーにほかの局も割り当てておくと、その局の終了を知らせる合図が届かない。
            let finished = finished.lock().expect("only the first game receives");
            for _ in 1..games {
                finished
                    .recv_timeout(GUARD)
                    .expect("the other workers play the remaining games");
            }
        } else {
            done.send(()).expect("the first game is receiving");
        }
        played.push(game);
    });
    let long = per_worker
        .iter()
        .find(|played| played.contains(&0))
        .expect("a worker plays the first game");
    assert_eq!(long, &[0]);
}
