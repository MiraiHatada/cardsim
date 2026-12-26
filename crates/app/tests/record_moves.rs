//! 記録の手数が、詳細（DBの欄）と対局検証（履歴の数え方）で同じになること。

use std::path::Path;

use cardsim_app::{
    Cards, GameSetup, Labels, RecordLibrary, Session, TimelineEntry, TimelineView, UserStore,
    Visibility,
};
use cardsim_core::{Action, Game, Rng, Seat};

mod common;

/// テストのDB `user/cardsim.db`。
fn temp_store(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "cardsim-record-moves-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("a temporary root");
    root.join("user").join("cardsim.db")
}

/// 一時ディレクトリを片付ける。
fn clean(path: &Path) {
    let root = path
        .parent()
        .and_then(Path::parent)
        .expect("the db is under the temporary root");
    let _ = std::fs::remove_dir_all(root);
}

/// 選択を含む対局を進める。選択が1つも出なければパニックする。
fn played_with_a_choice(cards: &Cards) -> Session {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let setup = GameSetup::new(
        7,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [
            cardsim_app::deck_player(&sword, "random"),
            cardsim_app::deck_player(&dragon, "random"),
        ],
    );
    let mut session = Session::start(cards, setup).expect("the decks are valid");
    let mut agent = cardsim_eumenides::RandomAgent::new(11);
    let mut choices = 0;
    for _ in 0..400 {
        if session.is_over() {
            break;
        }
        let Some(action) = session.step_agent(cards, &mut agent) else {
            break;
        };
        if matches!(action, Action::Choose(_)) {
            choices += 1;
        }
    }
    assert!(choices > 0, "the game has a choice to count");
    session
}

/// 有効化した盤面でエクストラPPを払うプレイ。無ければ `None`。
fn spending_play(game: &Game, cards: &Cards) -> Option<Action> {
    let second = game.player(Seat::Second);
    game.legal_actions(cards.db())
        .into_iter()
        .find(|action| match action {
            Action::Play { hand } => second
                .hand
                .get(*hand)
                .is_some_and(|card| card.cost(cards.db().get(card.card())) > second.pp),
            _ => false,
        })
}

/// 後攻がエクストラPPを有効化して払う局面まで対局を進め、続きもコンピュータに指させる。そういう局面が無ければパニックする。
fn played_with_an_arm(cards: &Cards) -> Session {
    for seed in 0..40u64 {
        let (sword, dragon) = (common::test_sword(), common::test_dragon());
        let setup = GameSetup::new(
            seed,
            [sword.deck_list().expand(), dragon.deck_list().expand()],
            [
                cardsim_app::deck_player(&sword, "random"),
                cardsim_app::deck_player(&dragon, "random"),
            ],
        );
        let mut session = Session::start(cards, setup).expect("the decks are valid");
        let mut rng = Rng::new(seed ^ 0x9e37);
        if !common::drive_to(&mut session, cards, &mut rng, |game| {
            common::can_arm_then_spend(game, cards)
        }) {
            continue;
        }
        if !session.apply(cards, Action::ArmExtraPp) {
            continue;
        }
        let Some(spend) = spending_play(session.game(), cards) else {
            continue;
        };
        if !session.apply(cards, spend) {
            continue;
        }
        // 選択の行も含めるため、そのままコンピュータに指させる。
        let mut agent = cardsim_eumenides::RandomAgent::new(seed.wrapping_add(7));
        for _ in 0..200 {
            if session.is_over() || session.step_agent(cards, &mut agent).is_none() {
                break;
            }
        }
        return session;
    }
    panic!("no position where the second player can arm and spend the extra PP");
}

/// 手として数える行動か。手で数えるときの一覧で、`move_count` とは別に書く。
fn counts_as_a_move(action: Option<Action>) -> bool {
    matches!(
        action,
        Some(
            Action::Mulligan { .. }
                | Action::Play { .. }
                | Action::Attack { .. }
                | Action::Evolve { .. }
                | Action::SuperEvolve { .. }
                | Action::Engage { .. }
                | Action::Fuse { .. }
                | Action::EndTurn
        )
    )
}

