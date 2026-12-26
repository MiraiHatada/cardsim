//! `find` に固有の振る舞い。手順が見つかるかどうかはリーサルと一掃のテストでも `solve` と照合する。

mod common;

use cardsim_core::effect::Target as EffectTarget;
use cardsim_core::{
    Ability, Action, CardDb, CardDef, CardFilter, CardId, CardKind, Effect, Game, Keywords,
    OptionReveal, Phase, Seat, Tribes, Trigger,
};
use cardsim_solve::{Answer, Goal, Next, NodeId, Plan, Question, solve};

use common::*;

/// (card:90021310)。1コスト。相手のフォロワーかリーダーに1ダメージ。
const GILDED_BLADE: u32 = 90021310;

#[test]
fn a_found_line_reaches_the_goal_with_any_random_values() {
    let db = db();
    for (name, game, shortest) in found_positions(&db) {
        let question = own(&game);
        assert_find_follows(&db, &question, shortest, name);
    }
}

#[test]
fn a_position_that_already_reaches_the_goal_needs_no_step() {
    let db = db();
    let mut game = base_game(&db, 48);
    game.turn = 5;
    let question = own(&game).with_goal(Goal::ClearBoard);
    let found = find_within(&db, &question, 0);
    assert!(plan_of(&found).is_some_and(Plan::is_empty));
    assert_eq!(found.steps, 0);
}

#[test]
fn a_move_dropped_for_an_unseen_card_marks_hidden_branches() {
    let db = db();
    // (card:10031310) で引いた札は中身が見えないので、その札を使う手は合法手から落ちる。
    let mut game = base_game(&db, 7);
    game.turn = 5;
    set_hand(&mut game, Seat::First, &[FORESIGHT]);
    set_deck(&mut game, Seat::First, &[QUICKBLADER, MARAUDER]);
    set_life(&mut game, Seat::Second, 1);
    let question = Question::hand_only(game).expect("a question inside a turn");
    assert_eq!(
        assert_find_gives_up(&db, &question, "the drawn card is unseen"),
        Answer::NoWin {
            hidden_branches: true
        }
    );
}

/// テスト用の0コストのスペル。
const FREE_SPELL: u32 = 999_402;

/// 手札が [`FREE_SPELL`] 1枚だけで勝ち筋の無い局面。スペルの効果は `effect` で指定する。
fn free_spell_position(effect: Effect) -> (CardDb, Game) {
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(FREE_SPELL),
        name: "test".to_string(),
        kind: CardKind::Spell,
        cost: 0,
        abilities: vec![Ability::new(Trigger::Spell, effect)],
        ..Default::default()
    });
    let mut game = base_game(&db, 64);
    game.turn = 5;
    set_hand(&mut game, Seat::First, &[FREE_SPELL]);
    (db, game)
}

#[test]
fn a_line_cut_at_the_length_limit_denies_nothing() {
    // プレイするたびに同じスペルが1枚手札に加わるので、手順の長さが上限に達する。
    let (db, game) = free_spell_position(Effect::AddToHand(CardId::new(FREE_SPELL), 1.into()));
    let found = find_within(&db, &own(&game), FIND_ENOUGH);
    assert_eq!(found.answer, Answer::Unknown { tested: 0 });
    assert!(
        found.steps < FIND_ENOUGH,
        "the length limit ends the search"
    );
}

#[test]
fn a_move_that_needs_an_unseen_card_marks_hidden_branches() {
    // どちらを引くか決めるには、見えない山札の2枚のコストが必要。
    let (db, mut game) = free_spell_position(Effect::DrawHighestCost(CardFilter::ANY));
    set_deck(&mut game, Seat::First, &[QUICKBLADER, MARAUDER]);
    let question = Question::hand_only(game).expect("a question inside a turn");
    assert_eq!(
        assert_find_gives_up(&db, &question, "the deck is unseen"),
        Answer::NoWin {
            hidden_branches: true
        }
    );
}
#[test]
fn an_opponents_secret_choice_marks_hidden_branches() {
    let (db, game) = secret_choice_position();
    assert_eq!(
        assert_find_gives_up(&db, &own(&game), "the opponent's secret choice"),
        Answer::NoWin {
            hidden_branches: true
        }
    );
}

#[test]
fn a_search_without_a_branch_left_out_marks_no_hidden_branch() {
    let db = db();
    let mut game = base_game(&db, 63);
    game.turn = 5;
    set_board(
        &mut game,
        Seat::First,
        &[(FAIRY, 1, 1, Keywords::NONE, 4, Tribes::PIXIE)],
    );
    assert_eq!(
        assert_find_gives_up(&db, &own(&game), "the enemy has too much life"),
        Answer::NoWin {
            hidden_branches: false
        }
    );
}

/// `node` から各節の最初の分岐をたどって得られる行動の並び。
fn first_line(plan: &Plan, node: NodeId) -> Vec<Action> {
    let node = plan.node(node);
    let mut actions = vec![node.action];
    if let Next::Node(next) = node.branches[0].next {
        actions.extend(first_line(plan, next));
    }
    actions
}

