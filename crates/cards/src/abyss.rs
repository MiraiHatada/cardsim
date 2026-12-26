//! ナイトメア（Abyss）のカード。

use alloc::boxed::Box;
use alloc::vec;

use cardsim_core::effect::{Event, EvolveKind, FaithGain, Target::*};
use cardsim_core::{
    Ability, Actor, AllyFilter, CardDb, CardFilter, CardId, CardKind, ChoiceFilter::*, Class, Cond,
    Effect::*, EvolutionKind, EvolutionMethod, Keywords, Rewrite, SigilKind, SubjectKind, Tribes,
    Trigger, Trigger::*, TurnSide, Until, Value, Watch, Zone,
};

use crate::Registry;
use crate::tokens::{CLUE, SNOW_KNIGHT, WILD_SNOWMAN};

pub(crate) fn install(db: &mut CardDb) {
    register(db);
}

pub(crate) fn register(r: &mut impl Registry) {
    // 《文面:10354110》
    r.script(
        10354110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                PayFaith {
                    cost: 10,
                    then: Box::new(Grant(LinkedFaith, Rewrite::ModeCountPlus(1).into())),
                },
            ),
            Ability::new(
                SuperEvolve,
                Seq(vec![Destroy(Chosen(0)), AddChosenCardToHand(0)]),
            )
            .choose(EnemyFollower, 1),
        ],
    )
    .faith(0, FaithGain::ModePlay);

    // (card:90051110) 0コスト1/1：文面なし。
    r.vanilla(SKELETON.raw());

    // 《文面:90051120》
    r.card(BAT.raw()).keywords(Keywords::DRAIN);

    // 《文面:90051130》
    r.script(
        GHOST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Banish(This),
        )],
    )
    .keywords(Keywords::STORM)
    .rewrite(Rewrite::BanishOnLeave);

    // 《文面:90051140》
    r.script(
        PUTRID_ZOMBIE.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Seq(vec![
                Summon(PUTRID_ZOMBIE, 1.into()),
                LoseLastWords(Summoned),
            ]),
        )],
    );

    // 《文面:90054110》
    r.script(
        MIMI.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Damage(EnemyLeader, 2.into()),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:90054120》
    r.script(
        COCO.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Heal(OwnLeader, 2.into()),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:90054130》
    r.script(
        HITOTSUO.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Buff(RandomAllyNamed(GINSETSU, 1), 1, 0),
        )],
    )
    .keywords(Keywords::RUSH | Keywords::WARD);

    // 《文面:90054310》
    r.script(
        SCREAM_SPREAD.raw(),
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Summon(LULUNAI, 2.into()),
                Grant(Summoned, Keywords::RUSH.into()),
            ]),
        )],
    );

    // 《文面:90054320》
    r.script(
        LOVE_FLIGHT.raw(),
        &[],
        vec![
            Ability::new(Spell, Grant(Chosen(0), Keywords::STORM.into()))
                .choose(AllyFollowerNamed(LULUNAI), 1),
        ],
    );

    // 《文面:90054330》
    r.script(
        ABYSS_OF_HEAVENLY_EYE.raw(),
        &[],
        vec![Ability::new(Spell, Draw(2.into()))],
    );

    // 《文面:10051110》
    r.card(10051110).keywords(Keywords::STORM | Keywords::BANE);

    // 《文面:10051120》
    r.script(
        10051120,
        &[],
        vec![Ability::new(Fanfare, Damage(OwnLeader, 1.into()))],
    );

    // 《文面:10051130》
    r.script(
        10051130,
        &[],
        vec![Ability::new(
            Fanfare,
            Necromancy {
                cost: 4,
                then: Box::new(Grant(This, Keywords::STORM.into())),
            },
        )],
    );

    // 《文面:10051310》
    r.script(
        10051310,
        &[],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    DrawFiltered(
                        CardFilter {
                            kind: Some(CardKind::Follower),
                            ..Default::default()
                        },
                        1,
                    ),
                    Reanimate(2),
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:10052110》
    r.script(
        10052110,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            AddToHand(BAT, 1.into()),
        )],
    );

    // 《文面:10052120》
    // 【超進化時】の「それ」は【進化時】で場に出したカードを指す [rule:referent.evolve-and-super-board]。
    r.script(
        10052120,
        &[],
        vec![Ability::new(
            Evolve,
            Seq(vec![
                Summon(GHOST, 2.into()),
                If(
                    Cond::SuperEvolving,
                    Box::new(Grant(Summoned, Keywords::DRAIN.into())),
                ),
            ]),
        )],
    );

    // 《文面:10052310》
    r.script(
        10052310,
        &[],
        vec![
            Ability::new(Spell, Seq(vec![Destroy(Chosen(0)), Draw(2.into())]))
                .choose(AllyFollower, 1),
        ],
    );

    // 《文面:10151110》
    r.script(
        10151110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(BAT, 1.into())),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::OtherAlly)
                    .kind(CardKind::Follower)
                    .card(BAT),
                Seq(vec![
                    Grant(Entering, Keywords::STORM.into()),
                    Damage(OwnLeader, 1.into()),
                ]),
            ),
        ],
    );

    // 《文面:10151120》
    r.script(
        10151120,
        &[],
        vec![Ability::new(Evolve, Summon(BAT, 2.into()))],
    );

    // 《文面:10151130》
    r.script(
        10151130,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Summon(SKELETON, 2.into()),
        )],
    );

    // 《文面:10151140》
    r.script(10151140, &[], vec![Ability::new(Fanfare, Reanimate(4))]);

    // 《文面:10151150》
    r.script(
        10151150,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![Draw(2.into()), Damage(OwnLeader, 2.into())]),
            ),
            Ability::new(Evolve, Damage(Chosen(0), 6.into())).choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10151310》
    r.script(
        10151310,
        &[],
        vec![
            Ability::new(Spell, Destroy(AllChosen))
                .choose(AllyFollower, 1)
                .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10152110》
    r.script(
        10152110,
        &[4],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::Enhanced(4),
                    Box::new(Grant(This, (Keywords::RUSH | Keywords::BANE).into())),
                ),
            ),
            Ability::new(Trigger::last_words(), AddToHand(SKELETON, 1.into())),
        ],
    );

    // 《文面:10152120》
    r.script(
        10152120,
        &[],
        vec![
            Ability::new(Fanfare, Damage(OwnLeader, 3.into())),
            Ability::new(Evolve, Heal(OwnLeader, 5.into())),
        ],
    );

    // 《文面:10152130》
    r.script(
        10152130,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Seq(vec![AddToHand(GHOST, 1.into()), AddToHand(BAT, 1.into())]),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:10152140》
    r.script(
        10152140,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![Damage(Chosen(0), 5.into()), Heal(OwnLeader, 5.into())]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10152210》
    r.script(
        10152210,
        &[],
        vec![
            Ability::new(Fanfare, AddCemetery(2)),
            Ability::new(Engage(0), Seq(vec![Destroy(This), Summon(GHOST, 2.into())])),
        ],
    );

    // 《文面:10153110》
    // 【バリア】も超進化後の条件の中 [rule:cond.barrier-under-super]。
    r.script(
        10153110,
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Seq(vec![
                Heal(OwnLeader, Value::when(Cond::ThisSuperEvolved, 4, 2)),
                If(
                    Cond::ThisSuperEvolved,
                    Box::new(Grant(This, Keywords::BARRIER.into())),
                ),
            ]),
        )],
    )
    .keywords(Keywords::BANE);

    // 《文面:10153120》
    r.script(
        10153120,
        &[],
        vec![
            Ability::new(Fanfare, AddCemetery(2)),
            Ability::new(
                Evolve,
                Necromancy {
                    cost: 4,
                    then: Box::new(Repeat(
                        2,
                        Box::new(Damage(RandomEnemyFollowers(1), 2.into())),
                    )),
                },
            ),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10153130》
    r.script(
        10153130,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Necromancy {
                    cost: 8,
                    then: Box::new(EvolveTargets(This, EvolveKind::Evolve)),
                },
            ),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::DEPARTED),
                Grant(Entering, Keywords::BANE.into()),
            ),
            Ability::new(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either,
                }),
                Summon(GHOST, 1.into()),
            ),
        ],
    );

    // 《文面:10153140》
    r.script(
        10153140,
        &[],
        vec![Ability::new(
            Fanfare,
            GainCrest {
                crest: BOUNTY_CREST,
                enemy: false,
            },
        )],
    );

    // 《文面:10153142》
    r.script(
        BOUNTY_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Damage(AllLeaders, 1.into()),
        )],
    )
    .countdown(4);

    // 《文面:10153310》
    r.script(
        10153310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Damage(Chosen(0), 3.into()),
                    Damage(OwnLeader, 2.into()),
                ]),
            )
            .choose(EnemyFollowerOrLeader, 1),
        ],
    );

    // 《文面:10154110》
    r.script(
        10154110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(MIMI, 1.into()),
                    Summon(COCO, 1.into()),
                    Necromancy {
                        cost: 6,
                        then: Box::new(Buff(OtherAllyFollowers, 2, 0)),
                    },
                ]),
            ),
            Ability::new(SuperEvolve, Repeat(2, Box::new(Reanimate(1)))),
        ],
    );

    // 《文面:10154120》
    r.script(
        10154120,
        &[],
        vec![Ability::new(
            Trigger::strike(),
            If(Cond::AttackingFollower, Box::new(Destroy(Engaged))),
        )],
    )
    .keywords(Keywords::RUSH)
    .rewrite(Rewrite::AttacksPerTurn(3));

    // 《文面:10154130》
    r.script(
        10154130,
        &[],
        vec![
            Ability::new(Fanfare, SplitDamage(EnemyFollowers, 7.into())),
            Ability::new(Evolve, Damage(AllLeaders, 3.into())),
        ],
    );

    // 《文面:10251110》
    r.script(
        10251110,
        &[],
        vec![
            Ability::new(
                Evolve,
                Seq(vec![Destroy(Chosen(0)), Damage(OwnLeader, 2.into())]),
            )
            .choose(EnemyFollower, 2),
        ],
    )
    .keywords(Keywords::BANE);

    // 《文面:10251120》
    r.script(
        10251120,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            AddToHand(GHOST, 1.into()),
        )],
    );

    // 《文面:10251310》
    r.script(
        10251310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                AddToHand(GHOST, 1.into()),
                AddToHand(SKELETON, 1.into()),
                AddToHand(PUTRID_ZOMBIE, 1.into()),
            ]),
        )],
    );

    // 《文面:10252110》
    // 効果による超進化でも働く。
    // 超進化したフォロワー自身は「他の」ではないので、このカードが超進化しても働かない [rule:evolve.ally-other-super-evolved]。
    r.script(
        10252110,
        &[],
        vec![Ability::new(
            Watch::on(Event::Evolved {
                kind: EvolutionKind::SuperEvolved,
                method: EvolutionMethod::Either,
            })
            .by(Actor::OtherAlly)
            .kind(CardKind::Follower),
            Seq(vec![Buff(Entering, 2, 0), Buff(This, 2, 0)]),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10252120》
    r.script(
        10252120,
        &[],
        vec![Ability::new(Fanfare, Summon(PUTRID_ZOMBIE, 2.into()))],
    );

    // 《文面:10252310》
    r.script(
        10252310,
        &[],
        vec![Ability::new(Spell, Summon(BAT, 2.into()))],
    );

    // 《文面:10253110》
    r.script(
        10253110,
        &[],
        vec![
            Ability::new(Fanfare, Grant(Chosen(0), Keywords::BANE.into()))
                .choose(OtherAllyFollower, 1),
            Ability::new(SuperEvolve, Grant(Chosen(0), Keywords::STORM.into()))
                .choose(OtherAllyFollower, 1),
        ],
    );

    // 《文面:10253120》
    r.script(
        10253120,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                BuffX(This, Value::OtherAllyFollowerCount, Value::Const(0)),
                Damage(OwnLeader, 2.into()),
            ]),
        )],
    )
    .keywords(Keywords::STORM);

    // 《文面:10254110》
    r.script(
        GINSETSU.raw(),
        &[],
        vec![
            Ability::new(
                Fanfare,
                Modes(vec![
                    Summon(HITOTSUO, 4.into()),
                    Seq(vec![
                        Destroy(RandomEnemyFollowers(4)),
                        Heal(OwnLeader, 4.into()),
                    ]),
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:10254120》
    r.script(
        10254120,
        &[],
        vec![
            Ability::new(Fanfare, Seq(vec![Reanimate(2), Reanimate(1)])),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::DEPARTED),
                Grant(Entering, Keywords::WARD.into()),
            ),
            Ability::new(
                SuperEvolve,
                GainCrest {
                    crest: KARON_CREST,
                    enemy: false,
                },
            ),
        ],
    );

    // 《文面:10254122》
    r.script(
        KARON_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnStart(TurnSide::Own)),
            Reanimate(3),
        )],
    )
    .countdown(2);

    // 《文面:10351110》
    let affirmer_modes = Modes(vec![Damage(EnemyFollowers, 1.into()), Buff(This, 2, 2)]);
    r.script(
        10351110,
        &[],
        vec![
            Ability::new(Fanfare, affirmer_modes.clone()).choose(Mode(2), 1),
            Ability::new(Evolve, affirmer_modes).choose(Mode(2), 1),
        ],
    );

    // 《文面:10351120》
    r.script(
        10351120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![Destroy(Chosen(0)), Damage(OwnLeader, 4.into())]),
            )
            .choose(EnemyFollower, 2),
        ],
    )
    .keywords(Keywords::STORM);

    // 《文面:10351310》
    r.script(
        10351310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                // 「ランダム2枚と…に2ダメージ」はランダム2枚を1度だけ選び、各1枚に2ダメージを与える。
                // 2回選び直すと、同じ1枚に4ダメージが入りうる。
                Damage(RandomEnemyFollowers(2), 2.into()),
                Damage(EnemyLeader, 2.into()),
            ]),
        )],
    );

    // 《文面:10352110》
    let priest_modes = Modes(vec![
        Damage(RandomEnemyFollowers(1), 3.into()),
        Heal(OwnLeader, 2.into()),
    ]);
    r.script(
        10352110,
        &[],
        vec![
            Ability::new(Fanfare, priest_modes.clone()).choose(Mode(2), 1),
            Ability::new(Evolve, priest_modes).choose(Mode(2), 1),
        ],
    );

    // 《文面:10352120》
    r.script(
        10352120,
        &[7],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::Enhanced(7),
                Box::new(Seq(vec![Reanimate(5), Reanimate(3)])),
            ),
        )],
    );

    // 《文面:10352210》
    let castle_modes = Modes(vec![Draw(1.into()), Buff(RandomAllyFollowers(1), 1, 1)]);
    r.script(
        10352210,
        &[],
        vec![
            Ability::new(Fanfare, castle_modes.clone()).choose(Mode(2), 1),
            Ability::new(Engage(1), Seq(vec![Destroy(This), castle_modes])).choose(Mode(2), 1),
        ],
    );

    // 《文面:10353110》
    let unifier_modes = Modes(vec![
        Seq(vec![
            Summon(UNIFIER, 1.into()),
            Grant(Summoned, Keywords::RUSH.into()),
            Grant(This, Keywords::RUSH.into()),
        ]),
        Seq(vec![
            Summon(UNIFIER, 1.into()),
            Grant(Summoned, Keywords::WARD.into()),
            Grant(This, Keywords::WARD.into()),
        ]),
        Buff(AllyNamed(UNIFIER), 2, 2),
    ]);
    r.script(
        UNIFIER.raw(),
        &[],
        vec![
            Ability::new(Fanfare, unifier_modes.clone()).choose(Mode(3), 1),
            Ability::new(SuperEvolve, unifier_modes).choose(Mode(3), 1),
        ],
    );

    // 《文面:10353310》
    r.script(
        10353310,
        &[],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    RecoverPp(1.into()),
                    DrawFiltered(
                        CardFilter {
                            kind: Some(CardKind::Follower),
                            ..Default::default()
                        },
                        1,
                    ),
                    DrawFiltered(
                        CardFilter {
                            kind: Some(CardKind::Spell),
                            min_cost: Some(3),
                            max_cost: Some(3),
                            ..Default::default()
                        },
                        1,
                    ),
                    Damage(RandomEnemyFollowers(1), 4.into()),
                ]),
            )
            .choose(Mode(4), 2),
        ],
    );

    // 《文面:10354120》
    r.script(
        LULUNAI.raw(),
        &[],
        vec![
            Ability::new(
                Fanfare,
                Modes(vec![
                    AddToHand(SCREAM_SPREAD, 1.into()),
                    AddToHand(LOVE_FLIGHT, 1.into()),
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:10451110》
    r.script(
        10451110,
        &[4],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::Enhanced(4),
                Box::new(Seq(vec![
                    EvolveTargets(This, EvolveKind::Evolve),
                    Buff(This, 1, 1),
                ])),
            ),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10451120》
    r.script(
        VASERAGA.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Seq(vec![
                Summon(VASERAGA, 1.into()),
                Damage(OwnLeader, 2.into()),
            ]),
        )],
    )
    .keywords(Keywords::INTIMIDATE);

    // 《文面:10451310》
    r.script(
        10451310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Damage(OwnLeader, 2.into()),
                GainCrest {
                    crest: VALIANT_EDGE_CREST,
                    enemy: false,
                },
            ]),
        )],
    );

    // 《文面:10451312》
    r.script(
        VALIANT_EDGE_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Seq(vec![
                Damage(RandomEnemyFollowers(1), 2.into()),
                Heal(OwnLeader, 1.into()),
            ]),
        )],
    )
    .countdown(2);

    // 《文面:10452110》
    r.script(
        10452110,
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Seq(vec![
                Damage(RandomEnemyFollowers(1), 4.into()),
                Damage(RandomEnemyFollowers(1), 2.into()),
            ]),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10452120》
    r.script(
        10452120,
        &[],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::OwnEvolvedFollower,
                Box::new(EvolveTargets(This, EvolveKind::Evolve)),
            ),
        )],
    )
    .keywords(Keywords::AURA);

    // 《文面:10452130》
    r.script(
        10452130,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Modes(vec![
                    Seq(vec![
                        Buff(
                            RandomAllyWhere(
                                AllyFilter {
                                    other: true,
                                    ..Default::default()
                                },
                                1,
                            ),
                            1,
                            1,
                        ),
                        Buff(This, 1, 1),
                    ]),
                    Damage(RandomEnemyFollowers(1), 3.into()),
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:10453110》
    r.script(
        10453110,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                EvolveTargets(AllyUnevolvedFollowers, EvolveKind::Evolve),
                Damage(OwnLeader, 2.into()),
            ]),
        )],
    )
    .keywords(Keywords::DRAIN);

    // 《文面:10453310》
    r.script(
        10453310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Buff(AllFollowers, -2, -2),
                GainCrest {
                    crest: CORRUPTION_CREST,
                    enemy: false,
                },
                GainCrest {
                    crest: CORRUPTION_CREST,
                    enemy: true,
                },
                If(
                    Cond::GaugeAtLeast(15),
                    Box::new(DestroyOwnCrest(CORRUPTION_CREST)),
                ),
            ]),
        )],
    );

    // 《文面:10453312》
    r.script(
        CORRUPTION_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Damage(OwnLeader, 2.into()),
        )],
    )
    .countdown(4);

    // 《文面:10454110》
    r.script(
        10454110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Necromancy {
                    cost: 6,
                    then: Box::new(Seq(vec![
                        Reanimate(2),
                        Reanimate(1),
                        EvolveTargets(Summoned, EvolveKind::Evolve),
                    ])),
                },
            ),
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Buff(EnemyFollowers, -2, -2),
            ),
        ],
    );

    // 《文面:10454120》
    r.script(
        10454120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Damage(OtherFollowers, 10.into()),
                    If(
                        Cond::GaugeAtLeast(15),
                        Box::new(GainCrest {
                            crest: BELIAL_CREST,
                            enemy: false,
                        }),
                    ),
                ]),
            ),
            Ability::new(SuperEvolve, AddCrestCountdown(BELIAL_CREST, -1)),
        ],
    );

    // 《文面:10454122》
    r.script(
        BELIAL_CREST.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Damage(EnemyLeader, 20.into()),
        )],
    )
    .countdown(4);

    // 《文面:10551110》
    r.script(
        10551110,
        &[6],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::Enhanced(6),
                Box::new(Seq(vec![
                    Buff(This, 0, 6),
                    Grant(This, (Keywords::BANE | Keywords::BARRIER).into()),
                ])),
            ),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10551120》
    r.script(
        10551120,
        &[],
        vec![
            Ability::new(Fanfare, Reanimate(2)),
            Ability::new(Evolve, Reanimate(2)),
        ],
    );

    // 《文面:10551310》
    r.script(
        10551310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Damage(Chosen(0), 5.into()),
                    AddToDeck(OKUBAHANA_WAR, 1),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10552110》
    r.script(
        10552110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![Summon(GHOST, 1.into()), Summon(SKELETON, 1.into())]),
            ),
            Ability::new(Evolve, Summon(PUTRID_ZOMBIE, 1.into())),
        ],
    );

    // 《文面:10552120》
    r.script(
        10552120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Grant(
                        Chosen(0),
                        Rewrite::CannotAttack.until(Until::OpponentTurnEnd),
                    ),
                    Draw(1.into()),
                ]),
            )
            .choose(EnemyFollower, 1),
            Ability::new(
                Evolve,
                Seq(vec![
                    Grant(
                        Chosen(0),
                        Rewrite::CannotAttack.until(Until::OpponentTurnEnd),
                    ),
                    Draw(1.into()),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10552310》
    r.script(
        10552310,
        &[],
        vec![Ability::new(Spell, Damage(MinLifeLeaders, 3.into()))],
    );

    // 《文面:10553110》
    r.script(
        10553110,
        &[],
        vec![
            Ability::new(Fanfare, Transform(OtherFollowers, SKELETON)),
            Ability::new(
                Watch::on(Event::Destroyed).by(Actor::Either).card(SKELETON),
                Heal(OwnLeader, 1.into()),
            ),
            Ability::new(Evolve, Damage(OtherFollowers, 1.into())),
        ],
    );

    // 《文面:10553310》
    r.script(
        10553310,
        &[],
        vec![Ability::new(
            Spell,
            GainCrest {
                crest: HARSH_OKUBAHANA_CREST,
                enemy: false,
            },
        )],
    );

    // 《文面:10553312》
    r.script(
        HARSH_OKUBAHANA_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Seq(vec![
                Draw(1.into()),
                // 「その後、」は直前で引いたカードも数える [rule:resolve.afterwards]。
                Afterwards(Box::new(If(
                    Cond::HandSameCostAtLeast(4),
                    Box::new(Seq(vec![
                        Summon(SKELETON, 1.into()),
                        Grant(Summoned, Keywords::WARD.into()),
                    ])),
                ))),
            ]),
        )],
    )
    .countdown(2);

    // 《文面:10554110》
    r.script(
        10554110,
        &[],
        vec![
            Ability::new(Fanfare, Seq(vec![Reanimate(4), Reanimate(2)])),
            Ability::new(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either,
                }),
                Seq(vec![
                    Destroy(RandomOtherFollowers(6)),
                    If(
                        Cond::SuperEvolving,
                        Box::new(GainCrest {
                            crest: MILTEO_LUZON_CREST,
                            enemy: false,
                        }),
                    ),
                ]),
            ),
        ],
    );

    // 《文面:10554112》
    r.script(
        MILTEO_LUZON_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::Played)
                .by(Actor::OtherAlly)
                .kind(CardKind::Follower),
            EvolveTargets(Entering, EvolveKind::Evolve),
        )],
    )
    .rewrite(Rewrite::SuppressFollowerFanfare);

    // 《文面:10554120》
    let shakudo_effect = Repeat(
        2,
        Box::new(Seq(vec![
            HandAllToDeck,
            Draw(Value::ReturnedCount),
            Afterwards(Box::new(If(
                Cond::HandSameCostAtLeast(4),
                Box::new(Damage(EnemyFollowersAndLeader, 4.into())),
            ))),
        ])),
    );
    r.script(
        10554120,
        &[],
        vec![
            Ability::new(Fanfare, shakudo_effect.clone()),
            Ability::new(SuperEvolve, shakudo_effect),
        ],
    );

    // 《文面:10651110》
    r.script(
        10651110,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Seq(vec![Draw(1.into()), Damage(OwnLeader, 1.into())]),
        )],
    );

    // 《文面:10651120》
    r.script(
        10651120,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            AddToHand(GHOST, 1.into()),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10651310》
    r.script(
        10651310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Draw(2.into()),
                Necromancy {
                    cost: 4,
                    then: Box::new(Heal(OwnLeader, 2.into())),
                },
            ]),
        )],
    );

    // 《文面:10652110》
    r.script(
        10652110,
        &[8],
        vec![Ability::new(
            Fanfare,
            If(Cond::Enhanced(8), Box::new(Reanimate(9))),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:10652120》
    r.script(
        10652120,
        &[7],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::Enhanced(7),
                    Box::new(Grant(This, Keywords::STORM.into())),
                ),
            ),
            Ability::new(Evolve, Damage(Chosen(0), 4.into())).choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10652310》
    r.script(
        10652310,
        &[],
        vec![Ability::new(Spell, StealCopy(Chosen(0))).choose(EnemyFollower, 1)],
    );

    // 《文面:10653110》
    r.script(
        10653110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::Chose(0),
                    Box::new(Seq(vec![
                        Destroy(Chosen(0)),
                        EvolveTargets(This, EvolveKind::Evolve),
                    ])),
                ),
            )
            .choose(OtherAllyFollower, 1),
            Ability::new(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either,
                }),
                Seq(vec![
                    Summon(BAT, 1.into()),
                    EvolveTargets(Summoned, EvolveKind::Evolve),
                ]),
            ),
        ],
    );

    // 《文面:10653310》
    r.script(
        10653310,
        &[],
        vec![
            Ability::new(
                Spell,
                Modes(vec![RecoverEp(1), Damage(EnemyFollowers, 2.into())]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:10654110》
    r.script(
        10654110,
        &[],
        vec![
            Ability::new(Trigger::clash(), Destroy(Engaged)),
            Ability::new(SuperEvolve, Grant(This, Rewrite::AttacksPerTurn(3).into())),
        ],
    )
    .keywords(Keywords::AURA)
    .rewrite(Rewrite::IndestructibleByAbilities);

    // 《文面:10654120》
    r.script(
        10654120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Necromancy {
                    cost: 4,
                    then: Box::new(EvolveTargets(This, EvolveKind::Evolve)),
                },
            ),
            Ability::new(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either,
                }),
                AddToHand(ABYSS_OF_HEAVENLY_EYE, 1.into()),
            ),
        ],
    );

    // 《文面:10751110》
    r.script(
        10751110,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            AddToHand(BAT, 1.into()),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10751120》
    r.script(
        10751120,
        &[],
        vec![
            Ability::new(Trigger::last_words(), Summon(SKELETON, 1.into())),
            Ability::new(Evolve, Damage(Chosen(0), 3.into())).choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10751310》
    r.script(
        10751310,
        &[],
        vec![
            Ability::new(Spell, Seq(vec![Buff(Chosen(0), 0, 1), Draw(1.into())]))
                .choose(AllyFollower, 2),
        ],
    );

    // 《文面:10752110》
    let tightrope_cat_ability = Ability::new(
        Fanfare,
        Seq(vec![
            Damage(Chosen(0), 3.into()),
            Summon(SKELETON, 1.into()),
        ]),
    )
    .choose(EnemyFollower, 1);
    r.script(
        10752110,
        &[],
        vec![
            tightrope_cat_ability.clone(),
            Ability {
                trigger: Trigger::Evolve,
                ..tightrope_cat_ability
            },
        ],
    );

    // 《文面:10752120》
    r.script(
        10752120,
        &[],
        vec![
            Ability::new(Fanfare, Seq(vec![Destroy(Chosen(0)), Reanimate(2)]))
                .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10752310》
    r.script(
        10752310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Summon(GHOST, 1.into()),
                Summon(BAT, 1.into()),
                Summon(SKELETON, 1.into()),
                EvolveTargets(Summoned, EvolveKind::Evolve),
            ]),
        )],
    );

    // 《文面:10753110》
    r.script(
        10753110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(PUTRID_ZOMBIE, 1.into()),
                    Summon(SKELETON, 1.into()),
                ]),
            ),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::DEPARTED),
                Grant(Entering, Keywords::STORM.into()),
            ),
            Ability::new(
                SuperEvolve,
                If(
                    Cond::Chose(0),
                    Box::new(Seq(vec![
                        Destroy(Chosen(0)),
                        Destroy(RandomEnemyFollowers(1)),
                    ])),
                ),
            )
            .choose(OtherAllyFollower, 1),
        ],
    );

    // 《文面:10753310》
    r.script(
        10753310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                SplitDamage(EnemyFollowers, 6.into()),
                Necromancy {
                    cost: 6,
                    then: Box::new(Damage(EnemyLeader, 2.into())),
                },
            ]),
        )],
    );

    // 《文面:10754110》
    r.script(
        10754110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                SummonFromDeck {
                    filter: CardFilter {
                        kind: Some(CardKind::Follower),
                        class: Some(Class::Abyss),
                        max_cost: Some(2),
                        ..Default::default()
                    },
                    count: 2,
                    distinct: true,
                },
            ),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::OtherAlly)
                    .kind(CardKind::Follower)
                    .class(Class::Abyss),
                Grant(Entering, Keywords::RUSH.into()),
            ),
            Ability::new(
                SuperEvolve,
                Buff(OtherAllyFollowersOfClass(Class::Abyss), 2, 2),
            ),
        ],
    );

    // 《文面:10754120》
    r.script(
        10754120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Necromancy {
                    cost: 10,
                    then: Box::new(Summon(PUTRID_ZOMBIE, 3.into())),
                },
            ),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::DEPARTED),
                If(
                    Cond::OwnTurn,
                    Box::new(Seq(vec![
                        Buff(Entering, 1, 0),
                        Grant(Entering, (Keywords::RUSH | Keywords::WARD).into()),
                        Damage(EnemyLeader, 1.into()),
                    ])),
                ),
            ),
        ],
    );

    // 《文面:10851110》
    r.card(10851110)
        .keywords(Keywords::STORM)
        .rewrite(Rewrite::IgnoreWard);

    // 《文面:10851120》
    r.script(
        10851120,
        &[],
        vec![
            Ability::new(Trigger::strike(), Damage(AllLeaders, 1.into())),
            Ability::new(Trigger::last_words(), AddToHand(BAT, 1.into())),
        ],
    );

    // 《文面:10851130》
    r.script(
        10851130,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(Cond::OwnLifeAboveEnemy, Box::new(Summon(BAT, 2.into()))),
            ),
            Ability::new(
                Evolve,
                If(Cond::OwnLifeAboveEnemy, Box::new(Summon(BAT, 2.into()))),
            ),
        ],
    );

    // 《文面:10852110》
    r.script(
        10852110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(BAT, 3.into())),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::OtherAlly)
                    .kind(CardKind::Follower)
                    .card(BAT),
                Grant(Entering, Keywords::RUSH.into()),
            ),
        ],
    );

    // 《文面:10852120》
    // フォロワーと両方のリーダーへのダメージは同じ段 [rule:damage.followers-and-all-leaders]。
    // 同じ段で両方のリーダーが0以下になれば、ターンプレイヤーでないプレイヤーが勝つ [rule:zones.both-leaders-zero]。
    let marsha_ability = Ability::new(Fanfare, Damage(EnemyFollowersAndAllLeaders, 1.into()));
    r.script(
        10852120,
        &[],
        vec![
            marsha_ability.clone(),
            Ability {
                trigger: Trigger::Evolve,
                ..marsha_ability
            },
        ],
    );

    // 《文面:10852310》
    r.script(
        10852310,
        &[],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    Damage(EnemyLeader, 1.into()),
                    Heal(OwnLeader, 2.into()),
                    Damage(RandomEnemyFollowers(1), 3.into()),
                    AddCemetery(4),
                ]),
            )
            .choose(Mode(4), 2),
        ],
    );

    // 《文面:10853110》
    r.script(
        10853110,
        &[],
        vec![
            Ability::new(Fanfare, Buff(Chosen(0), 0, -3)).choose(EnemyFollower, 1),
            Ability::new(Evolve, Buff(Chosen(0), 3, 0)).choose(AllyHandFollower, 1),
        ],
    );

    // 《文面:10853310》
    r.script(
        10853310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    HandToDeck(0),
                    Draw(2.into()),
                    If(Cond::SuperEvolveTurn, Box::new(ModifyCost(Added, -1))),
                ]),
            )
            .choose(AllyHandCard, 1),
        ],
    );

    // 《文面:10854110》
    r.script(
        10854110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Modes(vec![
                    Seq(vec![
                        Damage(EnemyLeader, 4.into()),
                        Heal(OwnLeader, 4.into()),
                    ]),
                    Seq(vec![Damage(EnemyFollowers, 5.into()), RecoverEp(1)]),
                ]),
            )
            .choose(Mode(2), 1),
            Ability::new(Evolve, Modes(vec![Draw(2.into()), RecoverPp(2.into())]))
                .choose(Mode(2), 1),
        ],
    );

    // 《文面:10854120》
    r.script(
        10854120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Necromancy {
                    cost: 20,
                    then: Box::new(ModifyCost(AllyHandCardsOfClass(Class::Abyss), -2)),
                },
            ),
            Ability::new(Trigger::clash(), Damage(Engaged, 4.into())),
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Heal(OwnLeader, 4.into()),
            ),
        ],
    );

    // 《文面:10951110》
    r.script(
        10951110,
        &[],
        vec![Ability::new(Fanfare, Damage(AllLeaders, 2.into()))],
    );

    // 《文面:10951120》
    r.script(
        NETHER_LIEUTENANT.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Seq(vec![
                Summon(NETHER_LIEUTENANT, 1.into()),
                Buff(Summoned, 1, 0),
                Grant(Summoned, Keywords::RUSH.into()),
                LoseLastWords(Summoned),
            ]),
        )],
    );

    // 《文面:10951310》
    r.script(
        10951310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Summon(GHOST, 1.into()),
                Summon(PUTRID_ZOMBIE, 1.into()),
            ]),
        )],
    );

    // 《文面:10952110》
    r.script(
        ABYSS_COLONEL.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Seq(vec![
                Destroy(RandomEnemyFollowers(1)),
                Heal(OwnLeader, 2.into()),
            ]),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:10952112》
    r.script(
        10952112,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Summon(ABYSS_COLONEL, 1.into()),
        )],
    )
    .countdown(4);

    // 《文面:10952120》
    r.script(
        10952120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![Destroy(Chosen(0)), Damage(EnemyLeader, 2.into())]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10952310》
    r.script(
        10952310,
        &[4],
        vec![Ability::new(
            Spell,
            RepeatX(
                Value::when(Cond::Enhanced(4), 2, 1),
                Box::new(Seq(vec![
                    Damage(RandomEnemyFollowers(1), 3.into()),
                    Damage(AllLeaders, 1.into()),
                ])),
            ),
        )],
    );

    // 《文面:10953110》
    // フォロワーと両方のリーダーへのダメージを同じ段で処理する [rule:damage.followers-and-all-leaders]。
    r.script(
        10953110,
        &[],
        vec![
            Ability::new(Fanfare, Damage(EnemyFollowersAndAllLeaders, 3.into())),
            Ability::new(
                SuperEvolve,
                Seq(vec![Draw(2.into()), Damage(AllLeaders, 1.into())]),
            ),
        ],
    );

    // 《文面:10953310》
    r.script(
        10953310,
        &[],
        vec![
            Ability::new(Spell, GrantText(Chosen(0), 1)).choose(AllyFollower, 1),
            Ability::granted(Trigger::last_words(), SummonDeadCard),
        ],
    );

    // 《文面:10954110》
    r.script(
        10954110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Repeat(3, Box::new(Reanimate(2))),
                    Damage(EnemyFollowers, 2.into()),
                ]),
            ),
            Ability::new(
                SuperEvolve,
                GainCrest {
                    crest: MULTILGATE_CREST,
                    enemy: false,
                },
            ),
        ],
    );

    // 《文面:10954112》
    r.script(
        MULTILGATE_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            If(
                Cond::OwnLastWordsCard,
                Box::new(Seq(vec![
                    Destroy(RandomAllyWithLastWords(1)),
                    Destroy(RandomEnemyFollowers(1)),
                ])),
            ),
        )],
    );

    // 《文面:10954120》
    r.script(
        10954120,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)).at(Zone::HAND),
                If(
                    Cond::OwnLeaderLifeAtMost(12),
                    Box::new(ModifyCost(This, -1)),
                ),
            ),
            Ability::new(
                Fanfare,
                Modes(vec![
                    Seq(vec![
                        Grant(This, Keywords::STORM.into()),
                        Damage(OwnLeader, 2.into()),
                    ]),
                    Seq(vec![
                        Grant(This, Keywords::WARD.into()),
                        Damage(EnemyFollowers, 8.into()),
                    ]),
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:11051110》
    r.script(
        11051110,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Seq(vec![Summon(CLUE, 1.into()), AddToHand(CLUE, 1.into())]),
        )],
    );

    // 《文面:11051120》
    r.script(
        11051120,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Damage(OwnLeader, 2.into()),
        )],
    );

    // 《文面:11051310》
    r.script(
        11051310,
        &[],
        vec![Ability::new(Spell, AddToHand(GHOST, 1.into()))],
    );

    // 《文面:11052110》
    r.script(
        11052110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(PUTRID_ZOMBIE, 1.into())),
            Ability::new(
                Watch::on(Event::Banished)
                    .by(Actor::OtherAlly)
                    .kinds(SubjectKind::FollowerOrAmulet),
                If(
                    Cond::OwnTurn,
                    Box::new(Seq(vec![
                        Remember(RandomAllyWhere(
                            AllyFilter {
                                tribe: Tribes::DEPARTED,
                                ..Default::default()
                            },
                            1,
                        )),
                        Buff(Remembered, 2, 2),
                        Grant(Remembered, Keywords::RUSH.into()),
                    ])),
                ),
            ),
            Ability::new(Evolve, Summon(CLUE, 1.into())),
        ],
    );

    // 《文面:11052120》
    r.script(
        11052120,
        &[],
        vec![Ability::new(
            Trigger::strike(),
            Necromancy {
                cost: 4,
                then: Box::new(Damage(EnemyFollowers, 4.into())),
            },
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:11052310》
    r.script(
        11052310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![Summon(CLUE, 1.into()), AddToHand(CLUE, 1.into())]),
        )],
    );

    // 《文面:11053110》
    fn summon_ghost_with_bane() -> cardsim_core::Effect {
        Seq(vec![
            Summon(GHOST, 1.into()),
            Grant(Summoned, Keywords::BANE.into()),
        ])
    }
    r.script(
        11053110,
        &[],
        vec![
            Ability::new(Fanfare, summon_ghost_with_bane()),
            Ability::new(
                Watch::on(Event::Banished)
                    .by(Actor::OtherAlly)
                    .kinds(SubjectKind::FollowerOrAmulet),
                If(Cond::OwnTurn, Box::new(Heal(OwnLeader, 2.into()))),
            ),
            Ability::new(SuperEvolve, summon_ghost_with_bane()),
        ],
    );

    // 《文面:11053310》
    r.script(
        11053310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Damage(EnemyFollowers, Value::AllySigils(SigilKind::Clue)),
                Banish(AllyAmuletsOfTribe(Tribes::CLUE)),
            ]),
        )],
    );

    // 《文面:11054110》
    r.script(
        11054110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(GHOST, 1.into()),
                    Grant(Summoned, Keywords::BANE.into()),
                ]),
            ),
            Ability::new(
                Watch::on(Event::Banished)
                    .by(Actor::OtherAlly)
                    .kinds(SubjectKind::FollowerOrAmulet),
                If(
                    Cond::OwnTurn,
                    Box::new(Seq(vec![
                        Summon(SKELETON, 1.into()),
                        Buff(Summoned, 2, 4),
                        Grant(Summoned, Keywords::WARD.into()),
                    ])),
                ),
            ),
            Ability::new(Evolve, AddToHand(LAST_WILL_HEARING, 1.into())),
        ],
    );

    // 《文面:11054120》
    r.script(
        11054120,
        &[],
        vec![
            Ability::new(
                Trigger::last_words(),
                Necromancy {
                    cost: 2,
                    then: Box::new(Draw(1.into())),
                },
            ),
            Ability::new(
                Evolve,
                GainCrest {
                    crest: GREMORY_CREST,
                    enemy: false,
                },
            ),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:11054122》
    r.script(
        GREMORY_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            AddCemetery(2),
        )],
    );

    // 《文面:11151110》
    r.script(
        11151110,
        &[],
        vec![
            Ability::new(Fanfare, Damage(OwnLeader, 1.into())),
            Ability::new(Trigger::last_words(), Damage(EnemyLeader, 5.into())),
        ],
    )
    .keywords(Keywords::RUSH);

    // 《文面:11151120》
    r.script(
        11151120,
        &[],
        vec![Ability::new(Fanfare, Destroy(Chosen(0))).choose(EnemyFollower, 1)],
    )
    .keywords(Keywords::WARD);

    // 《文面:11151310》
    r.script(
        11151310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Damage(Chosen(0), 4.into()),
                    Damage(OwnLeader, 1.into()),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:11152110》
    r.script(
        11152110,
        &[],
        vec![
            Ability::new(Fanfare, Damage(OwnLeader, 1.into())),
            Ability::new(
                Evolve,
                Grant(
                    Chosen(0),
                    Rewrite::CannotAttack.until(Until::OpponentTurnEnd),
                ),
            )
            .choose(EnemyFollower, 1),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:11152120》
    // 0ダメージも「ダメージを受けた」に数える [rule:damage.leader-damaged-zero]。
    r.script(
        11152120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Draw(Value::when(Cond::OwnLeaderDamagedThisTurn, 2, 1)),
            ),
            Ability::new(Evolve, Summon(LIGHTFOOTED_REINDEER, 1.into())),
        ],
    );

    // 《文面:11152310》
    r.script(
        11152310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![Reanimate(7), Damage(OwnLeader, 3.into())]),
        )],
    );

    // 《文面:11153110》
    r.script(
        11153110,
        &[],
        vec![Ability::new(
            Trigger::strike(),
            Seq(vec![
                Damage(OwnLeader, 1.into()),
                If(
                    Cond::AttackingFollower,
                    Box::new(Grant(
                        This,
                        Rewrite::AttacksPerTurn(2).until(Until::EndOfTurn),
                    )),
                ),
            ]),
        )],
    )
    .keywords(Keywords::STORM);

    // 《文面:11153310》
    // 0ダメージも「ダメージを受けた」に数える [rule:damage.leader-damaged-zero]。
    r.script(
        11153310,
        &[],
        vec![Ability::new(
            Spell,
            IfElse(
                Cond::OwnLeaderDamagedThisTurn,
                Box::new(Summon(WILD_SNOWMAN, 1.into())),
                Box::new(Summon(SNOW_KNIGHT, 1.into())),
            ),
        )],
    );

    // 《文面:11154110》
    r.script(
        11154110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    GainCrest {
                        crest: VANIA_CREST,
                        enemy: false,
                    },
                    Damage(AllLeaders, 1.into()),
                ]),
            ),
            Ability::new(
                Evolve,
                RepeatX(
                    Value::when(Cond::SuperEvolving, 2, 1),
                    Box::new(Damage(AllLeaders, 1.into())),
                ),
            ),
        ],
    );

    // 《文面:11154112》
    // 0ダメージも「ダメージを受けた」に数える [rule:damage.leader-damaged-zero]。
    r.script(
        VANIA_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::LeaderDamaged).by(Actor::Ally),
            If(
                Cond::OwnTurn,
                Box::new(Seq(vec![
                    Summon(BAT, 1.into()),
                    Grant(Summoned, Keywords::RUSH.into()),
                ])),
            ),
        )],
    )
    .countdown(3);

    // 《文面:11154120》
    r.script(
        11154120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![Damage(OwnLeader, 1.into()), AddToHand(COCO, 1.into())]),
            ),
            Ability::new(
                Evolve,
                Seq(vec![Damage(OwnLeader, 1.into()), AddToHand(MIMI, 1.into())]),
            ),
        ],
    );
}

