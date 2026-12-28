//! 選択中に画面に表示するカードと選択の取り消し。

use std::sync::Arc;

use cardsim_app::{
    Action, AgentKind, BoardView, CardId, Cards, GameSetup, HandView, Match, PhaseView, Resume,
    Session, Visibility, Zone,
};
use cardsim_core::effect::{ChoiceFilter, Target};
use cardsim_core::{Ability, CardDef, CardKind, Class, Effect, Phase, Pick, Seat, Trigger, Value};

mod common;

/// 手札を2枚選び、1枚を引くスペル3種。コスト1で、名前だけが違う。
const PICKERS: [CardId; 3] = [CardId::new(970), CardId::new(971), CardId::new(972)];
/// 自分の手札から1枚を選ぶ【アクト】を持つ、コスト1のアミュレット。
const ENGAGE_AMULET: CardId = CardId::new(973);

/// 3つから2つを選ぶ【モード】のスペル。
const MODES: CardId = CardId::new(974);
/// 4つから3つを選ぶ【モード】のスペル。
const THREE_MODES: CardId = CardId::new(976);
/// 【進化時】に自分の手札から1枚を選ぶフォロワー。
const EVOLVER: CardId = CardId::new(975);

fn cards() -> Cards {
    let mut db = cardsim_testcards::db();
    for (index, id) in PICKERS.into_iter().enumerate() {
        db.insert(CardDef {
            id,
            name: format!("test picker {index}"),
            class: Class::Neutral,
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![
                Ability::new(
                    Trigger::Spell,
                    Effect::Seq(vec![
                        Effect::ModifyCost(Target::Chosen(0), -1),
                        Effect::Draw(Value::Const(1)),
                    ]),
                )
                .choose(ChoiceFilter::AllyHandCard, 2),
            ],
            ..Default::default()
        });
    }
    db.insert(CardDef {
        id: ENGAGE_AMULET,
        name: "test engage amulet".to_string(),
        class: Class::Neutral,
        kind: CardKind::Amulet,
        cost: 1,
        abilities: vec![
            Ability::new(
                Trigger::Engage(0),
                Effect::ModifyCost(Target::Chosen(0), -1),
            )
            .choose(ChoiceFilter::AllyHandCard, 1),
        ],
        ..Default::default()
    });
    for (id, of, count) in [(MODES, 3, 2), (THREE_MODES, 4, 3)] {
        db.insert(CardDef {
            id,
            name: format!("test {count} modes"),
            class: Class::Neutral,
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![
                Ability::new(Trigger::Spell, Effect::Draw(Value::Const(1)))
                    .choose(ChoiceFilter::Mode(of), count),
            ],
            ..Default::default()
        });
    }
    db.insert(CardDef {
        id: EVOLVER,
        name: "test evolver".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![
            Ability::new(Trigger::Evolve, Effect::ModifyCost(Target::Chosen(0), -1))
                .choose(ChoiceFilter::AllyHandCard, 1),
        ],
        ..Default::default()
    });
    let catalog = cardsim_testcards::catalog_of(&db);
    let table = cardsim_testcards::table_of(&db);
    Cards::from_parts(db, catalog, table)
}

/// 選ぶスペルだけのデッキ。
fn picker_deck() -> Vec<CardId> {
    PICKERS.into_iter().cycle().take(40).collect()
}

/// 両者のマリガンを終えた、先攻の1ターン目。
fn first_turn(cards: &Cards, deck: Vec<CardId>, agents: [&str; 2], seed: u64) -> Session {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let setup = GameSetup::new(
        seed,
        [deck, dragon.deck_list().expand()],
        [
            cardsim_app::deck_player(&sword, agents[0]),
            cardsim_app::deck_player(&dragon, agents[1]),
        ],
    );
    let mut session = Session::start(cards, setup).expect("the decks start a game");
    for _ in 0..2 {
        assert!(session.apply(cards, Action::Mulligan { swap: 0 }));
    }
    assert_eq!(session.game().phase, Phase::Main(Seat::First));
    session
}

fn open() -> Visibility {
    Visibility::for_seats([true, true], false)
}

/// 後攻から見た盤面。先攻の手札は伏せてある。
fn from_second() -> Visibility {
    Visibility::for_seats([false, true], false)
}

fn boards(session: &Session) -> Vec<u64> {
    let steps = session.steps().iter();
    steps.map(|step| step.game.state_hash()).collect()
}

