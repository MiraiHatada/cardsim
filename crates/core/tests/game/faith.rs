//! 【信仰】：バトル開始時のリーダーエリアへの配置 [rule:faith.placed] と、リーダーエリアの枠 [rule:crest.leader-area-limit]。

use cardsim_core::effect::{FaithDef, FaithGain};
use cardsim_core::{CardDb, CardDef, CardId, CardKind, Class, Game, Phase, Seat, SetupError};

/// 【信仰】を持ち、`link` の信仰に紐づくフォロワー `id`。
fn faith_card_linked(id: u32, name: &str, link: u32) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: name.to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        faith: Some(FaithDef {
            start: 0,
            gain: FaithGain::AllyEvolved,
        }),
        faith_link: Some(CardId::new(link)),
        ..Default::default()
    }
}

/// 【信仰】を持ち、自分の信仰に紐づくフォロワー `id`。
fn faith_card(id: u32, name: &str) -> CardDef {
    faith_card_linked(id, name, id)
}

/// `1` と名前が同じで id が違う信仰のカード。データでは再録が `base_card_id` で同じカード定義に寄り、その信仰に紐づく。
const FAITH_ONE_AGAIN: u32 = 7;

/// 【信仰】を持つカード7種類（うち2種類は同名で別 id）と、持たないフォロワー1種類。
fn faith_db() -> CardDb {
    let mut db = CardDb::new();
    for (id, name) in [
        (1, "faith one"),
        (2, "faith two"),
        (3, "faith three"),
        (4, "faith four"),
        (5, "faith five"),
        (6, "faith six"),
    ] {
        db.insert(faith_card(id, name));
    }
    // 7は1の再録：名前は同じで、紐づけは1の信仰を指す。
    db.insert(faith_card_linked(FAITH_ONE_AGAIN, "faith one", 1));
    db.insert(CardDef {
        id: CardId::new(10),
        name: "plain follower".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        ..Default::default()
    });
    db
}

/// デッキに信仰を持つカードを1枚ずつ入れる。残りは信仰を持たないフォロワーで埋める。
fn deck_with_faiths(faiths: &[u32]) -> Vec<CardId> {
    let mut deck: Vec<CardId> = faiths.iter().map(|&id| CardId::new(id)).collect();
    while deck.len() < 40 {
        deck.push(CardId::new(10));
    }
    deck
}

/// デッキの信仰を持つカードが指す信仰の持ち主ごとに1つ、リーダーエリアに置かれる [rule:faith.placed]。
/// 再録は同じカード定義に寄るので、デッキに再録だけがあっても、置かれる信仰は元のカードの1つだけになり、`source` も元のカードになる。
#[test]
fn a_reprint_places_the_faith_of_the_card_it_links_to() {
    let db = faith_db();
    // デッキには再録の7だけを入れ、元のカード1は入れない。2は別の信仰。
    let deck = deck_with_faiths(&[FAITH_ONE_AGAIN, 2]);
    let game = Game::new(&db, [deck.clone(), deck], 1).expect("the deck starts");
    for seat in [Seat::First, Seat::Second] {
        let faiths = &game.player(seat).leader_area.faiths;
        assert_eq!(
            faiths.len(),
            2,
            "{seat:?}: one faith for the card 7 points to, and one for card 2"
        );
        // 置かれる信仰の並びは、山札の並びによらずカードIDの昇順。7の信仰は元のカード1のもの。
        let sources: Vec<CardId> = faiths.iter().map(|f| f.source).collect();
        assert_eq!(
            sources,
            vec![CardId::new(1), CardId::new(2)],
            "the faiths are placed by card id"
        );
        assert!(faiths.iter().all(|f| f.value == 0), "faith starts at 0");
    }
}

/// 信仰を持たないデッキでは、リーダーエリアに何も置かれない。
#[test]
fn a_deck_without_faiths_places_none() {
    let db = faith_db();
    let game = Game::new(&db, [deck_with_faiths(&[]), deck_with_faiths(&[])], 2).unwrap();
    for seat in [Seat::First, Seat::Second] {
        assert!(game.player(seat).leader_area.faiths.is_empty(), "{seat:?}");
    }
}

