//! 手札のカードを今プレイすればプレイ時の能力の条件を満たすか（`Game::meets_play_condition`） [fact:screen.card-frames]。

use cardsim_core::effect::{ChoiceFilter, Event, Target, Watch};
use cardsim_core::{
    Ability, CardDb, CardDef, CardId, CardKind, Cond, Effect, Game, Keywords, Seat, Tribes,
    Trigger, Unseen, Value,
};

use crate::common::{build_game, db, deck, make_hand_card, make_unit, player_mut};

/// 調べるカード。
const CARD: u32 = 100;
/// 調べるカードとは別のフォロワー。
const OTHER: u32 = 101;
/// 土の印のアミュレット。
const SIGIL: u32 = 102;
/// 【信仰】を持つカード。
const FAITH: u32 = 103;
/// 【アクセラレート】と【結晶】の形。
const FORM: u32 = 104;
/// フォロワーの【ファンファーレ】を止めるクレスト。
const SILENCER: u32 = 105;

/// 調べるカードの定義。コスト2。
fn card(kind: CardKind, abilities: Vec<Ability>) -> CardDef {
    let body = i32::from(kind == CardKind::Follower);
    CardDef {
        id: CardId::new(CARD),
        name: "card under test".to_string(),
        kind,
        cost: 2,
        atk: body,
        life: body,
        abilities,
        ..Default::default()
    }
}

fn spell(effect: Effect) -> CardDef {
    card(CardKind::Spell, vec![Ability::new(Trigger::Spell, effect)])
}

fn follower(effect: Effect) -> CardDef {
    card(
        CardKind::Follower,
        vec![Ability::new(Trigger::Fanfare, effect)],
    )
}

fn hit() -> Effect {
    Effect::Damage(Target::EnemyLeader, 1.into())
}

fn when(cond: Cond, then: Effect) -> Effect {
    Effect::If(cond, Box::new(then))
}

fn either(cond: Cond, then: Effect, otherwise: Effect) -> Effect {
    Effect::IfElse(cond, Box::new(then), Box::new(otherwise))
}

/// PP最大値が `n` 以上という条件。
fn pp(n: u8) -> Cond {
    Cond::MaxPpAtLeast(n)
}

fn not(cond: Cond) -> Cond {
    Cond::Not(Box::new(cond))
}

/// 先攻のメインフェイズ。調べるカードは手札の0番で、残りPPとPP最大値はともに `n`。
fn table(under_test: CardDef, n: u8) -> (CardDb, Game) {
    let mut db = db();
    db.insert(under_test);
    db.insert(CardDef {
        id: CardId::new(OTHER),
        name: "another card".to_string(),
        kind: CardKind::Follower,
        cost: 7,
        atk: 1,
        life: 1,
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(SIGIL),
        name: "earth sigil".to_string(),
        kind: CardKind::Amulet,
        tribes: Tribes::EARTH_SIGIL,
        ..Default::default()
    });
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
    let player = player_mut(&mut game, Seat::First);
    player.hand = vec![make_hand_card(1, CARD)];
    player.board.clear();
    player.pp = n;
    player.max_pp = n;
    (db, game)
}

fn ask((db, game): &(CardDb, Game)) -> Result<bool, Unseen> {
    game.meets_play_condition(db, Seat::First, 0)
}

/// PP最大値が `n` のときに `under_test` がプレイ時の条件を満たすか。
fn answer(under_test: CardDef, n: u8) -> bool {
    ask(&table(under_test, n)).expect("every card asked about is seen")
}

mod shapes {
    use super::*;

    #[test]
    fn an_if_is_met_when_its_condition_holds() {
        let card = || spell(when(pp(5), hit()));
        assert!(answer(card(), 5));
        assert!(!answer(card(), 4));
    }

    #[test]
    fn a_condition_inside_an_unmet_condition_is_not_looked_at() {
        let card = || spell(when(pp(5), when(pp(1), hit())));
        assert!(!answer(card(), 4));
        assert!(answer(card(), 5));
    }

    #[test]
    fn only_the_replacing_side_of_an_instead_sentence_counts() {
        let card = || spell(either(pp(5), hit(), hit()));
        assert!(answer(card(), 5));
        assert!(!answer(card(), 4));

        let nested = || spell(either(pp(5), when(pp(1), hit()), when(pp(3), hit())));
        assert!(
            answer(nested(), 4),
            "the condition on the original side holds"
        );
        assert!(!answer(nested(), 2));
    }

