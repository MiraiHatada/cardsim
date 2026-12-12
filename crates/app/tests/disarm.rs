//! エクストラPPの有効化解除と記録からの盤面の再現。
//!
//! 有効化を解除する操作はゲームの行動ではない [rule:extra-pp.disarm]。
//! 保存時は有効化と解除の対を除く。
//! 間の行動を有効化前から再生して解除後と同じ盤面になることを確かめる。

use std::path::Path;

use cardsim_app::{Cards, DeckFile, GameSetup, Notice, PlayerRecord, Resume, Session, UserStore};
use cardsim_core::{Action, Game, Phase, Rng, Seat};

mod common;

fn player(deck: &DeckFile) -> PlayerRecord {
    cardsim_app::deck_player(deck, "human")
}

fn setup(cards: &Cards, sword: &DeckFile, dragon: &DeckFile, seed: u64) -> GameSetup {
    cards.setup(
        seed,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [player(sword), player(dragon)],
    )
}

/// `ArmExtraPp` を除くランダムな合法手で対局を進める。`stop` を満たしたら `true`。
fn drive_to(
    session: &mut Session,
    cards: &Cards,
    rng: &mut Rng,
    stop: impl Fn(&Game) -> bool,
) -> bool {
    for _ in 0..4_000 {
        if stop(session.game()) {
            return true;
        }
        if session.is_over() {
            return false;
        }
        let legal: Vec<Action> = session
            .game()
            .legal_actions(cards.db())
            .into_iter()
            .filter(|action| *action != Action::ArmExtraPp)
            .collect();
        if legal.is_empty() {
            return false;
        }
        let action = legal[rng.below(legal.len())];
        if !session.apply(cards, action) {
            return false;
        }
    }
    false
}

fn can_arm(game: &Game, cards: &Cards) -> bool {
    matches!(game.phase, Phase::Main(Seat::Second))
        && game.legal_actions(cards.db()).contains(&Action::ArmExtraPp)
}

fn can_attack(game: &Game, cards: &Cards) -> bool {
    game.legal_actions(cards.db())
        .iter()
        .any(|action| matches!(action, Action::Attack { .. }))
}

/// 先攻・後攻のどちらでもよい。`can_arm` を満たすまでランダムに進めた対局。
fn armed_position(seed: u64) -> Option<Session> {
    let cards = common::test_cards();
    let sword = common::test_sword();
    let dragon = common::test_dragon();
    let mut session =
        Session::start(&cards, setup(&cards, &sword, &dragon, seed)).expect("valid decks");
    let mut rng = Rng::new(seed ^ 0x1234_5678);
    if drive_to(&mut session, &cards, &mut rng, |game| can_arm(game, &cards)) {
        Some(session)
    } else {
        None
    }
}

#[test]
fn a_folded_arm_at_the_branch_point_lowers_the_origin_step() {
    let cards = common::test_cards();
    let Some(mut parent_session) = (0..40u64).find_map(armed_position) else {
        panic!("no position where the second player may arm the extra PP");
    };
    // 親の記録の最後の指し手を有効化にする。
    assert!(parent_session.apply(&cards, Action::ArmExtraPp));
    let parent = parent_session.to_record(&cards).expect("the parent writes");
    let parent_moves = cardsim_record::action_count(&parent);

    // 親の最後から続け、すぐ解除する。
    // 有効化は親の指し手なので、解除と対にして落とすと共有する指し手も1つ減る。
    let mut continued = Session::default();
    continued
        .resume_from(
            &cards,
            &parent,
            &Resume {
                source: "parent.kamo".to_string(),
                step: parent_moves,
                humans: Some([false, false]),
                agent: "random".to_string(),
            },
        )
        .expect("the parent continues");
    assert!(continued.resume(31));
    assert!(continued.disarm_extra_pp());
    let child = continued.to_record(&cards).expect("the child writes");
    assert_eq!(
        cardsim_record::action_count(&child),
        parent_moves - 1,
        "the folded arm leaves one move fewer"
    );
    let origin = child
        .from
        .as_ref()
        .expect("the child keeps its parent")
        .value;
    assert_eq!(
        origin.step as usize,
        parent_moves - 1,
        "the shared moves follow the folded move"
    );
    let replayed = cardsim_record::replay(cards.db(), &child).expect("the child replays");
    assert!(replayed.agrees());
}

