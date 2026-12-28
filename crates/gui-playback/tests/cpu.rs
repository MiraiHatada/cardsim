//! CPUの手がいつ入るかと、対局が入れ替わったときの扱い。

use std::sync::Arc;

use cardsim_app::{Action, AgentOutcome, Cards, Match};
use cardsim_gui_playback::{Director, PlayState, Wake};

mod common;

use common::{
    FIRST_ONLY, OPEN, director, end_turn, full, match_of, ms, policy, settle, test_cards,
};

/// 人（先攻）がターンを終えた直後で、CPU（後攻）の考えた結果がまだ届いていない。
fn deciding(cards: &Arc<Cards>) -> (Match, Director, AgentOutcome) {
    let mut m = match_of(cards, ["human", "greedy"], 5);
    assert!(m.apply(Action::Mulligan { swap: 0 }));
    let job = m.start_agent().expect("the agent's mulligan");
    assert!(m.receive_agent(job.think()));
    assert!(m.commit_agent());
    let mut director = director(&m, full());
    assert!(end_turn(&mut director, &mut m));
    let outcome = director
        .start_agent(&mut m)
        .expect("the agent's turn")
        .think();
    (m, director, outcome)
}

fn permutations(items: &[char]) -> Vec<Vec<char>> {
    if items.is_empty() {
        return vec![Vec::new()];
    }
    let mut all = Vec::new();
    for (index, &first) in items.iter().enumerate() {
        let mut rest = items.to_vec();
        rest.remove(index);
        for mut tail in permutations(&rest) {
            tail.insert(0, first);
            all.push(tail);
        }
    }
    all
}

/// 結果の到着、間の終わり、停止、過去への移動、復帰、公開範囲の切り替えの順によらず、CPUの手は最後までに1度だけ対局に入る。
#[test]
fn a_cpu_move_goes_in_exactly_once_whatever_happens_first() {
    let cards = test_cards();
    let expected = {
        let (mut m, mut director, outcome) = deciding(&cards);
        let before = m.session().len();
        assert!(director.receive_agent(&mut m, outcome));
        settle(&mut director, &mut m);
        assert!(m.session().len() > before);
        m.session().len()
    };
    for order in permutations(&['r', 'g', 's', 'p', 'l', 'v']) {
        let (mut m, mut director, outcome) = deciding(&cards);
        let before = m.session().len();
        let mut outcome = Some(outcome);
        for event in &order {
            match event {
                'r' => {
                    let outcome = outcome.take().expect("one result");
                    assert!(director.receive_agent(&mut m, outcome), "{order:?}");
                }
                'g' => director.advance(&mut m, ms(5_000)),
                's' => director.pause(&mut m),
                'p' => director.first(&mut m),
                'v' => director.set_visibility(&mut m, FIRST_ONLY),
                _ => director.last(&mut m),
            }
            let len = m.session().len();
            assert!(len == before || len == expected, "{order:?}: {len}");
        }
        director.last(&mut m);
        director.play(&mut m);
        settle(&mut director, &mut m);
        assert_eq!(m.session().len(), expected, "{order:?}");
        assert!(!m.has_agent_move(), "{order:?}");
    }
}

/// 人のマリガンは見える経過が無いが、その後も手と手の間を置いてから、後攻のCPUのマリガンを入れる。
#[test]
fn the_mulligan_of_the_second_agent_waits_the_gap_after_the_humans() {
    let cards = test_cards();
    let mut m = match_of(&cards, ["human", "greedy"], 5);
    let mut director = director(&m, full());
    assert!(director.operate(&mut m, |m| m.apply(Action::Mulligan { swap: 0 })));
    let outcome = director
        .start_agent(&mut m)
        .expect("the agent's mulligan")
        .think();
    let before = m.session().len();
    assert!(director.receive_agent(&mut m, outcome));
    director.advance(&mut m, ms(419));
    assert_eq!(m.session().len(), before, "inside the gap");
    director.advance(&mut m, ms(1));
    assert!(m.session().len() > before);
}