/// 信仰に紐づくだけで信仰を持たないカードは、デッキにあっても信仰を置かない [rule:faith.placed] [rule:faith.linked]。
/// (card:90034330) の形：信仰を持たず、(card:10634120) の信仰に紐づく。
#[test]
fn a_card_that_only_links_to_a_faith_places_none() {
    const LINKED_ONLY: u32 = 9;
    // 信仰に紐づくが、信仰を持たないカード。
    let linked_only = CardDef {
        id: CardId::new(LINKED_ONLY),
        name: "linked only".to_string(),
        class: Class::Neutral,
        kind: CardKind::Spell,
        cost: 1,
        faith: None,
        faith_link: Some(CardId::new(1)),
        ..Default::default()
    };

    let mut db = faith_db();
    db.insert(linked_only);
    // デッキは紐づくだけのカードだけで、信仰を持つカードを入れない。
    let deck = deck_with_faiths(&[LINKED_ONLY]);
    let game = Game::new(&db, [deck.clone(), deck], 7).expect("the deck starts");
    for seat in [Seat::First, Seat::Second] {
        assert!(
            game.player(seat).leader_area.faiths.is_empty(),
            "{seat:?}: a card that only links to a faith must not place it"
        );
    }
}

/// 同名でない信仰がリーダーエリアの枠（5）を超えるデッキは、`Game::new` が断る。
/// 信仰を持つカードはクラスごとに1種類まで [fact:faith.class-limit] なので、6種類はクラスの決まりに反する。
/// 超えたときにどの信仰を残すかのルールは決まっていないので、どれかを落として始めない。
#[test]
fn a_deck_with_six_faiths_is_refused() {
    let db = faith_db();
    let deck = deck_with_faiths(&[1, 2, 3, 4, 5, 6]);
    let error = Game::new(&db, [deck.clone(), deck_with_faiths(&[])], 3)
        .expect_err("six faiths do not fit in the leader area");
    assert_eq!(
        error,
        SetupError::TooManyFaiths {
            seat: Seat::First,
            count: 6,
        }
    );
}

/// 5種類ならちょうど枠に収まる。
#[test]
fn a_deck_with_five_faiths_starts() {
    let db = faith_db();
    let deck = deck_with_faiths(&[1, 2, 3, 4, 5]);
    let game = Game::new(&db, [deck.clone(), deck], 4).expect("five faiths fit");
    assert_eq!(game.player(Seat::First).leader_area.faiths.len(), 5);
    assert_eq!(game.player(Seat::Second).leader_area.faiths.len(), 5);
    assert_eq!(game.phase, Phase::Mulligan(Seat::First));
}

/// 後攻の席のデッキも数えて断る。先攻の席が1種類でも、後攻の席が6種類なら断る。
#[test]
fn a_second_seat_with_six_faiths_is_refused() {
    let db = faith_db();
    let six = deck_with_faiths(&[1, 2, 3, 4, 5, 6]);
    let error = Game::new(&db, [deck_with_faiths(&[1]), six], 5)
        .expect_err("the second seat has six faiths");
    assert_eq!(
        error,
        SetupError::TooManyFaiths {
            seat: Seat::Second,
            count: 6,
        }
    );
}

mod increase_timing {
    use crate::cards::ordering::*;

    use cardsim_core::{Action, CardId, CardKind, Evolution, Keywords, Pick, Seat};

    /// 信仰値の+1は処理待ちに積む1項目で、働いている能力の後ろの段は、まだ上がっていない値を読む [rule:faith.increase-timing]。
    ///
    /// `FAITH_GROWER` のファンファーレは、自分のフォロワーを進化させてから信仰値を-1する。
    /// 進化の+1はファンファーレの後に解決するので、支払いの時点では0のままで、`FAITH_REWARD` は手札に加わらない。その後に+1して1になる。
    #[test]
    fn the_increase_waits_behind_the_rest_of_the_ability() {
        let db = order_db(cardsim_core::Effect::Seq(vec![]));
        let mut cards = deck(1, 39);
        cards.push(CardId::new(FAITH_GROWER));
        let mut g = build_game(&db, [cards, deck(1, 40)], 1);
        let me = player_mut(&mut g, Seat::First);
        me.hand = vec![make_hand_card(900, FAITH_GROWER)];
        me.board = vec![make_unit(
            600,
            2,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            0,
        )];
        me.max_pp = 5;
        me.pp = 5;

        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();

        assert_eq!(
            g.player(Seat::First).board[0].evolution,
            Evolution::Evolved,
            "the fanfare evolved the other follower"
        );
        assert!(
            !g.player(Seat::First)
                .hand
                .iter()
                .any(|h| h.card == CardId::new(FAITH_REWARD)),
            "the faith value was still 0 at the payment, so no reward was added"
        );
        assert_eq!(
            g.player(Seat::First).leader_area.faiths[0].value,
            1,
            "the increase resolved after the fanfare"
        );
    }
}