#[test]
fn an_arm_and_disarm_pair_is_folded_away() {
    let cards = common::test_cards();
    let sword = common::test_sword();
    let dragon = common::test_dragon();
    let mut found = None;
    for seed in 0..40u64 {
        let mut session =
            Session::start(&cards, setup(&cards, &sword, &dragon, seed)).expect("valid decks");
        let mut rng = Rng::new(seed ^ 0x1234_5678);
        if drive_to(&mut session, &cards, &mut rng, |game| can_arm(game, &cards)) {
            found = Some(session);
            break;
        }
    }
    let Some(mut session) = found else {
        panic!("no position where the second player may arm the extra PP");
    };

    let before_arm = session.game().clone();
    assert!(session.apply(&cards, Action::ArmExtraPp));
    assert!(session.disarm_extra_pp());
    let disarmed = session.game().clone();
    // 有効化と解除でエクストラPPの状態以外が変わらないことを確かめる。
    assert_eq!(disarmed, before_arm);
    let steps_before = session.len();

    let record = session.to_record(&cards).expect("a disarm folds away");
    assert_eq!(cardsim_record::action_count(&record), steps_before - 3);

    let mut reopened = Session::default();
    reopened
        .open(&cards, &record, "test.kamo")
        .expect("the record replays");
    assert_eq!(reopened.len(), steps_before - 2);
    reopened.goto_latest();
    assert_eq!(
        reopened.game().state_hash(),
        disarmed.state_hash(),
        "the reopened board is the same"
    );
    assert!(
        reopened
            .notice()
            .is_some_and(|notice| matches!(notice, Notice::RecordOpened { .. })),
        "the notice says the record was opened"
    );

    // DBに保存して読み直した記録でも解除後の盤面を再現できる。
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("extra-pp-disarm");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a place to write");
    let mut store = UserStore::open(&dir.join("user").join("cardsim.db")).expect("the store opens");
    let id = session
        .save_record(&cards, &mut store, None)
        .expect("the record writes");
    let stored = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored");
    let saved = cardsim_kamo::parse_record(&stored.text).expect("the saved text reads");
    let mut from_store = Session::default();
    from_store
        .open(&cards, &saved, "the saved record")
        .expect("the saved record opens");
    from_store.goto_latest();
    assert_eq!(from_store.game().state_hash(), disarmed.state_hash());
    assert_eq!(from_store.len(), steps_before - 2);
}

#[test]
fn an_attack_between_the_arm_and_the_disarm_is_kept() {
    let cards = common::test_cards();
    let sword = common::test_sword();
    let dragon = common::test_dragon();
    let mut found = None;
    for seed in 0..80u64 {
        let mut session =
            Session::start(&cards, setup(&cards, &sword, &dragon, seed)).expect("valid decks");
        let mut rng = Rng::new(seed ^ 0x9ABC_DEF0);
        let ok = drive_to(&mut session, &cards, &mut rng, |game| {
            can_arm(game, &cards) && can_attack(game, &cards)
        });
        if ok {
            found = Some(session);
            break;
        }
    }
    let Some(mut session) = found else {
        panic!("no position where the second player may arm and attack");
    };

    let attack = session
        .game()
        .legal_actions(cards.db())
        .into_iter()
        .find(|action| matches!(action, Action::Attack { .. }))
        .expect("an attack is legal");
    assert!(session.apply(&cards, Action::ArmExtraPp));
    assert!(session.apply(&cards, attack));
    assert!(session.disarm_extra_pp());
    let disarmed = session.game().clone();
    let steps_before = session.len();

    let record = session.to_record(&cards).expect("a disarm folds away");
    assert_eq!(cardsim_record::action_count(&record), steps_before - 3);

    let mut reopened = Session::default();
    reopened
        .open(&cards, &record, "test.kamo")
        .expect("the record replays");
    assert_eq!(reopened.len(), steps_before - 2);
    reopened.goto_latest();
    assert_eq!(reopened.game().state_hash(), disarmed.state_hash());
    // 有効化と解除の間の攻撃は記録に残す。
    assert_eq!(
        reopened.step(reopened.len() - 1).unwrap().action,
        Some(attack)
    );
    assert_eq!(
        record
            .result
            .value
            .hash
            .expect("a reproducible record has the last hash")
            .value(),
        cardsim_kamo::board_hash(&disarmed).value()
    );
}
