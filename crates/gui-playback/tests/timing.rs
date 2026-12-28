//! 出来事の長さ、盤面を替える時、まとめ方。期待値は出来事ごとの秒数を手で足した数（ミリ秒）。

use cardsim_app::{
    AttackTarget, CardId, Declaration, InstanceId, MomentEvent, Outcome, PhaseView, Seat,
    StageKind, StatsChange,
};
use cardsim_gui_playback::{Amount, Anchor, Gap, MotionKind, Playback, Speed, Wake};

mod common;

use common::{
    at, base_board, declared, face_down, full, input, kinds, moment, ms, policy, replay, run,
    staged, with_card, with_crest, with_field,
};

const SPELL: CardId = CardId::new(403);

fn damage(seat: Seat) -> MomentEvent {
    MomentEvent::LeaderDamaged { seat, amount: 1 }
}

fn unit_damage(unit: u32, amount: i32) -> MomentEvent {
    MomentEvent::UnitDamaged {
        unit: InstanceId(unit),
        amount,
    }
}

fn destroyed(unit: u32) -> MomentEvent {
    MomentEvent::Destroyed {
        seat: Seat::First,
        unit: InstanceId(unit),
        card: CardId::new(1),
    }
}

/// ターン開始の帯が出てから0.42秒で盤面が替わり、0.88秒でカードを引く。
/// 引く動きは0.38秒続き、手と手の間は引いた時点から0.42秒。
#[test]
fn a_turn_banner_changes_the_board_midway_and_holds_back_the_next_event() {
    let start = base_board();
    let drawn = with_card(start.clone(), Seat::First, SPELL);
    let replay = replay(
        &start,
        vec![
            moment(MomentEvent::TurnStarted { seat: Seat::First }, &start),
            moment(
                MomentEvent::Drawn {
                    seat: Seat::First,
                    card: Some(SPELL),
                },
                &drawn,
            ),
        ],
    );
    let run = run(Playback::new(replay, full(), 0));
    assert_eq!(run.boards, [(0, 0), (420, 1), (880, 2)]);
    assert_eq!((run.caught, run.gap, run.motions), (880, 1300, 1260));
}

/// 倒れる、消える、捨てるなどは、まとまりの途中で盤面を替える。
#[test]
fn leaving_cards_stay_on_the_board_until_their_motion_is_partway() {
    let board = base_board();
    let events = [
        destroyed(1),
        MomentEvent::Banished {
            seat: Seat::First,
            unit: InstanceId(2),
            card: CardId::new(1),
        },
        MomentEvent::Discarded {
            seat: Seat::First,
            card: None,
        },
        MomentEvent::CrestLost {
            seat: Seat::First,
            card: CardId::new(903),
        },
        MomentEvent::Evolved {
            unit: InstanceId(3),
            super_evolve: false,
        },
        MomentEvent::Transformed {
            from: InstanceId(4),
            to: InstanceId(5),
            card: CardId::new(1),
        },
        damage(Seat::First),
    ];
    let moments = events.iter().map(|&event| moment(event, &board)).collect();
    let run = run(Playback::new(replay(&board, moments), full(), 0));
    // 始まりからの時刻は、前のまとまりの「次へ」を足して、盤面を替える時を足した数。
    assert_eq!(
        run.boards,
        [
            (0, 0),
            (340, 1),
            (1060, 2),
            (1600, 3),
            (2000, 4),
            (2440, 5),
            (2700, 6),
            (3000, 7),
        ]
    );
}

/// カードを引く動きと手札に加える動きは0.14秒間隔。最後の1枚を引いた後は0.26秒、加えた後は0.18秒待つ。
#[test]
fn consecutive_cards_into_the_hand_follow_closely_and_pause_after_the_last_one() {
    let board = base_board();
    let drawn = MomentEvent::Drawn {
        seat: Seat::First,
        card: None,
    };
    let added = MomentEvent::AddedToHand {
        seat: Seat::First,
        card: None,
    };
    let boards = |events: &[MomentEvent]| {
        let moments = events.iter().map(|&event| moment(event, &board)).collect();
        run(Playback::new(replay(&board, moments), full(), 0)).boards
    };
    assert_eq!(
        boards(&[drawn, drawn, drawn, damage(Seat::First)]),
        [(0, 1), (140, 2), (280, 3), (680, 4)]
    );
    assert_eq!(
        boards(&[added, added, damage(Seat::First)]),
        [(0, 1), (140, 2), (460, 3)]
    );
}