    #[test]
    fn a_value_that_depends_on_a_condition_is_looked_at_wherever_it_is() {
        let amount = || Value::when(pp(5), 3, 1);
        let damage = || spell(Effect::Damage(Target::EnemyLeader, amount()));
        assert!(answer(damage(), 5));
        assert!(!answer(damage(), 4));

        let chosen = || {
            card(
                CardKind::Spell,
                vec![
                    Ability::new(Trigger::Spell, Effect::Seq(Vec::new())).choose(
                        ChoiceFilter::EnemyFollowerOrLeader,
                        Value::when(pp(5), 1, 0),
                    ),
                ],
            )
        };
        assert!(answer(chosen(), 5));
        assert!(!answer(chosen(), 4));
    }

    #[test]
    fn necromancy_is_met_when_the_cemetery_can_pay() {
        let card = spell(Effect::Necromancy {
            cost: 3,
            then: Box::new(when(pp(1), hit())),
        });
        let mut table = table(card, 2);
        player_mut(&mut table.1, Seat::First).cemetery = 3;
        assert_eq!(ask(&table), Ok(true));
        player_mut(&mut table.1, Seat::First).cemetery = 2;
        assert_eq!(
            ask(&table),
            Ok(false),
            "the text behind the payment is not looked at"
        );
    }

    #[test]
    fn earth_rite_is_met_when_a_sigil_can_pay() {
        let card = spell(Effect::EarthRite {
            cost: 1,
            then: Box::new(when(pp(1), hit())),
        });
        let mut table = table(card, 2);
        assert_eq!(ask(&table), Ok(false));
        let mut sigil = make_unit(2, SIGIL, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
        sigil.tribes = Tribes::EARTH_SIGIL;
        sigil.sigils = 1;
        player_mut(&mut table.1, Seat::First).board.push(sigil);
        assert_eq!(ask(&table), Ok(true));
    }

    #[test]
    fn paying_faith_is_met_when_the_linked_faith_is_high_enough() {
        let mut card = spell(Effect::PayFaith {
            cost: 3,
            then: Box::new(when(pp(1), hit())),
        });
        card.faith_link = Some(CardId::new(FAITH));
        let mut table = table(card, 2);
        assert_eq!(ask(&table), Ok(false), "there is no linked faith");
        let faith = |value| cardsim_core::Faith {
            source: CardId::new(FAITH),
            value,
            granted: Vec::new(),
        };
        player_mut(&mut table.1, Seat::First).leader_area.faiths = vec![faith(3)];
        assert_eq!(ask(&table), Ok(true));
        player_mut(&mut table.1, Seat::First).leader_area.faiths = vec![faith(2)];
        assert_eq!(ask(&table), Ok(false));
    }

    #[test]
    fn paying_pp_is_met_with_what_remains_after_the_play() {
        let card = || {
            spell(Effect::PayPp {
                cost: 3,
                then: Box::new(when(pp(1), hit())),
            })
        };
        assert!(answer(card(), 5));
        assert!(!answer(card(), 4), "the play itself takes 2 PP");
    }

    #[test]
    fn discarding_a_matching_card_is_met_when_the_hand_holds_one() {
        let card = spell(Effect::DiscardRandomHandMatching {
            filter: cardsim_core::effect::CardFilter {
                kind: Some(CardKind::Follower),
                ..Default::default()
            },
            then: Box::new(hit()),
        });
        let mut table = table(card, 2);
        assert_eq!(ask(&table), Ok(false), "the card itself has left the hand");
        player_mut(&mut table.1, Seat::First)
            .hand
            .push(make_hand_card(2, OTHER));
        assert_eq!(ask(&table), Ok(true));
    }

    #[test]
    fn removing_sigils_is_not_a_condition_but_what_follows_is_looked_at() {
        let consume = |then| {
            spell(Effect::ConsumeSigil {
                kind: cardsim_core::SigilKind::EarthSigil,
                count: 1,
                then: Some(Box::new(then)),
            })
        };
        assert!(!answer(consume(hit()), 2));
        assert!(answer(consume(when(pp(2), hit())), 2));
        assert!(!answer(consume(when(pp(3), hit())), 2));
    }

    #[test]
    fn a_condition_after_then_is_not_counted() {
        let after = spell(Effect::Seq(vec![
            hit(),
            Effect::Afterwards(Box::new(when(pp(1), hit()))),
        ]));
        assert!(!answer(after, 2));
        let before = spell(Effect::Seq(vec![hit(), when(pp(1), hit())]));
        assert!(answer(before, 2));
    }

    #[test]
    fn a_condition_about_what_was_chosen_is_not_counted_nor_looked_into() {
        let chose = || Cond::Chose(0);
        assert!(!answer(spell(when(chose(), when(pp(1), hit()))), 2));
        assert!(!answer(spell(when(not(chose()), hit())), 2));
        assert!(!answer(
            spell(either(chose(), hit(), when(pp(1), hit()))),
            2
        ));
    }

    #[test]
    fn a_negated_condition_is_met_when_the_negation_holds() {
        let card = || spell(when(not(pp(5)), hit()));
        assert!(answer(card(), 4));
        assert!(!answer(card(), 5));
    }

    #[test]
    fn a_play_that_is_not_enhanced_is_not_a_met_condition() {
        let unless = |then| spell(when(not(Cond::Enhanced(9)), then));
        assert!(!answer(unless(hit()), 2));
        assert!(answer(unless(when(pp(2), hit())), 2));
        assert!(!answer(unless(when(pp(3), hit())), 2));
    }

    #[test]
    fn an_enhanced_play_is_met() {
        let card = || {
            let mut card = spell(when(Cond::Enhanced(5), hit()));
            card.enhance = vec![5];
            card
        };
        assert!(answer(card(), 5));
        assert!(!answer(card(), 4));
    }

    #[test]
    fn repeats_and_sequences_are_looked_into() {
        let held = || when(pp(2), hit());
        let unheld = || when(pp(3), hit());
        let repeat = |inner| spell(Effect::Repeat(2, Box::new(inner)));
        let sequence = |inner| spell(Effect::Seq(vec![hit(), inner]));
        for card in [repeat, sequence] {
            assert!(answer(card(held()), 2));
            assert!(!answer(card(unheld()), 2));
        }
    }

    #[test]
    fn a_condition_counts_around_a_mode_but_not_inside_it() {
        let modes = |inner| Effect::Modes(vec![hit(), inner]);
        assert!(!answer(spell(modes(when(pp(2), hit()))), 2));
        assert!(answer(spell(when(pp(2), modes(hit()))), 2));
        assert!(answer(
            spell(Effect::Seq(vec![modes(hit()), when(pp(2), hit())])),
            2
        ));
    }
}

mod abilities {
    use super::*;

