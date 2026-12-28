//! 操作ごとの移り方。進行中・余韻・静止のそれぞれで、操作がどう働くか。
//!
//! 人どうしの対局でターンを終了する。0.42秒でターン開始の盤面に替わり、0.88秒でカードを引く。
//! 帯は1秒で消え、表の札を引く動きは1.26秒で終わる。手と手の間はカードを引いてから0.42秒。

use std::time::Duration;

use cardsim_app::{Action, Match, MoveList, Seat};
use cardsim_gui_playback::{Amount, Director, DoublePress, Gap, PlayState, Policy, Speed, Wake};

mod common;

use common::{
    OPEN, after_turns, director, end_turn, full, human_match, ms, policy, settle, shot, test_cards,
};

/// 1手前に戻れる状態でターン終了を指した直後（進行中）。
fn playing() -> (Match, Director) {
    let cards = test_cards();
    let (mut m, mut director) = after_turns(&cards, 1);
    assert!(end_turn(&mut director, &mut m));
    assert_eq!(director.frame().state, PlayState::Progress);
    (m, director)
}

/// 盤面が最新になり、数字や帯が残っている（余韻）。
fn lingering() -> (Match, Director) {
    let (mut m, mut director) = playing();
    director.advance(&mut m, ms(900));
    assert_eq!(director.frame().state, PlayState::Afterglow);
    (m, director)
}

fn still() -> (Match, Director) {
    let (mut m, mut director) = playing();
    settle(&mut director, &mut m);
    assert_eq!(director.frame().state, PlayState::Still);
    (m, director)
}

fn len(m: &Match) -> usize {
    m.session().len()
}

/// 表示中の盤面が、対局の `step` の盤面か。
fn shows(director: &Director, m: &Match, step: usize) -> bool {
    Some(director.frame().board.clone()) == m.cards().board_at(m.session(), step, OPEN)
}

/// 手の区切りの終わりの盤面の添字。
fn ends(m: &Match) -> Vec<usize> {
    MoveList::of(m.session(), OPEN)
        .moves()
        .iter()
        .map(|span| span.end)
        .collect()
}

/// カードを押す：進行中は見るだけ、余韻と静止ではふだんどおり指せる。
#[test]
fn a_card_can_only_be_looked_at_while_the_move_plays() {
    let (m, director) = playing();
    assert!(!director.operable(&m));
    let (m, director) = lingering();
    assert!(director.operable(&m));
    let (m, director) = still();
    assert!(director.operable(&m));
}

/// 対局の操作：進行中は受けず、溜めもしない。余韻では残りの動きを消して新しい手を始める。静止では受ける。
#[test]
fn match_operations_wait_until_the_board_has_caught_up() {
    let (mut m, mut director) = playing();
    let before = len(&m);
    assert!(!end_turn(&mut director, &mut m));
    assert!(!director.decide_mulligan(&mut m, Seat::First));
    assert_eq!(len(&m), before);
    settle(&mut director, &mut m);
    assert_eq!(len(&m), before, "nothing was queued");

    let (mut m, mut director) = lingering();
    let before = len(&m);
    assert!(end_turn(&mut director, &mut m));
    assert!(len(&m) > before);
    assert_eq!(director.frame().state, PlayState::Progress);
    // 前の手の残りの動きは無く、新しい手の帯が始まったところ。
    assert!(
        director
            .frame()
            .motions
            .iter()
            .all(|motion| motion.progress == 0.0)
    );

    let (mut m, mut director) = still();
    assert!(end_turn(&mut director, &mut m));
}

/// ダブルクリック：進行中はその手の最後で静止して間も終える。余韻と静止はふつうのクリック。
#[test]
fn a_double_click_skips_only_a_move_that_is_playing() {
    let (mut m, mut director) = playing();
    let first = director.press();
    director.advance(&mut m, ms(100));
    assert_eq!(director.double_press(&mut m, first), DoublePress::Skip);
    assert_eq!(director.frame().state, PlayState::Still);
    assert!(!director.frame().gap_left);
    assert!(shows(&director, &m, len(&m) - 1));

    for (mut m, mut director) in [lingering(), still()] {
        let first = director.press();
        let before = shot(&director, &m);
        assert_eq!(director.double_press(&mut m, first), DoublePress::Normal);
        assert_eq!(shot(&director, &m), before);
    }
}