/// 相手の手札に引く札は、裏のまま長めに動かして左端に入れる。自分の札は右端に入れる。
#[test]
fn a_drawn_card_goes_to_the_left_end_of_a_hidden_hand() {
    let start = base_board();
    let drawn = with_card(start.clone(), Seat::Second, SPELL);
    let event = MomentEvent::Drawn {
        seat: Seat::Second,
        card: None,
    };
    let slot = |visibility: cardsim_app::Visibility, board: &cardsim_app::BoardView| {
        let mut replay = replay(&start, vec![moment(event, board)]);
        replay.visibility = visibility;
        let playback = Playback::new(replay, full(), 0);
        let motion = playback
            .motions()
            .into_iter()
            .find(|motion| matches!(motion.kind, MotionKind::Draw { .. }))
            .expect("a draw is shown");
        (motion.target, run(playback).motions)
    };
    let last = drawn.seats[1].hand_len - 1;
    assert_eq!(
        slot(common::OPEN, &drawn),
        (
            Anchor::Hand {
                seat: Seat::Second,
                slot: last,
            },
            380
        )
    );
    assert_eq!(
        slot(common::FIRST_ONLY, &face_down(drawn.clone(), Seat::Second)),
        (
            Anchor::Hand {
                seat: Seat::Second,
                slot: 0,
            },
            460
        )
    );
}

/// 「一緒」の出来事は、同じ種類が続き、同じ個体が2度出ない間をまとめる。
#[test]
fn unmarked_events_of_one_kind_are_shown_together_until_something_else_comes() {
    let board = base_board();
    let boards = |events: &[MomentEvent]| {
        let moments = events.iter().map(|&event| moment(event, &board)).collect();
        run(Playback::new(replay(&board, moments), full(), 0)).boards
    };
    // 2体の破壊は1まとまりで、0.34で替わる。
    assert_eq!(boards(&[destroyed(1), destroyed(2)]), [(0, 0), (340, 2)]);
    // 同じ個体の能力値の変化は分ける。0.42の後に2つ目。
    let buff = |unit| MomentEvent::StatsChanged {
        unit: InstanceId(unit),
        change: StatsChange::Added {
            atk: 1,
            life: 1,
            until: None,
        },
    };
    assert_eq!(boards(&[buff(1), buff(2)]), [(0, 2)]);
    assert_eq!(boards(&[buff(1), buff(1)]), [(0, 1), (420, 2)]);
    // 能力の終わりを挟むと分ける。
    let ended = MomentEvent::AbilityEnded {
        seat: Seat::First,
        card: SPELL,
    };
    assert_eq!(boards(&[unit_damage(1, 1), unit_damage(2, 1)]), [(0, 2)]);
    assert_eq!(
        boards(&[unit_damage(1, 1), ended, unit_damage(2, 1)]),
        [(0, 1), (420, 3)]
    );
    // 種類の違うものは分ける。
    let healed = MomentEvent::LeaderHealed {
        seat: Seat::First,
        amount: 1,
    };
    assert_eq!(boards(&[damage(Seat::First), healed]), [(0, 1), (420, 2)]);
    // まとめないもの（出た順に意味がある）。
    let entered = |unit| MomentEvent::Entered {
        seat: Seat::First,
        unit: InstanceId(unit),
        card: CardId::new(1),
    };
    assert_eq!(boards(&[entered(1), entered(2)]), [(0, 1), (320, 2)]);
}

/// 同時の印が付いた経過は `first` が偽の間を1つにし、種類が混ざれば長い方に合わせる。
#[test]
fn marked_events_are_one_group_as_long_as_the_longest_member() {
    let board = base_board();
    let banished = MomentEvent::Banished {
        seat: Seat::First,
        unit: InstanceId(2),
        card: CardId::new(1),
    };
    let together = vec![
        staged(destroyed(1), StageKind::Leave, true, &board),
        staged(banished, StageKind::Leave, false, &board),
        moment(damage(Seat::First), &board),
    ];
    assert_eq!(
        run(Playback::new(replay(&board, together), full(), 0)).boards,
        [(0, 0), (560, 2), (720, 3)]
    );
    let apart = vec![
        staged(destroyed(1), StageKind::Leave, true, &board),
        staged(banished, StageKind::Leave, true, &board),
    ];
    assert_eq!(
        run(Playback::new(replay(&board, apart), full(), 0)).boards,
        [(0, 0), (340, 1), (1060, 2)]
    );
}