/// やり直し（分岐）の後は、前の手の結果も、続けて流す予約も、新しい対局を動かさない。
#[test]
fn nothing_left_from_before_a_branch_moves_the_new_game() {
    let cards = test_cards();
    let (mut m, mut director, outcome) = deciding(&cards);
    settle(&mut director, &mut m);
    director.first(&mut m);
    director.play(&mut m);
    assert!(director.continuous());
    assert!(director.receive_agent(&mut m, outcome));
    assert!(m.has_agent_move());

    let branch = m.session().current();
    assert!(m.resume(99));
    director.advance(&mut m, ms(60_000));
    assert!(!m.has_agent_move());
    assert!(!director.continuous());
    assert_eq!(m.session().current(), branch);
    assert_eq!(m.session().len(), branch + 1);
    assert_eq!(director.frame().state, PlayState::Still);
}

/// 別の対局（記録の再開など）に替わったら、前の対局のCPUの結果は入らない。
#[test]
fn a_result_of_another_game_is_not_taken() {
    let cards = test_cards();
    let (_, _, outcome) = deciding(&cards);
    let mut other = match_of(&cards, ["human", "greedy"], 6);
    let mut director = director(&other, full());
    let len = other.session().len();
    assert!(!director.receive_agent(&mut other, outcome));
    assert_eq!(other.session().len(), len);
}

/// 公開範囲を変えて静止に戻っても、次の呼び出しで保持していたCPUの手が対局に入る。
#[test]
fn switching_what_is_shown_does_not_leave_a_held_move_unwoken() {
    let cards = test_cards();
    let (mut m, mut director, outcome) = deciding(&cards);
    let before = m.session().len();
    assert!(director.receive_agent(&mut m, outcome));
    assert!(m.has_agent_move(), "held while the turn end plays");
    director.set_visibility(&mut m, FIRST_ONLY);
    assert_ne!(director.wake(&m), Wake::Idle);
    director.advance(&mut m, ms(0));
    assert!(m.session().len() > before);
}

/// CPUの手を適用できるとき、画面に次の呼び出しを求めているかを確かめる。
fn assert_wakes_when_due(director: &Director, m: &Match, what: &str) {
    assert!(
        !(director.may_commit(m) && director.wake(m) == Wake::Idle),
        "{what}: a held move may enter but nothing wakes the screen"
    );
}

const OPERATIONS: usize = 19;

/// まとめ役の操作のうち `index` 番目を実行する。
fn operation(index: usize, director: &mut Director, m: &mut Match) {
    let latest = m.session().len() - 1;
    match index {
        0 => director.advance(m, ms(0)),
        1 => director.advance(m, ms(900)),
        2 => director.advance(m, ms(5_000)),
        3 => director.pause(m),
        4 => director.play(m),
        5 => director.next(m),
        6 => director.previous(m),
        7 => director.first(m),
        8 => director.last(m),
        9 => director.jump(m, latest),
        10 => director.turn_start(m, latest),
        11 => {
            let press = director.press();
            director.double_press(m, press);
        }
        12 => {
            director.set_front(m, false);
            director.set_front(m, true);
        }
        13 => director.set_front(m, false),
        14 => director.set_policy(
            m,
            policy(
                cardsim_gui_playback::Amount::None,
                cardsim_gui_playback::Gap::Normal,
            ),
        ),
        15 => director.set_visibility(m, FIRST_ONLY),
        16 => director.set_visibility(m, OPEN),
        17 => {
            end_turn(director, m);
        }
        _ => {
            director.decide_mulligan(m, cardsim_app::Seat::First);
        }
    }
}

/// CPUの手を保持した状態で任意の操作を2回行っても、適用できる手があれば次の呼び出しを求める。
#[test]
fn no_operation_leaves_a_due_cpu_move_unwoken() {
    let cards = test_cards();
    // CPUの手を受け取る時点：ターン開始の帯を表示中と、最新の盤面に追いついて次の手を待つ間。
    for waited in [0, 900] {
        for first in 0..OPERATIONS {
            for second in 0..OPERATIONS {
                let (mut m, mut director, outcome) = deciding(&cards);
                director.advance(&mut m, ms(waited));
                assert!(director.receive_agent(&mut m, outcome));
                for (turn, op) in [first, second].into_iter().enumerate() {
                    operation(op, &mut director, &mut m);
                    assert_wakes_when_due(
                        &director,
                        &m,
                        &format!("waited {waited}, operations {first} {second}, after {turn}"),
                    );
                }
            }
        }
    }
}
