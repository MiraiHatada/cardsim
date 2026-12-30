//! 時間の分け方と、途中の設定の変更。

use cardsim_app::{
    AgentKind, AttackTarget, CardId, Declaration, InstanceId, Match, MomentEvent, Seat, StageKind,
};
use cardsim_gui_playback::{Amount, Anchor, Gap, MotionKind, Playback, Policy, Speed};

mod common;

use common::{
    base_board, declared, finished_game, full, moment, ms, policy, replay, shot, staged, test_cards,
};

/// 同じ時間を1度に渡しても、1ミリ秒ずつに分けて渡しても、同じ位置・余韻・間・次の手になる。
#[test]
fn a_second_at_once_is_the_same_as_a_thousand_milliseconds() {
    let cards = test_cards();
    let session = common::finished_session(&cards, 3);
    for speed in [Speed::Quarter, Speed::One, Speed::Double, Speed::Quadruple] {
        let mut whole = Match::from_session(cards.clone(), session.clone(), AgentKind::Greedy, 3);
        let mut split = Match::from_session(cards.clone(), session.clone(), AgentKind::Greedy, 3);
        let watch = |m: &mut cardsim_app::Match| {
            let mut director = common::director(m, Policy { speed, ..full() });
            director.first(m);
            director.play(m);
            director
        };
        let mut a = watch(&mut whole);
        let mut b = watch(&mut split);
        for second in 0..60 {
            a.advance(&mut whole, ms(1_000));
            for _ in 0..1_000 {
                b.advance(&mut split, ms(1));
            }
            assert_eq!(
                shot(&a, &whole),
                shot(&b, &split),
                "{speed:?} after {second}"
            );
            assert_eq!(
                whole.session().current(),
                split.session().current(),
                "{speed:?} after {second}"
            );
        }
        assert!(whole.session().current() > 5, "several moves passed");
    }
}

/// 予告と本編があり、戦闘ダメージを同時に見せる手。動きの種類と対象の組は重複しない。
fn long_move() -> cardsim_app::ReplayMove {
    let board = common::with_field(base_board(), Seat::First, &[1, 2]);
    let fired = MomentEvent::AbilityFired {
        seat: Seat::First,
        source: Some(InstanceId(2)),
        card: CardId::new(1),
    };
    let unit_damage = |unit| MomentEvent::UnitDamaged {
        unit: InstanceId(unit),
        amount: 1,
    };
    let moments = vec![
        moment(
            MomentEvent::Attacked {
                attacker: InstanceId(1),
                target: AttackTarget::Unit(InstanceId(9)),
            },
            &board,
        ),
        moment(fired, &board),
        moment(
            MomentEvent::LeaderDamaged {
                seat: Seat::Second,
                amount: 1,
            },
            &board,
        ),
        staged(unit_damage(9), StageKind::Combat, true, &board),
        staged(unit_damage(1), StageKind::Combat, false, &board),
        moment(
            MomentEvent::Destroyed {
                seat: Seat::Second,
                unit: InstanceId(9),
                card: CardId::new(1),
            },
            &board,
        ),
        moment(MomentEvent::TurnStarted { seat: Seat::Second }, &board),
    ];
    declared(
        replay(&board, moments),
        Declaration::Attack {
            seat: Seat::First,
            attacker: InstanceId(1),
            target: AttackTarget::Unit(InstanceId(9)),
        },
    )
}

/// 再生中に表示した盤面の番号と、各動きが表示された区間の数。
fn watch(mut playback: Playback, change: Option<(u64, Policy)>) -> (Vec<usize>, Vec<usize>) {
    let mut numbers = Vec::new();
    // 動きの種類と対象ごとに、出ていた区間の数と、直前の回に出ていたか。
    let mut runs: Vec<((MotionKind, Anchor), (usize, bool))> = Vec::new();
    let until = change.map_or(0, |(at, _)| at);
    for time in 0..20_000 {
        if let Some((at, policy)) = change
            && at == time
        {
            playback.set_policy(policy);
        }
        if numbers.last() != Some(&playback.board_number()) {
            numbers.push(playback.board_number());
        }
        let shown: Vec<(MotionKind, Anchor)> = playback
            .motions()
            .iter()
            .filter(|motion| motion.kind != MotionKind::Slide)
            .map(|motion| (motion.kind, motion.target))
            .collect();
        for (name, run) in &mut runs {
            run.1 = run.1 && shown.contains(name);
        }
        for name in shown {
            let index = runs
                .iter()
                .position(|(known, _)| *known == name)
                .unwrap_or_else(|| {
                    runs.push((name, (0, false)));
                    runs.len() - 1
                });
            let run = &mut runs[index].1;
            if !run.1 {
                run.0 += 1;
                run.1 = true;
            }
        }
        // 動きと手の間の待ち時間が終わっても、予定した設定変更までは再生を進める。
        if playback.motions_done() && playback.gap_over() && time >= until {
            break;
        }
        playback.advance(ms(1));
    }
    (numbers, runs.into_iter().map(|(_, run)| run.0).collect())
}

/// 再生速度・演出の量・間を変えても、同じ動きを2度見せずに手の終わりの盤面まで進む。
#[test]
fn changing_a_setting_at_any_time_never_shows_an_event_twice() {
    let move_ = long_move();
    let end = move_.moments.len() + 1;
    let policies = [
        policy(Amount::Low, Gap::Normal),
        policy(Amount::None, Gap::Normal),
        policy(Amount::Full, Gap::None),
        policy(Amount::Full, Gap::Long),
        Policy {
            speed: Speed::Quadruple,
            ..full()
        },
    ];
    // 設定を変えなければ、予告は0.82秒まで。手と手の間が3.54秒で終わり、帯が3.70秒で消える。
    for at in (0..6_000).step_by(97) {
        for new in policies {
            let playback = Playback::new(move_.clone(), full(), 0);
            let (numbers, runs) = watch(playback, Some((at, new)));
            assert!(
                numbers.windows(2).all(|pair| pair[0] < pair[1]),
                "{at} {new:?}: {numbers:?}"
            );
            let last = numbers.last().copied();
            assert!(
                last == Some(end) || last == Some(end - 1),
                "{at} {new:?}: {numbers:?}"
            );
            assert!(runs.iter().all(|&run| run == 1), "{at} {new:?}");
        }
    }
}

/// 時計を止めている間に設定を替えても、再開してから同じ出来事を2度出さない。
#[test]
fn a_setting_changed_while_stopped_does_not_replay_events() {
    let cards = test_cards();
    let mut m = finished_game(&cards, 3);
    let mut director = common::director(&m, full());
    director.first(&mut m);
    director.play(&mut m);
    director.advance(&mut m, ms(2_000));
    director.pause(&mut m);
    let position = m.session().current();
    assert!(position > 0, "the clock moved before it was stopped");
    assert!(
        position < m.session().len() - 1,
        "the game has not ended when it is stopped"
    );
    let key = director.frame().board_key;
    director.set_policy(&mut m, policy(Amount::Low, Gap::Long));
    assert_eq!(m.session().current(), position);
    assert_eq!(director.frame().board_key, key);
    director.play(&mut m);
    assert_eq!(director.frame().board_key, key);
    common::settle(&mut director, &mut m);
    assert_eq!(m.session().current(), m.session().len() - 1);
}