    #[test]
    fn fanfare_and_entering_abilities_of_the_played_card_count() {
        let entering = |n| {
            card(
                CardKind::Follower,
                vec![Ability::new(Watch::on(Event::Entered), when(pp(n), hit()))],
            )
        };
        assert!(answer(follower(when(pp(2), hit())), 2));
        assert!(!answer(follower(when(pp(3), hit())), 2));
        assert!(answer(entering(2), 2));
        assert!(!answer(entering(3), 2));
    }

    #[test]
    fn evolving_abilities_do_not_count() {
        let card = card(
            CardKind::Follower,
            vec![Ability::new(Trigger::Evolve, when(pp(1), hit()))],
        );
        assert!(!answer(card, 2));
    }

    #[test]
    fn abilities_of_other_cards_do_not_count() {
        let mut table = table(follower(hit()), 2);
        table.0.insert(CardDef {
            id: CardId::new(SIGIL),
            name: "watcher".to_string(),
            kind: CardKind::Amulet,
            abilities: vec![Ability::new(Watch::on(Event::Entered), when(pp(1), hit()))],
            ..Default::default()
        });
        player_mut(&mut table.1, Seat::First).board.push(make_unit(
            2,
            SIGIL,
            CardKind::Amulet,
            0,
            0,
            Keywords::NONE,
            0,
        ));
        assert_eq!(ask(&table), Ok(false));
    }

    #[test]
    fn a_suppressed_fanfare_does_not_count() {
        let silence = |table: &mut (CardDb, Game)| {
            table.0.insert(CardDef {
                id: CardId::new(SILENCER),
                name: "silencer".to_string(),
                kind: CardKind::Crest,
                rewrites: vec![cardsim_core::Rewrite::SuppressFollowerFanfare],
                ..Default::default()
            });
            let id = crate::common::test_id(9);
            player_mut(&mut table.1, Seat::First)
                .leader_area
                .crests
                .push(cardsim_core::Crest {
                    id,
                    card: CardId::new(SILENCER),
                    countdown: None,
                    once_used: false,
                    options_used: 0,
                    seq_step: 0,
                });
        };
        let mut fanfare = table(follower(when(pp(1), hit())), 2);
        silence(&mut fanfare);
        assert_eq!(ask(&fanfare), Ok(false));

        let amulet = card(
            CardKind::Amulet,
            vec![Ability::new(Trigger::Fanfare, when(pp(1), hit()))],
        );
        let mut amulet = table(amulet, 2);
        silence(&mut amulet);
        assert_eq!(ask(&amulet), Ok(true), "only followers are silenced");
    }