mod linked {
    use crate::common::*;
    use cardsim_core::effect::Event;
    use cardsim_core::effect::{FaithDef, FaithGain, Target};
    use cardsim_core::{
        Ability, Action, Actor, CardDb, CardDef, CardId, CardKind, Class, Effect, EvolutionKind,
        EvolutionMethod, Faith, Keywords, Rewrite, Seat, Trigger, Watch,
    };

    /// データの(card:10624120) の形：進化で信仰値5を払い、信仰に能力を与える。
    const IDOMETA: u32 = 10624120;
    /// 上のカードの信仰を持たない、別の信仰のカード。
    const OTHER_FAITH: u32 = 40;
    /// `IDOMETA` の信仰に書き換えを与えるスペル。
    const GRANTER: u32 = 41;

    fn idometa_db() -> CardDb {
        let mut db = db();
        db.insert(CardDef {
            id: CardId::new(IDOMETA),
            name: "follower cost 2, 2/2 evolve: pay 5 faith".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 2,
            atk: 2,
            life: 2,
            faith: Some(FaithDef {
                start: 0,
                gain: FaithGain::EnhancedPlay,
            }),
            faith_link: Some(CardId::new(IDOMETA)),
            abilities: vec![
                Ability::new(
                    Trigger::Evolve,
                    Effect::PayFaith {
                        cost: 5,
                        then: Box::new(Effect::GrantFaith(1)),
                    },
                ),
                Ability::faith(
                    Watch::on(Event::Evolved {
                        kind: EvolutionKind::Either,
                        method: EvolutionMethod::Either,
                    })
                    .by(Actor::Ally)
                    .kind(CardKind::Follower),
                    Effect::Seq(Vec::new()),
                ),
            ],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(OTHER_FAITH),
            name: "follower cost 1, 1/1 faith".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            faith: Some(FaithDef {
                start: 0,
                gain: FaithGain::ModePlay,
            }),
            faith_link: Some(CardId::new(OTHER_FAITH)),
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(GRANTER),
            name: "spell granting a rewrite to the linked faith".to_string(),
            class: Class::Neutral,
            kind: CardKind::Spell,
            cost: 1,
            faith_link: Some(CardId::new(IDOMETA)),
            abilities: vec![Ability::new(
                Trigger::Spell,
                Effect::Grant(Target::LinkedFaith, Rewrite::ModeCountPlus(1).into()),
            )],
            ..Default::default()
        });
        db
    }

    /// 紐づいた信仰がリーダーエリアに無ければ、値は0として読み、「信仰値を-5」は払わず、信仰に能力も与えない [rule:faith.linked-absent]。
    /// (card:10802310) で写した(card:10624120) を、その信仰が無い側の場に置いて進化させる盤面。
    #[test]
    fn a_card_without_its_linked_faith_pays_nothing() {
        let db = idometa_db();
        let mut g = build_game(&db, [deck(2, 40), deck(2, 40)], 1);
        let turn = g.turn;
        let me = player_mut(&mut g, Seat::First);
        me.turns_taken = 5;
        me.ep = 2;
        me.hand.clear();
        me.board = vec![make_unit(
            600,
            IDOMETA,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            turn,
        )];
        me.leader_area.faiths = vec![Faith {
            source: CardId::new(OTHER_FAITH),
            value: 7,
            granted: Vec::new(),
        }];

        g.step(&db, Action::Evolve { unit: 0 }).expect("evolve");

        let faiths = &g.player(Seat::First).leader_area.faiths;
        assert_eq!(faiths.len(), 1);
        assert_eq!(
            faiths[0].value, 7,
            "another faith in the leader area is not a substitute"
        );
        assert!(
            faiths[0].granted.is_empty(),
            "the ability is not granted to another faith"
        );
    }