/// 場のフォロワー全部（2体以上）への同時のダメージは、先に線を走らせて0.09で盤面を替える。
/// 【バリア】で防いだ0ダメージも、及んだ数に入れる。
#[test]
fn a_line_sweeps_the_field_when_every_follower_is_damaged() {
    let board = with_field(base_board(), Seat::First, &[1, 2]);
    let play = |events: &[(MomentEvent, bool)], start: &cardsim_app::BoardView| {
        let mut moments: Vec<_> = events
            .iter()
            .map(|&(event, first)| staged(event, StageKind::Damage, first, &board))
            .collect();
        moments.push(moment(damage(Seat::First), &board));
        Playback::new(replay(start, moments), full(), 0)
    };
    let barrier = play(
        &[(unit_damage(1, 2), true), (unit_damage(2, 0), false)],
        &board,
    );
    assert!(kinds(&barrier).contains("Sweep"));
    assert!(!kinds(&barrier).contains("Number"), "the line comes first");
    assert!(kinds(&at(barrier.clone(), 90)).contains("Number"));
    assert_eq!(run(barrier).boards, [(0, 0), (90, 2), (510, 3)]);

    let one_of_two = play(&[(unit_damage(1, 2), true)], &board);
    assert!(!kinds(&one_of_two).contains("Sweep"));
    assert_eq!(run(one_of_two).boards, [(0, 1), (420, 2)]);

    let single = with_field(base_board(), Seat::First, &[1]);
    let only_one = play(&[(unit_damage(1, 2), true)], &single);
    assert!(
        !kinds(&only_one).contains("Sweep"),
        "one follower is not a field"
    );
}

/// プレイした札がそのまま場に出るなら手札から場への1つの動きにまとめる。
/// 場に出ない札は中央に0.80秒（人が今出した手は0.70秒）見せて左へ送る。「控えめ」では直接左に出し、0.6倍の時間で次へ進む。
#[test]
fn a_played_card_moves_to_the_field_or_is_shown_in_the_middle_then_left() {
    let board = base_board();
    let played = MomentEvent::Played {
        seat: Seat::First,
        card: SPELL,
    };
    let entered = MomentEvent::Entered {
        seat: Seat::First,
        unit: InstanceId(1),
        card: SPELL,
    };
    let field = vec![
        moment(played, &board),
        moment(entered, &board),
        moment(damage(Seat::First), &board),
    ];
    let summon = Playback::new(replay(&board, field), full(), 0);
    assert!(kinds(&summon).contains("Summon"));
    assert_eq!(run(summon).boards, [(0, 2), (440, 3)]);

    let spell = vec![moment(played, &board), moment(damage(Seat::First), &board)];
    let cast = Playback::new(replay(&board, spell.clone()), full(), 0);
    assert!(kinds(&cast).contains("Cast"));
    let left = at(cast.clone(), 800);
    assert!(kinds(&left).contains("Source"));
    assert!(!kinds(&left).contains("Cast"));
    assert_eq!(run(cast).boards, [(0, 1), (800, 2)]);

    let own = Playback::new(input(replay(&board, spell.clone())), full(), 0);
    assert_eq!(run(own).boards, [(0, 1), (700, 2)]);

    let low = policy(Amount::Low, Gap::Normal);
    let quiet = Playback::new(replay(&board, spell.clone()), low, 0);
    assert!(kinds(&quiet).contains("Source"));
    assert!(!kinds(&quiet).contains("Cast"));
    assert_eq!(run(quiet).boards, [(0, 1), (480, 2)]);
    let quiet = Playback::new(input(replay(&board, spell)), low, 0);
    assert_eq!(run(quiet).boards, [(0, 1), (420, 2)]);
}

/// 左の札は、能力の終わりと最後の結果の0.17秒後に下がる。
#[test]
fn the_card_on_the_left_drops_shortly_after_the_last_result() {
    let board = base_board();
    let moments = vec![
        moment(
            MomentEvent::Played {
                seat: Seat::First,
                card: SPELL,
            },
            &board,
        ),
        moment(damage(Seat::Second), &board),
        moment(
            MomentEvent::AbilityEnded {
                seat: Seat::First,
                card: SPELL,
            },
            &board,
        ),
    ];
    let playback = Playback::new(replay(&board, moments), full(), 0);
    // ダメージは0.80で、そこから0.17秒で札が下がる。
    assert!(kinds(&at(playback.clone(), 969)).contains("Source"));
    assert!(!kinds(&at(playback, 970)).contains("Source"));
}