#[test]
fn a_double_click_does_nothing_when_skipping_is_off() {
    let (mut m, mut director) = playing();
    director.set_policy(
        &mut m,
        Policy {
            skip: false,
            ..full()
        },
    );
    let first = director.press();
    let before = shot(&director, &m);
    assert_eq!(director.double_press(&mut m, first), DoublePress::Normal);
    assert_eq!(shot(&director, &m), before);
}

/// 追いつく境目をまたいだダブルクリックは、どちらの向きでも2回目を捨てる。
#[test]
fn a_double_click_across_the_catching_up_is_ignored() {
    let (mut m, mut director) = playing();
    let first = director.press();
    director.advance(&mut m, ms(900));
    assert_eq!(director.double_press(&mut m, first), DoublePress::Ignore);

    let (mut m, mut director) = still();
    let first = director.press();
    assert!(end_turn(&mut director, &mut m));
    assert_eq!(director.double_press(&mut m, first), DoublePress::Ignore);
    assert_eq!(director.frame().state, PlayState::Progress);
}

/// ›：進行中と余韻は今の手を切り上げて次の手を始めから、静止は次の手を流す。
#[test]
fn next_cuts_the_current_move_and_plays_the_following_one() {
    for wait in [0, 900, 3_000] {
        let cards = test_cards();
        let (mut m, mut director) = after_turns(&cards, 3);
        let ends = ends(&m);
        director.jump(&mut m, ends[ends.len() - 3]);
        director.next(&mut m);
        director.advance(&mut m, ms(wait));
        director.next(&mut m);
        assert_eq!(m.session().current(), ends[ends.len() - 1], "{wait}");
        assert_eq!(director.frame().state, PlayState::Progress, "{wait}");
        assert!(shows(&director, &m, ends[ends.len() - 2]), "{wait}");
        assert!(director.frame().motions.iter().all(|m| m.progress == 0.0));
    }
}

/// 最後の手を見終えたら › と「再生」は押せない。流している途中の最後の手では押せて、› は切り上げる。
#[test]
fn forward_is_disabled_once_the_last_move_has_been_watched() {
    for (mut m, mut director) in [lingering(), still()] {
        assert!(!director.can_forward(&m));
        let before = shot(&director, &m);
        director.next(&mut m);
        director.play(&mut m);
        assert_eq!(shot(&director, &m), before);
    }
    let (mut m, mut director) = playing();
    assert!(director.can_forward(&m));
    director.next(&mut m);
    assert_eq!(director.frame().state, PlayState::Still);
    assert!(shows(&director, &m, len(&m) - 1));
}

/// ‹・最初と最後へ・ログの行：どの状態からも、切り上げてその盤面で静止し、連続再生を終える。
#[test]
fn going_back_or_to_a_row_stops_on_that_board() {
    for state in 0..3 {
        let (mut m, mut director) = [playing, lingering, still][state]();
        let ends = ends(&m);
        let target = ends[ends.len() - 2];
        director.previous(&mut m);
        assert_eq!(director.frame().state, PlayState::Still, "{state}");
        assert!(shows(&director, &m, target), "{state}");
        assert_eq!(director.wake(&m), Wake::Idle);

        director.play(&mut m);
        assert!(director.continuous());
        director.first(&mut m);
        assert!(!director.continuous());
        assert_eq!(director.frame().state, PlayState::Still);
        director.last(&mut m);
        assert!(shows(&director, &m, len(&m) - 1));
        director.jump(&mut m, ends[0]);
        assert_eq!(m.session().current(), ends[0]);
        assert!(shows(&director, &m, ends[0]));
    }
}

/// ログのターンの見出し：切り上げて、ターン開始の盤面で帯を出したまま時計を止める。
#[test]
fn a_turn_heading_stops_the_clock_on_the_start_of_that_turn() {
    for state in 0..3 {
        let (mut m, mut director) = [playing, lingering, still][state]();
        let ends = ends(&m);
        let step = ends[ends.len() - 1];
        director.turn_start(&mut m, step);
        let stopped = shot(&director, &m);
        assert_eq!(stopped.wake, Wake::Idle, "{state}");
        assert!(
            stopped
                .motions
                .iter()
                .any(|motion| format!("{:?}", motion.kind).starts_with("TurnBanner")),
            "{state}"
        );
        director.advance(&mut m, Duration::from_secs(10));
        assert_eq!(shot(&director, &m), stopped, "{state}");
        // › はその手の残りを流し、次の手へは行かない。
        assert!(director.can_forward(&m));
        director.next(&mut m);
        settle(&mut director, &mut m);
        assert_eq!(m.session().current(), step);
        assert!(shows(&director, &m, step));
    }
}