    #[test]
    fn an_accelerated_or_crystallized_play_reads_the_form_that_is_played() {
        for kind in [CardKind::Spell, CardKind::Amulet] {
            let trigger = if kind == CardKind::Spell {
                Trigger::Spell
            } else {
                Trigger::Fanfare
            };
            let with_form = |form_pp, own_pp| {
                let mut under_test = follower(when(pp(own_pp), hit()));
                under_test.cost = 8;
                under_test.alt_forms = vec![CardId::new(FORM)];
                let mut table = table(under_test, 2);
                table.0.insert(CardDef {
                    id: CardId::new(FORM),
                    name: "cheaper form".to_string(),
                    kind,
                    cost: 1,
                    abilities: vec![Ability::new(trigger, when(pp(form_pp), hit()))],
                    ..Default::default()
                });
                ask(&table)
            };
            assert_eq!(with_form(2, 3), Ok(true));
            assert_eq!(with_form(3, 2), Ok(false));
        }
    }

    #[test]
    fn no_ability_is_run_before_the_condition_is_read() {
        let draw_then = spell(Effect::Seq(vec![
            Effect::Draw(1.into()),
            when(Cond::HandCountAtLeast(1), hit()),
        ]));
        let hurt_then = spell(Effect::Seq(vec![
            Effect::Damage(Target::OwnLeader, 5.into()),
            when(Cond::OwnLeaderLifeAtMost(15), hit()),
        ]));
        for card in [draw_then, hurt_then] {
            let table = table(card, 2);
            let before = table.1.state_hash();
            assert_eq!(ask(&table), Ok(false));
            assert_eq!(table.1.state_hash(), before, "the board is not changed");
        }
    }
}

mod after_the_play {
    use super::*;

    #[test]
    fn the_board_counts_the_card_that_entered() {
        let card = || follower(when(Cond::OwnBoardAtLeast(2), hit()));
        let mut table = table(card(), 2);
        assert_eq!(ask(&table), Ok(false));
        player_mut(&mut table.1, Seat::First).board.push(make_unit(
            2,
            OTHER,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            0,
        ));
        assert_eq!(ask(&table), Ok(true));
    }

    #[test]
    fn rally_does_not_count_the_card_being_played() {
        let card = follower(when(Cond::RallyAtLeast(1), hit()));
        let mut table = table(card, 2);
        assert_eq!(ask(&table), Ok(false), "[rule:rally.not-self]");
        player_mut(&mut table.1, Seat::First)
            .tally
            .followers_entered = 1;
        assert_eq!(ask(&table), Ok(true));
    }

    #[test]
    fn combo_counts_the_play() {
        let card = spell(when(Cond::ComboAtLeast(3), hit()));
        let mut table = table(card, 2);
        player_mut(&mut table.1, Seat::First).combo = 2;
        assert_eq!(ask(&table), Ok(true));
        player_mut(&mut table.1, Seat::First).combo = 1;
        assert_eq!(ask(&table), Ok(false));
    }
}

mod unseen {
    use super::*;

    /// プレイ後の手札は両者とも1枚。元のコストは自分が7で、相手は `opponent_card` による。
    fn comparing(effect: Effect, opponent_card: u32) -> Result<bool, Unseen> {
        let mut table = table(spell(effect), 2);
        player_mut(&mut table.1, Seat::First)
            .hand
            .push(make_hand_card(2, OTHER));
        player_mut(&mut table.1, Seat::Second).hand = vec![make_hand_card(3, opponent_card)];
        ask(&table)
    }

    #[test]
    fn a_condition_about_the_opponent_hand_is_unknown_whatever_it_holds() {
        let card = || when(Cond::HandTopOriginalCostsExceed(1), hit());
        assert_eq!(comparing(card(), 1), Err(Unseen));
        assert_eq!(comparing(card(), 10), Err(Unseen));
    }

    #[test]
    fn a_met_condition_wins_over_an_unknown_one() {
        let both = |n| {
            Effect::Seq(vec![
                when(Cond::HandTopOriginalCostsExceed(1), hit()),
                when(pp(n), hit()),
            ])
        };
        assert_eq!(comparing(both(2), 1), Ok(true));
        assert_eq!(comparing(both(3), 1), Err(Unseen));
    }
}
