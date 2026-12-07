//! 海洋フォロワーを場に置いたときの働き。

use super::*;
use crate::common;

// (card:10542120) と(card:10342120) は自分の海洋フォロワーが場に出るたびに働く。
#[test]
fn ocean_followers_trigger_jellyfish_and_rider() {
    let db = card_db();
    let mut game = common::init_game(&db);
    common::player_mut(&mut game, Seat::First).board = vec![common::make_unit(
        1,
        10542120,
        CardKind::Follower,
        2,
        1,
        Keywords::NONE,
        0,
    )];
    play(&db, &mut game, Seat::First, OCEAN_RIDER, 7); // 【覚醒】なので(card:90041130) 2枚
    let board = &game.player(Seat::First).board;
    assert!(board[0].keywords.contains(Keywords::RUSH));
    assert!(board[0].keywords.contains(Keywords::BANE));
    let orcas: Vec<_> = board.iter().filter(|u| u.card == ORCA).collect();
    assert_eq!(orcas.len(), 2);
    assert!(orcas.iter().all(|u| u.keywords.contains(Keywords::WARD)));
}