/// ターン開始の指定は、演出の量が「なし」でもその盤面で止まる。
#[test]
fn a_turn_heading_stops_even_without_any_motion() {
    let (mut m, mut director) = still();
    director.set_policy(&mut m, policy(Amount::None, Gap::Normal));
    let ends = ends(&m);
    let step = ends[ends.len() - 1];
    director.turn_start(&mut m, step);
    assert!(!shows(&director, &m, step), "the board at the turn start");
    director.advance(&mut m, Duration::from_secs(10));
    assert!(!shows(&director, &m, step));
    director.next(&mut m);
    settle(&mut director, &mut m);
    assert!(shows(&director, &m, step));
}

/// 「再生」：1手を流している途中なら、そのまま連続再生に替わる。
#[test]
fn play_turns_a_single_move_into_continuous_playback() {
    let cards = test_cards();
    let (mut m, mut director) = after_turns(&cards, 3);
    let ends = ends(&m);
    director.jump(&mut m, ends[ends.len() - 3]);
    director.next(&mut m);
    director.advance(&mut m, ms(100));
    director.play(&mut m);
    assert_eq!(m.session().current(), ends[ends.len() - 2]);
    // 残りの0.78と間の0.42で、次の手が始まる。
    director.advance(&mut m, ms(1_199));
    assert_eq!(m.session().current(), ends[ends.len() - 2]);
    director.advance(&mut m, ms(1));
    assert_eq!(m.session().current(), ends[ends.len() - 1]);
    settle(&mut director, &mut m);
    assert!(!director.continuous(), "it ends after the last move");
    assert!(shows(&director, &m, len(&m) - 1));
}

/// 「再生」：余韻からは間の後に次の手、静止からはすぐ次の手。
#[test]
fn play_waits_for_the_gap_after_a_move_but_starts_at_once_from_a_still_board() {
    let cards = test_cards();
    let (mut m, mut director) = after_turns(&cards, 3);
    let ends = ends(&m);
    let (second, third) = (ends[ends.len() - 2], ends[ends.len() - 1]);
    director.jump(&mut m, ends[ends.len() - 3]);
    director.play(&mut m);
    assert_eq!(m.session().current(), second, "at once from a still board");

    director.pause(&mut m);
    director.jump(&mut m, ends[ends.len() - 3]);
    director.next(&mut m);
    director.advance(&mut m, ms(900));
    assert_eq!(director.frame().state, PlayState::Afterglow);
    director.play(&mut m);
    assert_eq!(m.session().current(), second);
    // 盤面が最新になったのは0.88、間の終わりは1.30。
    director.advance(&mut m, ms(399));
    assert_eq!(m.session().current(), second);
    director.advance(&mut m, ms(1));
    assert_eq!(m.session().current(), third);
}

/// 「再生」：時計が止まっていれば、続きから流す。
#[test]
fn play_resumes_a_stopped_clock() {
    let (mut m, mut director) = playing();
    director.advance(&mut m, ms(100));
    director.play(&mut m);
    director.pause(&mut m);
    let stopped = shot(&director, &m);
    director.play(&mut m);
    assert_eq!(
        shot(&director, &m).motions,
        stopped.motions,
        "not from the start"
    );
    director.advance(&mut m, ms(320));
    assert!(director.frame().board_key.1 > 0, "the banner reached 0.42");
}

/// 「停止」：進行中はその場で時計を止める。
#[test]
fn pause_freezes_a_move_that_is_playing() {
    let (mut m, mut director) = playing();
    director.advance(&mut m, ms(100));
    director.pause(&mut m);
    let stopped = shot(&director, &m);
    assert_eq!(stopped.state, PlayState::Progress);
    assert_eq!(stopped.wake, Wake::Idle);
    director.advance(&mut m, Duration::from_secs(10));
    assert_eq!(shot(&director, &m), stopped);
    // 時計が止まっていても、スキップは効く。
    let first = director.press();
    assert_eq!(director.double_press(&mut m, first), DoublePress::Skip);
    assert_eq!(director.frame().state, PlayState::Still);
}

