//! ドラゴンのカード。

use alloc::boxed::Box;
use alloc::vec;

use cardsim_core::effect::{Event, EvolveKind, Target::*};
use cardsim_core::{
    Ability, Actor, AllyFilter, AttackTargetKind, CardDb, CardFilter, CardId, CardKind,
    ChoiceFilter::*, Class, Cond, CostChange, Effect::*, EvolutionKind, EvolutionMethod, Keywords,
    Rewrite, Tribes, Trigger, Trigger::*, TurnSide, Until, Value, Watch, Zone,
};

use crate::Registry;
use crate::forest::CURIOUS_RAT;
use crate::revision::PATCH_10_1;
use crate::tokens::{CLUE, WILD_SNOWMAN, WINGED_DRAGON};

pub(crate) fn install(db: &mut CardDb) {
    register(db);
}

pub(crate) fn register(r: &mut impl Registry) {
    // 《文面:10443310》
    r.script(
        10443310,
        &[],
        vec![
            Ability::new(Spell, Seq(vec![Banish(Chosen(0)), AddChosenCardToHand(0)]))
                .choose(EnemyBoardCard, 1),
        ],
    );

    // 《文面:10741310》
    r.script(
        10741310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                RaiseMaxPp(1),
                TransformHandAndDeck {
                    from: CardId::new(10741310),
                    into: DRAGON_NAP,
                },
            ]),
        )],
    );

    // 《文面:10543110》
    r.script(
        10543110,
        &[],
        vec![Ability::new(
            SuperEvolve,
            Seq(vec![
                BanishDeck(CardFilter {
                    cost_in: Some(0b10_1010_1010),
                    ..CardFilter::ANY
                }),
                SplitDamage(EnemyFollowers, Value::DeckBanishedCount),
            ]),
        )],
    );

    // 《文面:10843310》
    r.script(
        10843310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Damage(Chosen(0), 1.into()),
                    AddToDeck(CardId::new(10843310), 1),
                    If(Cond::Overflow, Box::new(Draw(1.into()))),
                ]),
            )
            .choose(EnemyFollowerOrLeader, 1),
        ],
    );

    // 《文面:10844110》
    r.script(
        DRAKE_ALZARD.raw(),
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    BuffX(
                        This,
                        Value::EnteredThisBattleNamed(DRAKE_ALZARD),
                        Value::EnteredThisBattleNamed(DRAKE_ALZARD),
                    ),
                    If(
                        Cond::EnteredThisBattleNamedAtLeast(DRAKE_ALZARD, 2),
                        Box::new(EvolveTargets(This, EvolveKind::Evolve)),
                    ),
                ]),
            ),
            Ability::new(
                Trigger::last_words(),
                GainCrest {
                    crest: DRAKE_ALZARD_CREST,
                    enemy: false,
                },
            ),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10844112》
    r.script(
        DRAKE_ALZARD_CREST.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Seq(vec![AddToHand(DRAKE_ALZARD, 1.into()), SetCost(Added, 2)]),
        )],
    )
    .countdown(2);

    // 《文面:90041110》
    r.card(BABY_FIREDRAKE.raw()).keywords(Keywords::INTIMIDATE);

    // 《文面:90041120》
    r.card(WINGED_DRAGON.raw()).keywords(Keywords::INTIMIDATE);

    // 《文面:90041130》
    r.card(ORCA.raw()).keywords(Keywords::RUSH);

    // 《文面:90043110》
    r.card(OTOHIME_GUARD.raw())
        .keywords(Keywords::WARD | Keywords::STORM);

    // 《文面:90044110》
    // (card:10144130) が場に出す。
    r.card(HAIDOU_GOLD.raw()).keywords(Keywords::WARD);

    // 《文面:90044120》
    // (card:10144130) が場に出す。
    r.card(HAIDOU_SILVER.raw()).keywords(Keywords::RUSH);

    // 《文面:90044310》
    // (card:10244110) が手札に加える。
    r.script(
        SILVER_FROST_BREATH.raw(),
        &[],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    Destroy(EnemyDamagedFollowers),
                    ModifyCostUntilOpponentTurnEnd(EnemyHandCards, 1),
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:90044320》
    // (card:10344122) が手札に加える。
    r.script(
        GARMIYU_FANG.raw(),
        &[],
        vec![Ability::new(Spell, Damage(AllFollowers, 1.into()))],
    );

    // 《文面:10242110》
    r.script(
        10242110,
        &[],
        vec![Ability::new(
            Fanfare,
            If(Cond::OwnSuperEvolvedFollower, Box::new(Draw(2.into()))),
        )],
    );

    // 《文面:10942110》
    r.script(
        10942110,
        &[],
        vec![Ability::new(
            Trigger::strike(),
            If(
                Cond::AttackedLeaderLastTurn,
                Box::new(BuffUntilEndOfTurn(This, 1)),
            ),
        )],
    )
    .keywords(Keywords::STORM);

    // 《文面:10943110》
    r.script(
        10943110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                RepeatX(
                    Value::when(Cond::AttackedLeaderLastTurn, 2, 1),
                    Box::new(Damage(RandomEnemyFollowers(1), Value::Const(4))),
                ),
            ),
            Ability::new(Evolve, Summon(RAIDER, 1.into())),
        ],
    );

    // 《文面:10544110》
    r.script(
        10544110,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Seq(vec![
                    If(
                        Cond::Not(Box::new(Cond::ThisEvolved)),
                        Box::new(Seq(vec![
                            Damage(RandomEnemyFollowers(2), Value::Const(8)),
                            Heal(OwnLeader, Value::Const(8)),
                        ])),
                    ),
                    If(
                        Cond::ThisEvolved,
                        Box::new(Damage(EnemyLeader, Value::Const(8))),
                    ),
                ]),
            ),
            Ability::new(
                Evolve,
                Seq(vec![
                    Lose(This, Keywords::WARD),
                    Grant(This, Keywords::INTIMIDATE.into()),
                ]),
            ),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10242210》
    r.script(
        10242210,
        &[],
        vec![
            Ability::new(
                Engage(1),
                Seq(vec![
                    Destroy(This),
                    Buff(Chosen(0), 1, 1),
                    GrantText(Chosen(0), 1),
                ]),
            )
            .choose(AllyFollower, 1),
            Ability::granted(
                Trigger::last_words(),
                Summon(CardId::new(10242210), 1.into()),
            ),
        ],
    );

    // 《文面:10941110》
    r.script(
        10941110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::AttackedLeaderLastTurn,
                    Box::new(Grant(This, Keywords::STORM.into())),
                ),
            ),
            Ability::new(
                Trigger::last_words(),
                Seq(vec![
                    AddToHand(CardId::new(10941110), 1.into()),
                    LoseLastWords(Added),
                ]),
            ),
        ],
    );

    // 《文面:10041310》
    r.script(
        10041310,
        &[],
        vec![
            Ability::new(Spell, Damage(Chosen(0), Value::when(Cond::Overflow, 4, 2)))
                .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10041110》
    r.script(
        10041110,
        &[],
        vec![Ability::new(Fanfare, Damage(Chosen(0), 1.into())).choose(EnemyFollower, 1)],
    );

    // 《文面:10541110》
    r.script(
        10541110,
        &[],
        vec![
            Ability::new(Evolve, Damage(Chosen(0), 5.into()))
                .choose(EnemyFollower, Value::when(Cond::SuperEvolving, 2, 1)),
        ],
    );

    // 《文面:10042310》
    r.script(
        10042310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                RaiseMaxPp(1),
                Afterwards(Box::new(If(
                    Cond::MaxPpAtLeast(10),
                    Box::new(Draw(1.into())),
                ))),
            ]),
        )],
    );

    // 《文面:10441110》
    r.card(10441110).keywords(Keywords::WARD | Keywords::AURA);

    // 《文面:10042110》
    r.script(
        10042110,
        &[],
        vec![
            Ability::new(
                Evolve,
                If(
                    Cond::Not(Box::new(Cond::SuperEvolving)),
                    Box::new(Damage(Chosen(0), 4.into())),
                ),
            )
            .choose(EnemyFollower, Value::when(Cond::SuperEvolving, 0, 1)),
            Ability::new(SuperEvolve, Damage(EnemyFollowers, 4.into())),
        ],
    );

    // 《文面:10841110》
    r.script(
        10841110,
        &[],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::OwnLeaderLifeAtMost(10),
                Box::new(EvolveTargets(This, EvolveKind::Evolve)),
            ),
        )],
    )
    .keywords(Keywords::WARD | Keywords::BANE);

    // 《文面:10741120》
    r.script(
        10741120,
        &[],
        vec![
            Ability::new(Fanfare, Buff(Chosen(0), 2, 2)).choose(OtherAllyFollower, 1),
            Ability::new(Evolve, Buff(Chosen(0), 2, 2)).choose(AllyHandFollower, 1),
        ],
    );

    // 《文面:10042120》
    r.script(
        10042120,
        &[7],
        vec![Ability::new(
            Fanfare,
            If(Cond::Enhanced(7), Box::new(Summon(WINGED_DRAGON, 1.into()))),
        )],
    );

    // 《文面:10041120》
    r.card(10041120).keywords(Keywords::WARD);

    // 《文面:10743310》
    r.script(
        10743310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Damage(EnemyFollowers, 5.into()),
                Damage(EnemyLeader, 3.into()),
            ]),
        )],
    );

    // 《文面:10841120》
    r.script(
        10841120,
        &[],
        vec![Ability::new(Trigger::last_words(), Draw(3.into()))],
    )
    .keywords(Keywords::WARD);

    // 《文面:10542110》
    r.script(
        10542110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Damage(Chosen(0), 7.into()),
                    Summon(WINGED_DRAGON, 1.into()),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10041130》
    r.script(
        10041130,
        &[],
        vec![Ability::new(Fanfare, Damage(EnemyLeader, 6.into()))],
    );

    // 《文面:10241120》
    r.script(
        10241120,
        &[],
        vec![Ability::new(
            Fanfare,
            If(Cond::Overflow, Box::new(Draw(1.into()))),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10343310》
    r.script(
        10343310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Damage(Chosen(0), 1.into()),
                    Damage(RandomEnemyFollowers(1), 3.into()),
                    If(Cond::Overflow, Box::new(DrawFiltered(DRAGON_FOLLOWER, 1))),
                ]),
            )
            .choose(AllyFollower, 1),
        ],
    );

    // 《文面:10941310》
    r.script(
        10941310,
        &[3],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Summon(BABY_FIREDRAKE, 1.into()),
                If(
                    Cond::Enhanced(3),
                    Box::new(Damage(RandomEnemyFollowers(1), 3.into())),
                ),
            ]),
        )],
    );

    // 《文面:10141140》
    r.script(
        10141140,
        &[],
        vec![
            Ability::new(Fanfare, Summon(BABY_FIREDRAKE, 1.into())),
            Ability::new(Evolve, Summon(BABY_FIREDRAKE, 1.into())),
        ],
    );

    // 《文面:10543310》
    r.script(
        10543310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Repeat(2, Box::new(Damage(RandomEnemyFollowers(1), 2.into()))),
                If(Cond::Overflow, Box::new(Damage(EnemyLeader, 2.into()))),
            ]),
        )],
    );

    // 《文面:10641120》
    r.script(
        RIPE_FISH.raw(),
        &[6],
        vec![
            Ability::new(
                Fanfare,
                If(Cond::Enhanced(6), Box::new(Summon(RIPE_FISH, 2.into()))),
            ),
            Ability::new(Trigger::last_words(), Heal(OwnLeader, 1.into())),
        ],
    );

    // 《文面:10741110》
    r.script(
        HERALD_DRAGONEWT.raw(),
        &[4],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::Enhanced(4),
                Box::new(Summon(HERALD_DRAGONEWT, 2.into())),
            ),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10742120》
    r.script(
        10742120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::MaxPpAtLeast(10),
                    Box::new(EvolveTargets(This, EvolveKind::Evolve)),
                ),
            ),
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Heal(OwnLeader, Value::when(Cond::ThisEvolved, 2, 1)),
            ),
        ],
    );

    // 《文面:10142120》
    r.script(
        10142120,
        &[],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::Overflow,
                Box::new(Grant(This, Keywords::INTIMIDATE.into())),
            ),
        )],
    )
    .keywords(Keywords::STORM);

    // 《文面:10142130》
    r.script(
        10142130,
        &[],
        vec![
            Ability::new(SuperEvolve, Grant(Chosen(0), Keywords::STORM.into()))
                .choose(OtherAllyFollower, 1),
        ],
    );

    // 《文面:10142310》
    r.script(
        10142310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Draw(2.into()),
                If(Cond::Overflow, Box::new(Heal(OwnLeader, 2.into()))),
            ]),
        )],
    );

    // 《文面:10143120》
    r.script(
        10143120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::Overflow,
                    Box::new(EvolveTargets(This, EvolveKind::Evolve)),
                ),
            ),
            Ability::new(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either,
                }),
                RaiseMaxPp(1),
            ),
        ],
    );

    // 《文面:10742310》
    r.script(
        10742310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Heal(OwnLeader, 3.into()),
                If(Cond::Overflow, Box::new(Draw(1.into()))),
            ]),
        )],
    );

    // 《文面:10141130》
    r.script(
        10141130,
        &[],
        vec![Ability::new(Fanfare, Destroy(Chosen(0))).choose(EnemyFollower, 1)],
    );

    // 《文面:10141150》
    r.script(
        10141150,
        &[],
        vec![Ability::new(
            Fanfare,
            If(Cond::Overflow, Box::new(Heal(OwnLeader, 4.into()))),
        )],
    );

    // 《文面:10142140》
    // 強化の値は覚醒なら+3/+3、そうでなければ+2/+2なので `IfElse`。
    r.script(
        10142140,
        &[],
        vec![
            Ability::new(
                Fanfare,
                IfElse(
                    Cond::Overflow,
                    Box::new(Buff(Chosen(0), 3, 3)),
                    Box::new(Buff(Chosen(0), 2, 2)),
                ),
            )
            .choose(OtherAllyFollower, 1),
        ],
    );

    // 《文面:10141120》
    r.script(
        10141120,
        &[],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::Overflow,
                Box::new(Grant(This, Keywords::STORM.into())),
            ),
        )],
    );

    // 《文面:10242120》
    r.script(
        10242120,
        &[],
        vec![
            Ability::new(Fanfare, Summon(ORCA, 2.into())),
            Ability::new(Evolve, Summon(ORCA, 1.into())),
        ],
    );

    // 《文面:10442110》
    r.script(
        10442110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::MaxPpAtLeast(10),
                    Box::new(EvolveTargets(This, EvolveKind::Evolve)),
                ),
            ),
            Ability::new(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either,
                }),
                Damage(EnemyFollowers, 3.into()),
            ),
        ],
    );

    // 《文面:10941120》
    r.script(
        10941120,
        &[],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::Overflow,
                Box::new(EvolveTargets(This, EvolveKind::Evolve)),
            ),
        )],
    )
    .keywords(Keywords::AMBUSH);

    // 《文面:10141310》
    r.script(
        10141310,
        &[],
        vec![Ability::new(Spell, Damage(AllFollowers, 5.into()))],
    );

    // 《文面:10143130》
    r.script(
        10143130,
        &[],
        vec![Ability::new(Fanfare, Summon(WINGED_DRAGON, 1.into()))],
    )
    .keywords(Keywords::WARD);

    // 《文面:10144120》
    r.card(10144120)
        .keywords(Keywords::STORM | Keywords::INTIMIDATE);

    // 《文面:10842310》
    // フォロワーへのダメージと破壊を処理してからリーダーにダメージを与える [rule:damage.simultaneous-trigger-order]。
    r.script(
        10842310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Damage(RandomEnemyFollowers(1), 4.into()),
                Damage(EnemyLeader, 4.into()),
            ]),
        )],
    );

    // 《文面:10444110》
    r.script(
        10444110,
        &[],
        vec![
            Ability::new(Fanfare, Damage(Chosen(0), 8.into())).choose(EnemyFollower, 1),
            Ability::new(Evolve, Damage(Chosen(0), 8.into())).choose(EnemyFollower, 1),
        ],
    )
    .keywords(Keywords::INTIMIDATE);

    // 《文面:10742110》
    r.script(
        10742110,
        &[],
        vec![Ability::new(Fanfare, Destroy(Chosen(0))).choose(EnemyFollower, 1)],
    )
    .keywords(Keywords::WARD);

    // 《文面:10141110》
    r.script(
        10141110,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Summon(WINGED_DRAGON, 1.into()),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:10942120》
    r.script(
        10942120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![Heal(OwnLeader, 3.into()), RecoverPp(3.into())]),
            ),
            Ability::new(Evolve, Buff(Chosen(0), 3, 3)).choose(OtherAllyFollower, 1),
        ],
    );

    // 《文面:10642120》
    r.script(
        10642120,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                EvolveTargets(This, EvolveKind::Evolve),
            ),
            Ability::new(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either,
                }),
                Damage(EnemyFollowersAndLeader, 3.into()),
            ),
        ],
    );

    // 《文面:10143140》
    r.script(
        10143140,
        &[],
        vec![
            Ability::new(Fanfare, Buff(EnemyFollowers, 0, -9)),
            Ability::new(SuperEvolve, Draw(3.into())),
        ],
    );

    // 《文面:10143110》
    r.card(10143110).keywords(Keywords::STORM);

    // 《文面:10542120》
    r.script(
        10542120,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(ORCA, 1.into())),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::MARINE),
                Grant(This, (Keywords::RUSH | Keywords::BANE).into()),
            ),
        ],
    );

    // 《文面:10342120》
    r.script(
        10342120,
        &[],
        vec![
            Ability::new(Fanfare, Summon(ORCA, Value::when(Cond::Overflow, 2, 1))),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::MARINE),
                Grant(Entering, Keywords::WARD.into()),
            ),
        ],
    );

    // 《文面:10541120》
    r.script(
        10541120,
        &[],
        vec![
            Ability::new(Fanfare, Summon(ORCA, 1.into())),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::MARINE),
                Heal(OwnLeader, 2.into()),
            ),
        ],
    );

    // 《文面:10842110》
    r.script(
        LEAF_RORO.raw(),
        &[],
        vec![
            Ability::new(Fanfare, Summon(LEAF_RORO, 1.into())),
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                AddToHand(ORCA, 1.into()),
            ),
        ],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10241310》
    r.script(
        ORCA_CALL.raw(),
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Summon(ORCA, 1.into()),
                If(
                    Cond::Overflow,
                    Box::new(DrawFiltered(
                        CardFilter {
                            card: Some(ORCA_CALL),
                            ..Default::default()
                        },
                        1,
                    )),
                ),
            ]),
        )],
    );

    // 《文面:10944120》
    let nomagdara = || {
        Modes(vec![
            Seq(vec![Draw(1.into()), Heal(OwnLeader, 3.into())]),
            Buff(EnemyFollowers, 0, -4),
        ])
    };
    r.script(
        10944120,
        &[],
        vec![
            Ability::new(Fanfare, nomagdara()).choose(Mode(2), 1),
            Ability::new(Evolve, nomagdara()).choose(Mode(2), 1),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10843110》
    r.script(
        10843110,
        &[],
        vec![Ability::new(
            Trigger::strike(),
            Seq(vec![
                Grant(This, Keywords::BARRIER.into()),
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
    .keywords(Keywords::RUSH | Keywords::INTIMIDATE);

    // 《文面:10342210》
    r.script(
        10342210,
        &[],
        vec![Ability::new(Engage(1), Damage(AllFollowers, 1.into()))],
    )
    .countdown(4);

    // 《文面:10143210》
    r.script(
        10143210,
        &[],
        vec![
            Ability::new(
                Engage(3),
                Seq(vec![Summon(OTOHIME_GUARD, 1.into()), Discard(0)]),
            )
            .choose(AllyHandCard, 1),
        ],
    );

    // 《文面:10241110》
    r.script(
        10241110,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::SuperEvolved,
                    method: EvolutionMethod::Either,
                })
                .by(Actor::Ally)
                .at(Zone::HAND)
                .kind(CardKind::Follower),
                ModifyCost(This, -3),
            ),
            Ability::new(Fanfare, Summon(WINGED_DRAGON, 1.into())),
        ],
    );

    // 《文面:10441120》
    r.script(
        10441120,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::SuperEvolved,
                    method: EvolutionMethod::Either,
                })
                .by(Actor::Ally)
                .at(Zone::HAND)
                .kind(CardKind::Follower)
                .original_cost(3),
                SetCostUntilEndOfTurn(This, 0),
            ),
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Buff(RandomAllySuperEvolved(1), 1, 1),
            ),
        ],
    );

    // 《文面:10244120》
    r.script(10244120, &[], vec![Ability::new(Fanfare, HalveDeckCosts)]);

    // 《文面:10243310》
    r.script(
        10243310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    ModifyCost(Chosen(0), -2),
                    Damage(EnemyFollowers, 3.into()),
                ]),
            )
            .choose(AllyHandCard, 1),
        ],
    );

    // 《文面:10641310》
    r.script(
        TENTOU_GRANT.raw(),
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Discarded).at(Zone::HAND),
                If(
                    Cond::ThisCostIs(4),
                    Box::new(Seq(vec![
                        AddToHand(TENTOU_GRANT, 1.into()),
                        SetCost(Added, 2),
                    ])),
                ),
            ),
            Ability::new(Spell, Buff(Chosen(0), 2, 2)).choose(AllyFollower, 1),
        ],
    );

    // 《文面:10643310》
    let next_blade = |from: u8, to: u8| {
        If(
            Cond::ThisCostIs(from),
            Box::new(Seq(vec![
                AddToHand(BEHEADING_BLADE, 1.into()),
                SetCost(Added, to),
            ])),
        )
    };
    r.script(
        BEHEADING_BLADE.raw(),
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Discarded).at(Zone::HAND),
                Seq(vec![next_blade(7, 5), next_blade(5, 3)]),
            ),
            Ability::new(Spell, Damage(EnemyFollowers, Value::ThisCost)),
        ],
    );

    // 《文面:10642310》
    r.script(
        RED_FLOW.raw(),
        &[],
        vec![
            Ability::new(Spell, Seq(vec![Discard(0), Destroy(Chosen(1))]))
                .choose(AllyHandCard, 1)
                .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10644120》
    r.script(
        VORALAI.raw(),
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Discarded).at(Zone::HAND),
                Summon(VORALAI, 1.into()),
            ),
            Ability::new(
                Evolve,
                AddToHand(TENTOU_ABYSS, Value::when(Cond::SuperEvolving, 3, 1)),
            ),
        ],
    )
    .keywords(Keywords::BANE);

    // 《文面:90044330》
    let abyss = || {
        Seq(vec![
            Damage(EnemyLeader, 1.into()),
            Heal(OwnLeader, 1.into()),
        ])
    };
    r.script(
        TENTOU_ABYSS.raw(),
        &[],
        vec![
            Ability::new(Watch::on(Event::Discarded).at(Zone::HAND), abyss()),
            Ability::new(Spell, abyss()),
        ],
    );

    // 《文面:10842120》
    let kimika = || Seq(vec![Discard(0), Draw(1.into()), Heal(OwnLeader, 1.into())]);
    r.script(
        10842120,
        &[],
        vec![
            Ability::new(Fanfare, kimika()).choose(AllyHandCard, 1),
            Ability::new(Evolve, kimika()).choose(AllyHandCard, 1),
        ],
    );

    // 《文面:10641110》
    r.script(
        10641110,
        &[],
        vec![
            Ability::new(Fanfare, Discard(0)).choose(AllyHandCard, 1),
            Ability::new(Trigger::last_words(), Draw(2.into())),
        ],
    );

    // 《文面:10942310》
    r.script(
        10942310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Discard(0),
                    Damage(RandomEnemyFollowers(1), 3.into()),
                    Damage(EnemyLeader, 3.into()),
                ]),
            )
            .choose(AllyHandCard, 2),
        ],
    );

    // 《文面:10642110》
    r.script(
        10642110,
        &[],
        vec![Ability::new(Fanfare, Discard(0)).choose(AllyHandCard, 1)],
    )
    .keywords(Keywords::RUSH | Keywords::BARRIER);

    // 《文面:10142110》
    r.script(
        10142110,
        &[],
        vec![Ability::new(
            Watch::on(Event::Discarded).at(Zone::HAND),
            Buff(RandomAllyFollowers(1), 1, 0),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10643110》
    let blocker = || Seq(vec![Discard(0), Damage(RandomEnemyFollowers(1), 6.into())]);
    r.script(
        10643110,
        &[],
        vec![
            Ability::new(Fanfare, blocker()).choose(AllyHandCard, 1),
            Ability::new(Evolve, blocker()).choose(AllyHandCard, 1),
        ],
    )
    .keywords(Keywords::WARD | Keywords::BARRIER);

    // 《文面:10644110》
    r.script(
        10644110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![Discard(0), AddToHand(RED_FLOW, 2.into())]),
            )
            .choose(AllyHandCard, 1),
        ],
    )
    .keywords(Keywords::STORM | Keywords::BANE | Keywords::AURA);

    // 《文面:10844120》
    r.script(
        10844120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![Discard(0), Damage(EnemyFollowersAndLeader, 4.into())]),
            )
            .choose(AllyHandCard, 2),
            Ability::new(SuperEvolve, Draw(3.into())),
        ],
    );

    // 《文面:10844122》
    r.script(10844122, &[], vec![Ability::new(Spell, RaiseMaxPp(1))]);

    // 《文面:10443110》
    r.script(
        10443110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::GaugeAtLeast(10),
                    Box::new(EvolveTargets(This, EvolveKind::SuperEvolve)),
                ),
            ),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::OtherAlly)
                    .kind(CardKind::Follower)
                    .original_cost(2),
                Grant(This, Keywords::WARD.into()),
            ),
        ],
    );

    // 《文面:10442120》
    r.script(
        10442120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::GaugeAtLeast(15),
                    Box::new(Grant(This, Keywords::STORM.into())),
                ),
            ),
            Ability::new(SuperEvolve, Destroy(Chosen(0))).choose(EnemyFollower, 2),
        ],
    );

    // 《文面:10441310》
    r.script(
        10441310,
        &[],
        vec![Ability::new(Spell, gain(CRESCENT_CREST))],
    );
    // 《文面:10441312》
    r.script(
        CRESCENT_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Buff(RandomAllyFollowers(1), 1, 1),
        )],
    )
    .countdown(4);

    // 《文面:10841130》
    r.script(
        10841130,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(ORCA, 1.into())),
            Ability::new(Evolve, gain(WADATSUMI_CREST)),
        ],
    );
    // 《文面:10841132》
    r.script(
        WADATSUMI_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::Entered)
                .by(Actor::Ally)
                .kind(CardKind::Follower)
                .tribe(Tribes::MARINE),
            Buff(Entering, 1, 1),
        )],
    );

    // 《文面:10544120》
    r.script(
        10544120,
        &[],
        vec![
            Ability::new(Fanfare, Summon(ORCA, 1.into())),
            Ability::new(
                Evolve,
                Seq(vec![Discard(0), RaiseMaxPp(1), gain(YUUBE_CREST)]),
            )
            .choose(AllyHandCard, 1),
        ],
    );
    // 《文面:10544122》
    r.script(
        YUUBE_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::Attacked {
                target: AttackTargetKind::Either,
            })
            .by(Actor::Ally)
            .kind(CardKind::Follower)
            .tribe(Tribes::MARINE),
            Seq(vec![
                BuffUntilEndOfTurn(Entering, 1),
                OncePerTurn(Box::new(AddToHand(ORCA, 1.into()))),
            ]),
        )],
    );

    // 《文面:10243110》
    r.script(
        10243110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![gain(NEPTUNE_CREST), Summon(ORCA, 2.into())]),
            ),
            Ability::new(SuperEvolve, Summon(ORCA, 2.into())),
        ],
    )
    .keywords(Keywords::WARD);
    // 《文面:10243112》
    r.script(
        NEPTUNE_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::Entered)
                .by(Actor::Ally)
                .kind(CardKind::Follower)
                .tribe(Tribes::MARINE),
            Heal(OwnLeader, 1.into()),
        )],
    );

    // 《文面:10144110》
    r.script(
        10144110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Discard(0),
                    Damage(EnemyFollowers, Value::DiscardedCost),
                ]),
            )
            .choose(AllyHandCard, 1),
            Ability::new(SuperEvolve, give_enemy(SCORCHING_CREST)),
        ],
    );
    // 《文面:10144112》
    r.script(
        SCORCHING_CREST.raw(),
        &[],
        vec![
            Ability::new(
                Watch::on(Event::TurnStart(TurnSide::Own)),
                Damage(OwnLeader, 1.into()),
            ),
            Ability::new(
                Watch::on(Event::LeaderHealed).by(Actor::Ally),
                OncePerTurn(Box::new(Damage(OwnLeader, 1.into()))),
            ),
        ],
    );

    // 《文面:10744110》
    r.script(
        10744110,
        &[],
        vec![
            Ability::new(Fanfare, Damage(EnemyFollowers, 9.into())),
            Ability::new(SuperEvolve, give_enemy(ASHEN_CREST)),
        ],
    );
    // 《文面:10744112》
    r.script(
        ASHEN_CREST.raw(),
        &[],
        vec![
            Ability::new(
                Watch::on(Event::TurnStart(TurnSide::Own)),
                Damage(OwnLeader, 2.into()),
            ),
            Ability::new(
                Watch::on(Event::LeaderHealed).by(Actor::Ally),
                OncePerTurn(Box::new(Damage(OwnLeader, 1.into()))),
            ),
        ],
    );

    // 《文面:10744120》
    r.script(
        10744120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![Summon(WINGED_DRAGON, 1.into()), gain(ELDER_CREST)]),
            ),
            Ability::new(SuperEvolve, AddCrestCountdown(ELDER_CREST, 2)),
        ],
    )
    .keywords(Keywords::WARD);
    // 《文面:10744122》
    r.script(
        ELDER_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Summon(WINGED_DRAGON, 1.into()),
        )],
    )
    .countdown(2);

    // 《文面:10442310》
    r.script(
        10442310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Damage(Chosen(0), 3.into()),
                    Grant(
                        Chosen(0),
                        Rewrite::CannotAttack.until(Until::OpponentTurnEnd),
                    ),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10542310》
    r.script(
        10542310,
        &[],
        vec![Ability::new(
            Spell,
            Damage(AllFollowers, Value::AllFollowerCount),
        )],
    );

    // 《文面:10541310》
    // 手札が上限で燃えたカードでも、そのコストはXに数える。
    // このカードをプレイすると手札は8枚以下になるので、このカードでは起きない [rule:damage.x-drawn-cost]。
    r.script(
        10541310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                DrawFiltered(
                    CardFilter {
                        kind: Some(CardKind::Follower),
                        ..Default::default()
                    },
                    1,
                ),
                Damage(RandomEnemyFollowers(1), Value::AddedCost),
            ]),
        )],
    );

    // 《文面:10342110》
    r.script(
        10342110,
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Seq(vec![HealToFull(This), Heal(OwnLeader, Value::LastHealed)]),
        )],
    )
    .keywords(Keywords::WARD | Keywords::RUSH);

    // 《文面:10341310》
    r.script(
        10341310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Damage(MaxLifeFollowers, 5.into()),
                If(Cond::Overflow, Box::new(Damage(MaxLifeLeaders, 3.into()))),
            ]),
        )],
    );

    // 《文面:10743110》
    // 「その能力が働く。」の文が破壊より前なので、モードを先に処理する [rule:mode.at-trigger-sentence]。
    r.script(
        10743110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Modes(vec![
                        EvolveTargets(This, EvolveKind::Evolve),
                        Grant(This, Keywords::AMBUSH.into()),
                    ]),
                    Destroy(RandomEnemyMaxAtk(1)),
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:10341120》
    r.script(
        10341120,
        &[],
        vec![Ability::new(Fanfare, Destroy(EnemyDamagedFollowers))],
    );

    // 《文面:10444120》
    r.script(
        10444120,
        &[10],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                RaiseMaxPp(1),
                If(
                    Cond::Enhanced(10),
                    Box::new(Seq(vec![
                        Grant(This, Keywords::STORM.into()),
                        SetOwnLeaderMaxLife(1),
                        Grant(
                            OwnLeader,
                            Rewrite::DamageCap { at_least: 1, to: 0 }.until(Until::OpponentTurnEnd),
                        ),
                    ])),
                ),
            ]),
        )],
    );
    // 《文面:10943310》
    r.script(
        10943310,
        &[],
        vec![Ability::new(
            Spell,
            SplitDamage(
                EnemyFollowers,
                Value::when(Cond::AttackedLeaderLastTurn, 6, 3),
            ),
        )],
    );

    // 《文面:10944110》
    r.script(
        10944110,
        &[],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::AttackedLeaderLastTurn,
                Box::new(Grant(This, Keywords::STORM.into())),
            ),
        )],
    )
    .keywords(Keywords::RUSH)
    .rewrite(Rewrite::IgnoreWard);

    // 《文面:10144130》
    r.script(
        10144130,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(HAIDOU_GOLD, 1.into()),
                    Summon(HAIDOU_SILVER, 1.into()),
                ]),
            ),
            Ability::new(
                SuperEvolve,
                Seq(vec![
                    Grant(AllyNamed(HAIDOU_GOLD), Keywords::STORM.into()),
                    Grant(AllyNamed(HAIDOU_SILVER), Keywords::BARRIER.into()),
                ]),
            ),
        ],
    );

    // 《文面:10244110》
    r.script(
        10244110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::Overflow,
                    Box::new(AddToHand(SILVER_FROST_BREATH, 1.into())),
                ),
            ),
            Ability::new(Evolve, Damage(EnemyFollowers, 1.into())),
        ],
    )
    .keywords(Keywords::BANE);

    // 《文面:10341110》
    r.script(
        10341110,
        &[],
        vec![Ability::new(
            Watch::on(Event::SurvivedDamage),
            If(
                Cond::OwnTurn,
                Box::new(DrawFiltered(
                    CardFilter {
                        kind: Some(CardKind::Follower),
                        class: Some(Class::Dragon),
                        ..Default::default()
                    },
                    1,
                )),
            ),
        )],
    );

    // 《文面:10343110》
    // 「ドラゴン」はクラス（タイプではない）。
    // `AllyHandCardsMatching` に渡す `CardFilter` で、手札のカードのうちクラスがドラゴンのフォロワーだけを対象にする。
    // スペル・アミュレットは `kind` に `CardKind::Follower` を指定して除く。
    r.script(
        10343110,
        &[],
        vec![
            Ability::new(Fanfare, Damage(AllFollowers, 3.into())),
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                If(
                    Cond::ThisLifeAtMost(3),
                    Box::new(Buff(
                        AllyHandCardsMatching(CardFilter {
                            kind: Some(CardKind::Follower),
                            class: Some(Class::Dragon),
                            ..CardFilter::ANY
                        }),
                        1,
                        1,
                    )),
                ),
            ),
        ],
    );

    // 《文面:10344110》
    r.script(
        10344110,
        &[],
        vec![
            Ability::new(Fanfare, Repeat(3, Box::new(Damage(AllFollowers, 2.into())))),
            Ability::new(
                Watch::on(Event::SurvivedDamage),
                If(Cond::OwnTurn, Box::new(Damage(EnemyLeader, 1.into()))),
            ),
            Ability::new(
                SuperEvolve,
                Seq(vec![
                    HealToFull(This),
                    Repeat(3, Box::new(Damage(AllFollowers, 2.into()))),
                ]),
            ),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10344120》
    r.script(
        10344120,
        &[7],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    gain(GARMIYU_CREST),
                    If(
                        Cond::Enhanced(7),
                        Box::new(Grant(This, Keywords::STORM.into())),
                    ),
                ]),
            ),
            Ability::new(
                Watch::on(Event::SurvivedDamage),
                OncePerTurn(Box::new(Damage(RandomEnemyFollowers(1), 3.into()))),
            ),
        ],
    );
    // 《文面:10344122》
    r.script(
        GARMIYU_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::SurvivedDamage)
                .by(Actor::Ally)
                .kind(CardKind::Follower),
            OncePerTurn(Box::new(AddToHand(GARMIYU_FANG, 1.into()))),
        )],
    );

    // 《文面:11041110》
    r.script(
        11041110,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            AddToHand(CLUE, 1.into()),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:11041120》
    r.script(
        11041120,
        &[7],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                RepeatX(
                    Value::when(Cond::Enhanced(7), 3, 1),
                    Box::new(Damage(RandomEnemyFollowers(1), 3.into())),
                ),
                If(Cond::Enhanced(7), Box::new(Buff(This, 5, 5))),
            ]),
        )],
    );

    // 《文面:11041310》
    r.script(
        11041310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Draw(1.into()),
                Heal(OwnLeader, 1.into()),
                If(Cond::Overflow, Box::new(RaiseMaxPp(1))),
            ]),
        )],
    );

    // 《文面:11042110》
    r.script(
        11042110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![Destroy(Chosen(0)), AddToHand(CLUE, 2.into())]),
            )
            .choose(EnemyFollower, 2),
        ],
    );

    // 《文面:11042120》
    r.script(
        11042120,
        &[],
        vec![Ability::new(
            Trigger::strike(),
            EvolveTargets(
                RandomAllyWhere(
                    AllyFilter {
                        other: true,
                        unevolved: true,
                        ..AllyFilter::default()
                    },
                    1,
                ),
                EvolveKind::Evolve,
            ),
        )],
    )
    .keywords(Keywords::AMBUSH);

    // 《文面:11042310》
    r.script(
        11042310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Damage(RandomEnemyFollowers(1), 4.into()),
                DiscardRandomHandMatching {
                    filter: CLUE_AMULET,
                    then: Box::new(DrawFiltered(
                        CardFilter {
                            min_original_cost: Some(5),
                            ..CardFilter::ANY
                        },
                        1,
                    )),
                },
            ]),
        )],
    );

    // 《文面:11043110》
    r.script(
        11043110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                DiscardRandomHandMatching {
                    filter: CLUE_AMULET,
                    then: Box::new(RaiseMaxPp(1)),
                },
            ),
            Ability::new(Evolve, Damage(Chosen(0), 4.into())).choose(EnemyFollower, 1),
        ],
    );

    // 《文面:11043310》
    r.script(
        11043310,
        &[],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    Summon(CURIOUS_RAT, 1.into()),
                    Buff(LeftmostAllyFollowers(2), 1, 0),
                    AddToHand(CLUE, 3.into()),
                    Damage(RandomEnemyFollowers(1), 4.into()),
                ]),
            )
            .choose(Mode(4), 2),
        ],
    );

    // 《文面:11044110》
    r.script(
        11044110,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                BanishDeck(CardFilter {
                    max_original_cost: Some(4),
                    ..CardFilter::ANY
                }),
                DiscardHandMatching(CLUE_AMULET),
                RepeatX(
                    Value::DiscardedCount,
                    Box::new(Damage(RandomEnemyFollowers(1), 8.into())),
                ),
            ]),
        )],
    )
    .keywords(Keywords::STORM);

    // 《文面:11044120》
    r.script(
        11044120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                SplitDamage(EnemyFollowers, Value::EnemyLeaderMissingLife),
            ),
            Ability::new(
                SuperEvolve,
                Grant(This, (Keywords::STORM | Keywords::WARD).into()),
            ),
        ],
    );

    // 《文面:11141110》
    r.script(
        11141110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![Damage(Chosen(0), 9.into()), Draw(2.into())]),
            )
            .choose(EnemyFollower, 2),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:11141120》
    r.script(
        11141120,
        &[],
        vec![
            Ability::new(Fanfare, Summon(ORCA, 2.into())),
            Ability::new(Evolve, Buff(AllyFollowersOfTribe(Tribes::MARINE), 0, 2)),
        ],
    );

    // 《文面:11141310》
    // 【覚醒】は攻撃しようとする時点で見る [rule:keyword.cannot-attack-without-overflow]。
    r.script(
        11141310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Summon(WINGED_DRAGON, 1.into()),
                Grant(Summoned, Rewrite::CannotAttackWithoutOverflow.into()),
            ]),
        )],
    );

    // 《文面:11142110》
    r.script(
        11142110,
        &[],
        vec![
            Ability::new(Fanfare, RaiseMaxPp(1)),
            Ability::new(Evolve, RaiseMaxPp(1)),
        ],
    );

    // 《文面:11142120》
    r.script(
        11142120,
        &[],
        vec![
            Ability::new(Fanfare, If(Cond::Overflow, Box::new(Draw(1.into())))),
            Ability::new(Evolve, Damage(Chosen(0), 2.into())).choose(EnemyFollower, 1),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:11142310》
    r.script(
        11142310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Summon(WINGED_DRAGON, 1.into()),
                Damage(EnemyFollowersAndLeader, 5.into()),
            ]),
        )],
    );

    // 《文面:11143110》
    r.script(
        11143110,
        &[],
        vec![Ability::new(
            Fanfare,
            If(Cond::Overflow, Box::new(Summon(WILD_SNOWMAN, 1.into()))),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:11143310》
    r.script(
        11143310,
        &[],
        vec![Ability::new(Spell, ModifyCost(Chosen(0), -2)).choose(AllyHandCard, 1)],
    );

    // 《文面:11144110》
    r.script(
        11144110,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                ModifyDeckCosts {
                    filter: CardFilter {
                        min_cost: Some(6),
                        ..CardFilter::ANY
                    },
                    change: CostChange::Set(5),
                },
                If(
                    Cond::ThisCostAtMost(5),
                    Box::new(Damage(EnemyFollowers, 5.into())),
                ),
            ]),
        )],
    );

    // 《文面:11144120》
    r.script(
        11144120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Summon(FILENE_CRYSTAL, Value::when(Cond::Overflow, 2, 1)),
            ),
            Ability::new(Evolve, Summon(FILENE_CRYSTAL, 1.into())),
        ],
    );

    // 《文面:11144122》
    r.script(
        FILENE_CRYSTAL.raw(),
        &[],
        vec![
            Ability::new(
                Engage(0),
                Seq(vec![Destroy(This), Damage(Chosen(0), 3.into())]),
            )
            .choose(EnemyFollower, 1),
        ],
    );
}

