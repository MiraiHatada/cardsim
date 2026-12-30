//! 新しい対局の始め方。左右の席と手番、選べる環境と形式。

use std::sync::Arc;

use cardsim_app::{
    AgentKind, Annotated, Annotations, Cards, Class, DeckBody, DeckFile, DeckId, DeckVersionId,
    FormatKind, FormatWord, GameForm, NewGame, Seat, Seating, StoredDeck, TurnOrder,
};

mod common;

fn stored(id: i64) -> StoredDeck {
    StoredDeck {
        id: DeckId::new(id),
        file: DeckFile {
            header: Annotations::default(),
            format: None,
            class: Annotated::new(Class::Sword),
            deck: DeckBody {
                name: None,
                cards: Vec::new(),
            },
        },
        version_id: DeckVersionId::new(id),
        version_number: 1,
        saved_at: 0,
        tags: Vec::new(),
        memo: String::new(),
        archetype: None,
    }
}

fn against_agent(turn_order: TurnOrder) -> NewGame {
    NewGame {
        turn_order,
        ..NewGame::default()
    }
}

#[test]
fn the_default_is_a_random_turn_against_the_greedy_agent_without_decks() {
    assert_eq!(
        NewGame::default(),
        NewGame {
            decks: [None, None],
            form: GameForm::AgainstAgent,
            turn_order: TurnOrder::Random,
            agent: AgentKind::Greedy,
            format: FormatWord::Rotation,
        }
    );
}

/// 選んだ手番を左の列に割り当て、人はその席だけを操作する。
#[test]
fn the_chosen_turn_order_seats_the_human_on_the_left() {
    assert_eq!(
        against_agent(TurnOrder::First).seating(0),
        Seating {
            left: Seat::First,
            humans: [true, false]
        }
    );
    assert_eq!(
        against_agent(TurnOrder::Second).seating(0),
        Seating {
            left: Seat::Second,
            humans: [false, true]
        }
    );
}

/// 両方の席を人が操作する対局とCPU同士の対局では、手番の設定にかかわらず左が先攻。
#[test]
fn the_left_column_is_first_without_a_chosen_turn_order() {
    for (form, humans) in [
        (GameForm::Manual, [true, true]),
        (GameForm::Agents, [false, false]),
    ] {
        for turn_order in TurnOrder::ALL {
            let new_game = NewGame {
                form,
                turn_order,
                ..NewGame::default()
            };
            assert_eq!(
                new_game.seating(3),
                Seating {
                    left: Seat::First,
                    humans
                },
                "{form:?} {turn_order:?}"
            );
        }
    }
}

#[test]
fn a_random_turn_order_depends_only_on_the_seed_and_gives_both_seats() {
    let new_game = against_agent(TurnOrder::Random);
    let mut first = 0;
    for seed in 0..1000 {
        let seating = new_game.seating(seed);
        assert_eq!(seating, new_game.seating(seed), "seed {seed}");
        assert_eq!(
            seating.humans,
            [seating.left == Seat::First, seating.left == Seat::Second]
        );
        first += usize::from(seating.left == Seat::First);
    }
    assert!((400..=600).contains(&first), "{first} of 1000");
}

#[test]
fn the_seating_arranges_left_and_right_into_first_and_second() {
    let first = against_agent(TurnOrder::First).seating(0);
    assert_eq!(first.arrange(["left", "right"]), ["left", "right"]);
    let second = against_agent(TurnOrder::Second).seating(0);
    assert_eq!(second.arrange(["left", "right"]), ["right", "left"]);
}

#[test]
fn a_deck_that_no_longer_exists_is_forgotten() {
    let mut new_game = NewGame {
        decks: [Some(DeckId::new(1)), Some(DeckId::new(2))],
        ..NewGame::default()
    };
    new_game.forget_missing_decks(&[stored(2)]);
    assert_eq!(new_game.decks, [None, Some(DeckId::new(2))]);
}

/// 一覧の先頭はカードIDテーブルの最新の環境で、どの環境でもカードデータを作れる。
#[test]
fn every_environment_can_be_opened_and_the_first_one_is_the_newest() {
    let cards: Cards = common::table_cards(None);
    let environments = cards.environments();
    assert_eq!(environments.first(), Some(&cards.data_environment()));
    assert!(
        environments.windows(2).all(|pair| pair[0] > pair[1]),
        "newest first: {environments:?}"
    );
    let cards = Arc::new(cards);
    for environment in environments {
        let found = cards
            .in_format(FormatWord::Rotation, environment)
            .unwrap_or_else(|error| panic!("{environment:?}: {error}"));
        assert_eq!(found.data_environment(), environment);
    }
}

#[test]
fn the_same_format_shares_the_card_data() {
    let cards = Arc::new(common::table_cards(None));
    let environment = cards.data_environment();
    let same = cards
        .in_format(FormatWord::Rotation, environment)
        .expect("the current format");
    assert!(Arc::ptr_eq(&cards, &same));

    let unlimited = cards
        .in_format(FormatWord::Unlimited, environment)
        .expect("the unlimited format");
    assert!(!Arc::ptr_eq(&cards, &unlimited));
    assert!(matches!(
        unlimited.format().kind,
        FormatKind::Unlimited { .. }
    ));
    assert!(unlimited.legal_cards().len() > cards.legal_cards().len());
}