/// 1手の中で働いた能力のn個目から後は0.82の(n−1)乗、0.6より短くしない。数字の長さは変えない。
#[test]
fn a_chain_of_abilities_speeds_up_down_to_six_tenths() {
    let board = with_field(base_board(), Seat::First, &[1]);
    let fired = MomentEvent::AbilityFired {
        seat: Seat::First,
        source: Some(InstanceId(1)),
        card: CardId::new(1),
    };
    let moments: Vec<_> = (0..10)
        .map(|index| {
            let event = if index % 2 == 0 {
                fired
            } else {
                damage(Seat::Second)
            };
            moment(event, &board)
        })
        .collect();
    let playback = Playback::new(replay(&board, moments), full(), 0);
    // 能力の「次へ」0.34とダメージの0.42に、順に1.0、0.82、0.6724、0.6、0.6を掛けて足した数。
    assert_eq!(
        run(playback.clone()).boards,
        [
            (0, 1),
            (340, 2),
            (760, 3),
            (1039, 4),
            (1384, 5),
            (1612, 6),
            (1895, 7),
            (2099, 8),
            (2351, 9),
            (2555, 10),
        ]
    );
    // 5個目の能力の後のダメージの数字も、0.65秒残る。
    let last = at(playback, 2555);
    let number = |playback: &Playback| {
        playback
            .motions()
            .iter()
            .filter(|motion| matches!(motion.kind, MotionKind::Number { .. }))
            .count()
    };
    assert_eq!(number(&last), 2, "the fourth and the fifth");
    assert_eq!(number(&at(last.clone(), 649)), 1);
    assert_eq!(number(&at(last, 650)), 0);
}

/// 「控えめ」は0.6倍、数字は0.8倍。残った札が詰まる動きは出さない。「なし」は終わりの盤面にする。
#[test]
fn a_reduced_amount_is_shorter_and_none_shows_the_end_at_once() {
    let start = with_field(base_board(), Seat::First, &[1]);
    let after = with_field(base_board(), Seat::First, &[]);
    let moments = vec![
        moment(destroyed(1), &after),
        moment(damage(Seat::Second), &after),
    ];
    let play = |amount, gap| Playback::new(replay(&start, moments.clone()), policy(amount, gap), 0);
    let full = play(Amount::Full, Gap::Normal);
    assert!(kinds(&at(full.clone(), 340)).contains("Slide"));
    let got = run(full);
    assert_eq!(got.boards, [(0, 0), (340, 1), (500, 2)]);
    assert_eq!((got.caught, got.gap, got.motions), (500, 920, 1150));

    let low = play(Amount::Low, Gap::Normal);
    assert!(!kinds(&at(low.clone(), 204)).contains("Slide"));
    let got = run(low);
    assert_eq!(got.boards, [(0, 0), (204, 1), (300, 2)]);
    assert_eq!((got.caught, got.gap, got.motions), (300, 720, 820));

    for (gap, end) in [
        (Gap::None, 0),
        (Gap::Short, 210),
        (Gap::Normal, 420),
        (Gap::Long, 714),
    ] {
        let got = run(play(Amount::None, gap));
        assert_eq!(got.boards, [(0, 3)], "{gap:?}");
        assert_eq!((got.caught, got.gap, got.motions), (0, end, 0), "{gap:?}");
    }
}

/// 経過の無い手（エクストラPPの有効化など）は、間も置かずに終わりの盤面で静止になる。
#[test]
fn a_move_without_events_is_still_at_once() {
    let start = base_board();
    let mut armed = replay(&start, Vec::new());
    armed.end.seats[1].pp += 1;
    let playback = Playback::new(armed, full(), 0);
    assert!(playback.gap_over());
    assert_eq!(playback.wake(), Wake::Idle);
    assert_eq!(playback.board_number(), 1);
}