/// 「停止」：余韻と静止では次の手へ進まない。
#[test]
fn pause_after_the_board_has_caught_up_does_not_go_on() {
    // 連続再生で、帯が残る0.9秒と、動きが消えて間だけが残る1.27秒。
    for (stop_at, state) in [(900, PlayState::Afterglow), (1_270, PlayState::Still)] {
        let cards = test_cards();
        let (mut m, mut director) = after_turns(&cards, 3);
        let ends = ends(&m);
        director.jump(&mut m, ends[ends.len() - 3]);
        director.play(&mut m);
        director.advance(&mut m, ms(stop_at));
        assert_eq!(director.frame().state, state, "{stop_at}");
        director.pause(&mut m);
        assert!(!director.continuous(), "{stop_at}");
        director.advance(&mut m, Duration::from_secs(10));
        assert_eq!(m.session().current(), ends[ends.len() - 2], "{stop_at}");
    }
}

/// 設定を変える：進行中は今のまとまりを前の方針で見せ、次の出来事から新しい方針。
#[test]
fn a_setting_changed_mid_move_applies_from_the_next_event() {
    let (mut m, mut director) = playing();
    director.advance(&mut m, ms(100));
    director.set_policy(&mut m, policy(Amount::Low, Gap::Normal));
    let banner = |director: &Director| {
        director
            .frame()
            .motions
            .iter()
            .find(|motion| format!("{:?}", motion.kind).starts_with("TurnBanner"))
            .map(|motion| motion.progress)
    };
    assert_eq!(banner(&director), Some(0.1), "the banner keeps its second");
    director.advance(&mut m, ms(780));
    // 引くのは0.88から。「控えめ」では詰まる動きを出さない。
    assert!(
        director
            .frame()
            .motions
            .iter()
            .all(|motion| format!("{:?}", motion.kind) != "Slide")
    );
}

#[test]
fn switching_motion_off_stops_the_move_at_once() {
    let (mut m, mut director) = playing();
    director.advance(&mut m, ms(100));
    director.set_policy(&mut m, policy(Amount::None, Gap::Normal));
    assert_eq!(director.frame().state, PlayState::Still);
    assert!(shows(&director, &m, len(&m) - 1));
}

/// 倍速はすぐ効く。
#[test]
fn a_new_speed_applies_at_once() {
    let (mut m, mut director) = playing();
    director.advance(&mut m, ms(100));
    director.set_policy(
        &mut m,
        Policy {
            speed: Speed::Quadruple,
            ..full()
        },
    );
    // 残りの0.78が、4倍速では0.195。
    director.advance(&mut m, ms(194));
    assert_eq!(director.frame().state, PlayState::Progress);
    director.advance(&mut m, ms(1));
    assert_eq!(director.frame().state, PlayState::Afterglow);
}

/// 余韻で変えた倍速もすぐ効き、静止で変えた倍速は次の手に効く。
#[test]
fn a_new_speed_applies_to_what_is_left_and_to_the_next_move() {
    let fast = Policy {
        speed: Speed::Quadruple,
        ..full()
    };
    let (mut m, mut director) = lingering();
    director.set_policy(&mut m, fast);
    // 残りの0.36が、4倍速では0.09。
    director.advance(&mut m, ms(89));
    assert_eq!(director.frame().state, PlayState::Afterglow);
    director.advance(&mut m, ms(1));
    assert_eq!(director.frame().state, PlayState::Still);

    let (mut m, mut director) = still();
    director.set_policy(&mut m, fast);
    assert!(end_turn(&mut director, &mut m));
    // 盤面が最新になる0.88が、4倍速では0.22。
    director.advance(&mut m, ms(219));
    assert!(!director.caught_up(&m));
    director.advance(&mut m, ms(1));
    assert!(director.caught_up(&m));
}