    /// 紐づく信仰がなければ、別の信仰に書き換えを与えない [rule:faith.linked-absent]。
    #[test]
    fn a_linked_faith_rewrite_grant_without_its_faith_does_nothing() {
        let db = idometa_db();
        let mut g = build_game(&db, [deck(2, 40), deck(2, 40)], 1);
        let me = player_mut(&mut g, Seat::First);
        me.turns_taken = 5;
        me.max_pp = 5;
        me.pp = 5;
        me.hand = vec![make_hand_card(900, GRANTER)];
        me.leader_area.faiths = vec![Faith {
            source: CardId::new(OTHER_FAITH),
            value: 7,
            granted: Vec::new(),
        }];

        g.step(&db, Action::Play { hand: 0 }).expect("play");

        let faiths = &g.player(Seat::First).leader_area.faiths;
        assert_eq!(faiths.len(), 1);
        assert_eq!(faiths[0].value, 7);
        assert!(
            faiths[0].granted.is_empty(),
            "the rewrite is not granted to another faith"
        );
    }
}

mod ordering {
    use crate::cards::ordering::*;
    use cardsim_core::effect::{Event, FaithDef, FaithGain, Target};
    use cardsim_core::state::Faith;
    use cardsim_core::{
        Ability, Action, Actor, CardDef, CardId, CardKind, Effect, EvolutionKind, EvolutionMethod,
        Gained, Keywords, Seat, Watch,
    };

    fn evolve_watch() -> Watch {
        Watch::on(Event::Evolved {
            kind: EvolutionKind::Either,
            method: EvolutionMethod::Either,
        })
        .by(Actor::Ally)
        .kind(CardKind::Follower)
    }

    fn test_follower(id: u32, abilities: Vec<Ability>) -> CardDef {
        CardDef {
            id: CardId::new(id),
            name: format!("faith order test {id}"),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities,
            ..Default::default()
        }
    }

    /// 同じ信仰が得た能力が同時に誘発すると、得た順に働く [rule:faith.granted-order]。
    #[test]
    fn one_faith_granted_abilities_work_in_grant_order() {
        const SOURCE: u32 = 160;
        const GIVE_DAMAGE: u32 = 161;
        const GIVE_HEAL: u32 = 162;
        let mut db = order_db(Effect::Seq(vec![]));
        db.insert(CardDef {
            faith: Some(FaithDef {
                start: 0,
                gain: FaithGain::AllyEvolved,
            }),
            ..test_follower(SOURCE, Vec::new())
        });
        db.insert(test_follower(
            GIVE_DAMAGE,
            vec![Ability::faith(
                evolve_watch(),
                Effect::Damage(Target::EnemyLeader, 5.into()),
            )],
        ));
        db.insert(test_follower(
            GIVE_HEAL,
            vec![Ability::faith(
                evolve_watch(),
                Effect::Heal(Target::EnemyLeader, 1.into()),
            )],
        ));
        for (order, expected) in [
            ([GIVE_DAMAGE, GIVE_HEAL], 16),
            ([GIVE_HEAL, GIVE_DAMAGE], 15),
        ] {
            let mut g = setup(&db);
            let me = player_mut(&mut g, Seat::First);
            me.turns_taken = 5;
            me.ep = 2;
            me.board = vec![unit(600, PLAIN)];
            me.leader_area.faiths = vec![Faith {
                source: CardId::new(SOURCE),
                value: 0,
                granted: order
                    .iter()
                    .map(|&card| Gained::Text(CardId::new(card), 0))
                    .collect(),
            }];
            g.step(&db, Action::Evolve { unit: 0 }).expect("evolve");
            assert_eq!(
                g.player(Seat::Second).life,
                expected,
                "faith-granted abilities in grant order {order:?}"
            );
        }
    }

