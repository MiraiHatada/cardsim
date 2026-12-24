//! ニュートラルのカード。

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use cardsim_core::effect::{AttackTargetKind, Event, EvolveKind, RandomDamagePool, Target::*};
use cardsim_core::{
    Ability, Actor, AtTrigger, CardDb, CardFilter, CardId, CardKind, ChoiceFilter::*, Class, Cond,
    Effect::*, EvolutionKind, EvolutionMethod, Keywords, OptionReveal, Rewrite, SigilKind, Tribes,
    Trigger, Trigger::*, TurnSide, Until, Value, Watch, Zone,
};

use crate::Registry;
use crate::revision::PATCH_5_1;
use crate::tokens::{CLUE, SNOWMAN};

pub(crate) fn install(db: &mut CardDb) {
    register(db);
}

pub(crate) fn register(r: &mut impl Registry) {
    // (card:90001110) 1コスト1/2：文面なし。場に出すスクリプトがあるので登録する。
    r.vanilla(GOBLIN.raw());

    // (card:90001120) は1コストの1/1。文面なし。
    r.vanilla(90001120);

    // 《文面:90001130》
    r.card(90001130).keywords(Keywords::WARD);

    // 《文面:90001140》
    r.card(90001140).keywords(Keywords::STORM);

    // 《文面:10104120》
    r.script(
        10104120,
        &[],
        vec![Ability::new(Fanfare, ReplaceDeck(apocalypse_deck()))],
    );

    // 《文面:10304110》
    r.script(
        10304110,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(MAGNIFICENT_PROOF, 1.into())),
            Ability::new(
                Evolve,
                GainCrest {
                    crest: MAZELBANE_CREST,
                    enemy: false,
                },
            ),
        ],
    );

    // 《文面:10304112》
    r.script(
        10304112,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::CrestGained),
                Seq(vec![
                    ReplaceDeck(mazelbane_deck()),
                    TransformDeckBottomToVictory,
                ]),
            ),
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Seq(vec![DiscardHandExcept(MAGNIFICENT_PROOF), Draw(6.into())]),
            ),
        ],
    );

    // 《文面:10404110》
    r.script(
        10404110,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::TurnStart(TurnSide::Own)).at(Zone::DECK),
                If(Cond::BattleEvolvesAtLeast(6), Box::new(DirectSummon)),
            ),
            Ability::new(
                Watch::on(Event::DirectSummoned),
                Seq(vec![
                    GainCrest {
                        crest: SANDALPHON_CREST,
                        enemy: false,
                    },
                    ReturnToHand(This),
                ]),
            ),
            Ability::new(
                Fanfare,
                If(
                    Cond::GaugeAtLeast(15),
                    Box::new(Repeat(
                        5,
                        Box::new(DamageRandom {
                            pool: RandomDamagePool::EnemyFollowersAndLeader,
                            amount: 2,
                        }),
                    )),
                ),
            ),
        ],
    );

    // 《文面:10904110》
    r.script(
        10904110,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)).at(Zone::DECK),
                If(
                    Cond::PlayedOriginalCostsInclude(COSTS_ONE_TO_EIGHT),
                    Box::new(DirectSummon),
                ),
            ),
            Ability::new(Fanfare, Damage(Chosen(0), 9.into())).choose(EnemyFollower, 1),
        ],
    )
    .keywords(Keywords::INTIMIDATE);

    // 《文面:10903210》
    r.script(
        10903210,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                If(
                    Cond::PlayedOriginalCostsInclude(COSTS_ONE_TO_EIGHT),
                    Box::new(Destroy(This)),
                ),
            ),
            Ability::new(
                Trigger::last_words(),
                Seq(vec![
                    SummonDestroyedFollowers {
                        count: 4,
                        distinct: true,
                    },
                    Buff(AllyFollowers, 3, 3),
                ]),
            ),
        ],
    );

    // 《文面:10901310》
    r.script(
        10901310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![AddDestroyedHighestCostToDeck, Draw(1.into())]),
        )],
    );

    // 《文面:10602210》
    r.script(
        10602210,
        &[],
        vec![Ability::new(Engage(0), TransformChosenToEnemyDeckCopy(0)).choose(AllyHandCard, 1)],
    );

    // 《文面:10501110》
    r.script(
        10501110,
        &[],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::OtherCardOfOriginalCostOnBoard(1),
                Box::new(Buff(This, 1, 1)),
            ),
        )],
    );

    // 《文面:10704110》
    r.script(
        HEILEM.raw(),
        &[],
        vec![
            Ability::new(
                Trigger::strike(),
                If(
                    Cond::AttackingFollower,
                    Box::new(Seq(vec![
                        Grant(This, Keywords::BARRIER.into()),
                        Grant(Engaged, Rewrite::CannotAttack.into()),
                        GrantText(Engaged, 2),
                    ])),
                ),
            ),
            Ability::new(
                Trigger::last_words(),
                GainCrest {
                    crest: HEILEM_CREST,
                    enemy: false,
                },
            ),
            Ability::granted(Watch::on(Event::TurnEnd(TurnSide::Own)), Banish(This)),
        ],
    );

    // 《文面:10704112》
    r.script(
        HEILEM_CREST.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Seq(vec![
                Summon(HEILEM, 1.into()),
                EvolveTargets(Summoned, EvolveKind::Evolve),
            ]),
        )],
    )
    .countdown(2);

    // 《文面:10804120》
    r.script(10804120, &[], vec![Ability::new(Fanfare, RecoverSep(2))])
        .keywords(Keywords::WARD);

    // 《文面:10503210》
    r.script(
        10503210,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Played)
                    .by(Actor::Ally)
                    .at_trigger(AtTrigger::AllyCardPlayedSameCostOnBoard),
                AddCountdown((-1).into()),
            ),
            Ability::new(Trigger::last_words(), Draw(2.into())),
        ],
    )
    .countdown(5);

    // 《文面:10604110》
    r.script(
        10604110,
        &[],
        vec![
            Ability::new(Fanfare, omega_options()),
            Ability::new(SuperEvolve, omega_options()),
        ],
    );

    // 《文面:10801120》
    r.script(10801120, &[], vec![Ability::new(Fanfare, RecoverEp(1))]);

    // 《文面:10402110》
    r.script(
        10402110,
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Heal(AllyFollowersAndLeader, 1.into()),
        )],
    )
    .keywords(Keywords::AURA);

    // 《文面:10701310》
    r.script(
        10701310,
        &[],
        vec![Ability::new(Spell, Banish(Chosen(0))).choose(EnemyBoardCard, 1)],
    );

    // 《文面:90004310》
    r.script(
        90004310,
        &[],
        vec![Ability::new(Spell, SetEnemyLeaderMaxLife(1))],
    );

    // 《文面:10503310》
    r.script(
        10503310,
        &[10],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Draw(2.into()),
                Destroy(RandomEnemyMaxAtk(1)),
                If(
                    Cond::Enhanced(10),
                    Box::new(Damage(EnemyFollowersAndLeader, 4.into())),
                ),
            ]),
        )],
    );

    // 《文面:10803310》
    r.script(
        10803310,
        &[],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    Damage(RandomEnemyFollowers(1), 3.into()),
                    Reanimate(2),
                    Buff(AllyFollowers, 1, 0),
                ]),
            )
            .choose(Mode(3), 1),
        ],
    );

    // 《文面:10903110》
    r.script(
        10903110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    AddToHand(OLDEST_WARDEN, 1.into()),
                    Damage(
                        RandomEnemyFollowers(2),
                        Value::HandCount(CardFilter {
                            class: Some(Class::Neutral),
                            ..Default::default()
                        }),
                    ),
                ]),
            ),
            Ability::new(Evolve, RecoverPp(1.into())),
        ],
    );

    // 《文面:10803110》
    r.script(
        10803110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                AddDestroyedCopies {
                    tribe: Tribes::NONE,
                    count: 1,
                    distinct: false,
                },
            ),
            Ability::new(
                Evolve,
                AddDestroyedCopies {
                    tribe: Tribes::NONE,
                    count: 1,
                    distinct: false,
                },
            ),
        ],
    );

    // 《文面:10603110》
    r.script(
        10603110,
        &[],
        vec![Ability::new(
            Fanfare,
            // 選んだキーワードは場のカードの表示で両者に見える [rule:visible.random-option]。
            RandomOptions(
                OptionReveal::Both,
                3,
                vec![
                    Grant(This, Keywords::STORM.into()),
                    Grant(This, Keywords::BANE.into()),
                    Grant(This, Keywords::INTIMIDATE.into()),
                    Grant(This, Keywords::DRAIN.into()),
                    Grant(This, Keywords::AURA.into()),
                    Grant(This, Keywords::BARRIER.into()),
                ],
            ),
        )],
    );

    // 《文面:10303210》
    r.script(
        10303210,
        &[],
        vec![
            Ability::new(Fanfare, DedupeDeck),
            Ability::new(Engage(1), Draw(1.into())),
        ],
    );

    // 《文面:10404112》
    r.script(
        10404112,
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Heal(AllyFollowersAndLeader, 1.into()),
        )],
    )
    .countdown(2);

    // 《文面:10502120》
    r.script(
        10502120,
        &[],
        vec![Ability::new(
            Evolve,
            If(
                Cond::HandTopOriginalCostsExceed(3),
                Box::new(Destroy(EnemyFollowers)),
            ),
        )],
    );

    // 《文面:10603210》
    r.script(
        10603210,
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Damage(AllFollowersNotOfTribe(Tribes::ENCROACHER), 2.into()),
        )],
    )
    .countdown(2);

    // 《文面:10703210》
    r.script(
        10703210,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                InTurn(vec![
                    Damage(RandomEnemyFollowers(1), 2.into()),
                    Heal(OwnLeader, 2.into()),
                    Seq(vec![Damage(EnemyLeader, 2.into()), Destroy(This)]),
                ]),
            ),
            Ability::new(Engage(1), Seq(vec![Discard(0), AddCountdown((1).into())]))
                .choose(AllyHandCard, 1),
        ],
    )
    .countdown(1);

    // 《文面:10502110》
    r.script(
        10502110,
        &[],
        vec![Ability::new(Evolve, Seq(vec![Discard(0), CopyHandLeft(3)])).choose(AllyHandCard, 3)],
    );

    // 《文面:10201110》
    r.script(
        10201110,
        &[],
        vec![Ability::new(Fanfare, Damage(Chosen(0), 4.into())).choose(
            EnemyFollower,
            Value::when(Cond::OwnSuperEvolvedFollower, 1, 0),
        )],
    );

    // 《文面:10001110》
    r.script(
        10001110,
        &[4],
        vec![Ability::new(
            Fanfare,
            If(Cond::Enhanced(4), Box::new(Buff(This, 3, 3))),
        )],
    );

    // 《文面:10001120》
    r.script(
        10001120,
        &[],
        vec![
            Ability::new(Trigger::last_words(), Draw(1.into())),
            Ability::new(Evolve, Draw(1.into())),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10103110》
    r.script(
        10103110,
        &[],
        vec![Ability::new(Evolve, Destroy(Chosen(0))).choose(EnemyFollower, 1)],
    );

    // 《文面:10202110》
    r.script(
        10202110,
        &[],
        vec![Ability::new(
            Fanfare,
            If(Cond::SuperEvolveTurn, Box::new(Buff(This, 0, 3))),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:10401120》
    r.script(
        10401120,
        &[],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::SuperEvolveTurn,
                Box::new(EvolveTargets(This, EvolveKind::Evolve)),
            ),
        )],
    );

    // 《文面:10403120》
    r.script(
        10403120,
        &[8],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::Enhanced(8),
                Box::new(Seq(vec![
                    DrawFiltered(
                        CardFilter {
                            kind: Some(CardKind::Follower),
                            min_cost: Some(7),
                            ..Default::default()
                        },
                        1,
                    ),
                    RecoverPp(7.into()),
                ])),
            ),
        )],
    )
    .keywords(Keywords::BARRIER);

    // 《文面:10601110》
    r.script(
        10601110,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Damage(EnemyLeader, 1.into()),
        )],
    );

    // 《文面:10701110》
    r.script(
        10701110,
        &[],
        vec![Ability::new(
            Evolve,
            DrawFiltered(
                CardFilter {
                    class: Some(Class::Neutral),
                    ..Default::default()
                },
                1,
            ),
        )],
    );

    // 《文面:10801110》
    r.script(10801110, &[], vec![Ability::new(Evolve, Buff(This, 5, 5))]);

    // 《文面:10002110》
    r.script(
        10002110,
        &[],
        vec![Ability::new(
            Evolve,
            Heal(OwnLeader, Value::when(Cond::SuperEvolving, 4, 2)),
        )],
    );

    // 《文面:10102110》
    r.script(
        10102110,
        &[],
        vec![
            Ability::new(Fanfare, Damage(EnemyFollowers, 1.into())),
            Ability::new(Evolve, Damage(EnemyFollowers, 1.into())),
        ],
    );

    // 《文面:10102310》
    r.script(10102310, &[], vec![Ability::new(Spell, Draw(2.into()))]);

    // 《文面:10702110》
    r.script(
        GODS_REPORTER.raw(),
        &[],
        vec![
            Ability::new(Trigger::last_words(), Draw(1.into())),
            Ability::new(SuperEvolve, Summon(GODS_REPORTER, 2.into())),
        ],
    );

    // 《文面:10704120》
    r.script(
        10704120,
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Draw(1.into()),
        )],
    )
    .keywords(Keywords::AMBUSH);

    // 《文面:10001130》
    r.card(10001130).keywords(Keywords::WARD);

    // 《文面:10802110》
    r.script(
        10802110,
        &[],
        vec![
            Ability::new(Fanfare, Damage(Chosen(0), 4.into())).choose(EnemyFollower, 1),
            Ability::new(Evolve, Grant(This, Keywords::STORM.into())),
        ],
    );

    // 《文面:10101310》
    r.script(
        10101310,
        &[],
        vec![Ability::new(Spell, Summon(GOBLIN, 5.into()))],
    );

    // 《文面:10601120》
    r.script(
        10601120,
        &[],
        vec![Ability::new(Fanfare, Destroy(Chosen(0))).choose(EnemyFollower, 1)],
    )
    .keywords(Keywords::BANE);

    // (card:10002120) 7コスト10/10：文面なし。
    r.vanilla(10002120);

    // 《文面:10902110》
    r.script(
        10902110,
        &[],
        vec![Ability::new(Fanfare, Buff(Chosen(0), 3, 3)).choose(OtherAllyFollower, 2)],
    );

    // 《文面:90004110》
    // 【アポカリプスデッキ】の中身。
    r.card(SILENT_WARLORD.raw()).keywords(Keywords::STORM);

    // (card:90004120) 1コスト13/13：文面なし。
    r.vanilla(SATANS_SERVANT.raw());

    // 《文面:90004130》
    // 相手の場にフォロワーがいなくてもリーダーは6ダメージ《カードQ&A:90004130》。
    r.script(
        ABYSSAL_DEMON.raw(),
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Damage(Chosen(0), 6.into()),
                    Damage(EnemyLeader, 6.into()),
                ]),
            )
            .choose(EnemyFollower, 2),
        ],
    );

    // 《文面:90004320》
    r.script(
        MAGNIFICENT_PROOF.raw(),
        &[],
        vec![Ability::new(Spell, Destroy(Chosen(0))).choose(EnemyFollower, 1)],
    );

    // 《文面:90004330》
    r.script(
        DRY_AMBROSIA.raw(),
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Damage(RandomEnemyFollowers(1), 5.into()),
                Damage(EnemyLeader, 5.into()),
            ]),
        )],
    );

    // 《文面:10001210》
    r.script(
        10001210,
        &[],
        vec![
            Ability::new(
                Engage(0),
                Seq(vec![Destroy(This), Lose(Chosen(0), Keywords::WARD)]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10002210》
    r.script(
        10002210,
        &[],
        vec![
            Ability::new(
                Fanfare,
                DrawFiltered(
                    CardFilter {
                        kind: Some(CardKind::Follower),
                        ..Default::default()
                    },
                    1,
                ),
            ),
            Ability::new(
                Engage(0),
                Seq(vec![Destroy(This), Grant(Chosen(0), Keywords::RUSH.into())]),
            )
            .choose(AllyFollower, 1),
        ],
    );

    // 《文面:10504110》
    r.script(
        10504110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    DiscardHand,
                    Modes(vec![
                        Draw(8.into()),
                        Seq(vec![Draw(2.into()), ModifyCost(Added, -8)]),
                    ]),
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:10804110》
    r.script(
        10804110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Modes(vec![
                    Banish(OtherFollowers),
                    Banish(AllAmulets),
                    BanishAllCrests,
                ]),
            )
            .choose(Mode(3), 1),
        ],
    );

    // 《文面:10703110》
    r.script(
        10703110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![Discard(0), Damage(EnemyFollowers, 2.into())]),
            )
            .choose(AllyHandCard, 1),
        ],
    );

    // 《文面:10204120》
    r.script(
        10204120,
        &[],
        vec![Ability::new(
            Fanfare,
            GainCrest {
                crest: GRIMNIR_CREST,
                enemy: false,
            },
        )],
    )
    .keywords(Keywords::WARD);
    // 《文面:10204122》
    r.script(
        GRIMNIR_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            If(
                Cond::OwnSuperEvolvedFollower,
                Box::new(Damage(EnemyFollowers, 2.into())),
            ),
        )],
    );

    // 《文面:10403110》
    // 「その能力が働く。」の文が【奥義】より前なので、モードを先に処理する [rule:mode.at-trigger-sentence]。
    r.script(
        10403110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Modes(vec![
                        Damage(RandomEnemyFollowers(1), 5.into()),
                        DrawFiltered(
                            CardFilter {
                                kind: Some(CardKind::Follower),
                                ..Default::default()
                            },
                            2,
                        ),
                    ]),
                    If(
                        Cond::GaugeAtLeast(10),
                        Box::new(EvolveTargets(This, EvolveKind::Evolve)),
                    ),
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:10802310》
    r.script(
        10802310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                CopyEnemyHand(1),
                ModifyCost(Added, -1),
                Draw(1.into()),
            ]),
        )],
    );

    // 《文面:10901110》
    r.script(
        10901110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Damage(Chosen(0), 6.into()),
                    Damage(RandomEnemyFollowersNotChosen(0, 1), 2.into()),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10901112》
    r.script(
        10901112,
        &[],
        vec![Ability::new(
            Spell,
            Damage(RandomEnemyFollowers(1), 2.into()),
        )],
    );

    // 《文面:10401110》
    r.script(
        10401110,
        &[],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::GaugeAtLeast(10),
                Box::new(Damage(RandomEnemyFollowers(2), 5.into())),
            ),
        )],
    )
    .keywords(Keywords::WARD)
    .rewrite(Rewrite::DamageCap { at_least: 4, to: 3 });

    // 《文面:10101110》
    // 手札がこのカード1枚のときは戻さずに1枚引く《カードQ&A:10101110》。
    r.script(
        10101110,
        &[],
        vec![
            Ability::new(Fanfare, Seq(vec![HandToDeck(0), Draw(1.into())])).choose(AllyHandCard, 1),
        ],
    );

    // 《文面:10101120》
    r.script(
        10101120,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            AddToHand(DETECTIVE_LOUPE, 1.into()),
        )],
    );

    // 《文面:10103310》
    r.script(
        10103310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Destroy(RandomEnemyMaxAtk(1)),
                Damage(EnemyFollowers, 1.into()),
            ]),
        )],
    );

    // 《文面:10104110》
    // 能力で超進化したフォロワーの【進化時】・【超進化時】は働かない《カードQ&A:10104110》。
    r.script(
        10104110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Draw(2.into()),
                    Heal(OwnLeader, 2.into()),
                    RecoverPp(2.into()),
                ]),
            ),
            Ability::new(
                SuperEvolve,
                EvolveTargets(Chosen(0), EvolveKind::SuperEvolve),
            )
            .choose(OtherAllyUnevolvedFollower, 1),
        ],
    );

    // 《文面:10201310》
    r.script(
        10201310,
        &[],
        vec![Ability::new(Spell, Buff(Chosen(0), 2, -2)).choose(BoardFollower, 1)],
    );

    // 《文面:10203110》
    r.script(
        10203110,
        &[],
        vec![Ability::new(
            Evolve,
            EvolveTargets(AllyUnevolvedFollowers, EvolveKind::Evolve),
        )],
    );

    // 《文面:10204110》
    r.script(
        10204110,
        &[],
        vec![Ability::new(Fanfare, Banish(Chosen(0))).choose(EnemyBoardCard, 1)],
    )
    .keywords(Keywords::STORM);

    // 《文面:10301110》
    r.script(
        10301110,
        &[],
        vec![Ability::new(Fanfare, Buff(Chosen(0), 4, -4)).choose(OtherFollower, 1)],
    );

    // 《文面:10301310》
    // 判定はプレイした時点 [rule:cond.highlander-at-play]。引いて重複が消えても回復しない。
    r.script(
        10301310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Draw(3.into()),
                If(Cond::DeckHighlanderAtPlay, Box::new(RecoverPp(3.into()))),
            ]),
        )],
    );

    // 《文面:10302110》
    r.script(
        10302110,
        &[],
        vec![Ability::new(
            Watch::on(Event::Evolved {
                kind: EvolutionKind::SuperEvolved,
                method: EvolutionMethod::Either,
            })
            .by(Actor::Enemy)
            .at(Zone::HAND)
            .kind(CardKind::Follower),
            Grant(This, Keywords::BANE.into()),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:10303110》
    r.script(
        10303110,
        &[],
        vec![Ability::new(
            Watch::on(Event::Evolved {
                kind: EvolutionKind::SuperEvolved,
                method: EvolutionMethod::Either,
            })
            .by(Actor::Enemy)
            .at(Zone::HAND)
            .kind(CardKind::Follower),
            Grant(This, Keywords::STORM.into()),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10304120》
    r.script(
        10304120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Buff(Chosen(0), 2, -2),
                    If(
                        Cond::BothMaxPpAtLeast(10),
                        Box::new(AddToHand(DRY_AMBROSIA, 1.into())),
                    ),
                ]),
            )
            .choose(OtherFollower, 1),
            Ability::new(Evolve, Buff(Chosen(0), 2, -2)).choose(BoardFollower, 1),
        ],
    )
    .keywords(Keywords::DRAIN);

    // 《文面:10203120》
    // 【ラストワード】の「これ」は破壊された時点のカード。
    // 進化の状態もその時点で読む（`Ctx::gone`） [rule:grant.lastword-evolved-state]。
    r.script(
        10203120,
        &[5],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::Enhanced(5),
                    Box::new(EvolveTargets(This, EvolveKind::Evolve)),
                ),
            ),
            Ability::new(
                Trigger::last_words(),
                If(
                    Cond::ThisEvolved,
                    Box::new(Damage(RandomEnemyFollowers(1), 4.into())),
                ),
            ),
        ],
    );

    // 《文面:11003210》
    r.script(
        11003210,
        &[],
        vec![
            Ability::new(Watch::on(Event::Banished), Heal(OwnLeader, 2.into())),
            Ability::new(
                Engage(1),
                Seq(vec![
                    Draw(1.into()),
                    ConsumeSigil {
                        kind: SigilKind::Clue,
                        count: 1,
                        then: None,
                    },
                ]),
            ),
        ],
    );

    // 《文面:90001210》
    r.script(
        90001210,
        &[],
        vec![Ability::new(
            Engage(1),
            Seq(vec![
                Draw(1.into()),
                ConsumeSigil {
                    kind: SigilKind::Clue,
                    count: 1,
                    then: None,
                },
            ]),
        )],
    );

    // 《文面:11001110》
    r.script(
        11001110,
        &[],
        vec![Ability::new(Fanfare, AddToHand(CLUE, 1.into()))],
    )
    .keywords(Keywords::RUSH);

    // 《文面:11002110》
    fn damage_enemy_follower_and_add_clue(trigger: Trigger) -> Ability {
        Ability::new(
            trigger,
            Seq(vec![Damage(Chosen(0), 2.into()), AddToHand(CLUE, 1.into())]),
        )
        .choose(EnemyFollower, 1)
    }
    r.script(
        11002110,
        &[],
        vec![
            damage_enemy_follower_and_add_clue(Fanfare),
            damage_enemy_follower_and_add_clue(Evolve),
        ],
    );

    // 《文面:11003110》
    r.script(
        11003110,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                Damage(EnemyFollowers, 2.into()),
                AddToHand(CLUE, 2.into()),
            ]),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:11004110》
    r.script(
        11004110,
        &[],
        vec![
            Ability::new(Fanfare, Damage(Chosen(0), 9.into())).choose(EnemyFollower, 1),
            Ability::new(
                SuperEvolve,
                GainCrest {
                    crest: REZEAL_CREST,
                    enemy: false,
                },
            ),
        ],
    );

    // 《文面:11004112》
    r.script(
        11004112,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Played)
                    .by(Actor::OtherAlly)
                    .kind(CardKind::Follower),
                Seq(vec![
                    GrantText(Entering, 1),
                    Grant(Entering, Rewrite::CannotAttack.until(Until::EndOfTurn)),
                ]),
            ),
            Ability::granted(Trigger::last_words(), SummonDeadCard),
        ],
    );

    // 《文面:11002210》
    r.script(
        11002210,
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Seq(vec![
                Banish(RandomEnemyFollowers(1)),
                SummonForOpponent(CLUE, 1.into()),
            ]),
        )],
    )
    .countdown(3);

    // 《文面:11101110》
    r.script(
        MINI_GOBLIN_MAGE.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            DrawFiltered(
                CardFilter {
                    kind: Some(CardKind::Follower),
                    min_cost: Some(2),
                    max_cost: Some(2),
                    ..CardFilter::ANY
                },
                1,
            ),
        )],
    );

    // 《文面:11101310》
    r.script(
        11101310,
        &[],
        vec![Ability::new(Spell, Buff(Chosen(0), 0, 2)).choose(AllyHandFollower, 1)],
    );

    // 《文面:11102110》
    r.script(
        11102110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(LIGHTFOOTED_REINDEER, 2.into())),
            Ability::new(Evolve, Grant(Chosen(0), Keywords::BARRIER.into()))
                .choose(OtherAllyFollower, 1),
        ],
    );

    // 《文面:11102310》
    r.script(
        11102310,
        &[],
        vec![Ability::new(Spell, Damage(Chosen(0), 1.into())).choose(EnemyFollowerOrLeader, 1)],
    );

    // 《文面:11103110》
    // 【進化時】に働くのは【ファンファーレ】だけで、【エンハンス_5】の効果は含まない 《カードQ&A:11103110》。
    r.script(
        11103110,
        &[5],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Damage(Chosen(0), 3.into()),
                    If(
                        Cond::Enhanced(5),
                        Box::new(Summon(MINI_GOBLIN_MAGE, 1.into())),
                    ),
                ]),
            )
            .choose(EnemyFollower, 1),
            Ability::new(Evolve, Damage(Chosen(0), 3.into())).choose(EnemyFollower, 1),
        ],
    );

    // 《文面:11103310》
    r.script(
        11103310,
        &[],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    Summon(SNOWMAN, 2.into()),
                    GainCrest {
                        crest: SNACK_CREST,
                        enemy: false,
                    },
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:11103312》
    // 「自分のターンごとに1回」は持ち主のターンだけで数える [rule:crest.once-per-own-turn]。
    r.script(
        SNACK_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::Attacked {
                target: AttackTargetKind::Either,
            })
            .by(Actor::Ally)
            .kind(CardKind::Follower),
            OncePerTurn(Box::new(Heal(OwnLeader, 1.into()))),
        )],
    )
    .countdown(4);

    // 《文面:11104110》
    r.script(
        11104110,
        &[],
        vec![
            Ability::new(Fanfare, Transform(Chosen(0), SNOWMAN)).choose(EnemyFollower, 1),
            Ability::new(
                Evolve,
                If(
                    Cond::HandAndDeckAtLeast(
                        CardFilter {
                            class: Some(Class::Neutral),
                            ..CardFilter::ANY
                        },
                        12,
                    ),
                    Box::new(GainCrest {
                        crest: ALICE_CREST,
                        enemy: false,
                    }),
                ),
            ),
        ],
    );

    // 《文面:11104112》
    // 「自分のターンごとに1回」は持ち主のターンだけで数える [rule:crest.once-per-own-turn]。
    r.script(
        ALICE_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::Evolved {
                kind: EvolutionKind::Either,
                method: EvolutionMethod::Either,
            })
            .by(Actor::Ally)
            .kind(CardKind::Follower)
            .class(Class::Neutral),
            OncePerTurn(Box::new(Seq(vec![Buff(AllyFollowers, 1, 1), RecoverEp(1)]))),
        )],
    );

    // 《文面:11104120》
    r.script(
        11104120,
        &[],
        vec![Ability::new(
            Watch::on(Event::Played)
                .by(Actor::OtherAlly)
                .kind(CardKind::Follower),
            NextUnusedOption(vec![
                Grant(Entering, Keywords::RUSH.into()),
                Grant(Entering, (Keywords::WARD | Keywords::BARRIER).into()),
                Buff(Entering, 3, 3),
            ]),
        )],
    );
}