/// 選んでいる途中は、手札のどこからプレイしても、そのカードと元の位置が分かる。
/// 1枚目を選んだ後も変わらない。
#[test]
fn the_card_being_played_keeps_its_place_in_the_hand() {
    let cards = cards();
    let session = first_turn(&cards, picker_deck(), ["human", "human"], 3);
    let before = cards.board(&session, open());
    let hand = &before.seat(Seat::First).hand;
    assert_eq!(hand.len(), 5, "four opening cards and one draw");
    assert_eq!(cards.playing(&session, open()), None, "nothing is played");
    for (slot, card) in hand.iter().enumerate() {
        let mut session = session.clone();
        assert!(session.apply(&cards, Action::Play { hand: slot }));
        for pick in 0..2 {
            let playing = cards.playing(&session, open()).expect("a card is played");
            assert_eq!((playing.seat, playing.hand), (Seat::First, slot));
            assert_eq!(&HandView::FaceUp(playing.card), card);
            assert!(session.apply(&cards, Action::Choose(Pick::Hand(pick))));
        }
        assert_eq!(cards.playing(&session, open()), None, "the play is settled");
    }
}

/// PPと【コンボ】は選択中は宣言前の値を表示し、選び終えると更新する。
#[test]
fn the_pp_and_combo_stay_until_the_choice_is_settled() {
    let cards = cards();
    let mut session = first_turn(&cards, picker_deck(), ["human", "human"], 3);
    let pp = |session: &Session| {
        let board = cards.board(session, open());
        let seat = board.seat(Seat::First);
        (seat.pp, seat.combo)
    };
    assert_eq!(pp(&session), (1, 0));
    for action in [Action::Play { hand: 0 }, Action::Choose(Pick::Hand(0))] {
        assert!(session.apply(&cards, action));
        assert_eq!(pp(&session), (1, 0), "{action:?}");
    }
    assert!(session.apply(&cards, Action::Choose(Pick::Hand(1))));
    assert_eq!(pp(&session), (0, 1));
}

/// 進化と超進化の対象を選ぶ間は、場の札は進化前の姿で、EPとSEPも減らない。
/// 進化した後の姿は、大きく出す札だけが持つ。
#[test]
fn a_follower_evolves_only_when_the_choice_is_settled() {
    let cards = cards();
    for (action, paid) in [
        (Action::Evolve { unit: 0 }, (1, 0)),
        (Action::SuperEvolve { unit: 0 }, (0, 1)),
    ] {
        let mut session = first_turn(&cards, vec![EVOLVER; 40], ["human", "human"], 3);
        assert!(session.apply(&cards, Action::Play { hand: 0 }));
        while !session.game().legal_actions(cards.db()).contains(&action) {
            assert!(session.apply(&cards, Action::EndTurn));
        }
        let points = |session: &Session| {
            let board = cards.board(session, open());
            let seat = board.seat(Seat::First);
            (seat.ep, seat.sep)
        };
        let field =
            |session: &Session| cards.board(session, open()).seat(Seat::First).board.clone();
        let (before, unevolved) = (points(&session), field(&session));
        assert_eq!(cards.acting_card(&session, open()), None);
        assert!(session.apply(&cards, action));
        assert_eq!(points(&session), before, "{action:?}");
        assert_eq!(field(&session), unevolved, "{action:?}");
        let acting = cards.acting_card(&session, open()).expect("it is evolving");
        assert!(session.apply(&cards, Action::Choose(Pick::Hand(0))));
        let after = (before.0 - paid.0, before.1 - paid.1);
        assert_eq!(points(&session), after, "{action:?}");
        let evolved = &field(&session)[0];
        assert_ne!(evolved.stats, unevolved[0].stats);
        assert_eq!(acting.stats, unevolved[0].stats, "{action:?}");
        assert_eq!(acting.evolution, evolved.evolution, "{action:?}");
        assert_eq!(acting.image_key, evolved.image_key, "{action:?}");
    }
}