/// 数字が残る間は毎フレーム、間だけが残れば残りの秒数、終われば起こさない。
#[test]
fn the_wake_tells_whether_the_screen_has_to_draw_again() {
    let board = base_board();
    let moments = vec![moment(damage(Seat::First), &board)];
    let playback = Playback::new(replay(&board, moments), policy(Amount::Full, Gap::Long), 0);
    // ダメージの数字は0.65、間は0.714。
    assert_eq!(at(playback.clone(), 649).wake(), Wake::EveryFrame);
    assert_eq!(at(playback.clone(), 650).wake(), Wake::After(ms(64)));
    assert_eq!(at(playback.clone(), 714).wake(), Wake::Idle);
    // 2倍速では、実際に待つ時間が半分になる。
    let mut fast = playback;
    fast.set_policy(cardsim_gui_playback::Policy {
        speed: Speed::Double,
        ..policy(Amount::Full, Gap::Long)
    });
    fast.advance(ms(325));
    assert_eq!(fast.wake(), Wake::After(ms(32)));
}

fn attack(target: u32) -> Declaration {
    Declaration::Attack {
        seat: Seat::First,
        attacker: InstanceId(1),
        target: AttackTarget::Unit(InstanceId(target)),
    }
}

fn attacked(target: u32) -> MomentEvent {
    MomentEvent::Attacked {
        attacker: InstanceId(1),
        target: AttackTarget::Unit(InstanceId(target)),
    }
}

/// 攻撃は予告の0.82の後、ぶつかる動きを出して0.20でダメージを重ねる。
#[test]
fn an_attack_lunges_and_the_damage_lands_when_it_hits() {
    let board = base_board();
    let moments = vec![
        moment(attacked(9), &board),
        staged(unit_damage(9, 1), StageKind::Combat, true, &board),
        staged(unit_damage(1, 1), StageKind::Combat, false, &board),
    ];
    let move_ = declared(replay(&board, moments), attack(9));
    let playback = Playback::new(move_, full(), 0);
    let stance = playback.stance().expect("the preview");
    assert_eq!(
        stance.arc,
        Some((Anchor::Unit(InstanceId(1)), Anchor::Unit(InstanceId(9))))
    );
    assert_eq!(stance.glow, [Anchor::Unit(InstanceId(9))]);
    assert_eq!(
        at(playback.clone(), 410).stance().map(|s| s.progress),
        Some(0.5)
    );
    assert!(at(playback.clone(), 819).stance().is_some());
    assert!(at(playback.clone(), 820).stance().is_none());
    assert!(!kinds(&at(playback.clone(), 819)).contains("Lunge"));
    let hit = at(playback.clone(), 820);
    assert!(kinds(&hit).contains("Lunge"));
    assert!(!kinds(&hit).contains("Number"));
    assert!(kinds(&at(playback.clone(), 1020)).contains("Burst"));
    assert!(kinds(&at(playback.clone(), 1020)).contains("Number"));
    let got = run(playback);
    assert_eq!(got.boards, [(0, 0), (820, 1), (1020, 3)]);
    assert_eq!((got.caught, got.gap), (1020, 1440));
}

/// 戦闘の前に相手がいなくなれば、ぶつかる動きは出さず、手の終わりで構えを消す。
#[test]
fn an_attack_on_a_vanished_target_does_not_lunge() {
    let board = base_board();
    let fired = MomentEvent::AbilityFired {
        seat: Seat::First,
        source: Some(InstanceId(1)),
        card: CardId::new(1),
    };
    let moments = vec![
        moment(attacked(9), &board),
        moment(fired, &board),
        moment(destroyed(9), &board),
    ];
    let move_ = declared(replay(&board, moments), attack(9));
    let playback = Playback::new(move_, full(), 0);
    for time in (0..4_000).step_by(10) {
        assert!(
            !kinds(&at(playback.clone(), time)).contains("Lunge"),
            "{time}"
        );
    }
    // 予告0.82、能力の「次へ」0.34、破壊で盤面が替わる0.34。構えはそこで消える。
    assert!(at(playback.clone(), 1499).stance().is_some());
    assert!(at(playback.clone(), 1500).stance().is_none());
    assert_eq!(run(playback).caught, 1500);
}

