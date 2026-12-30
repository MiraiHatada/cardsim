//! 見本のデッキを使った対局を1手ずつ最後まで再生する。どの手も終わりの盤面が `Cards` の盤面と一致する。

use std::path::PathBuf;
use std::sync::Arc;

use cardsim_app::{AgentKind, Cards, Match, MoveList, MoveOrigin, load_deck};
use cardsim_gui_playback::{Amount, Gap, Playback};

mod common;

use common::{FIRST_ONLY, OPEN, full, ms, policy, session_of};

fn sample_deck(name: &str) -> Vec<cardsim_app::CardId> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/decks")
        .join(format!("{name}.damo"));
    load_deck(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        .deck_list()
        .expand()
}

/// 見本のデッキで終局まで進めたCPU同士の対局。
fn sample_game() -> Match {
    let cards = Arc::new(Cards::from_table(None).unwrap_or_else(|error| panic!("{error}")));
    let decks = [
        sample_deck("env10/r1/sword_rally"),
        sample_deck("env10/r1/dragon_ramp"),
    ];
    let session = session_of(&cards, decks, ["greedy", "greedy"], 11);
    let session = common::played_out(&cards, session, 11);
    assert!(session.is_over());
    Match::from_session(cards, session, AgentKind::Greedy, 11)
}

/// 16ミリ秒ずつ再生を進めて得た手の終わりの盤面。
fn played(mut playback: Playback) -> cardsim_app::BoardView {
    for _ in 0..10_000 {
        if playback.motions_done() && playback.gap_over() {
            return playback.board().clone();
        }
        playback.advance(ms(16));
    }
    panic!("the move never ends");
}

#[test]
fn every_move_of_a_sample_game_ends_on_the_board_of_the_match() {
    let m = sample_game();
    let mut moves = 0;
    let mut events = 0;
    for visibility in [OPEN, FIRST_ONLY] {
        let list = MoveList::of(m.session(), visibility);
        for (index, &span) in list.moves().iter().enumerate() {
            let expected = m
                .cards()
                .board_at(m.session(), span.end, visibility)
                .expect("in the history");
            for origin in [MoveOrigin::Other, MoveOrigin::Input] {
                for amount in [Amount::Full, Amount::Low, Amount::None] {
                    let replay = m
                        .cards()
                        .replay_move(
                            m.session(),
                            span,
                            visibility,
                            origin,
                            amount != Amount::None,
                        )
                        .expect("in the history");
                    events += replay.moments.len();
                    let playback = Playback::new(replay, policy(amount, Gap::Normal), index as u64);
                    assert_eq!(
                        played(playback.clone()),
                        expected,
                        "move {index} {amount:?} {origin:?}"
                    );
                    let mut skipped = playback;
                    skipped.skip();
                    assert_eq!(skipped.board(), &expected, "skipped move {index}");
                    assert!(skipped.motions().is_empty());
                    assert!(skipped.stance().is_none());
                }
            }
            moves += 1;
        }
    }
    assert!(moves > 40, "a whole game: {moves} moves");
    assert!(events > 400, "the moves have events: {events}");
}

/// まとめ役で最後の手に移っても、最初から連続再生しても、終局の盤面が `Cards` の盤面と一致する。
#[test]
fn watching_the_whole_game_ends_on_the_latest_board() {
    let mut m = sample_game();
    let moves = MoveList::of(m.session(), OPEN).moves().len();
    assert!(moves > 40, "a whole game: {moves} moves");
    let latest = m
        .cards()
        .board_at(m.session(), m.session().len() - 1, OPEN)
        .expect("in the history");
    let mut director = common::director(&m, full());
    director.first(&mut m);
    director.play(&mut m);
    common::settle(&mut director, &mut m);
    assert_eq!(director.frame().board, &latest);
    director.first(&mut m);
    director.last(&mut m);
    assert_eq!(director.frame().board, &latest);
}