/// 【モード】を2つ選ぶ途中では、選び終えた選択肢も印を付けて文面の順に残す。
#[test]
fn a_picked_mode_stays_in_the_list() {
    let cards = cards();
    let mut session = first_turn(&cards, vec![MODES; 40], ["human", "human"], 3);
    let prompt = |session: &Session| {
        let prompt = cards.interaction(session).mode_prompt()?;
        let picked: Vec<bool> = prompt.modes.iter().map(|mode| mode.picked).collect();
        Some((prompt.count, picked))
    };
    assert_eq!(prompt(&session), None);
    assert!(session.apply(&cards, Action::Play { hand: 0 }));
    assert_eq!(prompt(&session), Some((2, vec![false; 3])));
    assert!(session.apply(&cards, Action::Choose(Pick::Mode(1))));
    assert_eq!(prompt(&session), Some((2, vec![false, true, false])));
    assert!(session.apply(&cards, Action::Choose(Pick::Mode(0))));
    assert_eq!(prompt(&session), None);
}

/// 選んだ【モード】は、全部そろうまで1つずつ外せる。外した後に選び直した結果は、初めからそう選んだときと同じ。
#[test]
fn a_picked_mode_can_be_taken_back_until_all_are_picked() {
    let cards = cards();
    let start = first_turn(&cards, vec![MODES; 40], ["human", "human"], 3);
    let mode = |index| Action::Choose(Pick::Mode(index));
    let play = |actions: &[Action]| {
        let mut session = start.clone();
        for &action in actions {
            assert!(session.apply(&cards, action), "{action:?}");
        }
        session
    };
    let declared = play(&[Action::Play { hand: 0 }]);
    let mut session = play(&[Action::Play { hand: 0 }, mode(1)]);
    assert!(!session.unpick_mode(&cards, 0), "it is not picked");
    let version = session.version();
    assert!(session.unpick_mode(&cards, 1));
    assert!(session.version() > version, "the history has changed");
    assert_eq!(session.steps(), declared.steps());
    for action in [mode(2), mode(0)] {
        assert!(session.apply(&cards, action));
    }
    let straight = play(&[Action::Play { hand: 0 }, mode(2), mode(0)]);
    assert_eq!(session.steps(), straight.steps());
    assert!(!session.unpick_mode(&cards, 2), "the play is settled");
}

/// 3つ選ぶ【モード】で先に選んだものを外しても、後から選んだものは残る。
#[test]
fn taking_back_the_first_mode_keeps_the_later_one() {
    let cards = cards();
    let mut session = first_turn(&cards, vec![THREE_MODES; 40], ["human", "human"], 3);
    for action in [
        Action::Play { hand: 0 },
        Action::Choose(Pick::Mode(3)),
        Action::Choose(Pick::Mode(1)),
    ] {
        assert!(session.apply(&cards, action));
    }
    assert!(session.unpick_mode(&cards, 3));
    let prompt = cards.interaction(&session).mode_prompt().expect("a prompt");
    let picked: Vec<bool> = prompt.modes.iter().map(|mode| mode.picked).collect();
    assert_eq!(picked, [false, true, false, false]);
    assert!(session.cancel_choice());
    assert_eq!(session.game().phase, Phase::Main(Seat::First));
}

/// 【融合】の素材は好きな順に選んで決められる。結果は、手札の順に1枚ずつ選んだときと同じ。
/// 候補を全部選んでも、最後の1枚を選んでも、決めるまでは何も起きない。
#[test]
fn a_fusion_takes_its_materials_together_in_any_order() {
    let cards = cards();
    let fuser = cardsim_testcards::FUSE_SPELL;
    let start = first_turn(&cards, vec![fuser; 40], ["human", "human"], 3);
    let count = start.game().player(Seat::First).hand.len();
    let pick = |slot| Action::Choose(Pick::Hand(slot));
    let mut declared = start.clone();
    assert!(declared.apply(&cards, Action::Fuse { hand: 1 }));
    let prompt = cards.fusion_prompt(&declared).expect("a prompt");
    assert_eq!(prompt.card, Zone::hand(Seat::First, 1));
    let slots: Vec<usize> = prompt.materials.iter().map(|m| m.slot).collect();
    let others: Vec<usize> = (0..count).filter(|&slot| slot != 1).collect();
    assert_eq!(slots, others);
    assert!(prompt.picked().is_empty());

    let mut refused = declared.clone();
    assert!(!refused.fuse(&cards, &[]), "a fusion needs a material");
    assert!(!refused.fuse(&cards, &[0, 1]), "not into itself");
    assert_eq!(refused.steps(), declared.steps());

    let mut straight = declared.clone();
    for action in [pick(0), pick(2), Action::Choose(Pick::Done)] {
        assert!(straight.apply(&cards, action));
    }
    let mut fused = declared.clone();
    assert!(fused.fuse(&cards, &[2, 0]));
    assert_eq!(fused.steps(), straight.steps());
    assert_eq!(fused.game().phase, Phase::Main(Seat::First));
    assert_eq!(fused.game().player(Seat::First).hand.len(), count - 2);
    assert!(cards.fusion_prompt(&fused).is_none());

    let mut all = declared.clone();
    assert!(all.fuse(&cards, &others));
    assert_eq!(all.game().player(Seat::First).hand.len(), 1);

    // 途中まで選んだ記録の続きでも、前に選んだものを外せる。
    let mut half = declared.clone();
    assert!(half.apply(&cards, pick(2)));
    assert_eq!(cards.fusion_prompt(&half).unwrap().picked(), [2]);
    assert!(half.fuse(&cards, &[0]));
    declared.fuse(&cards, &[0]);
    assert_eq!(half.steps(), declared.steps());
}