#[test]
fn a_different_move_for_each_drawn_card_makes_branches() {
    let db = db();
    // (card:10031310) で引くのは2枚のどちらか。
    // (card:10021110) ならプレイして攻撃し、(card:90021310) なら相手のリーダーを選ぶ。
    let mut game = base_game(&db, 61);
    game.turn = 5;
    set_hand(&mut game, Seat::First, &[FORESIGHT]);
    set_deck(&mut game, Seat::First, &[QUICKBLADER, GILDED_BLADE]);
    set_life(&mut game, Seat::Second, 1);
    let question = own(&game);
    let found = assert_find_follows(&db, &question, 3, "a drawn card");
    let plan = plan_of(&found).expect("checked by the helper");
    let branches = &plan.node(plan.root()).branches;
    assert_eq!(branches.len(), 2);
    let lines: Vec<Vec<Action>> = branches
        .iter()
        .map(|branch| match branch.next {
            Next::Node(next) => first_line(plan, next),
            Next::Win => panic!("drawing alone does not win"),
        })
        .collect();
    assert_ne!(lines[0], lines[1], "each drawn card needs its own moves");
}

/// 無作為に選ぶ2つの効果が同じ1コストのスペル。
const EITHER_WAY: u32 = 999_401;

/// スペルで相手の【守護】を倒さなければ勝てない局面。どちらの効果でも相手のフォロワーすべてに1ダメージを与える。
fn either_way_position() -> (CardDb, Game) {
    let mut db = db();
    let damage = || Effect::Damage(EffectTarget::EnemyFollowers, 1.into());
    db.insert(CardDef {
        id: CardId::new(EITHER_WAY),
        name: "test".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::RandomOptions(OptionReveal::Both, 1, vec![damage(), damage()]),
        )],
        ..Default::default()
    });
    let mut game = base_game(&db, 62);
    game.turn = 5;
    set_hand(&mut game, Seat::First, &[EITHER_WAY]);
    set_board(
        &mut game,
        Seat::First,
        &[(FAIRY, 1, 1, Keywords::NONE, 4, Tribes::PIXIE)],
    );
    set_board(
        &mut game,
        Seat::Second,
        &[(WHITE_FOX, 1, 1, Keywords::WARD, 0, Tribes::NONE)],
    );
    set_life(&mut game, Seat::Second, 1);
    (db, game)
}

#[test]
fn two_random_values_that_reach_the_same_position_count_as_reached() {
    let (db, game) = either_way_position();
    let question = own(&game);
    // 先に攻撃すると(card:10061120) と相打ちになり、攻撃するフォロワーが残らない。
    // 勝つにはスペルで倒してから(card:90011110) で攻撃する必要がある。
    let solution = solve(&db, &question, |_| true);
    assert!(matches!(solution.answer, Answer::Found(ref plan) if plan.length() == 2));
    let found = assert_find_follows(&db, &question, 2, "either way");
    let plan = plan_of(&found).expect("checked by the helper");
    let branches = &plan.node(plan.root()).branches;
    assert_eq!(branches.len(), 2);
    // どちらの値でも同じ局面に到達するので、両方の分岐が次の節を共有する。
    assert_eq!(branches[0].next, branches[1].next);
}

#[test]
fn the_answer_does_not_depend_on_hidden_cards() {
    let db = db();
    let mut found = 0;
    let mut compared = 0;
    for seed in 0..8u64 {
        for game in simulate(&db, 100 + seed) {
            let game = reduce(game);
            let (Phase::Main(seat) | Phase::Choosing(seat)) = game.phase else {
                continue;
            };
            let mut others = game.clone();
            replace_hidden_cards(&mut others, seat);
            let mut deck_too = others.clone();
            replace_own_deck(&mut deck_too, seat);
            let pairs = [
                (own(&game), own(&others)),
                (
                    Question::hand_only(game.clone()).expect("a question inside a turn"),
                    Question::hand_only(deck_too).expect("a question inside a turn"),
                ),
            ];
            for (question, replaced) in pairs {
                for goal in [Goal::Lethal, Goal::ClearBoard] {
                    let question = question.clone().with_goal(goal);
                    let replaced = replaced.clone().with_goal(goal);
                    let answer = find_within(&db, &question, FIND_ENOUGH);
                    assert_eq!(
                        answer,
                        find_within(&db, &replaced, FIND_ENOUGH),
                        "seed {seed}, turn {}, seat {seat:?}, {goal:?}",
                        game.turn
                    );
                    found += usize::from(plan_of(&answer).is_some_and(|plan| !plan.is_empty()));
                    compared += 1;
                }
            }
        }
    }
    // 空でない手順が見つかった局面も比較に含める。
    assert!(found >= 8, "too few found positions: {found}");
    assert!(compared >= 320, "too few compared positions: {compared}");
}