/// (card:10604110) の【ファンファーレ】と【超進化時】に共通の選択肢。
fn omega_options() -> cardsim_core::Effect {
    // 選んだ結果はどれも見える [rule:visible.random-option]。
    RandomOptions(
        OptionReveal::Both,
        2,
        vec![
            Destroy(RandomEnemyFollowers(1)),
            Damage(EnemyLeader, 2.into()),
            RecoverPp(2.into()),
            Seq(vec![Buff(This, 4, 4), ActivateOwnFanfare]),
        ],
    )
}

/// 【アポカリプスデッキ】：(card:90004310) が1枚、ほかの3種類が3枚ずつの10枚 [rule:deck.replaced]。
pub fn apocalypse_deck() -> Vec<CardId> {
    let mut deck = Vec::new();
    for card in [SILENT_WARLORD, SATANS_SERVANT, ABYSSAL_DEMON] {
        deck.extend([card; 3]);
    }
    deck.push(CardId::new(90004310));
    deck
}

/// 【マゼルベインデッキ】：第3弾のカード1枚ずつの76枚。
/// (card:10304110) 自身は入らない [rule:deck.replaced]。
/// 【マゼルベインデッキ】の中身。
pub fn mazelbane_deck() -> Vec<CardId> {
    MAZELBANE_DECK.iter().map(|&id| CardId::new(id)).collect()
}