// クレスト：クレストを持つカードの id の末尾を2にしたもの。
const BOUNTY_CREST: CardId = CardId::new(10153142);
const KARON_CREST: CardId = CardId::new(10254122);
const VALIANT_EDGE_CREST: CardId = CardId::new(10451312);
const CORRUPTION_CREST: CardId = CardId::new(10453312);
const BELIAL_CREST: CardId = CardId::new(10454122);
const HARSH_OKUBAHANA_CREST: CardId = CardId::new(10553312);
const MILTEO_LUZON_CREST: CardId = CardId::new(10554112);
const MULTILGATE_CREST: CardId = CardId::new(10954112);
const GREMORY_CREST: CardId = CardId::new(11054122);
const LAST_WILL_HEARING: CardId = CardId::new(11052310);

const VANIA_CREST: CardId = CardId::new(11154112);
/// (card:11161120)。
const LIGHTFOOTED_REINDEER: CardId = CardId::new(11161120);

const SKELETON: CardId = CardId::new(90051110);
const BAT: CardId = CardId::new(90051120);
const GHOST: CardId = CardId::new(90051130);
const PUTRID_ZOMBIE: CardId = CardId::new(90051140);
const ABYSS_OF_HEAVENLY_EYE: CardId = CardId::new(90054330);
const MIMI: CardId = CardId::new(90054110);
const COCO: CardId = CardId::new(90054120);
const HITOTSUO: CardId = CardId::new(90054130);
const SCREAM_SPREAD: CardId = CardId::new(90054310);
const LOVE_FLIGHT: CardId = CardId::new(90054320);
const GINSETSU: CardId = CardId::new(10254110);
const UNIFIER: CardId = CardId::new(10353110);
const LULUNAI: CardId = CardId::new(10354120);
const VASERAGA: CardId = CardId::new(10451120);
const OKUBAHANA_WAR: CardId = CardId::new(10551310);
const NETHER_LIEUTENANT: CardId = CardId::new(10951120);
const ABYSS_COLONEL: CardId = CardId::new(10952110);
