//! ビショップ（Haven）のカード。

use alloc::boxed::Box;
use alloc::vec;

use cardsim_core::effect::{Event, EvolveKind, FaithGain, Target::*};
use cardsim_core::{
    Ability, Actor, AllyFilter, AttackTargetKind, CardDb, CardFilter, CardId, CardKind,
    ChoiceFilter::*, Cond, Effect::*, EvolutionKind, EvolutionMethod, Keywords, Rewrite, Tribes,
    Trigger, Trigger::*, TurnSide, Until, Value, Watch, Zone,
};

use crate::Registry;
use crate::revision::{PATCH_6_2, PATCH_11_0};
use crate::tokens::{CLUE, SNOW_KNIGHT};

pub(crate) fn install(db: &mut CardDb) {
    register(db);
}

pub(crate) fn register(r: &mut impl Registry) {
    // 《文面:90061110》
    r.card(HOLY_FALCON.raw()).keywords(Keywords::STORM);

    // 《文面:90061130》
    r.card(REGAL_FALCON.raw()).keywords(Keywords::STORM);

    // 《文面:90061120》
    r.card(HOLYFLAME_TIGER.raw()).keywords(Keywords::RUSH);

    // 《文面:10061120》
    r.card(PURE_WHITE_FOX.raw()).keywords(Keywords::WARD);

    // 《文面:90064110》
    r.card(PALADIN_TOKEN.raw()).keywords(Keywords::WARD);

    // 《文面:10662110》
    r.card(REVERENT_ANOINTER.raw())
        .keywords(Keywords::RUSH | Keywords::BANE);

    // 《文面:10662112》
    r.script(
        10662112,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Summon(REVERENT_ANOINTER, 1.into()),
        )],
    )
    .countdown(3);

    // 《文面:10661110》
    r.script(
        DEVOUT_COWARD.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::Entered),
            Heal(OwnLeader, 2.into()),
        )],
    )
    .keywords(Keywords::WARD | Keywords::BANE);

    // 《文面:10661112》
    r.script(
        10661112,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Summon(DEVOUT_COWARD, 1.into()),
        )],
    )
    .countdown(3);

    // 《文面:10663110》
    r.script(
        WORSHIP_PALADIN.raw(),
        &[],
        vec![
            Ability::new(Fanfare, Summon(WORSHIP_PALADIN, 1.into())),
            Ability::new(Evolve, Destroy(Chosen(0))).choose(EnemyFollower, 1),
        ],
    )
    .keywords(Keywords::BANE | Keywords::AURA);

    // 《文面:10663112》
    r.script(
        10663112,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Summon(WORSHIP_PALADIN, 1.into()),
        )],
    )
    .countdown(3);

    // 《文面:10962120》
    r.card(MIRACLE_ALMIRAJ.raw()).keywords(Keywords::STORM);

    // 《文面:10962122》
    r.script(
        10962122,
        &[],
        vec![
            Ability::new(Trigger::last_words(), Summon(MIRACLE_ALMIRAJ, 1.into())),
            Ability::new(Engage(1), AddCountdown((-1).into())),
        ],
    )
    .countdown(3);

    // 《文面:10061110》
    r.script(
        HEALING_SISTER.raw(),
        &[],
        vec![Ability::new(Fanfare, Heal(OwnLeader, 5.into()))],
    )
    .keywords(Keywords::WARD);

    // 《文面:10061130》
    r.script(
        10061130,
        &[],
        vec![
            Ability::new(Fanfare, Buff(Chosen(0), 1, 1)).choose(OtherAllyFollower, 1),
            Ability::new(Evolve, Buff(Chosen(0), 1, 1)).choose(OtherAllyFollower, 1),
        ],
    );

    // 《文面:10061210》
    r.script(
        10061210,
        &[],
        vec![
            Ability::new(Trigger::last_words(), Summon(REGAL_FALCON, 1.into())),
            Ability::new(Engage(2), AddCountdown((-2).into())),
        ],
    )
    .countdown(2);

    // 《文面:10062110》
    r.script(
        10062110,
        &[],
        vec![
            Ability::new(
                Evolve,
                If(
                    Cond::Not(Box::new(Cond::SuperEvolving)),
                    Box::new(Banish(Chosen(0))),
                ),
            )
            .choose(
                EnemyFollowerLifeAtMost(3),
                Value::when(Cond::SuperEvolving, 0, 1),
            ),
            Ability::new(SuperEvolve, Banish(EnemyFollowersLifeAtMost(3))),
        ],
    );

    // 《文面:10062120》
    r.script(
        10062120,
        &[],
        vec![Ability::new(
            Watch::on(Event::Engaged)
                .by(Actor::Ally)
                .kind(CardKind::Amulet),
            Grant(This, Keywords::STORM.into()),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:10062210》
    r.script(
        10062210,
        &[],
        vec![
            Ability::new(Trigger::last_words(), Summon(HOLY_FALCON, 1.into())),
            Ability::new(Engage(1), AddCountdown((-1).into())),
        ],
    )
    .countdown(4);

    // 《文面:10461110》
    r.script(
        10461110,
        &[],
        vec![Ability::new(
            Watch::on(Event::Engaged)
                .by(Actor::Ally)
                .kind(CardKind::Amulet),
            Grant(This, Keywords::DRAIN.into()),
        )],
    )
    .keywords(Keywords::STORM);

    // 《文面:10461120》
    r.script(
        10461120,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                If(Cond::ThisEvolved, Box::new(Damage(AllFollowers, 2.into()))),
            ),
            Ability::new(
                Evolve,
                Grant(This, Rewrite::CannotAttack.until(Until::EndOfTurn)),
            ),
        ],
    );

    // 《文面:10461210》
    r.script(
        LILIE_LIGHTS.raw(),
        &[],
        vec![
            Ability::new(
                Engage(2),
                Seq(vec![
                    Destroy(This),
                    Transform(Chosen(0), LILIE_LIGHTS),
                    Draw(1.into()),
                ]),
            )
            .choose(AllyFollower, 1),
        ],
    );

    // 《文面:10462110》
    r.script(
        10462110,
        &[6],
        vec![
            Ability::new(Fanfare, If(Cond::Enhanced(6), Box::new(Buff(This, 0, 10)))),
            Ability::new(Evolve, Destroy(Chosen(0))).choose(EnemyDamagedFollower, 1),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10462120》
    r.script(
        10462120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                SummonFromDeck {
                    filter: CardFilter {
                        kind: Some(CardKind::Follower),
                        class: Some(cardsim_core::Class::Haven),
                        max_cost: Some(2),
                        ..Default::default()
                    },
                    count: 1,
                    distinct: false,
                },
            ),
            Ability::new(
                SuperEvolve,
                Grant(OtherAllyFollowers, Keywords::BARRIER.into()),
            ),
        ],
    );

    // 《文面:10462210》
    r.script(
        10462210,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Engaged)
                    .by(Actor::Ally)
                    .at(Zone::HAND)
                    .kind(CardKind::Amulet)
                    .tribe(Tribes::NONE),
                ModifyCost(This, -1),
            ),
            Ability::new(
                Engage(0),
                Seq(vec![
                    Destroy(This),
                    EvolveTargets(Chosen(0), EvolveKind::Evolve),
                ]),
            )
            .choose(OtherAllyUnevolvedFollower, 1),
        ],
    );

    // 《文面:10463110》
    r.script(
        10463110,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Engaged)
                    .by(Actor::Ally)
                    .kind(CardKind::Amulet),
                Heal(OwnLeader, 1.into()),
            ),
            Ability::new(Evolve, Damage(Chosen(0), 3.into())).choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10463210》
    r.script(
        10463210,
        &[],
        vec![
            Ability::new(
                Engage(0),
                Seq(vec![
                    Destroy(This),
                    Modes(vec![Destroy(RandomEnemyFollowers(1)), Draw(2.into())]),
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:10464110》
    r.script(
        10464110,
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            If(
                Cond::SuperEvolveTurn,
                Box::new(EvolveTargets(
                    RandomAllyWhere(
                        AllyFilter {
                            unevolved: true,
                            not_attacked: true,
                            ..Default::default()
                        },
                        1,
                    ),
                    EvolveKind::Evolve,
                )),
            ),
        )],
    )
    .keywords(Keywords::WARD)
    .rewrite(Rewrite::CannotAttack);

    // 《文面:10464120》
    r.script(
        10464120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Banish(Chosen(0)),
                    If(
                        Cond::GaugeAtLeast(15),
                        Box::new(EvolveTargets(This, EvolveKind::SuperEvolve)),
                    ),
                ]),
            )
            .choose(EnemyFollower, 2),
        ],
    )
    .keywords(Keywords::WARD)
    .rewrite(Rewrite::DamageCap { at_least: 4, to: 3 });

    // 《文面:10561110》
    r.script(
        10561110,
        &[],
        vec![
            Ability::new(Fanfare, Damage(Chosen(0), 2.into())).choose(EnemyFollower, 1),
            Ability::new(Evolve, Damage(Chosen(0), 2.into())).choose(EnemyFollower, 1),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10561120》
    r.script(
        10561120,
        &[4],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::Enhanced(4),
                    Box::new(Seq(vec![
                        Draw(1.into()),
                        Grant(This, Keywords::BANE.into()),
                    ])),
                ),
            ),
            Ability::new(
                Watch::on(Event::Drawn).by(Actor::Ally),
                If(Cond::OwnTurn, Box::new(Grant(This, Keywords::RUSH.into()))),
            ),
        ],
    );

    // 《文面:10561310》
    r.script(
        10561310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![RandomHandToDeck(1), Draw(3.into())]),
        )],
    );

    // 《文面:10562110》
    r.script(
        IMMOVABLE_PALADIN.raw(),
        &[],
        vec![Ability::new(Fanfare, Summon(IMMOVABLE_PALADIN, 3.into()))],
    )
    .keywords(Keywords::WARD);

    // 《文面:10562120》
    r.script(
        10562120,
        &[],
        vec![
            Ability::new(Fanfare, Draw(1.into())),
            Ability::new(
                Watch::on(Event::Drawn).by(Actor::Ally),
                If(Cond::OwnTurn, Box::new(Damage(EnemyFollowers, 1.into()))),
            ),
            Ability::new(Evolve, Draw(1.into())),
        ],
    );

    // 《文面:10562210》
    r.script(
        10562210,
        &[],
        vec![Ability::new(
            Engage(0),
            Seq(vec![Destroy(This), Draw(Value::AllyWardFollowerCount)]),
        )],
    );

    // 《文面:10563110》
    r.script(
        10563110,
        &[],
        vec![
            Ability::new(Fanfare, Heal(OwnLeader, 1.into())),
            Ability::new(
                Watch::on(Event::LeaderHealed).by(Actor::Ally),
                If(Cond::OwnTurn, Box::new(Summon(PURE_WHITE_FOX, 1.into()))),
            ),
            Ability::new(Evolve, Heal(OwnLeader, 1.into())),
            Ability::new(SuperEvolve, Heal(OwnLeader, 1.into())),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10563210》
    r.script(
        10563210,
        &[],
        vec![
            Ability::new(Fanfare, Damage(Chosen(0), 5.into())).choose(EnemyFollower, 1),
            Ability::new(
                Engage(0),
                Seq(vec![Destroy(This), RandomHandToDeck(2), Draw(2.into())]),
            ),
        ],
    );

    // 《文面:10564110》
    r.script(
        10564110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Modes(vec![
                    EvolveTargets(This, EvolveKind::Evolve),
                    Seq(vec![
                        Remember(RandomAllyWhere(
                            AllyFilter {
                                other: true,
                                unevolved: true,
                                keywords: Keywords::WARD,
                                ..Default::default()
                            },
                            1,
                        )),
                        EvolveTargets(Remembered, EvolveKind::Evolve),
                        Buff(Remembered, 1, 1),
                    ]),
                ]),
            )
            .choose(Mode(2), 1),
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                If(Cond::ThisEvolved, Box::new(Buff(OtherFollowers, -1, -1))),
            ),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10564120》
    r.script(
        10564120,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                GainCrest {
                    crest: KUKISHIRO_CREST,
                    enemy: false,
                },
                RandomHandToDeck(2),
                Draw(2.into()),
            ]),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10564122》
    r.script(
        KUKISHIRO_CREST.raw(),
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Drawn).by(Actor::Ally).cost_in(0b0010_1010),
                If(
                    Cond::OwnTurn,
                    Box::new(SummonOneOf {
                        cards: [PURE_WHITE_FOX, HOLY_FALCON],
                        enemy: false,
                    }),
                ),
            ),
            Ability::new(
                Watch::on(Event::Drawn).by(Actor::Ally).cost_in(0b0101_0100),
                If(
                    Cond::OwnTurn,
                    Box::new(SummonOneOf {
                        cards: [PURE_WHITE_FOX, HOLY_FALCON],
                        enemy: true,
                    }),
                ),
            ),
        ],
    );

    // 《文面:10661210》
    r.script(
        DEFILED_HOLY_WATER.raw(),
        &[],
        vec![
            Ability::new(
                Trigger::last_words(),
                Seq(vec![Draw(1.into()), Destroy(RandomEnemyFollowers(1))]),
            ),
            Ability::new(Engage(1), AddCountdown((-1).into())),
        ],
    )
    .countdown(3);

    // 《文面:10661310》
    r.script(
        10661310,
        &[],
        vec![Ability::new(
            Spell,
            DrawFiltered(
                CardFilter {
                    kind: Some(CardKind::Amulet),
                    ..Default::default()
                },
                2,
            ),
        )],
    );

    // 《文面:10662120》
    r.script(
        10662120,
        &[],
        vec![
            Ability::new(Fanfare, Summon(HOLY_FALCON, 1.into())),
            Ability::new(Evolve, Summon(HOLY_FALCON, 1.into())),
        ],
    );

    // 《文面:10662210》
    r.script(
        10662210,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Seq(vec![
                Draw(2.into()),
                Damage(EnemyFollowers, 2.into()),
                Heal(OwnLeader, 2.into()),
            ]),
        )],
    )
    .countdown(4);

    // 《文面:10663210》
    r.script(
        SUBLIME_SCRIPTURE.raw(),
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Destroy(Chosen(0)),
                    If(
                        Cond::ChoseAlly(0, CardKind::Amulet),
                        Box::new(RecoverPp(2.into())),
                    ),
                ]),
            )
            .choose(BoardCard, 1),
            Ability::new(
                Trigger::last_words(),
                SummonDestroyedAmulets {
                    max_cost: 2,
                    last_words: true,
                    count: 1,
                    distinct: false,
                    highest_cost: false,
                },
            ),
        ],
    )
    .countdown(2);

    // 《文面:10664110》
    r.script(
        10664110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                SummonDestroyedAmulets {
                    max_cost: 2,
                    last_words: true,
                    count: 2,
                    distinct: true,
                    highest_cost: false,
                },
            ),
            Ability::new(
                SuperEvolve,
                Seq(vec![
                    Destroy(Chosen(0)),
                    If(
                        Cond::ChoseAlly(0, CardKind::Amulet),
                        Box::new(Damage(EnemyFollowers, 3.into())),
                    ),
                ]),
            )
            .choose(BoardCard, 1),
        ],
    );

    // 《文面:10664120》
    r.script(
        10664120,
        &[],
        vec![
            Ability::new(Fanfare, Destroy(Chosen(0))).choose(BoardCard, 3),
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                PayFaith {
                    cost: 10,
                    then: Box::new(AddToHand(ABYSS_OF_HEAVENLY_SCRIPTURE, 1.into())),
                },
            ),
        ],
    )
    .keywords(Keywords::WARD)
    .faith(0, FaithGain::AmuletDestroyed);

    // 《文面:90064320》
    // 「…なら、」は続く「手札に加える」にもかかる [rule:resolve.if-covers-rest]。手札に加えるのは、自分のアミュレットを壊したときだけ。
    r.script(
        ABYSS_OF_HEAVENLY_SCRIPTURE.raw(),
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Destroy(Chosen(0)),
                    If(
                        Cond::ChoseAlly(0, CardKind::Amulet),
                        Box::new(Seq(vec![
                            Damage(EnemyLeader, 2.into()),
                            AddToHand(ABYSS_OF_HEAVENLY_SCRIPTURE, 1.into()),
                        ])),
                    ),
                ]),
            )
            .choose(BoardCard, 1),
        ],
    );

    // 《文面:10761110》
    r.script(
        COMMERCIAL_SUPPORTER.raw(),
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::OwnAmuletsAtLeast(3),
                    Box::new(Summon(COMMERCIAL_SUPPORTER, 1.into())),
                ),
            ),
            Ability::new(Trigger::last_words(), Draw(1.into())),
        ],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10761120》
    r.script(
        10761120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                DrawFiltered(
                    CardFilter {
                        kind: Some(CardKind::Amulet),
                        ..Default::default()
                    },
                    2,
                ),
            ),
            Ability::new(Evolve, Damage(EnemyFollowers, Value::HandAmuletCount)),
        ],
    );

    // 《文面:10761210》
    r.script(
        SUNLIGHT_EARRING.raw(),
        &[],
        vec![
            Ability::new(Fanfare, Seq(vec![HandToDeck(0), Draw(1.into())])).choose(AllyHandCard, 1),
            Ability::new(
                Engage(0),
                Seq(vec![Destroy(This), HandToDeck(0), Draw(1.into())]),
            )
            .choose(AllyHandCard, 1),
        ],
    );

    // 《文面:10762110》
    r.script(
        10762110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::OwnAmuletsAtLeast(3),
                    Box::new(Damage(Chosen(0), 5.into())),
                ),
            )
            .choose(EnemyFollower, Value::when(Cond::OwnAmuletsAtLeast(3), 1, 0)),
        ],
    );

    // 《文面:10762120》
    r.script(
        10762120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Banish(Chosen(0)),
                    If(
                        Cond::OwnAmuletsAtLeast(3),
                        Box::new(Heal(OwnLeader, 3.into())),
                    ),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    )
    .keywords(Keywords::STORM);

    // 《文面:10762210》
    r.script(
        10762210,
        &[4],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::Enhanced(4),
                    Box::new(Damage(EnemyFollowers, 1.into())),
                ),
            ),
            Ability::new(
                Engage(0),
                Seq(vec![Destroy(This), Damage(EnemyFollowers, 1.into())]),
            ),
        ],
    );

    // 《文面:10763110》
    r.script(
        10763110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::OwnAmuletsAtLeast(3),
                    Box::new(Seq(vec![
                        EvolveTargets(This, EvolveKind::Evolve),
                        Grant(This, Keywords::BARRIER.into()),
                    ])),
                ),
            ),
            Ability::new(Trigger::last_words(), Heal(OwnLeader, 3.into())),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10763210》
    r.script(
        10763210,
        &[],
        vec![
            Ability::new(Fanfare, Damage(Chosen(0), 4.into())).choose(EnemyFollower, 1),
            Ability::new(
                Engage(0),
                Seq(vec![Destroy(This), Damage(Chosen(0), 2.into())]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10764110》
    r.script(
        10764110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(MOONLIT_RING, 1.into())),
            Ability::new(Evolve, AddCountdownTo(RandomAllyNamed(MOONLIT_RING, 1), 1)),
        ],
    );

    // 《文面:90064210》
    r.script(
        MOONLIT_RING.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            If(
                Cond::OwnAmuletsAtLeast(3),
                Box::new(Damage(EnemyFollowersAndLeader, 3.into())),
            ),
        )],
    )
    .keywords(Keywords::AURA)
    .countdown(1);

    // 《文面:10764120》
    r.script(
        10764120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Banish(Chosen(0)),
                    If(
                        Cond::OwnAmuletsAtLeast(3),
                        Box::new(Heal(OwnLeader, 3.into())),
                    ),
                ]),
            )
            .choose(EnemyFollower, 1),
            Ability::new(
                SuperEvolve,
                Seq(vec![
                    Banish(Chosen(0)),
                    If(
                        Cond::OwnAmuletsAtLeast(3),
                        Box::new(Heal(OwnLeader, 3.into())),
                    ),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    )
    .keywords(Keywords::WARD | Keywords::AURA);

    // 《文面:10861110》
    r.script(
        10861110,
        &[],
        vec![
            Ability::new(Trigger::last_words(), Draw(1.into())),
            Ability::new(
                Evolve,
                Seq(vec![LoseAbilities(Chosen(0)), Damage(Chosen(0), 2.into())]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10861120》
    r.script(
        10861120,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                Summon(HEALING_SISTER, 1.into()),
                Buff(Summoned, 2, -2),
                Grant(Summoned, Keywords::STORM.into()),
            ]),
        )],
    );

    // 《文面:10861130》
    r.script(
        10861130,
        &[],
        vec![
            Ability::new(Fanfare, Destroy(Chosen(0))).choose(EnemyFollower, 1),
            Ability::new(Evolve, Destroy(Chosen(0))).choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10862110》
    r.script(
        APOSTLE_OF_THE_SUN.raw(),
        &[],
        vec![
            Ability::new(
                Trigger::last_words(),
                Seq(vec![
                    Summon(APOSTLE_OF_THE_SUN, 1.into()),
                    LoseLastWords(Summoned),
                ]),
            ),
            Ability::new(SuperEvolve, Destroy(Chosen(0))).choose(EnemyFollower, 1),
        ],
    )
    .keywords(Keywords::WARD | Keywords::AURA);

    // 《文面:10862120》
    r.script(
        10862120,
        &[],
        vec![Ability::new(
            Watch::on(Event::Evolved {
                kind: EvolutionKind::SuperEvolved,
                method: EvolutionMethod::Either,
            })
            .by(Actor::Ally)
            .at(Zone::HAND)
            .kind(CardKind::Follower),
            ModifyCost(This, -3),
        )],
    )
    .keywords(Keywords::RUSH | Keywords::BANE);

    // 《文面:10862310》
    r.script(
        10862310,
        &[5],
        vec![
            Ability::new(
                Spell,
                If(
                    Cond::Not(Box::new(Cond::Enhanced(5))),
                    Box::new(Banish(Chosen(0))),
                ),
            )
            .choose(
                EnemyFollowerLifeAtMost(3),
                Value::when(Cond::Enhanced(5), 0, 1),
            ),
            Ability::new(
                Spell,
                If(
                    Cond::Enhanced(5),
                    Box::new(Banish(EnemyFollowersLifeAtMost(3))),
                ),
            ),
        ],
    );

    // 《文面:10863110》
    r.script(
        10863110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::OwnEvolvedFollower,
                    Box::new(EvolveTargets(This, EvolveKind::Evolve)),
                ),
            ),
            Ability::new(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either,
                }),
                Repeat(2, Box::new(Damage(RandomEnemyFollowers(1), 1.into()))),
            ),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10863210》
    r.script(
        10863210,
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Seq(vec![
                Draw(1.into()),
                If(
                    Cond::OwnEvolvedFollower,
                    Box::new(Heal(
                        OwnLeader,
                        Value::when(Cond::OwnSuperEvolvedFollower, 2, 1),
                    )),
                ),
            ]),
        )],
    )
    .countdown(2);

    // 《文面:10864110》
    r.script(
        10864110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    SummonFromDeck {
                        filter: CardFilter {
                            kind: Some(CardKind::Follower),
                            max_cost: Some(2),
                            ..Default::default()
                        },
                        count: 1,
                        distinct: false,
                    },
                    EvolveTargets(Summoned, EvolveKind::SuperEvolve),
                ]),
            ),
            Ability::new(
                SuperEvolve,
                GainCrest {
                    crest: VERDILIA_CASTEL_CREST,
                    enemy: false,
                },
            ),
        ],
    );

    // 《文面:10864112》
    r.script(
        VERDILIA_CASTEL_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::Attacked {
                target: AttackTargetKind::Follower,
            })
            .by(Actor::Ally)
            .kind(CardKind::Follower)
            .tribe(Tribes::NONE)
            .super_evolved(),
            Grant(Entering, Rewrite::AttacksPerTurn(2).until(Until::EndOfTurn)),
        )],
    );

    // 《文面:10864120》
    // 「その能力が働く。」の文が「これに3ダメージ」より前なので、モードを先に処理する [rule:mode.at-trigger-sentence]。
    r.script(
        LITHELIEL.raw(),
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Modes(vec![
                        Damage(EnemyFollowers, 3.into()),
                        Damage(EnemyLeader, 3.into()),
                        Heal(OwnLeader, 3.into()),
                    ]),
                    Damage(This, 3.into()),
                ]),
            )
            .choose(Mode(3), 1),
            Ability::new(
                Evolve,
                GainCrest {
                    crest: LITHELIEL_CREST,
                    enemy: false,
                },
            ),
        ],
    );

    // 《文面:10864122》
    r.script(
        LITHELIEL_CREST.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Seq(vec![
                Summon(LITHELIEL, 1.into()),
                EvolveTargets(Summoned, EvolveKind::Evolve),
            ]),
        )],
    )
    .countdown(1);

    // 《文面:10961110》
    r.script(
        10961110,
        &[],
        vec![Ability::new(
            Watch::on(Event::LeaderHealed).by(Actor::Ally),
            If(
                Cond::OwnTurn,
                Box::new(EvolveTargets(This, EvolveKind::Evolve)),
            ),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:10961120》
    r.script(
        PERYTON.raw(),
        &[],
        vec![Ability::new(Fanfare, Summon(PERYTON, 2.into()))],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10961210》
    r.script(
        10961210,
        &[],
        vec![
            Ability::new(
                Trigger::last_words(),
                Seq(vec![
                    Summon(HOLYFLAME_TIGER, 1.into()),
                    Damage(RandomEnemyFollowers(1), 4.into()),
                ]),
            ),
            Ability::new(Engage(3), AddCountdown((-3).into())),
        ],
    )
    .countdown(3);

    // 《文面:10962110》
    r.script(
        10962110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Grant(This, Keywords::AMBUSH.until(Until::OpponentTurnEnd)),
            ),
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Heal(OwnLeader, 1.into()),
            ),
        ],
    );

    // 《文面:10962310》
    r.script(
        10962310,
        &[],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    Damage(RandomEnemyFollowers(1), 3.into()),
                    Heal(OwnLeader, 2.into()),
                ]),
            )
            .choose(
                Mode(2),
                Value::when(Cond::OwnCardOriginalCostAtLeast(6), 2, 1),
            ),
        ],
    );

    // 《文面:10963110》
    r.script(
        10963110,
        &[],
        vec![
            Ability::new(Fanfare, Heal(OwnLeader, 2.into())),
            Ability::new(
                Watch::on(Event::LeaderHealed).by(Actor::Ally),
                If(Cond::OwnTurn, Box::new(Destroy(RandomEnemyFollowers(1)))),
            ),
            Ability::new(SuperEvolve, Heal(OwnLeader, 2.into())),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10963210》
    r.script(
        10963210,
        &[],
        vec![
            Ability::new(Fanfare, Destroy(AllFollowers)),
            Ability::new(
                Engage(1),
                Seq(vec![
                    Destroy(This),
                    Draw(1.into()),
                    Heal(OwnLeader, 1.into()),
                ]),
            ),
        ],
    );

    // 《文面:10964110》
    r.script(
        10964110,
        &[],
        vec![
            Ability::new(Fanfare, Destroy(Chosen(0))).choose(EnemyFollower, 1),
            Ability::new(
                Evolve,
                GainCrest {
                    crest: ELLERDE_CREST,
                    enemy: false,
                },
            ),
        ],
    );

    // 《文面:10964112》
    r.script(
        ELLERDE_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            If(
                Cond::OwnCardOriginalCostAtLeast(6),
                Box::new(Seq(vec![
                    Damage(EnemyLeader, 1.into()),
                    Heal(OwnLeader, 1.into()),
                ])),
            ),
        )],
    );

    // 《文面:10964120》
    r.script(
        10964120,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Destroyed)
                    .by(Actor::Ally)
                    .kind(CardKind::Amulet),
                InTurn(vec![
                    Damage(RandomEnemyFollowers(2), 3.into()),
                    Heal(OwnLeader, 2.into()),
                    Summon(HOLY_FALCON, 1.into()),
                ]),
            ),
            Ability::new(Evolve, Destroy(AllyAmulets)),
        ],
    );

    // 《文面:10161110》
    r.script(
        10161110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                DrawFiltered(
                    CardFilter {
                        kind: Some(CardKind::Amulet),
                        ..CardFilter::ANY
                    },
                    1,
                ),
            ),
            Ability::new(Evolve, ModifyCost(Chosen(0), -1)).choose(AllyHandAmulet, 1),
        ],
    );

    // 《文面:10161120》
    r.card(10161120)
        .keywords(Keywords::WARD | Keywords::BARRIER);

    // 《文面:10161130》
    r.script(
        10161130,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![Draw(2.into()), Heal(OwnLeader, 2.into())]),
        )],
    );

    // 《文面:10161140》
    r.script(
        10161140,
        &[],
        vec![Ability::new(
            Watch::on(Event::Engaged)
                .by(Actor::Ally)
                .kind(CardKind::Amulet),
            BuffUntilEndOfTurn(This, 1),
        )],
    )
    .keywords(Keywords::AURA);

    // 《文面:10161210》
    r.script(
        10161210,
        &[],
        vec![
            Ability::new(Trigger::last_words(), Draw(2.into())),
            Ability::new(Engage(1), AddCountdown((-1).into())),
        ],
    )
    .countdown(3);

    // 《文面:10161310》
    r.script(
        10161310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Damage(EnemyFollowers, 3.into()),
                Summon(HOLY_FALCON, 1.into()),
            ]),
        )],
    );

    // 《文面:10162110》
    r.script(
        10162110,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Destroyed)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .keyword(Keywords::WARD),
                Buff(This, 1, 1),
            ),
            Ability::new(Evolve, Grant(This, Keywords::BARRIER.into())),
        ],
    );

    // 《文面:10162120》
    r.script(
        10162120,
        &[],
        vec![
            Ability::new(Trigger::clash(), Damage(EnemyLeader, 1.into())),
            Ability::new(SuperEvolve, Grant(This, Rewrite::AttacksPerTurn(2).into())),
        ],
    );

    // 《文面:10162130》
    // （文面にコストの上限が無いので `max_cost` は u8::MAX。`highest_cost` が「元のコスト最大」。）
    r.script(
        10162130,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            SummonDestroyedAmulets {
                max_cost: u8::MAX,
                last_words: false,
                count: 1,
                distinct: false,
                highest_cost: true,
            },
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:10162210》
    r.script(
        10162210,
        &[],
        vec![
            Ability::new(
                Engage(1),
                Seq(vec![Buff(Chosen(0), 1, 1), Heal(OwnLeader, 1.into())]),
            )
            .choose(AllyFollower, 1),
        ],
    );

    // 《文面:10162220》
    r.script(
        10162220,
        &[],
        vec![
            Ability::new(
                Engage(0),
                Seq(vec![
                    Destroy(This),
                    Damage(Chosen(0), 4.into()),
                    Heal(OwnLeader, 1.into()),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10163110》
    // 文面は「Xダメージ」で「割りふる」ではないので、フォロワーすべてにもリーダーにもXずつ。
    // フォロワーとリーダーは同じ段 [rule:damage.followers-and-leader]。
    // Xは段の始まりで1度だけ読む。
    r.script(
        10163110,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                Destroy(AllyAmulets),
                Damage(EnemyFollowersAndLeader, Value::DestroyedCount),
            ]),
        )],
    );

    // 《文面:10163120》
    r.script(
        10163120,
        &[],
        vec![Ability::new(Evolve, Destroy(Chosen(0))).choose(EnemyFollower, 1)],
    )
    .keywords(Keywords::AMBUSH);

    // 《文面:10163130》
    r.script(
        LAPIS.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            GainCrest {
                crest: LAPIS_CREST,
                enemy: false,
            },
        )],
    );

    // 《文面:10163132》
    r.script(
        LAPIS_CREST.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Seq(vec![
                Summon(LAPIS, 1.into()),
                Grant(Summoned, Keywords::STORM.into()),
            ]),
        )],
    )
    .countdown(2);

    // 《文面:10163210》
    r.script(
        10163210,
        &[],
        vec![
            Ability::new(Trigger::last_words(), Summon(HOLYFLAME_TIGER, 1.into())),
            Ability::new(Engage(1), AddCountdown((-1).into())),
        ],
    )
    .countdown(2);

    // 《文面:10163220》
    r.script(
        10163220,
        &[],
        vec![Ability::new(
            Engage(0),
            Seq(vec![Destroy(This), Destroy(AllFollowers)]),
        )],
    );

    // 《文面:10164110》
    r.script(
        10164110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Discard(0),
                    SummonFromDeck {
                        filter: CardFilter {
                            kind: Some(CardKind::Amulet),
                            max_cost: Some(3),
                            ..CardFilter::ANY
                        },
                        count: 3,
                        distinct: true,
                    },
                ]),
            )
            .choose(AllyHandCard, 1),
            Ability::new(
                SuperEvolve,
                Seq(vec![
                    Destroy(RandomEnemyMaxAtk(1)),
                    Damage(EnemyFollowers, 1.into()),
                ]),
            ),
        ],
    );

    // 《文面:10164120》
    r.script(
        10164120,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                Damage(EnemyFollowers, 6.into()),
                Buff(OtherAllyFollowers, 2, 4),
            ]),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:10164130》
    r.script(
        10164130,
        &[],
        vec![
            Ability::new(Fanfare, Heal(OwnLeader, 3.into())),
            Ability::new(Evolve, Damage(EnemyFollowers, 3.into())),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10261110》
    r.script(
        10261110,
        &[],
        vec![Ability::new(Evolve, Destroy(Chosen(0))).choose(EnemySuperEvolvedFollower, 1)],
    )
    .keywords(Keywords::WARD);

    // 《文面:10261210》
    r.script(
        10261210,
        &[],
        vec![Ability::new(
            Engage(1),
            Seq(vec![Destroy(This), Heal(OwnLeader, 4.into())]),
        )],
    );

    // 《文面:10262110》
    // （回数を1と2で切り替える `RepeatX`。条件は1度だけ読む。）
    r.script(
        10262110,
        &[],
        vec![Ability::new(
            Fanfare,
            RepeatX(
                Value::when(Cond::OwnAmuletsAtLeast(2), 2, 1),
                Box::new(Damage(RandomEnemyFollowers(1), 2.into())),
            ),
        )],
    );

    // 《文面:10262120》
    r.script(
        10262120,
        &[],
        vec![Ability::new(Fanfare, Banish(Chosen(0))).choose(EnemyFollower, 1)],
    );

    // 《文面:10262310》
    r.script(
        10262310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Buff(Chosen(0), 0, 1),
                    Damage(RandomEnemyFollowers(1), Value::ChosenLife(0)),
                ]),
            )
            .choose(AllyFollowerWithKeyword(Keywords::WARD), 1),
        ],
    );

    // 《文面:10263110》
    r.script(
        10263110,
        &[],
        vec![Ability::new(
            Trigger::strike(),
            If(
                Cond::OwnAmuletsAtLeast(2),
                Box::new(Destroy(RandomEnemyFollowersExceptEngaged(1))),
            ),
        )],
    )
    .keywords(Keywords::STORM);

    // 《文面:10263310》
    r.script(
        10263310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Heal(OwnLeader, 10.into()),
                GainCrest {
                    crest: GRACE_CREST,
                    enemy: false,
                },
            ]),
        )],
    );

    // 《文面:10263312》
    r.script(
        GRACE_CREST.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Damage(OwnLeader, 10.into()),
        )],
    )
    .countdown(2);

    // 《文面:10264110》
    r.script(
        10264110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                SummonFromDeck {
                    filter: CardFilter {
                        kind: Some(CardKind::Follower),
                        max_cost: Some(3),
                        ..CardFilter::ANY
                    },
                    count: 3,
                    distinct: true,
                },
            ),
            Ability::new(
                SuperEvolve,
                Seq(vec![
                    Buff(OtherAllyFollowers, 0, 2),
                    Grant(OtherAllyFollowers, Keywords::AURA.into()),
                ]),
            ),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10264120》
    r.script(
        10264120,
        &[],
        vec![
            Ability::new(Trigger::last_words(), Summon(PALADIN_TOKEN, 2.into())),
            Ability::new(
                Evolve,
                GainCrest {
                    crest: WILBERT_CREST,
                    enemy: false,
                },
            ),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10264122》
    r.script(
        WILBERT_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::Entered)
                .by(Actor::OtherAlly)
                .kind(CardKind::Follower)
                .keyword(Keywords::WARD),
            Buff(Entering, 1, 2),
        )],
    );

    // 《文面:10361110》
    r.script(
        10361110,
        &[],
        vec![Ability::new(
            Fanfare,
            GainCrest {
                crest: REST_AFFIRM_CREST,
                enemy: false,
            },
        )],
    );

    // 《文面:10361112》
    r.script(
        REST_AFFIRM_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            If(
                Cond::NoAllyFollowerAttackedThisTurn,
                Box::new(Seq(vec![
                    Remember(RandomAllyFollowers(1)),
                    Buff(Remembered, -2, 0),
                    Grant(Remembered, Keywords::WARD.into()),
                ])),
            ),
        )],
    )
    .countdown(4);

    // 《文面:10361120》
    r.script(
        10361120,
        &[],
        vec![Ability::new(
            Watch::on(Event::StatRaised),
            OncePerTurn(Box::new(Heal(OwnLeader, 1.into()))),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:10361310》
    r.script(
        10361310,
        &[8],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Damage(EnemyFollowers, 3.into()),
                If(
                    Cond::Enhanced(8),
                    Box::new(Seq(vec![Draw(3.into()), Heal(OwnLeader, 3.into())])),
                ),
            ]),
        )],
    );

    // 《文面:10362110》
    r.script(
        10362110,
        &[],
        vec![Ability::new(
            Fanfare,
            GainCrest {
                crest: REST_PRAYER_CREST,
                enemy: false,
            },
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:10362112》
    r.script(
        REST_PRAYER_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            If(
                Cond::NoAllyFollowerAttackedThisTurn,
                Box::new(Heal(OwnLeader, 1.into())),
            ),
        )],
    )
    .countdown(4);

    // 《文面:10362210》
    r.script(
        10362210,
        &[],
        vec![
            Ability::new(
                Trigger::last_words(),
                Seq(vec![
                    Heal(OwnLeader, 2.into()),
                    Grant(OwnLeader, Keywords::BARRIER.into()),
                ]),
            ),
            Ability::new(
                Engage(0),
                AddCountdown(Value::Neg(Box::new(Value::CrestCount))),
            ),
        ],
    )
    .countdown(4);

    // 《文面:10362220》
    r.script(
        10362220,
        &[],
        vec![
            Ability::new(
                Trigger::last_words(),
                Seq(vec![
                    Summon(HOLY_FALCON, 1.into()),
                    Summon(HOLYFLAME_TIGER, 1.into()),
                ]),
            ),
            Ability::new(Engage(1), AddCountdown((-1).into())),
        ],
    )
    .countdown(3);

    // 《文面:10363110》
    r.script(
        10363110,
        &[],
        vec![
            Ability::new(Fanfare, Destroy(Chosen(0))).choose(EnemyFollower, 1),
            Ability::new(
                Evolve,
                GainCrest {
                    crest: REST_UNITY_CREST,
                    enemy: false,
                },
            ),
        ],
    );

    // 《文面:10363112》
    r.script(
        REST_UNITY_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            If(
                Cond::NoAllyFollowerAttackedThisTurn,
                Box::new(DrawFiltered(
                    CardFilter {
                        kind: Some(CardKind::Follower),
                        life: Some(4),
                        ..CardFilter::ANY
                    },
                    1,
                )),
            ),
        )],
    )
    .countdown(4);

    // 《文面:10363210》
    r.script(
        10363210,
        &[],
        vec![
            Ability::new(
                Trigger::last_words(),
                Seq(vec![
                    SplitDamage(EnemyFollowersAndLeader, 4.into()),
                    Heal(OwnLeader, 4.into()),
                ]),
            ),
            Ability::new(
                Engage(0),
                AddCountdown(Value::Neg(Box::new(Value::CrestCount))),
            ),
        ],
    )
    .countdown(4);

    // 《文面:10364120》
    r.script(
        10364120,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(DESPAIR_TORRENT, 1.into())),
            Ability::new(
                Evolve,
                GainCrest {
                    crest: MARWYN_CREST,
                    enemy: false,
                },
            ),
        ],
    );

    // 《文面:90064310》
    r.script(
        DESPAIR_TORRENT.raw(),
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Banish(RandomEnemyFollowers(1)),
                AddAllCrestCountdown(1.into()),
            ]),
        )],
    );

    // 《文面:10364122》
    r.script(
        MARWYN_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            If(
                Cond::NoAllyFollowerAttackedThisTurn,
                Box::new(SplitDamage(EnemyFollowersAndLeader, Value::CrestCount)),
            ),
        )],
    );

    // 《文面:10261120》
    // 与えられたテキストの「自分」は与えられたカードの持ち主。
    // 超進化したフォロワーは自分のターン終了時の能力では破壊されない《カードQ&A:10261120》。
    r.script(
        10261120,
        &[],
        vec![
            Ability::new(Fanfare, GrantText(Chosen(0), 1)).choose(EnemyFollower, 1),
            // 与えるテキスト（このカード自身は働かない）。
            Ability::granted(Watch::on(Event::TurnEnd(TurnSide::Own)), Destroy(This)),
        ],
    );

    // 《文面:10364110》
    r.script(
        10364110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                GainCrest {
                    crest: HIMEKA_CREST,
                    enemy: false,
                },
            ),
            // 「攻撃力4になる」は+4ではなく4にする《カードQ&A:10361120》。
            Ability::new(
                SuperEvolve,
                SetStats {
                    target: EnemyFollowers,
                    atk: Some(4.into()),
                    life: None,
                },
            ),
        ],
    );

    // 《文面:10364112》
    // 「信仰」はクレストの数に入らない《カードQ&A:10364110》。
    r.script(
        HIMEKA_CREST.raw(),
        &[],
        vec![
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                If(
                    Cond::OwnNamedOnBoard(HIMEKA),
                    Box::new(Seq(vec![
                        // ランダムに選んだX枚へ2つのテキストを与えるので、選んだ結果を覚えてから与える（読み直すと別のカードになる）。
                        Remember(RandomEnemyFollowersAtkAtMost(4, Value::CrestCount)),
                        Grant(Remembered, Rewrite::CannotAttack.into()),
                        GrantText(Remembered, 1),
                    ])),
                ),
            ),
            // 与えるテキスト（このカード自身は働かない）。
            Ability::granted(Watch::on(Event::TurnEnd(TurnSide::Own)), Banish(This)),
        ],
    )
    .countdown(4);

    // 《文面:11061110》
    r.script(
        11061110,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            AddToHand(CLUE, 2.into()),
        )],
    );

    // 《文面:11061120》
    r.script(
        11061120,
        &[],
        vec![Ability::new(
            Trigger::strike(),
            Seq(vec![
                Buff(This, 2, 2),
                Grant(This, Keywords::BARRIER.into()),
            ]),
        )],
    )
    .keywords(Keywords::RUSH)
    .rewrite(Rewrite::AttacksPerTurn(2));

    // 《文面:11061310》
    r.script(
        11061310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Buff(Chosen(0), 2, 2),
                    Grant(Chosen(0), Keywords::BARRIER.into()),
                ]),
            )
            .choose(AllyFollower, 1),
        ],
    );

    // 《文面:11062110》
    r.script(
        11062110,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(EARTH_BANE_RABBIT, 1.into())),
            Ability::new(Evolve, RecoverPp(1.into())),
        ],
    );

    // 《文面:11062120》
    r.script(
        11062120,
        &[],
        vec![
            Ability::new(Fanfare, Summon(HOLY_FALCON, 1.into())),
            Ability::new(Evolve, Buff(OtherAllyFollowers, 1, 1)),
        ],
    );

    // 《文面:11062310》
    r.script(
        11062310,
        &[8],
        vec![Ability::new(
            Spell,
            Summon(EARTH_BANE_RABBIT, Value::when(Cond::Enhanced(8), 4, 2)),
        )],
    );

    // 《文面:11063110》
    r.script(
        11063110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![Banish(Chosen(0)), Summon(EARTH_BANE_RABBIT, 2.into())]),
            )
            .choose(EnemyFollower, 1),
            Ability::new(
                SuperEvolve,
                Seq(vec![Draw(2.into()), Heal(OwnLeader, 2.into())]),
            ),
        ],
    );

    // 《文面:11063310》
    r.script(
        11063310,
        &[],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    Seq(vec![
                        Damage(RandomEnemyFollowers(1), 4.into()),
                        GainCrest {
                            crest: BARREN_TESTIMONY_CREST,
                            enemy: false,
                        },
                    ]),
                    Summon(EARTH_BANE_RABBIT, 1.into()),
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:11063312》
    r.script(
        BARREN_TESTIMONY_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnStart(TurnSide::Own)),
            Seq(vec![Heal(OwnLeader, 1.into()), AddToHand(CLUE, 1.into())]),
        )],
    )
    .countdown(2);

    // 《文面:11064110》
    r.script(
        11064110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![Banish(Chosen(0)), Summon(EARTH_BANE_RABBIT, 1.into())]),
            )
            .choose(EnemyFollower, 1),
            Ability::new(
                Evolve,
                GainCrest {
                    crest: RAPID_HAT_CREST,
                    enemy: false,
                },
            ),
            Ability::new(SuperEvolve, AddCrestCountdown(RAPID_HAT_CREST, 1)),
        ],
    );

    // 《文面:11064112》
    r.script(
        RAPID_HAT_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnStart(TurnSide::Own)),
            Summon(EARTH_BANE_RABBIT, 1.into()),
        )],
    )
    .countdown(1);

    // 《文面:11064120》
    r.script(
        11064120,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Banished)
                    .by(Actor::Enemy)
                    .kind(CardKind::Follower),
                If(Cond::OwnTurn, Box::new(CopyBanishedToBoard)),
            ),
            Ability::new(Evolve, Banish(Chosen(0))).choose(EnemyFollower, 1),
        ],
    )
    .keywords(Keywords::INTIMIDATE | Keywords::AURA)
    .rewrite(Rewrite::CannotAttack);

    // 《文面:90061140》
    r.script(
        EARTH_BANE_RABBIT.raw(),
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Entered),
                Seq(vec![
                    BanishCheapestHandCard,
                    EvolveTargets(This, EvolveKind::Evolve),
                ]),
            ),
            Ability::new(Trigger::last_words(), Damage(EnemyLeader, 2.into())),
        ],
    );

    // 《文面:11161110》
    r.script(
        11161110,
        &[],
        vec![Ability::new(Fanfare, Summon(SNOW_KNIGHT, 2.into()))],
    )
    .keywords(Keywords::STORM);

    // 《文面:11161120》
    r.script(
        11161120,
        &[6],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::Enhanced(6),
                Box::new(Seq(vec![
                    Buff(This, 2, 2),
                    Grant(This, Keywords::STORM.into()),
                ])),
            ),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:11161310》
    r.script(
        11161310,
        &[3],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Heal(OwnLeader, 1.into()),
                If(Cond::Enhanced(3), Box::new(Draw(2.into()))),
            ]),
        )],
    );

    // 《文面:11162110》
    r.script(
        11162110,
        &[],
        vec![
            Ability::new(Fanfare, Heal(OwnLeader, 1.into())),
            Ability::new(
                Watch::on(Event::LeaderHealed).by(Actor::Ally),
                If(
                    Cond::OwnTurn,
                    Box::new(Damage(RandomEnemyFollowers(1), 3.into())),
                ),
            ),
        ],
    );

    // 《文面:11162120》
    r.script(
        11162120,
        &[],
        vec![Ability::new(Fanfare, Banish(EnemyFollowersLifeAtMost(3)))],
    );

    // 《文面:11162310》
    r.script(
        11162310,
        &[],
        vec![Ability::new(Spell, Destroy(RandomMaxAtkFollowers(1)))],
    );

    // 《文面:11163110》
    r.script(
        11163110,
        &[6],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::Enhanced(6),
                    Box::new(EvolveTargets(This, EvolveKind::SuperEvolve)),
                ),
            ),
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Heal(OwnLeader, Value::when(Cond::ThisEvolved, 2, 1)),
            ),
        ],
    );

    // 《文面:11163310》
    r.script(
        11163310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    HandToDeck(0),
                    GainCrest {
                        crest: REFINED_BAKING_CREST,
                        enemy: false,
                    },
                ]),
            )
            .choose(AllyHandCard, 1),
        ],
    );

    // 《文面:11163312》
    r.script(
        REFINED_BAKING_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Seq(vec![Draw(1.into()), Heal(OwnLeader, 1.into())]),
        )],
    )
    .countdown(3);

    // 《文面:11164110》
    r.script(
        11164110,
        &[],
        vec![
            Ability::new(Evolve, Summon(ELANAS_PRAYER, 1.into())),
            Ability::new(SuperEvolve, Heal(OwnLeader, 3.into())),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:11164120》
    r.script(
        11164120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                DrawFiltered(
                    CardFilter {
                        kind: Some(CardKind::Follower),
                        min_cost: Some(5),
                        ..CardFilter::ANY
                    },
                    1,
                ),
            ),
            Ability::new(Evolve, Damage(Chosen(0), 2.into())).choose(EnemyFollower, 1),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:90064220》
    r.script(
        ELANAS_PRAYER.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::LeaderHealed).by(Actor::Ally),
            If(Cond::OwnTurn, Box::new(Buff(AllyFollowers, 1, 1))),
        )],
    );
}
/// 過去の版（パッチを戻したときの姿）。
/// 今の版は `register` にあり、旧版は丸ごと書く（`Ability` の木構造の差分は表現できない）。
/// コメントには旧版で変わった文の文面とパッチの定数だけを書く。
pub(crate) fn register_environments(r: &mut impl Registry) {
    // 《文面:10664120》
    // `PATCH_6_2` の変更前。
    // 今の版は【守護】を持ち、トリガーが自分のターン終了時。
    // 旧版は【守護】が無く、トリガーが【進化時】（超進化でも働く《用語集:進化時》）。
    // ファンファーレと信仰は今の版と同じ。
    r.environment(
        PATCH_6_2,
        10664120,
        &[],
        vec![
            Ability::new(Fanfare, Destroy(Chosen(0))).choose(BoardCard, 3),
            Ability::new(
                Evolve,
                PayFaith {
                    cost: 10,
                    then: Box::new(AddToHand(ABYSS_OF_HEAVENLY_SCRIPTURE, 1.into())),
                },
            ),
        ],
    )
    .faith(0, FaithGain::AmuletDestroyed);
    // 【守護】はこの版には無い。`keywords` を書かない（`CardDef::default()` の `Keywords::NONE`）。

    // 《文面:10361120》
    // `PATCH_11_0` の変更前。+されるたびに回復する。
    r.environment(
        PATCH_11_0,
        10361120,
        &[],
        vec![Ability::new(
            Watch::on(Event::StatRaised),
            Heal(OwnLeader, 1.into()),
        )],
    )
    .keywords(Keywords::WARD);
}

