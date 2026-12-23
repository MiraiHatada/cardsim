//! CPUと指す対局（`Match`）。対局の始め方・CPUの手番・保存を検査する。

use std::sync::Arc;
use std::thread;

use cardsim_app::{
    Action, AgentKind, Cards, DeckFile, DeckId, DeckVersionId, GameSetup, Match, Notice,
    PlayerRecord, Session, StoredDeck, UserStore,
};
use cardsim_eumenides::GreedyAgent;
use cardsim_kamo::Record;

mod common;

/// 対局の `seed` に混ぜて、CPUの乱数の `seed` を作る値。
/// 実装の `AGENT_SEED_SALT` を手で写す。実装の値が変わると同じ `seed` でもCPUの手が変わり、このテストが落ちる。
const AGENT_SEED_SALT: u64 = 0x5EED_A6E7;

/// デッキの版を指す `StoredDeck`。
fn stored(file: DeckFile, id: i64, version: i64) -> StoredDeck {
    StoredDeck {
        id: DeckId::new(id),
        file,
        version_id: DeckVersionId::new(version),
        version_number: 1,
        tags: Vec::new(),
        memo: String::new(),
        archetype: None,
    }
}

/// 先攻と後攻で版の番号が違う、自作のカードのデッキ2つ。
fn decks() -> [StoredDeck; 2] {
    [
        stored(common::test_sword(), 1, 3),
        stored(common::test_dragon(), 2, 8),
    ]
}

/// `Match::start` と同じデッキ・席・`seed` の対局を、`Session` だけで始める。デッキの版は持たない。
fn plain_start(cards: &Cards, decks: &[StoredDeck; 2], agents: [&str; 2], seed: u64) -> Session {
    let players: [PlayerRecord; 2] = [
        cardsim_app::deck_player(&decks[0].file, agents[0]),
        cardsim_app::deck_player(&decks[1].file, agents[1]),
    ];
    let setup = GameSetup::new(
        seed,
        [
            decks[0].file.deck_list().expand(),
            decks[1].file.deck_list().expand(),
        ],
        players,
    );
    Session::start(cards, setup).expect("the test decks are valid")
}

/// 自作のカードで両者のマリガンまで指した記録。
fn a_record(cards: &Cards) -> Record {
    let decks = decks();
    let mut session = plain_start(cards, &decks, ["random", "random"], 5);
    assert!(session.apply(cards, Action::Mulligan { swap: 0 }));
    assert!(session.apply(cards, Action::Mulligan { swap: 0 }));
    session.to_record(cards).expect("the record is written")
}

/// 両方の席をCPUが指す、始めたばかりの対局。
fn cpu_game(cards: &Arc<Cards>, decks: &[StoredDeck; 2], seed: u64) -> Match {
    Match::start(
        cards.clone(),
        [&decks[0], &decks[1]],
        [false, false],
        AgentKind::Greedy,
        seed,
    )
    .expect("the test decks are valid")
}

/// 新しい対局は、人間の席・CPUの種類・2つのデッキの版を開始条件に持つ。
#[test]
fn a_new_game_records_the_seats_the_agent_and_the_deck_versions() {
    let cards = Arc::new(common::test_cards());
    let decks = decks();
    let matched = Match::start(
        cards,
        [&decks[0], &decks[1]],
        [true, false],
        AgentKind::Random,
        11,
    )
    .expect("the test decks are valid");
    let setup = matched.session().setup().expect("a new game has a setup");
    assert_eq!(setup.seed, Some(11));
    assert_eq!(
        setup.deck_versions,
        [Some(DeckVersionId::new(3)), Some(DeckVersionId::new(8))]
    );
    assert_eq!(setup.players[0].agent.kind, "human");
    assert_eq!(setup.players[1].agent.kind, "random");
    for (player, deck) in setup.players.iter().zip(&decks) {
        let name = player.deck.as_ref().and_then(|deck| deck.name.as_deref());
        assert_eq!(name, deck.file.deck.name());
    }
    assert_eq!(matched.session().human_seats(), [true, false]);
    assert_eq!(matched.agent(), AgentKind::Random);
}

/// 枚数の足りないデッキでは対局を始めず、`DeckRejected` を返す [rule:deck.size]。
#[test]
fn a_shorthanded_deck_is_rejected() {
    let cards = Arc::new(common::test_cards());
    let mut decks = decks();
    let last = decks[0]
        .file
        .deck
        .cards
        .last_mut()
        .expect("the test deck has cards");
    last.value.count -= 1;
    let rejected = Match::start(
        cards,
        [&decks[0], &decks[1]],
        [true, false],
        AgentKind::Greedy,
        2,
    );
    match rejected {
        Err(Notice::DeckRejected { problems }) => assert!(!problems.is_empty()),
        Err(other) => panic!("expected a rejected deck, got {other:?}"),
        Ok(_) => panic!("a shorthanded deck must be rejected"),
    }
}

