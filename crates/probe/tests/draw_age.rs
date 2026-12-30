//! 手札からプレイしたカードを引いた時期別に数えるテスト。各分類の期待値は記録から手で数えた。

mod common;

use cardsim_core::state::{InstanceId, OPENING_HAND, ReserveZone};
use cardsim_core::trace::{
    DrawMethod, EnterSource, Event, GroupRef, Latent, LeaveTo, PublicPlay, SeatSet, Selector, Trace,
};
use cardsim_core::{Action, CardId, Class, Game, Rng, Seat};
use cardsim_probe::fuzz::{card_pool, random_deck};
use cardsim_probe::{PlayAges, play_ages};

const ME: Seat = Seat::First;

fn ids(ids: &[u32]) -> Latent<Vec<InstanceId>> {
    Latent::new(ids.iter().map(|&id| InstanceId(id)).collect(), SeatSet::ALL)
}

fn enter(trace: &mut Trace, seat: Seat, at: usize, source: EnterSource, id: u32) {
    trace.push(Event::Enter {
        group: GroupRef::public(id),
        seat,
        zone: ReserveZone::Hand,
        at,
        source,
        cards: ids(&[id]),
    });
}

fn draw(trace: &mut Trace, seat: Seat, at: usize, id: u32) {
    let source = EnterSource::Drawn {
        method: DrawMethod::Any,
    };
    enter(trace, seat, at, source, id);
}

fn leave(trace: &mut Trace, seat: Seat, to: LeaveTo, id: u32) {
    let played = (to == LeaveTo::Played).then_some(PublicPlay {
        paid: 1,
        enhance: 0,
        played_as: None,
        entry: None,
    });
    trace.push(Event::Leave {
        seat,
        to,
        from: ReserveZone::Hand,
        played,
        cards: ids(&[id]),
        kinds: Latent::public(vec![CardId::new(1)]),
    });
}

fn play(trace: &mut Trace, id: u32) {
    leave(trace, ME, LeaveTo::Played, id);
}

/// 初期手札を引いた記録。個体IDは0から順に割り当てる。
fn opening() -> Trace {
    let mut trace = Trace::new();
    for i in 0..OPENING_HAND {
        draw(&mut trace, ME, i, i as u32);
    }
    trace
}

/// 手札の枚数は `held`。次の引きは末尾に入る。
fn draw_next(trace: &mut Trace, held: &mut usize, id: u32) {
    draw(trace, ME, *held, id);
    *held += 1;
}

#[test]
fn a_play_is_counted_by_the_number_of_cards_drawn_after_it_arrived() {
    let mut trace = opening();
    let mut held = OPENING_HAND;
    // 10から14まで順に引く。各カードを引いてからプレイするまでに引いた枚数は、14から逆順に0枚、1枚、2枚、3枚、4枚。
    for id in 10..15 {
        draw_next(&mut trace, &mut held, id);
    }
    for id in [14, 13, 12, 11, 10, 0] {
        play(&mut trace, id);
    }
    enter(
        &mut trace,
        ME,
        held - 6,
        EnterSource::Generated {
            card: CardId::new(1),
        },
        20,
    );
    play(&mut trace, 20);
    let ages = play_ages(&trace, ME);
    assert_eq!(
        ages,
        PlayAges {
            latest: 1,
            one: 1,
            two_or_three: 2,
            four_or_more: 1,
            initial: 1,
            not_drawn: 1,
            untracked: 0,
        }
    );
    assert_eq!(ages.total(), 7);
}

#[test]
fn a_redrawn_opening_card_belongs_to_the_opening_hand() {
    let mut trace = opening();
    // マリガンで位置1のカードを引き直す。引き直した9も初期手札に含める。
    draw(&mut trace, ME, 1, 9);
    let mut held = OPENING_HAND;
    draw_next(&mut trace, &mut held, 10);
    play(&mut trace, 9);
    play(&mut trace, 10);
    let ages = play_ages(&trace, ME);
    assert_eq!((ages.initial, ages.latest), (1, 1));
    assert_eq!(ages.total(), 2);
}

#[test]
fn a_draw_after_the_first_real_draw_is_never_a_redraw() {
    let mut trace = opening();
    let mut held = OPENING_HAND;
    draw_next(&mut trace, &mut held, 10);
    // 手札からカードが出た記録が欠けているため、すでに埋まっている位置に引いたように見える。
    draw(&mut trace, ME, 2, 11);
    play(&mut trace, 11);
    let ages = play_ages(&trace, ME);
    assert_eq!(
        ages,
        PlayAges {
            latest: 1,
            ..PlayAges::default()
        }
    );
}