/// 手札を見せていない席の選択は、盤面にもプレイ中のカードにも出ない [rule:choose.pending-hidden]。
#[test]
fn the_opponent_sees_the_same_board_while_a_card_is_chosen_for() {
    let cards = cards();
    let mut session = first_turn(&cards, picker_deck(), ["human", "human"], 3);
    let before = cards.board(&session, from_second());
    assert!(session.apply(&cards, Action::Play { hand: 2 }));
    assert_eq!(cards.board(&session, from_second()), before);
    assert_eq!(cards.playing(&session, from_second()), None);
    assert!(cards.playing(&session, open()).is_some());
}

/// 場に残るカードの能力では、選んでいる途中の盤面がそのカードの場所を持つ。
#[test]
fn an_engaged_amulet_is_the_source_of_the_choice() {
    let cards = cards();
    let mut session = first_turn(&cards, vec![ENGAGE_AMULET; 40], ["human", "human"], 3);
    assert_eq!(
        cards.card_action(&session, Zone::hand(Seat::First, 0)),
        None
    );
    assert!(session.apply(&cards, Action::Play { hand: 0 }));
    let amulet = Zone::board(Seat::First, 0);
    let engage = cards.card_action(&session, amulet).expect("it can engage");
    assert_eq!(engage.action, Action::Engage { unit: 0 });
    assert_eq!((engage.seat, engage.cost), (Seat::First, Some(0)));
    assert!(session.apply(&cards, Action::Engage { unit: 0 }));
    let board: BoardView = cards.board(&session, open());
    let PhaseView::Choosing { choice, .. } = board.phase else {
        panic!("the amulet asks for a card: {:?}", board.phase);
    };
    assert_eq!(choice.source, Some(Zone::board(Seat::First, 0)));
    assert_eq!(cards.playing(&session, open()), None);
}

/// やめると、何枚選んだ後でも、プレイする前の盤面と合法手に戻る。
/// 同じ手を指し直すと、やめなかったときと同じ盤面になり、記録にもやめた手は残らない。
#[test]
fn a_cancelled_play_leaves_nothing_behind() {
    let cards = cards();
    for picked in 0..2 {
        let start = first_turn(&cards, picker_deck(), ["human", "human"], 3);
        let finish = |session: &mut Session| {
            for action in [
                Action::Play { hand: 1 },
                Action::Choose(Pick::Hand(0)),
                Action::Choose(Pick::Hand(1)),
            ] {
                assert!(session.apply(&cards, action));
            }
            assert_eq!(session.game().phase, Phase::Main(Seat::First));
        };
        let mut straight = start.clone();
        finish(&mut straight);

        let mut session = start.clone();
        assert!(session.apply(&cards, Action::Play { hand: 3 }));
        for _ in 0..picked {
            assert!(session.apply(&cards, Action::Choose(Pick::Hand(2))));
        }
        let version = session.version();
        assert!(session.cancel_choice());
        assert!(session.version() > version, "the history has changed");
        assert_eq!(session.steps(), start.steps());
        assert_eq!(session.current(), start.current());
        assert_eq!(
            session.game().legal_actions(cards.db()),
            start.game().legal_actions(cards.db())
        );
        assert!(!session.cancel_choice(), "nothing is left to cancel");

        finish(&mut session);
        assert_eq!(boards(&session), boards(&straight));
        assert_eq!(
            session
                .to_record(&cards)
                .expect("the game is recorded")
                .body,
            straight
                .to_record(&cards)
                .expect("the game is recorded")
                .body
        );
    }
}