const MAZELBANE_DECK: [u32; 76] = [
    10301110, 10301310, 10302110, 10303110, 10303210, 10304120, 10311110, 10311120, 10311310,
    10312110, 10312120, 10312210, 10313110, 10313310, 10314110, 10314120, 10321110, 10321120,
    10321310, 10322110, 10322120, 10322210, 10323110, 10323310, 10324110, 10324120, 10331110,
    10331120, 10331310, 10332110, 10332210, 10332310, 10333110, 10333310, 10334110, 10334120,
    10341110, 10341120, 10341310, 10342110, 10342120, 10342210, 10343110, 10343310, 10344110,
    10344120, 10351110, 10351120, 10351310, 10352110, 10352120, 10352210, 10353110, 10353310,
    10354110, 10354120, 10361110, 10361120, 10361310, 10362110, 10362210, 10362220, 10363110,
    10363210, 10364110, 10364120, 10371110, 10371120, 10371310, 10372110, 10372120, 10372210,
    10373110, 10373310, 10374110, 10374120,
];

/// 過去の版（パッチを戻したときの姿）。
pub(crate) fn register_environments(r: &mut impl Registry) {
    // 《文面:10303210》
    // `PATCH_5_1` の変更前。【アクト】のコストが0。
    r.environment(
        PATCH_5_1,
        10303210,
        &[],
        vec![
            Ability::new(Fanfare, DedupeDeck),
            Ability::new(Engage(0), Draw(1.into())),
        ],
    );
}