    /// リーダーエリアの古い信仰から順に処理する [rule:faith.order]。
    /// 信仰ごとに信仰値を1増やしてから、その信仰が得た能力を処理する。
    #[test]
    fn faiths_raise_and_work_one_at_a_time_in_leader_area_order() {
        const OLD_FAITH: u32 = 166;
        const NEW_FAITH: u32 = 167;
        const OLD_FAITH_ABILITY: u32 = 168;
        const NEW_FAITH_ABILITY: u32 = 169;
        const REWARD: u32 = 170;
        let mut db = order_db(Effect::Seq(vec![]));
        db.insert(CardDef {
            faith: Some(FaithDef {
                start: 0,
                gain: FaithGain::AllyEvolved,
            }),
            ..test_follower(OLD_FAITH, Vec::new())
        });
        db.insert(CardDef {
            faith: Some(FaithDef {
                start: 0,
                gain: FaithGain::AllyEvolved,
            }),
            ..test_follower(NEW_FAITH, Vec::new())
        });
        // 古い信仰の能力は新しい信仰から1を払おうとする。支払えなくても、能力が働いたことを1ダメージで確かめる。
        let mut old_ability = test_follower(
            OLD_FAITH_ABILITY,
            vec![Ability::faith(
                evolve_watch(),
                Effect::Seq(vec![
                    Effect::Damage(Target::EnemyLeader, 1.into()),
                    Effect::PayFaith {
                        cost: 1,
                        then: Box::new(Effect::AddToHand(CardId::new(REWARD), 1.into())),
                    },
                ]),
            )],
        );
        old_ability.faith_link = Some(CardId::new(NEW_FAITH));
        db.insert(old_ability);
        db.insert(test_follower(
            NEW_FAITH_ABILITY,
            vec![Ability::faith(
                evolve_watch(),
                Effect::Damage(Target::EnemyLeader, 5.into()),
            )],
        ));
        db.insert(test_follower(REWARD, Vec::new()));

        let mut g = setup(&db);
        let me = player_mut(&mut g, Seat::First);
        me.turns_taken = 5;
        me.ep = 2;
        me.board = vec![unit(600, PLAIN)];
        me.leader_area.faiths = vec![
            Faith {
                source: CardId::new(OLD_FAITH),
                value: 0,
                granted: vec![Gained::Text(CardId::new(OLD_FAITH_ABILITY), 0)],
            },
            Faith {
                source: CardId::new(NEW_FAITH),
                value: 0,
                granted: vec![Gained::Text(CardId::new(NEW_FAITH_ABILITY), 0)],
            },
        ];
        g.step(&db, Action::Evolve { unit: 0 }).expect("evolve");

        let me = g.player(Seat::First);
        assert_eq!(
            me.leader_area.faiths[0].value, 1,
            "the old faith's +1 resolved"
        );
        assert_eq!(
            me.leader_area.faiths[1].value, 1,
            "the old faith's ability ran before the new faith's +1, so its pay saw 0 and spent nothing"
        );
        assert!(
            !me.hand.iter().any(|h| h.card == CardId::new(REWARD)),
            "the old faith's ability did not see the new faith's +1"
        );
        assert_eq!(
            g.player(Seat::Second).life,
            14,
            "both faiths' abilities ran: 1 damage from the old faith and 5 from the new"
        );
    }

    /// アミュレットの破壊で信仰値が1増えた後に、破壊に反応する場の能力が働く [rule:faith.amulet-gain-before-watchers]。
    #[test]
    fn amulet_destroyed_faith_gain_comes_before_the_watcher() {
        const SOURCE: u32 = 163;
        const WATCHER: u32 = 164;
        const REWARD: u32 = 165;
        let mut db = order_db(Effect::Destroy(Target::AllyAmulets));
        db.insert(CardDef {
            faith: Some(FaithDef {
                start: 0,
                gain: FaithGain::AmuletDestroyed,
            }),
            ..test_follower(SOURCE, Vec::new())
        });
        db.insert(CardDef {
            faith_link: Some(CardId::new(SOURCE)),
            ..test_follower(
                WATCHER,
                vec![Ability::new(
                    Watch::on(Event::Destroyed)
                        .by(Actor::Ally)
                        .kind(CardKind::Amulet),
                    Effect::PayFaith {
                        cost: 1,
                        then: Box::new(Effect::AddToHand(CardId::new(REWARD), 1.into())),
                    },
                )],
            )
        });
        db.insert(test_follower(REWARD, Vec::new()));
        let mut g = setup(&db);
        let me = player_mut(&mut g, Seat::First);
        me.board = vec![
            make_unit(600, WATCHER, CardKind::Follower, 1, 1, Keywords::NONE, 0),
            make_unit(601, 9, CardKind::Amulet, 0, 0, Keywords::NONE, 0),
        ];
        me.leader_area.faiths = vec![Faith {
            source: CardId::new(SOURCE),
            value: 0,
            granted: Vec::new(),
        }];
        g.step(&db, Action::Play { hand: 0 })
            .expect("destroy the amulet");
        let me = g.player(Seat::First);
        assert_eq!(
            me.leader_area.faiths[0].value, 0,
            "the watcher could pay the +1 that the destruction gave first"
        );
        assert!(
            me.hand.iter().any(|h| h.card == CardId::new(REWARD)),
            "the watcher's pay-faith continuation worked"
        );
    }
}