#[test]
fn a_burned_draw_counts_as_a_draw_and_the_opponent_does_not() {
    let mut trace = opening();
    let mut held = OPENING_HAND;
    draw_next(&mut trace, &mut held, 10);
    trace.push(Event::Burned {
        seat: ME,
        method: DrawMethod::Any,
        card: Latent::secret(InstanceId(50)),
        kind: Latent::public(CardId::new(1)),
    });
    for id in 60..65 {
        draw(&mut trace, ME.other(), (id - 60) as usize, id);
    }
    leave(&mut trace, ME.other(), LeaveTo::Played, 60);
    play(&mut trace, 10);
    let ages = play_ages(&trace, ME);
    assert_eq!(
        ages,
        PlayAges {
            one: 1,
            ..PlayAges::default()
        }
    );
}

#[test]
fn a_transformed_card_keeps_the_arrival_of_the_card_it_replaced() {
    let mut trace = opening();
    let mut held = OPENING_HAND;
    draw_next(&mut trace, &mut held, 10);
    draw_next(&mut trace, &mut held, 11);
    // 10は公開の変身、11は持ち主だけが知る変身。
    let transform = |from: u32, to: u32| Event::Transform {
        at: Selector::Group(GroupRef::public(0)),
        from: ids(&[from]),
        into: Latent::public(CardId::new(2)),
        out: GroupRef::public(1),
        ids: ids(&[to]),
    };
    trace.push(transform(10, 30));
    trace.push(Event::Private {
        owner: ME,
        event: Box::new(transform(11, 31)),
    });
    trace.push(Event::TransformKind {
        seat: ME,
        from: CardId::new(2),
        into: CardId::new(3),
        ids: Latent::public(vec![(InstanceId(0), InstanceId(32))]),
    });
    for id in [30, 31, 32] {
        play(&mut trace, id);
    }
    let ages = play_ages(&trace, ME);
    assert_eq!(
        ages,
        PlayAges {
            latest: 1,
            one: 1,
            initial: 1,
            ..PlayAges::default()
        }
    );
}

#[test]
fn a_card_sent_back_to_the_deck_takes_the_time_of_its_redraw() {
    let mut trace = opening();
    let mut held = OPENING_HAND;
    draw_next(&mut trace, &mut held, 10);
    draw_next(&mut trace, &mut held, 11);
    trace.push(Event::Enter {
        group: GroupRef::public(0),
        seat: ME,
        zone: ReserveZone::Deck,
        at: 0,
        source: EnterSource::Moved {
            from: ReserveZone::Hand,
        },
        cards: ids(&[10]),
    });
    held -= 1;
    draw_next(&mut trace, &mut held, 12);
    draw_next(&mut trace, &mut held, 10);
    play(&mut trace, 10);
    let ages = play_ages(&trace, ME);
    assert_eq!(
        ages,
        PlayAges {
            latest: 1,
            ..PlayAges::default()
        }
    );
}

#[test]
fn cards_that_leave_the_hand_without_being_played_are_not_counted() {
    let mut trace = opening();
    leave(&mut trace, ME, LeaveTo::Cemetery, 0);
    leave(&mut trace, ME, LeaveTo::Banished, 1);
    leave(&mut trace, ME, LeaveTo::Board(InstanceId(40)), 2);
    assert_eq!(play_ages(&trace, ME), PlayAges::default());
}

#[test]
fn every_play_of_a_real_game_is_counted_once() {
    let db = common::card_db();
    let mut rng = Rng::new(11);
    let decks = [Class::Sword, Class::Dragon]
        .map(|class| random_deck(&db, &card_pool(&db, class), &mut rng));
    for seed in 0..20 {
        let mut game = Game::new(&db, decks.clone(), seed).expect("valid decks");
        let mut plays = [0; 2];
        for _ in 0..400 {
            let Some(seat) = game.deciding_seat() else {
                break;
            };
            let legal = game.legal_actions(&db);
            let action = legal[rng.below(legal.len())];
            if matches!(action, Action::Play { .. }) {
                plays[seat.index()] += 1;
            }
            game.step(&db, action).expect("a legal action");
        }
        let trace = game.trace().expect("a sealed game");
        for seat in [Seat::First, Seat::Second] {
            let ages = play_ages(trace, seat);
            assert_eq!(ages.total(), plays[seat.index()], "seed {seed}");
            assert_eq!(ages.untracked, 0, "seed {seed}");
            assert!(ages.initial <= OPENING_HAND, "seed {seed}");
        }
    }
}