/// 過去の版（パッチを戻したときの姿）。
/// 今の版は `register` にあり、旧版は丸ごと書く（`Ability` の木構造の差分は表現できない）。
/// コメントには旧版で変わった文の文面とパッチの定数だけを書く。
pub(crate) fn register_environments(r: &mut impl Registry) {
    // 《文面:10544120》
    // `PATCH_10_1` の変更前（PP最大値を1上げる段が無い）。【ファンファーレ】は調整後の版と同じ。
    r.environment(
        PATCH_10_1,
        10544120,
        &[],
        vec![
            Ability::new(Fanfare, Summon(ORCA, 1.into())),
            Ability::new(Evolve, Seq(vec![Discard(0), gain(YUUBE_CREST)])).choose(AllyHandCard, 1),
        ],
    );

    // 《文面:11043110》
    // `PATCH_10_1` の変更前。【ファンファーレ】は調整後の版と同じで、3/3は数値のパッチが戻す。
    r.environment(
        PATCH_10_1,
        11043110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                DiscardRandomHandMatching {
                    filter: CLUE_AMULET,
                    then: Box::new(RaiseMaxPp(1)),
                },
            ),
            Ability::new(Evolve, Damage(Chosen(0), 3.into())).choose(EnemyFollower, 1),
        ],
    );
}