// クレスト：クレストを持つカードの id の末尾を2にしたもの。
const REFINED_BAKING_CREST: CardId = CardId::new(11163312);
const ELANAS_PRAYER: CardId = CardId::new(90064220);
const LITHELIEL_CREST: CardId = CardId::new(10864122);
const VERDILIA_CASTEL_CREST: CardId = CardId::new(10864112);
const ELLERDE_CREST: CardId = CardId::new(10964112);
const KUKISHIRO_CREST: CardId = CardId::new(10564122);
const LAPIS_CREST: CardId = CardId::new(10163132);
const GRACE_CREST: CardId = CardId::new(10263312);
const WILBERT_CREST: CardId = CardId::new(10264122);
const REST_AFFIRM_CREST: CardId = CardId::new(10361112);
const REST_PRAYER_CREST: CardId = CardId::new(10362112);
const REST_UNITY_CREST: CardId = CardId::new(10363112);
const MARWYN_CREST: CardId = CardId::new(10364122);
const HIMEKA_CREST: CardId = CardId::new(10364112);
const BARREN_TESTIMONY_CREST: CardId = CardId::new(11063312);
const RAPID_HAT_CREST: CardId = CardId::new(11064112);

const REVERENT_ANOINTER: CardId = CardId::new(10662110);
const DEVOUT_COWARD: CardId = CardId::new(10661110);
const WORSHIP_PALADIN: CardId = CardId::new(10663110);
const MIRACLE_ALMIRAJ: CardId = CardId::new(10962120);
const REGAL_FALCON: CardId = CardId::new(90061130);
const HOLY_FALCON: CardId = CardId::new(90061110);
const EARTH_BANE_RABBIT: CardId = CardId::new(90061140);
const HOLYFLAME_TIGER: CardId = CardId::new(90061120);
const PURE_WHITE_FOX: CardId = CardId::new(10061120);
const HEALING_SISTER: CardId = CardId::new(10061110);
const LILIE_LIGHTS: CardId = CardId::new(10461210);
const IMMOVABLE_PALADIN: CardId = CardId::new(10562110);
const DEFILED_HOLY_WATER: CardId = CardId::new(10661210);
const SUBLIME_SCRIPTURE: CardId = CardId::new(10663210);
const ABYSS_OF_HEAVENLY_SCRIPTURE: CardId = CardId::new(90064320);
const COMMERCIAL_SUPPORTER: CardId = CardId::new(10761110);
const SUNLIGHT_EARRING: CardId = CardId::new(10761210);
const MOONLIT_RING: CardId = CardId::new(90064210);
const APOSTLE_OF_THE_SUN: CardId = CardId::new(10862110);
const LITHELIEL: CardId = CardId::new(10864120);
const PERYTON: CardId = CardId::new(10961120);
const PALADIN_TOKEN: CardId = CardId::new(90064110);
const DESPAIR_TORRENT: CardId = CardId::new(90064310);
const LAPIS: CardId = CardId::new(10163130);
const HIMEKA: CardId = CardId::new(10364110);
