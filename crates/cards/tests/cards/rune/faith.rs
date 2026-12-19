//! 【信仰】：信仰値をX/Y/Zに分ける効果と、データで紐づいた信仰を読むこと。

use std::collections::BTreeSet;

use super::*;
use crate::common;
use cardsim_core::ViewEvent;

/// (card:10614120)。(card:90034330) に紐づかない信仰。
const OTHER_FAITH: u32 = 10614120;

// 信仰値の数だけ1点ずつ3つのどれかに割り当てる [rule:faith.random-split] 《カードQ&A:90034330》。
// Xは(card:10631110) の+X/+X、Yは自分のリーダーの回復、Zは相手のリーダーへのダメージ。
// (card:90034330) はリーダーエリアの先頭ではなく、データで紐づいた(card:10634120) の信仰値を読む [rule:faith.linked]。
#[test]
fn celestial_abyss_splits_the_linked_faith() {
    let db = common::card_db();
    let mut splits = BTreeSet::new();
    for seed in 0..12u64 {
        let mut g = setup(
            &db,
            &Setup {
                deck: KARGADENSRA,
                seed,
                ..Setup::main(vec![CELESTIAL_ABYSS], 10)
            },
        );
        {
            let me = common::player_mut(&mut g, Seat::First);
            assert_eq!(
                me.leader_area.faiths.len(),
                1,
                "the deck places the kargadensra faith"
            );
            // 値5の紐づく信仰の前に、値3の別の信仰を置く。
            me.leader_area.faiths.insert(
                0,
                cardsim_core::Faith {
                    source: CardId::new(OTHER_FAITH),
                    value: 3,
                    granted: Vec::new(),
                },
            );
            me.leader_area.faiths[1].value = 5;
            me.life = 10;
        }
        step(&mut g, &db, Action::Play { hand: 0 });

        let me = g.player(Seat::First);
        let hand = me
            .board
            .iter()
            .find(|u| u.card == CardId::new(CELESTIAL_HAND))
            .expect("the hand appears");
        let x = hand.atk - 1;
        let y = me.life - 10;
        let z = 20 - g.player(Seat::Second).life;
        assert_eq!(
            x + y + z,
            5,
            "seed {seed}: the sum is the linked faith, not the faith at the front"
        );
        assert_eq!(hand.life, hand.atk, "the hand gets +X/+X");
        splits.insert((x, y, z));
    }
    assert!(splits.len() > 1, "the split is random");
}

// 深淵が出した魔手の+1は、能力がすべて解決した後に入る [rule:faith.abyss-reads-first] [rule:faith.enter-step]。
// 手で数えた値：紐づいた信仰値5で使うとX＋Y＋Zは5、その後に5＋1で6。
// 別の信仰の3は動かない。
#[test]
fn celestial_abyss_raises_the_linked_faith_after_it_resolves() {
    let db = common::card_db();
    let mut g = setup(
        &db,
        &Setup {
            deck: KARGADENSRA,
            ..Setup::main(vec![CELESTIAL_ABYSS], 10)
        },
    );
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.leader_area.faiths.insert(
            0,
            cardsim_core::Faith {
                source: CardId::new(OTHER_FAITH),
                value: 3,
                granted: Vec::new(),
            },
        );
        me.leader_area.faiths[1].value = 5;
        me.life = 10;
    }
    let linked = g.player(Seat::First).leader_area.faiths[1].source;
    let moments = g
        .step_recording(&db, Action::Play { hand: 0 })
        .expect("the abyss is played");

    let me = g.player(Seat::First);
    let hand = me
        .board
        .iter()
        .find(|u| u.card == CardId::new(CELESTIAL_HAND))
        .expect("the hand appears");
    let split = (hand.atk - 1) + (me.life - 10) + (20 - g.player(Seat::Second).life);
    assert_eq!(split, 5, "the split reads the value before the hand enters");
    assert_eq!(me.leader_area.faiths[1].value, 6, "the hand raised it by 1");
    assert_eq!(me.leader_area.faiths[0].value, 3, "the other faith stays");
    let changes: Vec<_> = moments
        .iter()
        .filter_map(|m| match m.event {
            ViewEvent::FaithChanged { seat, faith, value } => Some((seat, faith, value)),
            _ => None,
        })
        .collect();
    assert_eq!(changes, vec![(Seat::First, linked, 6)], "one faith change");
}

// 魔手が場に出るたびの+1は、ほかのカードの「…が場に出たとき」より先に入る [rule:faith.enter-step] [rule:faith.increase]。
// 《文面:10632110》
// 《文面:10631310》
// 手で数えた順：魔手2枚が出て、処理待ちは1枚目の+1、生徒、2枚目の+1、生徒の順に並ぶ。
#[test]
fn each_celestial_hand_raises_the_faith_before_the_watcher_on_the_board() {
    let db = common::card_db();
    let mut g = setup(
        &db,
        &Setup {
            deck: KARGADENSRA,
            ..Setup::main(vec![CELESTIAL_GIFT], 10)
        },
    );
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.board = vec![unit_from_db(&db, 600, CELESTIAL_STUDENT)];
        me.life = 10;
    }
    let linked = g.player(Seat::First).leader_area.faiths[0].source;
    let moments = g
        .step_recording(&db, Action::Play { hand: 0 })
        .expect("the gift is played");
    let steps: Vec<String> = moments
        .iter()
        .filter_map(|m| match m.event {
            ViewEvent::FaithChanged { faith, value, .. } if faith == linked => {
                Some(format!("faith {value}"))
            }
            ViewEvent::AbilityFired { card, .. } => Some(format!("fired {}", card.raw())),
            _ => None,
        })
        .collect();
    assert_eq!(
        steps,
        vec![
            "faith 1".to_string(),
            format!("fired {CELESTIAL_STUDENT}"),
            "faith 2".to_string(),
            format!("fired {CELESTIAL_STUDENT}"),
        ]
    );
    assert_eq!(g.player(Seat::First).life, 12, "the student heals twice");
}

// 紐づいた信仰がリーダーエリアに無ければ、値は0として読む [rule:faith.linked-absent]。
// 別の信仰の値は使わず、X=Y=Z=0で(card:10631110) は出る。
#[test]
fn celestial_abyss_without_its_linked_faith_reads_zero() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![CELESTIAL_ABYSS], 10));
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.leader_area.faiths = vec![cardsim_core::Faith {
            source: CardId::new(OTHER_FAITH),
            value: 3,
            granted: Vec::new(),
        }];
    }
    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(CELESTIAL_HAND));
    assert_eq!((me.board[0].atk, me.board[0].life), (1, 1), "X=0");
    assert_eq!(me.life, 20, "Y=0");
    assert_eq!(g.player(Seat::Second).life, 20, "Z=0");
}