/// CPUの乱数の元は、対局の seed に定数を混ぜた値。同じ seed なら `step_agent` と同じ手を選ぶ。
#[test]
fn the_agent_chooses_the_same_move_as_step_agent_with_the_same_seed() {
    let cards = Arc::new(common::test_cards());
    let decks = decks();
    let mut matched = Match::start(
        cards.clone(),
        [&decks[0], &decks[1]],
        [true, false],
        AgentKind::Greedy,
        9,
    )
    .expect("the test decks are valid");
    // 先攻（人間）のマリガン。
    assert!(matched.apply(Action::Mulligan { swap: 0 }));
    let outcome = matched.start_agent().expect("the agent's mulligan").think();
    assert!(matched.finish_agent(outcome));
    let step = &matched.session().steps()[2];
    let picked = step.action.expect("the agent's move");
    assert!(step.thought.is_some(), "greedy keeps its candidates");

    let mut reference = plain_start(&cards, &decks, ["human", "greedy"], 9);
    assert!(reference.apply(&cards, Action::Mulligan { swap: 0 }));
    let expected = reference
        .step_agent(&cards, &mut GreedyAgent::new(9 ^ AGENT_SEED_SALT))
        .expect("the agent acts");
    assert_eq!(picked, expected);
}

/// 人間の番・考え中・読むだけ・過去の手・終局の後は、仕事を始めない。
#[test]
fn the_agent_does_not_start_when_it_has_no_move_to_make() {
    let cards = Arc::new(common::test_cards());
    let decks = decks();

    // 先攻のマリガンは人間の番。
    let mut human_turn = Match::start(
        cards.clone(),
        [&decks[0], &decks[1]],
        [true, false],
        AgentKind::Greedy,
        1,
    )
    .expect("the test decks are valid");
    assert!(human_turn.start_agent().is_none(), "the human's turn");

    // もう考え中。
    let mut thinking = cpu_game(&cards, &decks, 2);
    let job = thinking.start_agent().expect("the agent's turn");
    assert!(thinking.start_agent().is_none(), "already thinking");
    drop(job);

    // 読むだけの対局。
    let record = a_record(&cards);
    let mut opened = Match::open(cards.clone(), &record, "test.kamo", 0, AgentKind::Greedy, 3)
        .expect("the record replays");
    assert!(opened.start_agent().is_none(), "an opened record");

    // 過去の手を見ている。
    let mut past = cpu_game(&cards, &decks, 4);
    let outcome = past.start_agent().expect("the agent's turn").think();
    assert!(past.finish_agent(outcome));
    assert!(past.goto(0));
    assert!(past.start_agent().is_none(), "a past board");

    // 終局の後。
    let mut played = plain_start(&cards, &decks, ["greedy", "greedy"], 6);
    let mut greedy = GreedyAgent::new(6);
    for _ in 0..4_000 {
        if played.is_over() {
            break;
        }
        played
            .step_agent(&cards, &mut greedy)
            .expect("the agent acts");
    }
    assert!(played.is_over(), "the game goes to the end");
    let mut over = Match::from_session(cards, played, AgentKind::Greedy, 6);
    assert!(over.start_agent().is_none(), "the game is over");
}

/// 考え始めた後に履歴の長さを変えずに対局を変えると、結果は捨てられ、また考え始められる。
#[test]
fn a_move_chosen_before_a_new_random_seed_is_dropped() {
    let cards = Arc::new(common::test_cards());
    let decks = decks();
    let mut matched = cpu_game(&cards, &decks, 7);
    let before = matched.session().len();
    let outcome = matched.start_agent().expect("the agent's turn").think();
    // 最新の盤面のまま、新しい乱数で続ける。履歴の長さは変わらない。
    assert!(matched.resume(100));
    assert_eq!(matched.session().len(), before);
    assert!(!matched.finish_agent(outcome));
    assert_eq!(matched.session().len(), before);
    assert!(!matched.thinking(), "the work is over");
    assert!(matched.start_agent().is_some(), "the agent can think again");
}