/// 余韻と静止で変えた量と間は、次の手から。
#[test]
fn a_setting_changed_after_the_move_applies_from_the_next_move() {
    for (mut m, mut director) in [lingering(), still()] {
        let before = director.frame().motions.clone();
        director.set_policy(&mut m, policy(Amount::Low, Gap::None));
        assert_eq!(director.frame().motions, before);
        settle(&mut director, &mut m);
        assert!(end_turn(&mut director, &mut m));
        // 「控えめ」では0.88秒の0.6倍にあたる0.528秒で次へ進む。手と手の間は無い。
        director.advance(&mut m, ms(528));
        assert!(director.caught_up(&m));
        assert!(!director.frame().gap_left);
    }
}

/// エクストラPPの有効化と解除は経過の無い手で、解除すると有効化する前の盤面に戻る。
#[test]
fn disarming_the_extra_pp_shows_the_board_from_before_it_was_armed() {
    let cards = test_cards();
    let mut m = human_match(&cards, 5);
    let mut director = director(&m, full());
    assert!(end_turn(&mut director, &mut m));
    settle(&mut director, &mut m);
    let before = director.frame().board.clone();
    assert!(director.operate(&mut m, |m| m.apply(Action::ArmExtraPp)));
    assert_eq!(director.frame().state, PlayState::Still);
    assert_ne!(*director.frame().board, before);
    assert!(director.operate(&mut m, Match::disarm_extra_pp));
    assert_eq!(*director.frame().board, before);
}

/// 連続再生中のスキップは、その手だけを切り上げて次の手へ進む。
#[test]
fn skipping_during_continuous_playback_goes_on_to_the_next_move() {
    let cards = test_cards();
    let (mut m, mut director) = after_turns(&cards, 3);
    let ends = ends(&m);
    director.jump(&mut m, ends[ends.len() - 3]);
    director.play(&mut m);
    let first = director.press();
    assert_eq!(director.double_press(&mut m, first), DoublePress::Skip);
    assert_eq!(m.session().current(), ends[ends.len() - 1]);
    assert_eq!(director.frame().state, PlayState::Progress);
    assert!(director.continuous());
}

/// CPUの席とまとめ役。人の席は先攻。
fn with_cpu() -> (Match, Director) {
    let cards = test_cards();
    let mut m = common::match_of(&cards, ["human", "greedy"], 5);
    assert!(m.apply(Action::Mulligan { swap: 0 }));
    let job = m.start_agent().expect("the agent's mulligan");
    assert!(m.receive_agent(job.think()));
    assert!(m.commit_agent());
    let director = director(&m, full());
    (m, director)
}

fn think(director: &mut Director, m: &mut Match) -> cardsim_app::AgentOutcome {
    director.start_agent(m).expect("the agent's turn").think()
}

/// 進行中に決まったCPUの手は、手と手の間が終わってから対局に入れる。
#[test]
fn a_cpu_move_decided_while_playing_waits_for_the_gap() {
    let (mut m, mut director) = with_cpu();
    assert!(end_turn(&mut director, &mut m));
    let outcome = think(&mut director, &mut m);
    let before = len(&m);
    assert!(director.receive_agent(&mut m, outcome));
    assert!(m.has_agent_move());
    // 相手のターン開始は0.42、引くのは0.88、間の終わりは1.30。
    director.advance(&mut m, ms(900));
    assert_eq!(director.frame().state, PlayState::Afterglow);
    assert_eq!(len(&m), before, "held during the gap");
    director.advance(&mut m, ms(399));
    assert_eq!(len(&m), before);
    director.advance(&mut m, ms(1));
    assert!(len(&m) > before);
    assert!(!m.has_agent_move());
}

/// CPUの手が決まった：盤面が最新になった後でも、間が終わるまで入れない。
#[test]
fn a_cpu_move_decided_during_the_gap_waits_for_its_end() {
    let (mut m, mut director) = with_cpu();
    assert!(end_turn(&mut director, &mut m));
    let outcome = think(&mut director, &mut m);
    let before = len(&m);
    director.advance(&mut m, ms(900));
    assert!(director.receive_agent(&mut m, outcome));
    assert!(!director.may_commit(&m));
    assert_eq!(len(&m), before);
    director.advance(&mut m, ms(400));
    assert!(len(&m) > before);
}