/// 詳細の「手数」と、対局検証の手数とログの番号が、どれも選択を数えない同じ数になる。
#[test]
fn the_detail_and_the_replay_count_the_same_moves() {
    let cards = common::test_cards();
    let mut session = played_with_a_choice(&cards);
    let record = session.to_record(&cards).expect("the record writes");
    let path = temp_store("same-count");
    let mut store = UserStore::open(&path).expect("the store opens");
    let id = session
        .save_record(&cards, &mut store, None)
        .expect("the record is saved");

    let library = RecordLibrary::open(&store, &cardsim_app::BuiltinArchetypes::default());
    let summary = library
        .records
        .iter()
        .find(|summary| summary.id == id)
        .expect("the saved record is listed");
    let mut opened = Session::default();
    opened
        .open(&cards, &record, "count.kamo")
        .expect("the record opens");
    let timeline = TimelineView::build(
        &opened,
        cards.db(),
        cards.catalog(),
        Visibility::for_seats([true; 2], false),
        cardsim_core::Seat::First,
        Labels::JA,
    );

    assert!(cardsim_record::action_count(&record) > cardsim_record::move_count(&record));
    assert_eq!(
        summary.steps,
        cardsim_record::move_count(&record),
        "the detail counts the moves"
    );
    assert_eq!(
        timeline.moves,
        cardsim_record::move_count(&record),
        "the replay counts the same moves"
    );
    let last_move = timeline
        .entries
        .iter()
        .rev()
        .find_map(|entry| match entry {
            TimelineEntry::Step { number, .. } => *number,
            _ => None,
        })
        .expect("the log has a move");
    assert_eq!(
        last_move, timeline.moves,
        "the last row has the last move number"
    );
    clean(&path);
}

/// 有効化を含む記録でも、詳細の「手数」と対局検証の手数が、有効化を数えない同じ数になる。
#[test]
fn the_detail_and_the_replay_do_not_count_the_extra_pp_arm() {
    let cards = common::test_cards();
    let mut session = played_with_an_arm(&cards);
    // 手で数える：有効化・解除と選択の行を除いた、行動の数。
    let expected = session
        .steps()
        .iter()
        .filter(|step| counts_as_a_move(step.action))
        .count();
    let record = session.to_record(&cards).expect("the record writes");
    assert!(
        cardsim_record::actions(&record).contains(&Action::ArmExtraPp),
        "the record keeps the spent arm"
    );
    assert_eq!(
        cardsim_record::move_count(&record),
        expected,
        "the arm is not a move"
    );

    let path = temp_store("arm-count");
    let mut store = UserStore::open(&path).expect("the store opens");
    let id = session
        .save_record(&cards, &mut store, None)
        .expect("the record is saved");
    let library = RecordLibrary::open(&store, &cardsim_app::BuiltinArchetypes::default());
    let summary = library
        .records
        .iter()
        .find(|summary| summary.id == id)
        .expect("the saved record is listed");
    let mut opened = Session::default();
    opened
        .open(&cards, &record, "arm.kamo")
        .expect("the record opens");
    let timeline = TimelineView::build(
        &opened,
        cards.db(),
        cards.catalog(),
        Visibility::for_seats([true; 2], false),
        cardsim_core::Seat::First,
        Labels::JA,
    );

    assert_eq!(summary.steps, expected, "the detail does not count the arm");
    assert_eq!(
        timeline.moves, expected,
        "the replay does not count the arm"
    );
    // 有効化の行は出すが、手の番号は付けない。
    let arm = cardsim_record::actions(&record)
        .iter()
        .position(|action| *action == Action::ArmExtraPp)
        .expect("the record has an arm");
    let arm_display = (0..timeline.total)
        .find(|&display| timeline.session_step(display) == Some(arm + 1))
        .expect("the arm has a display row");
    let arm_number = timeline
        .entries
        .iter()
        .find_map(|entry| match entry {
            TimelineEntry::Step { index, number, .. } if *index == arm_display => Some(*number),
            _ => None,
        })
        .expect("the arm row is in the log");
    assert_eq!(arm_number, None, "the arm has no move number");
    clean(&path);
}