/// 表示位置を動かすだけでは版が変わらない。過去へ移って戻れば結果は適用され、過去のまま返すと捨てられる。
#[test]
fn a_move_survives_a_trip_to_a_past_board() {
    let cards = Arc::new(common::test_cards());
    let decks = decks();
    let mut matched = cpu_game(&cards, &decks, 8);
    let outcome = matched.start_agent().expect("the agent's turn").think();
    assert!(matched.finish_agent(outcome));
    let latest = matched.session().len() - 1;
    let version = matched.session().version();

    // 考え始めた後に過去へ移り、最新へ戻ってから結果を返すと適用される。
    let outcome = matched.start_agent().expect("the agent's turn").think();
    assert!(matched.goto(0));
    assert_eq!(
        matched.session().version(),
        version,
        "moving the position does not change the version"
    );
    assert!(matched.goto(latest));
    assert!(matched.finish_agent(outcome));
    assert_eq!(matched.session().len(), latest + 2);

    // 過去の手を見たまま返すと捨てられる。
    let len = matched.session().len();
    let outcome = matched.start_agent().expect("the agent's turn").think();
    assert!(matched.goto(0));
    assert!(!matched.finish_agent(outcome));
    assert_eq!(matched.session().len(), len);
    assert!(!matched.thinking());
    assert!(matched.goto(len - 1));
    assert!(matched.start_agent().is_some(), "the agent can think again");
}

/// 別の `Match` が始めた仕事の結果は、受け取る側の履歴も「考え中」も変えない。
#[test]
fn an_outcome_of_another_match_changes_nothing() {
    let cards = Arc::new(common::test_cards());
    let decks = decks();

    // 受け取る側が考え中でない。
    let other = cpu_game(&cards, &decks, 9)
        .start_agent()
        .expect("the agent's turn")
        .think();
    let mut matched = cpu_game(&cards, &decks, 9);
    let len = matched.session().len();
    assert!(!matched.finish_agent(other));
    assert_eq!(matched.session().len(), len);
    assert!(!matched.thinking());
    assert!(
        matched.start_agent().is_some(),
        "the other match's outcome does not start or end its own work"
    );

    // 受け取る側が考え中。
    let other = cpu_game(&cards, &decks, 10)
        .start_agent()
        .expect("the agent's turn")
        .think();
    let mut matched = cpu_game(&cards, &decks, 10);
    let job = matched.start_agent().expect("the agent's turn");
    let len = matched.session().len();
    assert!(matched.thinking());
    assert!(!matched.finish_agent(other));
    assert_eq!(matched.session().len(), len);
    assert!(matched.thinking(), "the receiver keeps its own work");
    drop(job);
}

/// 仕事は別のスレッドで回せる。
#[test]
fn a_job_thinks_on_another_thread() {
    let cards = Arc::new(common::test_cards());
    let decks = decks();
    let mut matched = Match::start(
        cards.clone(),
        [&decks[0], &decks[1]],
        [false, false],
        AgentKind::Random,
        3,
    )
    .expect("the test decks are valid");
    for _ in 0..20 {
        let Some(job) = matched.start_agent() else {
            break;
        };
        let outcome = thread::spawn(move || job.think())
            .join()
            .expect("the thread finishes");
        assert!(matched.finish_agent(outcome));
        if matched.session().is_over() {
            break;
        }
    }
    assert!(matched.session().len() > 1);
}