/// CPUの選択、過去の盤面、読むだけの記録では、選択をやめられない。
#[test]
fn only_the_player_who_is_choosing_now_can_cancel() {
    let cards = cards();
    let choosing = |agents| {
        let mut session = first_turn(&cards, picker_deck(), agents, 3);
        assert!(session.apply(&cards, Action::Play { hand: 0 }));
        session
    };
    let refuses = |mut session: Session| {
        let before = boards(&session);
        assert!(!session.cancel_choice());
        assert_eq!(boards(&session), before);
    };
    refuses(choosing(["greedy", "human"]));

    let mut past = choosing(["human", "human"]);
    let at = past.current();
    assert!(past.apply(&cards, Action::Choose(Pick::Hand(0))));
    assert!(past.goto(at));
    refuses(past);

    let record = choosing(["human", "human"]);
    let record = record.to_record(&cards).expect("the game is recorded");
    let mut opened = Session::default();
    opened.open(&cards, &record, "test").expect("it opens");
    opened.goto_latest();
    assert!(matches!(opened.game().phase, Phase::Choosing(_)));
    refuses(opened);
    refuses(Session::default());
}

/// 記録を選択途中の盤面から再開しても、選択を取り消して続きを指せる。
/// 戻した盤面には記録の値が残っていないので、再開したときの乱数を引き継ぐ。
#[test]
fn a_choice_resumed_from_a_record_can_be_cancelled_and_played_on() {
    let cards = cards();
    let mut session = first_turn(&cards, picker_deck(), ["human", "human"], 3);
    let before = session.current();
    assert!(session.apply(&cards, Action::Play { hand: 0 }));
    let record = session.to_record(&cards).expect("the game is recorded");

    let mut resumed = Session::default();
    let resume = Resume {
        source: "test".to_string(),
        step: before + 1,
        humans: Some([true, true]),
        agent: "greedy".to_string(),
    };
    resumed
        .resume_from(&cards, &record, &resume)
        .expect("the record resumes");
    assert!(!resumed.cancel_choice(), "a new seed comes first");
    assert!(resumed.resume(77));
    assert!(resumed.cancel_choice());
    assert_eq!(resumed.current(), before);
    assert_eq!(resumed.seed(), Some(77));
    for action in [
        Action::Play { hand: 0 },
        Action::Choose(Pick::Hand(0)),
        Action::Choose(Pick::Hand(1)),
    ] {
        assert!(resumed.apply(&cards, action), "{action:?}");
    }
    let child = resumed.to_record(&cards).expect("the game is recorded");
    let origin = child.from.expect("the record names its parent").value;
    assert_eq!(
        origin.step as usize, before,
        "the cancelled play is not shared"
    );
}

/// 保存した内容に戻れば、未保存の変更は無い。保存していない手が前にあれば、やめても残る。
#[test]
fn cancelling_back_to_the_saved_moves_leaves_nothing_unsaved() {
    let cards = Arc::new(cards());
    let session = first_turn(&cards, picker_deck(), ["human", "human"], 3);
    let mut game = Match::from_session(cards.clone(), session, AgentKind::Greedy, 3);
    assert!(!game.has_unsaved_changes());
    assert!(game.apply(Action::Play { hand: 0 }));
    assert!(game.apply(Action::Choose(Pick::Hand(0))));
    assert!(game.has_unsaved_changes());
    assert!(game.cancel_choice());
    assert!(!game.has_unsaved_changes());

    let modes = first_turn(&cards, vec![MODES; 40], ["human", "human"], 3);
    let mut choosing = Match::from_session(cards.clone(), modes, AgentKind::Greedy, 3);
    assert!(choosing.apply(Action::Play { hand: 0 }));
    assert!(choosing.apply(Action::Choose(Pick::Mode(1))));
    assert!(choosing.unpick_mode(1));
    assert!(choosing.has_unsaved_changes());
    assert!(choosing.cancel_choice());
    assert!(!choosing.has_unsaved_changes());

    assert!(game.apply(Action::EndTurn));
    assert!(game.apply(Action::EndTurn));
    assert!(game.apply(Action::Play { hand: 0 }));
    assert!(game.cancel_choice());
    assert!(game.has_unsaved_changes());
}