/// 「証拠・アミュレット」：タイプが証拠のアミュレット。
const CLUE_AMULET: CardFilter = CardFilter {
    kind: Some(CardKind::Amulet),
    tribe: Tribes::CLUE,
    ..CardFilter::ANY
};

fn gain(crest: CardId) -> cardsim_core::Effect {
    GainCrest {
        crest,
        enemy: false,
    }
}

fn give_enemy(crest: CardId) -> cardsim_core::Effect {
    GainCrest { crest, enemy: true }
}

// クレスト：クレストを持つカードの id の末尾を2にしたもの。
const CRESCENT_CREST: CardId = CardId::new(10441312);
const WADATSUMI_CREST: CardId = CardId::new(10841132);
const YUUBE_CREST: CardId = CardId::new(10544122);
const NEPTUNE_CREST: CardId = CardId::new(10243112);
const SCORCHING_CREST: CardId = CardId::new(10144112);
const ASHEN_CREST: CardId = CardId::new(10744112);
const ELDER_CREST: CardId = CardId::new(10744122);
const GARMIYU_CREST: CardId = CardId::new(10344122);

const BABY_FIREDRAKE: CardId = CardId::new(90041110);
const ORCA: CardId = CardId::new(90041130);
const RIPE_FISH: CardId = CardId::new(10641120);
const HERALD_DRAGONEWT: CardId = CardId::new(10741110);
const LEAF_RORO: CardId = CardId::new(10842110);
const ORCA_CALL: CardId = CardId::new(10241310);
const RED_FLOW: CardId = CardId::new(10642310);
const VORALAI: CardId = CardId::new(10644120);
const TENTOU_ABYSS: CardId = CardId::new(90044330);
const OTOHIME_GUARD: CardId = CardId::new(90043110);
const TENTOU_GRANT: CardId = CardId::new(10641310);
const BEHEADING_BLADE: CardId = CardId::new(10643310);
const HAIDOU_GOLD: CardId = CardId::new(90044110);
const HAIDOU_SILVER: CardId = CardId::new(90044120);
const SILVER_FROST_BREATH: CardId = CardId::new(90044310);
const GARMIYU_FANG: CardId = CardId::new(90044320);
const RAIDER: CardId = CardId::new(10942110);
const DRAGON_FOLLOWER: CardFilter = CardFilter {
    kind: Some(CardKind::Follower),
    class: Some(Class::Dragon),
    ..CardFilter::ANY
};

const FILENE_CRYSTAL: CardId = CardId::new(11144122);
const DRAKE_ALZARD: CardId = CardId::new(10844110);
const DRAKE_ALZARD_CREST: CardId = CardId::new(10844112);
const DRAGON_NAP: CardId = CardId::new(10742310);