/// 保存した対局はDBにあり、通知は `RecordSaved`。
#[test]
fn a_saved_game_is_in_the_store() {
    let root = std::env::temp_dir().join(format!("cardsim-match-save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("a temporary directory");
    let db = root.join("cardsim.db");
    let cards = Arc::new(common::test_cards());
    let decks = decks();
    let session = plain_start(&cards, &decks, ["human", "human"], 4);
    let mut matched = Match::from_session(cards, session, AgentKind::Greedy, 4);
    assert!(matched.apply(Action::Mulligan { swap: 0 }));
    let saved = matched.save(&db, None).expect("the game is saved");
    let Some(Notice::RecordSaved { id }) = matched.session().notice() else {
        panic!(
            "expected a saved notice, got {:?}",
            matched.session().notice()
        );
    };
    assert_eq!(*id, saved);
    assert_eq!(matched.record(), Some(saved));
    let store = UserStore::open(&db).expect("the store opens");
    let stored = store
        .record(saved)
        .expect("the record reads")
        .expect("the record is stored");
    let played_at = stored.entry.played_at.expect("the played time is recorded");
    let time = store.local_time(played_at).expect("the time converts");
    assert_eq!(
        matched.record_time(),
        Some(time),
        "the saved game carries the record time"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 開けないパスへ保存すると `RecordSaveFailed` になる。
#[test]
fn a_game_that_cannot_be_saved_reports_it() {
    let root = std::env::temp_dir().join(format!("cardsim-match-nosave-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("a temporary directory");
    // DBのファイルの場所にディレクトリがあるので、DBを開けない。
    let db = root.join("not-a-store");
    std::fs::create_dir_all(&db).expect("a directory in the place of the store");
    let cards = Arc::new(common::test_cards());
    let decks = decks();
    let session = plain_start(&cards, &decks, ["human", "human"], 5);
    let mut matched = Match::from_session(cards, session, AgentKind::Greedy, 5);
    assert!(matched.apply(Action::Mulligan { swap: 0 }));
    assert!(matched.save(&db, None).is_none());
    assert_eq!(
        matched.record_time(),
        None,
        "a failed save carries no record time"
    );
    assert!(
        matches!(
            matched.session().notice(),
            Some(Notice::RecordSaveFailed { .. })
        ),
        "a failed save is reported"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 読むだけの対局は保存しない。DBのファイルも作らない。
#[test]
fn an_opened_record_is_not_saved() {
    let root = std::env::temp_dir().join(format!("cardsim-match-readonly-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("a temporary directory");
    let db = root.join("cardsim.db");
    let cards = Arc::new(common::test_cards());
    let record = a_record(&cards);
    let mut matched = Match::open(cards, &record, "test.kamo", 0, AgentKind::Greedy, 6)
        .expect("the record replays");
    assert!(matched.save(&db, None).is_none());
    assert!(!db.exists(), "an opened record writes no store");
    assert!(
        !matches!(
            matched.session().notice(),
            Some(Notice::RecordSaved { .. } | Notice::RecordSaveFailed { .. })
        ),
        "an opened record is not saved"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 保存した後に変化の無い対局は、保存した記録の名前を変えられる。
/// 変化のある対局の名前は次の保存で書くので、DBに触れない。書けないDBでは変えず、失敗を通知する。
#[test]
fn a_saved_game_renames_its_record_only_while_it_is_unchanged() {
    let root = std::env::temp_dir().join(format!("cardsim-match-rename-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("a temporary directory");
    let db = root.join("cardsim.db");
    let cards = Arc::new(common::test_cards());
    let decks = decks();
    let session = plain_start(&cards, &decks, ["human", "human"], 10);
    let mut matched = Match::from_session(cards, session, AgentKind::Greedy, 10);
    assert!(matched.apply(Action::Mulligan { swap: 0 }));
    let id = matched
        .save(&db, Some("始めた名前"))
        .expect("the game is saved");
    assert_eq!(matched.record(), Some(id));

    // 保存した後に変化が無ければ書ける。
    assert_eq!(
        matched.rename(&db, Some("直した名前")),
        cardsim_app::RenameOutcome::Written
    );
    let store = UserStore::open(&db).expect("the store opens");
    assert_eq!(
        store
            .record(id)
            .expect("the record reads")
            .expect("the record is stored")
            .entry
            .name,
        "直した名前"
    );
    drop(store);

    // 書けないDBでは、名前を変えずに失敗を通知する。
    let broken = root.join("not-a-store");
    std::fs::create_dir_all(&broken).expect("a directory in the place of the store");
    assert_eq!(
        matched.rename(&broken, Some("失敗した名前")),
        cardsim_app::RenameOutcome::Failed
    );
    assert!(
        matches!(
            matched.session().notice(),
            Some(Notice::RecordSaveFailed { .. })
        ),
        "a failed rename is reported"
    );
    let store = UserStore::open(&db).expect("the store opens");
    assert_eq!(
        store
            .record(id)
            .expect("the record reads")
            .expect("the record is stored")
            .entry
            .name,
        "直した名前",
        "the failed rename keeps the old name"
    );
    drop(store);

    // 保存した後に手を進めた対局の名前は、次の保存で書く。前に保存した記録の名前は変えない。
    assert!(matched.apply(Action::Mulligan { swap: 0 }));
    assert!(matched.has_unsaved_changes());
    assert_eq!(
        matched.rename(&db, Some("進めた後の名前")),
        cardsim_app::RenameOutcome::Deferred
    );
    let store = UserStore::open(&db).expect("the store opens");
    assert_eq!(
        store
            .record(id)
            .expect("the record reads")
            .expect("the record is stored")
            .entry
            .name,
        "直した名前",
        "the game with unsaved changes keeps the old name"
    );
    let _ = std::fs::remove_dir_all(root);
}