// クレスト：クレストを持つカードの id の末尾を2にしたもの。
const GRIMNIR_CREST: CardId = CardId::new(10204122);

const MAZELBANE_CREST: CardId = CardId::new(10304112);
const SANDALPHON_CREST: CardId = CardId::new(10404112);
const HEILEM_CREST: CardId = CardId::new(10704112);
const REZEAL_CREST: CardId = CardId::new(11004112);

const OLDEST_WARDEN: CardId = CardId::new(10901110);
const HEILEM: CardId = CardId::new(10704110);
/// 元のコスト1〜8のビットの集合（ビットnがコストn）。
const COSTS_ONE_TO_EIGHT: u16 = 0b1_1111_1110;

const GODS_REPORTER: CardId = CardId::new(10702110);
const GOBLIN: CardId = CardId::new(90001110);
const DETECTIVE_LOUPE: CardId = CardId::new(10001210);
const MINI_GOBLIN_MAGE: CardId = CardId::new(11101110);
const SNACK_CREST: CardId = CardId::new(11103312);
const ALICE_CREST: CardId = CardId::new(11104112);
/// (card:11161120)。ビショップ・フォロワー。
const LIGHTFOOTED_REINDEER: CardId = CardId::new(11161120);
const SILENT_WARLORD: CardId = CardId::new(90004110);
const SATANS_SERVANT: CardId = CardId::new(90004120);
const ABYSSAL_DEMON: CardId = CardId::new(90004130);
const MAGNIFICENT_PROOF: CardId = CardId::new(90004320);
const DRY_AMBROSIA: CardId = CardId::new(90004330);