/// CPUの手が決まった：間が終わっていて最新を見ていれば、すぐ入る。過去を見ていれば持ち続ける。
#[test]
fn a_cpu_move_decided_on_a_still_board_goes_in_at_once() {
    let (mut m, mut director) = with_cpu();
    assert!(end_turn(&mut director, &mut m));
    settle(&mut director, &mut m);
    let outcome = think(&mut director, &mut m);
    let before = len(&m);
    assert!(director.receive_agent(&mut m, outcome));
    assert!(len(&m) > before);

    let (mut m, mut director) = with_cpu();
    assert!(end_turn(&mut director, &mut m));
    settle(&mut director, &mut m);
    let outcome = think(&mut director, &mut m);
    let before = len(&m);
    director.first(&mut m);
    assert!(director.receive_agent(&mut m, outcome));
    settle(&mut director, &mut m);
    assert_eq!(len(&m), before);
    director.last(&mut m);
    assert!(len(&m) > before);
}

/// タブか画面が後ろへ回る：時計を止め、前に戻ったら続ける。後ろにいた時間は数えない。
#[test]
fn the_clock_stops_while_the_tab_is_behind() {
    for state in [playing, lingering] {
        let (mut m, mut director) = state();
        let mut expected = shot(&director, &m);
        director.set_front(&mut m, false);
        assert_eq!(director.wake(&m), Wake::Idle);
        director.advance(&mut m, Duration::from_secs(10));
        director.set_front(&mut m, true);
        expected.wake = director.wake(&m);
        assert_eq!(shot(&director, &m), expected);
        assert_ne!(director.wake(&m), Wake::Idle);
    }
    let (mut m, mut director) = still();
    let before = shot(&director, &m);
    director.set_front(&mut m, false);
    director.set_front(&mut m, true);
    assert_eq!(shot(&director, &m), before);
}

/// 後ろから戻っても、利用者の停止とターン開始の停止は残る。
#[test]
fn other_reasons_to_stop_survive_a_trip_to_the_background() {
    let (mut m, mut director) = playing();
    director.pause(&mut m);
    let stopped = shot(&director, &m);
    director.set_front(&mut m, false);
    director.set_front(&mut m, true);
    director.advance(&mut m, Duration::from_secs(10));
    assert_eq!(shot(&director, &m), stopped);

    let (mut m, mut director) = still();
    let step = len(&m) - 1;
    director.turn_start(&mut m, step);
    let stopped = shot(&director, &m);
    director.set_front(&mut m, false);
    director.set_front(&mut m, true);
    director.advance(&mut m, Duration::from_secs(10));
    assert_eq!(shot(&director, &m), stopped);
}

/// 後ろにいる間は、CPUの手を入れない。
#[test]
fn a_cpu_move_does_not_go_in_while_the_tab_is_behind() {
    let (mut m, mut director) = with_cpu();
    assert!(end_turn(&mut director, &mut m));
    settle(&mut director, &mut m);
    let outcome = think(&mut director, &mut m);
    let before = len(&m);
    director.set_front(&mut m, false);
    assert!(director.receive_agent(&mut m, outcome));
    assert!(!director.may_commit(&m));
    assert_eq!(len(&m), before);
    director.set_front(&mut m, true);
    assert!(len(&m) > before);
}

/// 後ろにいる間は、CPUに考えさせない。
#[test]
fn the_cpu_does_not_start_thinking_while_the_tab_is_behind() {
    let (mut m, mut director) = with_cpu();
    assert!(end_turn(&mut director, &mut m));
    director.set_front(&mut m, false);
    assert!(director.start_agent(&mut m).is_none());
    director.set_front(&mut m, true);
    assert!(director.start_agent(&mut m).is_some());
}

/// 演出も間も「なし」なら、指したその場で静止し、連続再生は長さ0の手を並べて最後で止まる。
#[test]
fn moves_of_no_length_are_still_at_once_and_end_at_the_latest_board() {
    let cards = test_cards();
    let mut m = human_match(&cards, 5);
    let mut director = director(&m, policy(Amount::None, Gap::None));
    for _ in 0..6 {
        assert!(end_turn(&mut director, &mut m));
        assert_eq!(director.wake(&m), Wake::Idle);
        assert_eq!(director.frame().state, PlayState::Still);
    }
    director.first(&mut m);
    director.play(&mut m);
    assert_eq!(m.session().current(), len(&m) - 1);
    assert!(!director.continuous());
    assert!(shows(&director, &m, len(&m) - 1));
}