/// 能力のダメージを挟む攻撃は、能力の間は構えたまま、戦闘の始まりでだけぶつかる。
#[test]
fn ability_damage_in_the_middle_of_an_attack_keeps_the_stance_until_combat() {
    let board = base_board();
    let fired = MomentEvent::AbilityFired {
        seat: Seat::First,
        source: None,
        card: SPELL,
    };
    let ended = MomentEvent::AbilityEnded {
        seat: Seat::First,
        card: SPELL,
    };
    let moments = vec![
        moment(attacked(9), &board),
        moment(fired, &board),
        moment(damage(Seat::Second), &board),
        moment(ended, &board),
        staged(unit_damage(9, 1), StageKind::Combat, true, &board),
        staged(unit_damage(1, 1), StageKind::Combat, false, &board),
    ];
    let move_ = input(declared(replay(&board, moments), attack(9)));
    let playback = Playback::new(move_, full(), 0);
    assert!(at(playback.clone(), 759).stance().is_some());
    assert!(at(playback.clone(), 760).stance().is_none());
    assert!(!kinds(&at(playback.clone(), 340)).contains("Lunge"));
    assert!(kinds(&at(playback.clone(), 760)).contains("Lunge"));
    assert_eq!(run(playback).boards, [(0, 2), (340, 3), (760, 4), (960, 6)]);
}

/// 予告の長さは攻撃と進化が0.82秒、札を持ち上げるだけなら0.45秒。これに「間」の倍率を掛ける。
/// 「控えめ」でも縮めず、「なし」と人が今入力した手では出さない。
#[test]
fn a_move_is_announced_before_it_happens_except_when_the_player_just_made_it() {
    let board = base_board();
    let moments = vec![moment(damage(Seat::Second), &board)];
    let first_change = |declaration, amount, gap, own: bool| {
        let mut move_ = declared(replay(&board, moments.clone()), declaration);
        if own {
            move_ = input(move_);
        }
        let playback = Playback::new(move_, policy(amount, gap), 0);
        (0..3_000)
            .find(|&time| {
                let playback = at(playback.clone(), time);
                playback.board_number() > 0
            })
            .expect("the board changes")
    };
    let act = Declaration::Act {
        seat: Seat::First,
        unit: InstanceId(1),
    };
    let evolve = Declaration::Evolve {
        seat: Seat::First,
        unit: InstanceId(1),
    };
    let lift = Declaration::Play {
        seat: Seat::First,
        hand: Some(2),
    };
    let fuse = Declaration::Fuse {
        seat: Seat::First,
        hand: Some(2),
    };
    for (declaration, length) in [(act, 450), (lift, 450), (fuse, 450), (evolve, 820)] {
        assert_eq!(
            first_change(declaration, Amount::Full, Gap::Normal, false),
            length,
            "{declaration:?}"
        );
    }
    assert_eq!(
        first_change(attack(9), Amount::Low, Gap::Normal, false),
        820
    );
    assert_eq!(
        first_change(attack(9), Amount::Full, Gap::Short, false),
        410
    );
    assert_eq!(
        first_change(attack(9), Amount::Full, Gap::Long, false),
        1394
    );
    assert_eq!(first_change(attack(9), Amount::Full, Gap::None, false), 0);
    assert_eq!(first_change(attack(9), Amount::Full, Gap::Long, true), 0);
    // 「なし」は予告も出さず、初めから終わりの盤面。
    let none = Playback::new(
        declared(replay(&board, moments.clone()), attack(9)),
        policy(Amount::None, Gap::Long),
        0,
    );
    assert_eq!(none.board_number(), 2);
    assert!(none.stance().is_none());
    // 進化の予告は、玉と個体を光らせて弧を出す。
    let evolving = Playback::new(declared(replay(&board, moments), evolve), full(), 0);
    let stance = evolving.stance().expect("the preview");
    assert_eq!(stance.lifted, None);
    assert_eq!(
        stance.arc,
        Some((Anchor::Ep(Seat::First), Anchor::Unit(InstanceId(1))))
    );
}

