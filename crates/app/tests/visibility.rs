//! 盤面・ログ・探索候補の公開範囲と【信仰】の表示。

use cardsim_app::{Cards, DeckFile, GameSetup, PlayerRecord, Session, TimelineEntry, Visibility};
use cardsim_core::{Action, CardId, Game, Phase, Seat};
use cardsim_eumenides::GreedyAgent;

mod common;

fn player(deck: &DeckFile, agent: &str) -> PlayerRecord {
    cardsim_app::deck_player(deck, agent)
}

fn session(cards: &Cards, agents: [&str; 2]) -> Session {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let setup = GameSetup::new(
        42,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [player(&sword, agents[0]), player(&dragon, agents[1])],
    );
    Session::start(cards, setup).expect("the decks are valid")
}

fn name(cards: &Cards, id: CardId) -> String {
    cards
        .catalog()
        .get(id)
        .map(|meta| meta.def.name.clone())
        .expect("a card of the deck")
}

/// 対局の見出しに従って操作権限と手札の公開範囲を決める。
/// 画面が足すのは「隠れた情報を見せる」だけ。
#[test]
fn the_header_decides_who_plays_and_what_shows() {
    let cards = common::test_cards();
    let session = session(&cards, ["human", "random"]);
    assert_eq!(session.human_seats(), [true, false]);
    assert_eq!(
        session.visibility(false),
        Visibility {
            hand_face_up: [true, false]
        }
    );
    assert_eq!(
        session.visibility(true),
        Visibility {
            hand_face_up: [true, true]
        }
    );
    // インタラクションも同じ見出しを読む。先攻（人間）がクリックできて、CPUが後攻をプレイする。
    let interaction = cards.interaction(&session);
    assert!(
        interaction.operable(),
        "the first seat is a human and acts first"
    );
    assert!(!interaction.can_step_agent());

    let agents = session_of_agents(&cards);
    assert_eq!(agents.human_seats(), [false, false]);
    assert_eq!(agents.visibility(false), Visibility::hidden());
    assert!(!cards.interaction(&agents).operable());
    assert!(cards.interaction(&agents).can_step_agent());
}

fn session_of_agents(cards: &Cards) -> Session {
    session(cards, ["greedy", "greedy"])
}

/// どの手札も裏のとき、ログと `Agent` の候補は手札に残ったカードの名前を出さない。
/// プレイしたカードは名前を出す。
#[test]
fn the_log_of_face_down_hands_names_only_played_cards() {
    let cards = common::test_cards();
    let mut session = session_of_agents(&cards);
    let mut greedy = GreedyAgent::new(3);
    // 先攻のメインフェーズで未選択の手札候補がある局面まで進める。
    let (before, action) = loop {
        assert!(session.len() < 400, "no such decision in 400 steps");
        let before = session.game().clone();
        let action = session
            .step_agent(&cards, &mut greedy)
            .expect("the agent acts");
        let kept_a_playable_card = cards
            .timeline(&session, session.visibility(true), cardsim_app::Labels::JA)
            .thought
            .is_some_and(|thought| {
                thought
                    .candidates
                    .iter()
                    .any(|c| !c.chosen && matches!(c.action, Action::Play { .. }))
            });
        if matches!(before.phase, Phase::Main(Seat::First)) && kept_a_playable_card {
            break (before, action);
        }
    };
    let hand: Vec<String> = before
        .player(Seat::First)
        .hand
        .iter()
        .map(|card| name(&cards, card.card))
        .collect();
    // 場のカード名は攻撃の説明に表示する。同名カードが手札にあっても公開情報として扱う。
    let on_field: Vec<String> = [Seat::First, Seat::Second]
        .iter()
        .flat_map(|&seat| before.player(seat).board.iter())
        .map(|unit| name(&cards, unit.card))
        .collect();
    let hidden_names: Vec<&String> = hand.iter().filter(|n| !on_field.contains(n)).collect();

    let timeline = cards.timeline(&session, session.visibility(false), cardsim_app::Labels::JA);
    let thought = timeline.thought.expect("the greedy agent left a thought");
    assert!(thought.candidates.len() > 1, "{:?}", thought.candidates);
    assert!(!hidden_names.is_empty(), "a card stays in the hand");
    for candidate in thought.candidates.iter().filter(|c| !c.chosen) {
        for card in &hidden_names {
            assert!(
                !candidate.description.contains(card.as_str()),
                "{} names {card}, still in the face-down hand",
                candidate.description
            );
        }
    }
    let chosen: Vec<_> = thought.candidates.iter().filter(|c| c.chosen).collect();
    assert_eq!(chosen.len(), 1, "the step's own action is marked");
    assert_eq!(chosen[0].action, action);
    let last = timeline
        .entries
        .iter()
        .rev()
        .find(|entry| matches!(entry, TimelineEntry::Step { .. }))
        .expect("a step");
    let TimelineEntry::Step { description, .. } = last else {
        panic!("the last row is a step: {last:?}");
    };
    assert_eq!(&chosen[0].description, description);
    if let Action::Play { hand: slot } = action {
        assert!(description.contains(hand[slot].as_str()), "{description}");
    }

    // 手札を公開する設定では候補のカード名も表示する。
    let open = cards.timeline(&session, session.visibility(true), cardsim_app::Labels::JA);
    let named = open
        .thought
        .expect("the thought")
        .candidates
        .iter()
        .any(|candidate| hand.iter().any(|card| candidate.description.contains(card)));
    assert!(named, "face up, a play candidate names its card");
}

/// 【信仰】は名前と値を持って盤面にあり、両方の席のビューに出る。
#[test]
fn the_faith_is_on_the_board() {
    let cards = common::test_cards();
    let sword = common::test_sword();
    let dragon = common::test_dragon();
    // デッキにあれば【信仰】を開始時にリーダーエリアへ置く。
    let faith = cardsim_testcards::FAITH_FOLLOWER;
    let mut first = sword.deck_list().expand();
    first[0] = faith;
    let game = Game::new(cards.db(), [first, dragon.deck_list().expand()], 7).unwrap();
    let board =
        cardsim_app::BoardView::build(&game, cards.db(), cards.catalog(), Visibility::hidden());
    let faiths = &board.seat(Seat::First).faiths;
    assert_eq!(faiths.len(), 1, "{faiths:?}");
    assert_eq!(faiths[0].card, faith);
    assert_eq!(
        faiths[0].name,
        cards.catalog().get(faith).expect("the card").def.name
    );
    assert_eq!(faiths[0].value, 0);
    assert_eq!(faiths[0].granted, 0);
    assert!(board.seat(Seat::Second).faiths.is_empty());
}