/// マリガンの手は、最初のターン開始の前を見せず、ターン開始からはふつうに見せる。
#[test]
fn the_events_before_the_first_turn_of_a_mulligan_are_not_shown() {
    let start = base_board();
    let drawn = with_card(start.clone(), Seat::First, SPELL);
    let discarded = MomentEvent::Discarded {
        seat: Seat::First,
        card: None,
    };
    let turn = MomentEvent::TurnStarted { seat: Seat::First };
    let draw = MomentEvent::Drawn {
        seat: Seat::First,
        card: Some(SPELL),
    };
    let mulligan = Declaration::Mulligan { seat: Seat::Second };
    let moments = vec![
        moment(discarded, &start),
        moment(draw, &start),
        moment(turn, &start),
        moment(draw, &drawn),
    ];
    let playback = Playback::new(
        declared(replay(&start, moments.clone()), mulligan),
        full(),
        0,
    );
    assert!(!kinds(&playback).contains("Discard"));
    let got = run(playback);
    // 3つ目（ターン開始の直後）の盤面は0.42、引くのは0.88。
    assert_eq!(got.boards, [(0, 2), (420, 3), (880, 4)]);

    let none = Playback::new(
        declared(replay(&start, moments[..2].to_vec()), mulligan),
        full(),
        0,
    );
    let got = run(none);
    assert_eq!(got.boards, [(0, 2)]);
    assert_eq!((got.caught, got.gap), (0, 420));
}

/// 終局した手は、最後に終局の帯を1つ出す。「控えめ」では0.88秒。
#[test]
fn the_game_over_band_comes_once_after_the_deciding_move() {
    let board = base_board();
    let mut over = board.clone();
    over.phase = PhaseView::Over {
        outcome: Outcome::Win(Seat::First),
    };
    let moments = vec![moment(damage(Seat::Second), &board)];
    let mut deciding = replay(&board, moments);
    deciding.end = over;
    for (amount, end) in [(Amount::Full, 1520), (Amount::Low, 880 + 252)] {
        let playback = Playback::new(deciding.clone(), policy(amount, Gap::Normal), 0);
        assert!(!kinds(&playback).contains("GameOver"));
        let next = if amount == Amount::Low { 252 } else { 420 };
        let shown = at(playback.clone(), next);
        assert!(kinds(&shown).contains("GameOver"), "{amount:?}");
        let got = run(playback);
        assert_eq!(got.boards, [(0, 1), (next, 2)]);
        assert_eq!(got.motions, end, "{amount:?}");
    }
}

/// 動きが指す番号から、動きの前後の盤面を引ける。戻る個体は、盤面が替わった後も前の盤面にいる。
#[test]
fn a_motion_names_the_boards_to_draw_it_from() {
    let start = with_field(base_board(), Seat::First, &[1]);
    let after = with_card(
        with_field(base_board(), Seat::First, &[]),
        Seat::First,
        SPELL,
    );
    let returned = MomentEvent::ReturnedToHand {
        seat: Seat::First,
        unit: InstanceId(1),
        card: SPELL,
    };
    let playback = Playback::new(replay(&start, vec![moment(returned, &after)]), full(), 0);
    let motion = playback
        .motions()
        .into_iter()
        .find(|motion| motion.kind == MotionKind::ReturnToHand)
        .expect("the return is shown");
    assert_eq!(motion.source, Some(Anchor::Unit(InstanceId(1))));
    assert_eq!(playback.board(), &after);
    assert_eq!(playback.board_at(motion.from_board), &start);
    assert_eq!(playback.board_at(motion.to_board), &after);
}

/// クレストの能力はクレストの丸を、場の個体の能力はその個体を光らせ、場に無いカードは左に出す。
#[test]
fn a_fired_ability_lights_its_source_or_puts_the_card_on_the_left() {
    let crest = CardId::new(903);
    let board = with_crest(
        with_field(base_board(), Seat::First, &[1]),
        Seat::First,
        7,
        crest,
    );
    let shown = |source, card| {
        let fired = MomentEvent::AbilityFired {
            seat: Seat::First,
            source,
            card,
        };
        let playback = Playback::new(replay(&board, vec![moment(fired, &board)]), full(), 0);
        let motions = playback.motions();
        assert_eq!(motions.len(), 1);
        motions[0]
    };
    let glow = shown(Some(InstanceId(1)), CardId::new(1));
    assert_eq!(
        (glow.kind, glow.target),
        (MotionKind::Glow, Anchor::Unit(InstanceId(1)))
    );
    let glow = shown(None, crest);
    assert_eq!(
        (glow.kind, glow.target),
        (MotionKind::Glow, Anchor::Crest(InstanceId(7)))
    );
    let left = shown(None, SPELL);
    assert_eq!(
        (left.kind, left.target),
        (MotionKind::Source { card: SPELL }, Anchor::Left)
    );
    // 倒れた個体の能力（【ラストワード】）の札は、次の札と替わるまで残る。
    let gone = shown(Some(InstanceId(99)), CardId::new(1));
    assert_eq!(gone.target, Anchor::Left);
}
