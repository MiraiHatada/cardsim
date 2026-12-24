//! ロイヤル（Sword）のカード。

use alloc::boxed::Box;
use alloc::vec;

use cardsim_core::effect::{Event, EvolveKind, FaithGain, RandomDamagePool, Target::*};
use cardsim_core::{
    Ability, Actor, CardDb, CardFilter, CardId, CardKind, ChoiceFilter, ChoiceFilter::*, Class,
    Cond, Effect::*, EvolutionKind, EvolutionMethod, FusionFilter, Keywords, Rewrite, Tribes,
    Trigger, Trigger::*, TurnSide, Until, Value, Watch, Zone,
};

use crate::Registry;
use crate::revision::PATCH_9_1;
use crate::tokens::{
    ABOMINATION, CLUE, DESPERADO_SHOT, GOLDEN_CUP, GOLDEN_NECKLACE, GOLDEN_SHOES, GOLDEN_SWORD,
    KNIGHT, NACHT_SOLDIER, PIRATE_FLAG, SHINING_COIN, SNOW_KNIGHT, SNOWMAN, STEEL_KNIGHT,
    WILD_SNOWMAN,
};

pub(crate) fn install(db: &mut CardDb) {
    register(db);
}

pub(crate) fn register(r: &mut impl Registry) {
    // 《文面:10324120》
    r.script(
        10324120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                GainCrest {
                    crest: OCTRICE_CREST,
                    enemy: false,
                },
            ),
            Ability::new(
                Evolve,
                Seq(vec![
                    AddToHand(GOLDEN_SWORD, 1.into()),
                    AddToHand(GOLDEN_NECKLACE, 1.into()),
                ]),
            ),
        ],
    );

    // 《文面:10324122》
    r.script(
        OCTRICE_CREST.raw(),
        &[],
        vec![
            Ability::new(
                Watch::on(Event::PlayedOrFused).by(Actor::Ally).loot(),
                AddCrestCountdown(OCTRICE_CREST, -1),
            ),
            Ability::new(Trigger::last_words(), AddToHand(VOID_AFTERGLOW, 1.into())),
        ],
    )
    .countdown(8);

    // 《文面:90024310》
    r.script(
        VOID_AFTERGLOW.raw(),
        &[],
        vec![Ability::new(
            Spell,
            SplitDamage(EnemyFollowersAndLeader, 4.into()),
        )],
    );

    // 《文面:10423310》
    r.script(
        10423310,
        &[],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    Grant(
                        LeftmostAllyFollowerOfClass(Class::Sword),
                        Rewrite::AttacksPerTurn(2).into(),
                    ),
                    Seq(vec![
                        Buff(OtherAllyFollowersOfClass(Class::Sword), 1, 1),
                        Grant(
                            OtherAllyFollowersOfClass(Class::Sword),
                            Keywords::BARRIER.into(),
                        ),
                    ]),
                    Seq(vec![RecoverPp(2.into()), RecoverEp(1)]),
                    Heal(OwnLeader, 6.into()),
                ]),
            )
            .choose(Mode(4), 1),
        ],
    );

    // 《文面:10524110》
    r.script(
        10524110,
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Seq(vec![
                If(
                    Cond::Not(Box::new(Cond::ThisEvolved)),
                    Box::new(Damage(EnemyFollowers, 7.into())),
                ),
                If(
                    Cond::ThisEvolved,
                    Box::new(Repeat(
                        3,
                        Box::new(DamageRandom {
                            pool: RandomDamagePool::OtherFollowersAndLeaders,
                            amount: 7,
                        }),
                    )),
                ),
            ]),
        )],
    );

    // 《文面:10022120》
    r.script(
        10022120,
        &[],
        vec![Ability::new(
            SuperEvolve,
            Seq(vec![
                DrawFiltered(
                    CardFilter {
                        card: Some(CardId::new(10022120)),
                        ..Default::default()
                    },
                    u8::MAX,
                ),
                Grant(Added, Keywords::STORM.into()),
            ]),
        )],
    );

    // 《文面:90022110》
    // (card:10822310) の【エンハンス_6】が3枚出す。
    r.card(ABOMINATION.raw()).keywords(Keywords::RUSH);

    // (card:90021110) 0コスト1/1・(card:90021120) 1コスト2/2・(card:90021130) 3コスト4/4：文面なし。
    // 場に出すスクリプトがあるので、スクリプトの無いカードを作らないよう登録する。
    r.vanilla(KNIGHT.raw());
    r.vanilla(STEEL_KNIGHT.raw());
    r.vanilla(NACHT_SOLDIER.raw());

    // 《文面:90023110》
    r.script(
        QUIET_MAID_NONYA.raw(),
        &[],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::OwnNamedOnBoard(HOLIDAY_PRINCESS_PRIM),
                Box::new(Seq(vec![
                    Buff(This, 1, 1),
                    Grant(This, Keywords::BANE.into()),
                ])),
            ),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:90021350》
    r.script(
        SHINING_COIN.raw(),
        &[],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    Draw(1.into()),
                    Damage(RandomEnemyFollowers(1), 2.into()),
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:90021310》
    r.script(
        GOLDEN_SWORD.raw(),
        &[],
        vec![Ability::new(Spell, Damage(Chosen(0), 1.into())).choose(EnemyFollowerOrLeader, 1)],
    );

    // 《文面:90021320》
    r.script(
        GOLDEN_CUP.raw(),
        &[],
        vec![Ability::new(Spell, Heal(OwnLeader, 2.into()))],
    );

    // 《文面:90021330》
    r.script(
        GOLDEN_SHOES.raw(),
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Buff(Chosen(0), 1, 0),
                    Grant(Chosen(0), Keywords::RUSH.into()),
                ]),
            )
            .choose(AllyFollower, 1),
        ],
    );

    // 《文面:90021340》
    r.script(
        GOLDEN_NECKLACE.raw(),
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Buff(Chosen(0), 0, 1),
                    Grant(Chosen(0), Keywords::WARD.into()),
                ]),
            )
            .choose(AllyFollower, 1),
        ],
    );

    // 《文面:10123310》
    r.script(
        10123310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![Damage(Chosen(0), 5.into()), Heal(OwnLeader, 5.into())]),
            )
            .choose(EnemyFollowerOrLeader, 1),
        ],
    );

    // 《文面:10321110》
    r.script(
        10321110,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(GOLDEN_SHOES, 1.into())),
            Ability::new(Trigger::last_words(), AddToHand(GOLDEN_CUP, 1.into())),
        ],
    );

    // 《文面:10322110》
    r.script(
        10322110,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(GOLDEN_NECKLACE, 1.into())),
            Ability::new(Trigger::last_words(), AddToHand(GOLDEN_SWORD, 1.into())),
        ],
    );

    // 《文面:10322210》
    r.script(
        10322210,
        &[],
        vec![
            Ability::new(
                Engage(0),
                Seq(vec![
                    Destroy(This),
                    Modes(vec![
                        Seq(vec![
                            AddToHand(GOLDEN_SWORD, 1.into()),
                            AddToHand(GOLDEN_NECKLACE, 1.into()),
                        ]),
                        Seq(vec![
                            AddToHand(GOLDEN_CUP, 1.into()),
                            AddToHand(GOLDEN_SHOES, 1.into()),
                        ]),
                    ]),
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:10521120》
    r.script(
        10521120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::HandSpellsAtLeast(2),
                    Box::new(Seq(vec![
                        Buff(This, 1, 1),
                        Grant(This, Keywords::WARD.into()),
                    ])),
                ),
            ),
            Ability::new(Evolve, AddToHand(SHINING_COIN, 1.into())),
        ],
    );

    // 《文面:10523310》
    r.script(
        10523310,
        &[5],
        vec![Ability::new(
            Spell,
            AddToHand(SHINING_COIN, Value::when(Cond::Enhanced(5), 4, 2)),
        )],
    );

    // 《文面:10522120》
    r.script(
        10522120,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                If(
                    Cond::HandSpellsAtLeast(2),
                    Box::new(Damage(EnemyFollowers, 5.into())),
                ),
            ),
            Ability::new(Evolve, AddToHand(SHINING_COIN, 2.into())),
        ],
    );

    // 《文面:10122110》
    r.script(
        10122110,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::OFFICER),
                BuffUntilEndOfTurn(This, 1),
            ),
            Ability::new(Evolve, Summon(KNIGHT, 1.into())),
        ],
    );

    // 《文面:10222110》
    r.script(
        10222110,
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            If(
                Cond::OwnSuperEvolvedFollower,
                Box::new(Buff(AllyFollowers, 1, 1)),
            ),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:10124110》
    r.script(
        10124110,
        &[9],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::Enhanced(9),
                Box::new(Seq(vec![
                    Damage(EnemyFollowers, 3.into()),
                    Grant(This, Rewrite::AttacksPerTurn(2).into()),
                ])),
            ),
        )],
    )
    .keywords(Keywords::STORM);

    // 《文面:10621310》
    r.script(
        10621310,
        &[7],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Summon(VALIANT_SOLDIER, 3.into()),
                If(Cond::Enhanced(7), Box::new(Buff(Summoned, 2, 2))),
            ]),
        )],
    );

    // 《文面:10624110》
    r.script(
        10624110,
        &[7, 8],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(VALIANT_SOLDIER, 1.into()),
                    Grant(Summoned, Keywords::BANE.into()),
                    If(
                        Cond::Enhanced(7),
                        Box::new(Seq(vec![
                            Summon(VALIANT_SOLDIER, 1.into()),
                            Grant(Summoned, Keywords::DRAIN.into()),
                        ])),
                    ),
                    If(
                        Cond::Enhanced(8),
                        Box::new(Seq(vec![
                            Summon(VALIANT_SOLDIER, 1.into()),
                            Grant(Summoned, Keywords::STORM.into()),
                        ])),
                    ),
                ]),
            ),
            Ability::new(SuperEvolve, Buff(OtherAllyFollowers, 1, 1)),
        ],
    );

    // 《文面:10321120》
    r.script(
        10321120,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Seq(vec![
                Summon(CardId::new(10321120), 1.into()),
                LoseLastWords(Summoned),
            ]),
        )],
    );

    // 《文面:10522110》
    r.script(
        10522110,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Drawn).at(Zone::HAND),
                SetCostUntilEndOfTurn(This, 3),
            ),
            Ability::new(
                Fanfare,
                Seq(vec![Draw(1.into()), Heal(OwnLeader, 3.into())]),
            ),
        ],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10021110》
    r.card(10021110).keywords(Keywords::STORM);

    // 《文面:10022110》
    r.script(
        10022110,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Summon(KNIGHT, 1.into()),
        )],
    );

    // 《文面:10722110》
    r.script(
        10722110,
        &[],
        vec![
            Ability::new(Trigger::last_words(), Summon(KNIGHT, 1.into())),
            Ability::new(Evolve, Damage(Chosen(0), 3.into())).choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10621110》
    r.script(
        10621110,
        &[3],
        vec![Ability::new(
            Fanfare,
            If(Cond::Enhanced(3), Box::new(Buff(This, 1, 1))),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10721120》
    r.script(
        10721120,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                Summon(KNIGHT, 1.into()),
                AddToHand(STEEL_KNIGHT, 1.into()),
            ]),
        )],
    );

    // 《文面:10622110》
    r.script(
        10622110,
        &[4],
        vec![
            Ability::new(Fanfare, If(Cond::Enhanced(4), Box::new(Buff(This, 2, 2)))),
            Ability::new(Evolve, Damage(Chosen(0), 3.into())).choose(EnemyFollower, 1),
        ],
    )
    .keywords(Keywords::WARD);

    // (card:10422120) 3コスト5/4：文面なし。
    r.vanilla(10422120);

    // 《文面:10821130》
    r.script(
        10821130,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(STEEL_KNIGHT, 1.into()),
                    Grant(Summoned, Keywords::RUSH.into()),
                ]),
            ),
            Ability::new(
                Evolve,
                Seq(vec![
                    Summon(STEEL_KNIGHT, 1.into()),
                    Grant(Summoned, Keywords::WARD.into()),
                ]),
            ),
        ],
    );

    // 《文面:10921120》
    r.card(10921120).keywords(Keywords::WARD | Keywords::RUSH);

    // 《文面:10021120》
    r.script(
        10021120,
        &[],
        vec![Ability::new(Trigger::last_words(), Draw(1.into()))],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10722120》
    r.script(
        10722120,
        &[],
        vec![
            Ability::new(Fanfare, Seq(vec![Draw(2.into()), Summon(KNIGHT, 2.into())])),
            Ability::new(Evolve, Damage(Chosen(0), 3.into())).choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10922120》
    r.script(
        10922120,
        &[7],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                Summon(STEEL_KNIGHT, 2.into()),
                If(
                    Cond::Enhanced(7),
                    Box::new(Seq(vec![
                        Buff(Summoned, 3, 0),
                        Grant(Summoned, Keywords::RUSH.into()),
                        Buff(This, 3, 0),
                        Grant(This, Keywords::RUSH.into()),
                    ])),
                ),
            ]),
        )],
    );

    // 《文面:10422110》
    r.script(
        10422110,
        &[],
        vec![Ability::new(Fanfare, Damage(EnemyFollowers, 3.into()))],
    )
    .keywords(Keywords::INTIMIDATE);

    // 《文面:10821110》
    r.script(
        10821110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(NACHT_SOLDIER, 1.into()),
                    Damage(EnemyFollowers, 3.into()),
                ]),
            ),
            Ability::new(
                SuperEvolve,
                Seq(vec![
                    Summon(NACHT_SOLDIER, 1.into()),
                    Damage(EnemyFollowers, 3.into()),
                ]),
            ),
        ],
    );

    // 《文面:10221110》
    r.script(
        10221110,
        &[],
        vec![Ability::new(
            Fanfare,
            Damage(RandomEnemyFollowers(2), 1.into()),
        )],
    );

    // 《文面:10222310》
    r.script(
        10222310,
        &[4],
        vec![Ability::new(
            Spell,
            IfElse(
                Cond::Enhanced(4),
                Box::new(Damage(RandomEnemyFollowers(3), 4.into())),
                Box::new(Damage(RandomEnemyFollowers(1), 4.into())),
            ),
        )],
    );

    // 《文面:10321310》
    r.script(
        10321310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Grant(Chosen(0), Keywords::WARD.into()),
                    Damage(RandomEnemyFollowers(1), 4.into()),
                ]),
            )
            .choose(AllyFollower, 1),
        ],
    );

    // 《文面:10421110》
    r.script(
        10421110,
        &[5],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::Enhanced(5),
                Box::new(Grant(This, Keywords::STORM.into())),
            ),
        )],
    );

    // 《文面:10522310》
    r.script(
        10522310,
        &[4],
        vec![Ability::new(
            Spell,
            Summon(KNIGHT, Value::when(Cond::Enhanced(4), 4, 2)),
        )],
    );

    // 《文面:10921310》
    r.script(
        10921310,
        &[6],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Summon(STEEL_KNIGHT, Value::when(Cond::Enhanced(6), 5, 1)),
                Grant(Summoned, Keywords::WARD.into()),
            ]),
        )],
    );

    // 《文面:10121110》
    r.script(
        10121110,
        &[],
        vec![Ability::new(Fanfare, Buff(Chosen(0), 1, 1)).choose(OtherAllyFollower, 1)],
    )
    .keywords(Keywords::WARD);

    // 《文面:10121140》
    r.script(
        MILITARY_DOG.raw(),
        &[6],
        vec![Ability::new(
            Fanfare,
            If(Cond::Enhanced(6), Box::new(Summon(MILITARY_DOG, 2.into()))),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10123120》
    r.script(
        10123120,
        &[6],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Damage(Chosen(0), 5.into()),
                    If(
                        Cond::Enhanced(6),
                        Box::new(Seq(vec![
                            Buff(This, 2, 2),
                            Grant(This, Keywords::AMBUSH.into()),
                        ])),
                    ),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10222120》
    r.script(
        10222120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                DrawFiltered(
                    CardFilter {
                        kind: Some(CardKind::Spell),
                        ..Default::default()
                    },
                    1,
                ),
            ),
            Ability::new(Evolve, RecoverPp(2.into())),
        ],
    );

    // 《文面:10121310》
    r.script(
        10121310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![Destroy(Chosen(0)), Summon(STEEL_KNIGHT, 1.into())]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10123130》
    r.script(
        10123130,
        &[],
        vec![Ability::new(
            Evolve,
            Seq(vec![
                Summon(KNIGHT, 2.into()),
                Buff(OtherAllyFollowers, 1, 1),
            ]),
        )],
    );

    // 《文面:10422130》
    r.card(10422130).keywords(Keywords::BANE | Keywords::AMBUSH);

    // 《文面:10623110》
    r.script(
        10623110,
        &[6],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Destroy(Chosen(0)),
                    If(
                        Cond::Enhanced(6),
                        Box::new(Seq(vec![
                            RecoverPp(3.into()),
                            AddToHand(VALIANT_SOLDIER, 1.into()),
                        ])),
                    ),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10221120》
    r.card(10221120).keywords(Keywords::AMBUSH);

    // 《文面:10121120》
    r.script(
        10121120,
        &[],
        vec![
            Ability::new(Fanfare, Buff(OtherAllyFollowers, 1, 1)),
            Ability::new(Evolve, Buff(OtherAllyFollowers, 1, 1)),
        ],
    );

    // 《文面:10021130》
    r.card(10021130).keywords(Keywords::STORM);

    // 《文面:10822120》
    r.script(
        10822120,
        &[],
        vec![Ability::new(Fanfare, Damage(EnemyFollowers, 6.into()))],
    )
    .keywords(Keywords::INTIMIDATE);

    // 《文面:10121150》
    r.script(
        10121150,
        &[],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::SuperEvolveTurn,
                Box::new(Grant(This, Keywords::BANE.into())),
            ),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10421120》
    r.script(
        ARTHUR.raw(),
        &[],
        vec![Ability::new(Evolve, Summon(MORDRED, 1.into()))],
    )
    .keywords(Keywords::WARD);

    // 《文面:10421130》
    r.script(
        MORDRED.raw(),
        &[],
        vec![Ability::new(Evolve, Summon(ARTHUR, 1.into()))],
    )
    .keywords(Keywords::STORM);

    // 《文面:10122140》
    r.script(
        MUSASABI.raw(),
        &[],
        vec![Ability::new(Evolve, Summon(MUSASABI, 1.into()))],
    )
    .keywords(Keywords::AMBUSH);

    // 《文面:10424110》
    r.script(
        ZETA_BEATRIX.raw(),
        &[6],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                Summon(ZETA_BEATRIX, 1.into()),
                If(
                    Cond::Enhanced(6),
                    Box::new(Seq(vec![
                        Grant(Summoned, Keywords::BANE.into()),
                        Grant(This, Keywords::STORM.into()),
                    ])),
                ),
            ]),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10623310》
    r.script(
        10623310,
        &[3],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    Draw(1.into()),
                    Damage(RandomEnemyFollowers(1), 3.into()),
                ]),
            )
            .choose(Mode(2), Value::when(Cond::Enhanced(3), 2, 1)),
        ],
    );

    // 《文面:10122310》
    r.script(
        10122310,
        &[],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    Seq(vec![
                        Summon(STEEL_KNIGHT, 1.into()),
                        Summon(KNIGHT, 1.into()),
                    ]),
                    Buff(AllyFollowers, 1, 1),
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:10823310》
    r.script(
        10823310,
        &[],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    Damage(RandomEnemyFollowers(1), 4.into()),
                    Heal(OwnLeader, 2.into()),
                ]),
            )
            .choose(Mode(2), Value::when(Cond::OwnBoardAtLeast(2), 2, 1)),
        ],
    );

    // 《文面:10723110》
    r.script(
        10723110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(KNIGHT, 3.into()),
                    Modes(vec![
                        Seq(vec![
                            Buff(OtherAllyFollowers, 1, 0),
                            Grant(OtherAllyFollowers, Keywords::RUSH.into()),
                        ]),
                        Seq(vec![
                            Buff(OtherAllyFollowers, 0, 1),
                            Grant(OtherAllyFollowers, Keywords::WARD.into()),
                        ]),
                    ]),
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:10423110》
    r.script(
        10423110,
        &[8],
        vec![
            Ability::new(
                Fanfare,
                Modes(vec![
                    EvolveTargets(This, EvolveKind::SuperEvolve),
                    Damage(EnemyFollowers, 4.into()),
                    Heal(OwnLeader, 4.into()),
                ]),
            )
            .choose(Mode(3), Value::when(Cond::Enhanced(8), 3, 1)),
        ],
    );

    // 《文面:10122130》
    r.script(
        10122130,
        &[],
        vec![
            Ability::new(Fanfare, Summon(KNIGHT, 1.into())),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::OFFICER),
                Grant(Entering, Keywords::RUSH.into()),
            ),
        ],
    );

    // 《文面:10121130》
    r.script(
        10121130,
        &[],
        vec![
            Ability::new(Fanfare, Summon(STEEL_KNIGHT, 1.into())),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::OFFICER),
                Heal(OwnLeader, 1.into()),
            ),
        ],
    );

    // 《文面:10122120》
    r.script(
        10122120,
        &[],
        vec![
            Ability::new(Fanfare, Summon(STEEL_KNIGHT, 3.into())),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::OFFICER),
                Grant(Entering, Keywords::WARD.into()),
            ),
        ],
    );

    // 《文面:10123140》
    r.script(
        10123140,
        &[],
        vec![
            Ability::new(Fanfare, Summon(STEEL_KNIGHT, 4.into())),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::OtherAlly)
                    .kind(CardKind::Follower),
                Seq(vec![
                    Buff(Entering, 1, 0),
                    Grant(Entering, (Keywords::RUSH | Keywords::WARD).into()),
                ]),
            ),
        ],
    );

    // 《文面:10824120》
    r.script(
        10824120,
        &[],
        vec![
            Ability::new(Fanfare, Summon(KNIGHT, 3.into())),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::OFFICER),
                Seq(vec![
                    Buff(Entering, 2, 0),
                    Grant(Entering, Keywords::RUSH.into()),
                    Buff(This, 1, 0),
                ]),
            ),
            Ability::new(SuperEvolve, Summon(KNIGHT, 1.into())),
        ],
    )
    .keywords(Keywords::STORM | Keywords::BANE);

    // 《文面:10823110》
    let slash = || Box::new(Damage(Engaged, 3.into()));
    r.script(
        10823110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::SuperEvolveTurn,
                    Box::new(EvolveTargets(This, EvolveKind::Evolve)),
                ),
            ),
            Ability::new(
                Trigger::strike(),
                If(
                    Cond::AttackingFollower,
                    Box::new(RepeatX(Value::when(Cond::ThisEvolved, 3, 1), slash())),
                ),
            ),
        ],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10123110》
    r.script(
        10123110,
        &[],
        vec![Ability::new(
            Trigger::strike(),
            Seq(vec![
                Grant(This, Keywords::BARRIER.into()),
                Summon(KNIGHT, 1.into()),
            ]),
        )],
    )
    .keywords(Keywords::RUSH)
    .rewrite(Rewrite::AttacksPerTurn(2));

    // 《文面:10022210》
    r.script(
        10022210,
        &[],
        vec![Ability::new(
            Watch::on(Event::Entered)
                .by(Actor::OtherAlly)
                .kind(CardKind::Follower),
            Buff(Entering, 1, 1),
        )],
    )
    .countdown(4);

    // 《文面:10721110》
    r.script(
        10721110,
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
                SetCost(This, 1),
            ),
            Ability::new(Fanfare, Damage(Chosen(0), 3.into())).choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10922310》
    r.script(
        BURNING_TIES.raw(),
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Damage(Chosen(0), 5.into()),
                    If(
                        Cond::ThisCostIs(3),
                        Box::new(Seq(vec![
                            AddToHand(BURNING_TIES, 1.into()),
                            SetCost(Added, 1),
                        ])),
                    ),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10223110》
    r.script(
        10223110,
        &[5],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::Enhanced(5),
                    Box::new(Seq(vec![
                        DrawFiltered(
                            CardFilter {
                                kind: Some(CardKind::Follower),
                                class: Some(cardsim_core::Class::Sword),
                                max_cost: Some(2),
                                ..Default::default()
                            },
                            1,
                        ),
                        SetCost(Added, 0),
                    ])),
                ),
            ),
            Ability::new(
                Trigger::strike(),
                If(Cond::EngagedDamaged, Box::new(Destroy(Engaged))),
            ),
        ],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10521310》
    r.script(
        10521310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Discard(0),
                    Repeat(2, Box::new(Damage(RandomEnemyFollowers(1), 3.into()))),
                ]),
            )
            .choose(AllyHandSpell, 1),
        ],
    );

    // 《文面:10521110》
    r.script(
        10521110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Discard(0),
                    Heal(
                        OwnLeader,
                        Value::when(Cond::DiscardedKind(CardKind::Spell), 6, 3),
                    ),
                ]),
            )
            .choose(AllyHandCard, 1),
        ],
    );

    // 《文面:10723310》
    r.script(
        10723310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Damage(Chosen(0), 6.into()),
                    If(
                        Cond::RallyAtLeast(10),
                        Box::new(Damage(EnemyFollowers, Value::AllyFollowerCount)),
                    ),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10224110》
    r.script(
        10224110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::RallyAtLeast(20),
                    Box::new(EvolveTargets(This, EvolveKind::SuperEvolve)),
                ),
            ),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::OtherAlly)
                    .kind(CardKind::Follower),
                Damage(EnemyFollowers, 1.into()),
            ),
            Ability::new(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either,
                }),
                Seq(vec![
                    Summon(STEEL_KNIGHT, 2.into()),
                    Grant(Summoned, Keywords::RUSH.into()),
                ]),
            ),
        ],
    );

    // 《文面:90024330》
    r.script(
        DESPERADO_SHOT.raw(),
        &[],
        vec![Ability::new(
            Spell,
            Repeat(2, Box::new(Damage(RandomEnemyFollowers(1), 4.into()))),
        )],
    );

    // 《文面:10824110》
    r.script(
        BUNNY_BARON.raw(),
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(BUNNY_BARON, 1.into()),
                    If(
                        Cond::RallyAtLeast(20),
                        Box::new(Damage(EnemyLeader, 4.into())),
                    ),
                ]),
            ),
            Ability::new(Evolve, AddToHand(DESPERADO_SHOT, 1.into())),
        ],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10424120》
    // 進化と超進化が1つの文の2つの答えに分かれるので `IfElse`（条件は段の始まりで1度だけ読む）。
    r.script(
        10424120,
        &[],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::GaugeAtLeast(10),
                Box::new(IfElse(
                    Cond::GaugeAtLeast(15),
                    Box::new(EvolveTargets(
                        AllyUnevolvedFollowers,
                        EvolveKind::SuperEvolve,
                    )),
                    Box::new(EvolveTargets(AllyUnevolvedFollowers, EvolveKind::Evolve)),
                )),
            ),
        )],
    );

    // 《文面:90021210》
    r.script(
        PIRATE_FLAG.raw(),
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Played)
                    .by(Actor::Ally)
                    .kind(CardKind::Spell),
                AddCountdown((-1).into()),
            ),
            Ability::new(Trigger::last_words(), Damage(EnemyLeader, 2.into())),
        ],
    )
    .countdown(7);

    // 《文面:10921110》
    r.script(
        10921110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(PIRATE_FLAG, 1.into())),
            Ability::new(Evolve, AddToHand(GOLDEN_SHOES, 1.into())),
        ],
    );

    // 《文面:10922110》
    r.script(
        10922110,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                Summon(PIRATE_FLAG, 1.into()),
                AddToHand(GOLDEN_CUP, 1.into()),
            ]),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10923110》
    r.script(
        10923110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Damage(Chosen(0), 3.into()),
                    Summon(PIRATE_FLAG, 1.into()),
                ]),
            )
            .choose(EnemyFollower, 1),
            Ability::new(
                Evolve,
                Seq(vec![
                    Damage(Chosen(0), 3.into()),
                    Summon(PIRATE_FLAG, 1.into()),
                ]),
            )
            .choose(EnemyFollower, 1),
            Ability::new(
                SuperEvolve,
                Seq(vec![
                    AddToHand(GOLDEN_SWORD, 1.into()),
                    AddToHand(GOLDEN_NECKLACE, 1.into()),
                    SetCost(Added, 0),
                ]),
            ),
        ],
    );

    // 《文面:10923310》
    r.script(
        10923310,
        &[6],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Summon(PIRATE_FLAG, Value::when(Cond::Enhanced(6), 2, 1)),
                Damage(EnemyFollowers, Value::when(Cond::Enhanced(6), 4, 2)),
            ]),
        )],
    );

    // 《文面:10924110》
    r.script(
        10924110,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                Summon(PIRATE_FLAG, 1.into()),
                AddCountdownTo(AllyNamed(PIRATE_FLAG), -5),
            ]),
        )],
    )
    .keywords(Keywords::STORM);

    // 《文面:10822110》
    r.script(
        10822110,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Played)
                    .by(Actor::Ally)
                    .kind(CardKind::Spell),
                OncePerTurn(Box::new(Damage(RandomEnemyFollowers(1), 2.into()))),
            ),
            Ability::new(Evolve, AddToHand(SHINING_COIN, 1.into())),
        ],
    );

    // 《文面:10523110》
    r.script(
        10523110,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Summon(STEEL_KNIGHT, 1.into()),
            ),
            Ability::new(SuperEvolve, Buff(OtherAllyFollowers, 3, 3)),
        ],
    )
    .rewrite(Rewrite::CannotAttack);

    // 《文面:10821120》
    r.script(
        10821120,
        &[],
        vec![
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
    .keywords(Keywords::AMBUSH);

    // 《文面:10224120》
    r.script(
        10224120,
        &[],
        vec![
            Ability::new(Fanfare, SummonForOpponent(KNIGHT, 2.into())),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Enemy)
                    .kind(CardKind::Follower),
                Seq(vec![
                    Grant(
                        Entering,
                        Rewrite::CannotAttack.until(Until::OpponentTurnEnd),
                    ),
                    Damage(EnemyLeader, 1.into()),
                    Heal(OwnLeader, 1.into()),
                ]),
            ),
        ],
    );

    // 《文面:10721310》
    r.script(
        10721310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Damage(Chosen(0), 3.into()),
                    If(
                        Cond::RallyAtLeast(10),
                        Box::new(Grant(
                            Chosen(0),
                            Rewrite::CannotAttack.until(Until::OpponentTurnEnd),
                        )),
                    ),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10622120》
    r.script(
        10622120,
        &[],
        vec![Ability::new(Fanfare, Destroy(EnemyFollowersWithLife(1)))],
    )
    .keywords(Keywords::STORM);

    // 《文面:10822310》
    r.script(
        10822310,
        &[6],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Buff(RandomEnemyMaxAtk(1), -10, -10),
                If(Cond::Enhanced(6), Box::new(Summon(ABOMINATION, 3.into()))),
            ]),
        )],
    );

    // 《文面:10021310》
    r.script(
        10021310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![HandToDeck(0), DrawFiltered(SWORD_FOLLOWER, 2)]),
            )
            .choose(AllyHandCard, 1),
        ],
    );

    // 《文面:10621120》
    r.script(
        10621120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![HandToDeck(0), DrawFiltered(SWORD_FOLLOWER, 2)]),
            )
            .choose(AllyHandCard, 1),
        ],
    );

    // 《文面:10722310》
    r.script(
        10722310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                AddToHand(STEEL_KNIGHT, Value::when(Cond::RallyAtLeast(10), 2, 1)),
                Grant(Added, Keywords::RUSH.into()),
            ]),
        )],
    );

    // 《文面:10724120》
    r.script(
        10724120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(STEEL_KNIGHT, 2.into()),
                    Buff(OtherAllyFollowersOfClass(Class::Sword), 1, 3),
                    Grant(
                        OtherAllyFollowersOfClass(Class::Sword),
                        Keywords::WARD.into(),
                    ),
                ]),
            ),
            Ability::new(SuperEvolve, Destroy(Chosen(0))).choose(EnemyFollower, 1),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10624120》
    r.script(
        10624120,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(ABYSS_OF_HEAVENLY_SWORD, 1.into())),
            Ability::new(
                Evolve,
                PayFaith {
                    cost: 5,
                    then: Box::new(GrantFaith(2)),
                },
            ),
            // 信仰に付与する（index 2）。
            // カードの上では働かない（`AbilityHome::Faith`）。
            // リーダーエリアの信仰のみから働く。
            Ability::faith(
                Watch::on(Event::Played).by(Actor::Ally).enhanced(),
                Buff(AllyFollowers, 1, 1),
            ),
        ],
    )
    .faith(0, FaithGain::EnhancedPlay);

    // 《文面:90024320》
    r.script(
        ABYSS_OF_HEAVENLY_SWORD.raw(),
        &[1],
        vec![
            Ability::new(
                Spell,
                Damage(Chosen(0), Value::when(Cond::Enhanced(1), 3, 1)),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10924120》
    r.card(10924120)
        .keywords(Keywords::WARD | Keywords::STORM | Keywords::BANE | Keywords::AURA)
        .rewrite(Rewrite::AttacksPerTurn(3));

    // 《文面:10124120》
    r.script(
        10124120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    DrawFiltered(
                        CardFilter {
                            kind: Some(CardKind::Follower),
                            class: Some(Class::Sword),
                            ..Default::default()
                        },
                        2,
                    ),
                    RecoverPp(3.into()),
                ]),
            ),
            Ability::new(
                SuperEvolve,
                Grant(
                    OtherAllyFollowersOfClass(Class::Sword),
                    Keywords::BARRIER.into(),
                ),
            ),
        ],
    );

    // 《文面:10221310》
    r.script(
        10221310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![Draw(2.into()), DrawForOpponent(1)]),
        )],
    );

    // 《文面:10223120》
    r.script(
        HOLIDAY_PRINCESS_PRIM.raw(),
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(QUIET_MAID_NONYA, 1.into())),
            Ability::new(SuperEvolve, Buff(OtherAllyFollowers, 1, 1)),
        ],
    )
    .keywords(Keywords::AMBUSH);

    // 《文面:10322120》
    r.script(
        10322120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                SummonFromDeck {
                    filter: CardFilter {
                        kind: Some(CardKind::Follower),
                        class: Some(Class::Sword),
                        max_cost: Some(3),
                        ..Default::default()
                    },
                    count: 1,
                    distinct: false,
                },
            ),
            Ability::new(Evolve, Buff(Chosen(0), 2, 2)).choose(OtherAllyFollower, 1),
        ],
    );

    // 《文面:10323110》
    r.script(
        10323110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    AddToHand(GOLDEN_CUP, 1.into()),
                    AddToHand(GOLDEN_SHOES, 1.into()),
                ]),
            ),
            Ability::new(
                Watch::on(Event::PlayedOrFused).by(Actor::Ally).loot(),
                Damage(RandomEnemyFollowers(1), 3.into()),
            ),
            Ability::new(Evolve, RecoverPp(1.into())),
        ],
    );

    // 《文面:10323310》
    r.script(
        10323310,
        &[],
        vec![
            Ability::new(Fused, Seq(vec![])).choose(fusion_loot(), MAX_FUSION_MATERIALS),
            Ability::new(
                Spell,
                Seq(vec![
                    Damage(RandomEnemyFollowers(1), 2.into()),
                    AddToHand(GOLDEN_SWORD, 1.into()),
                    If(Cond::FusedKindsAtLeast(1), Box::new(Draw(1.into()))),
                ]),
            ),
        ],
    );

    // 《文面:10324110》
    r.script(
        10324110,
        &[],
        vec![
            Ability::new(Fused, Seq(vec![])).choose(fusion_loot(), MAX_FUSION_MATERIALS),
            Ability::new(Fanfare, damage_by_fused_kinds()),
            Ability::new(SuperEvolve, damage_by_fused_kinds()),
        ],
    );

    // 《文面:11021110》
    r.script(
        11021110,
        &[4],
        vec![
            Ability::new(
                // 証拠のアミュレットにだけ働く [rule:evidence.type]。
                Watch::on(Event::Engaged)
                    .by(Actor::Ally)
                    .at(Zone::HAND)
                    .kind(CardKind::Amulet)
                    .tribe(Tribes::CLUE),
                swap_stats_then_buff(),
            ),
            Ability::new(
                Fanfare,
                If(Cond::Enhanced(4), Box::new(CopyToBoard(This, 1.into()))),
            ),
            Ability::new(Trigger::last_words(), Summon(CLUE, 1.into())),
        ],
    )
    .keywords(Keywords::RUSH);

    // 《文面:11021120》
    r.script(
        11021120,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(GOLDEN_NECKLACE, 1.into())),
            Ability::new(
                Watch::on(Event::Played)
                    .by(Actor::Ally)
                    .kind(CardKind::Spell),
                OncePerTurn(Box::new(Damage(EnemyFollowersAndLeader, 2.into()))),
            ),
        ],
    );

    // 《文面:11022110》
    r.script(
        11022110,
        &[],
        vec![
            Ability::new(
                // 証拠のアミュレットにだけ働く [rule:evidence.type]。
                Watch::on(Event::Engaged)
                    .by(Actor::Ally)
                    .at(Zone::HAND)
                    .kind(CardKind::Amulet)
                    .tribe(Tribes::CLUE),
                swap_stats_then_buff(),
            ),
            Ability::new(
                Fanfare,
                Seq(vec![
                    Damage(Chosen(0), Value::ThisAtk),
                    Summon(CLUE, 1.into()),
                ]),
            )
            .choose(EnemyFollower, 1),
            Ability::new(Evolve, Summon(NEWSPAPER_SELLER, 1.into())),
        ],
    );

    // 《文面:11022120》
    fn banish_enemy_follower_if_own_amulet(trigger: Trigger) -> Ability {
        Ability::new(trigger, Banish(Chosen(0)))
            .choose(EnemyFollower, Value::when(Cond::OwnAmuletsAtLeast(1), 1, 0))
    }
    r.script(
        11022120,
        &[],
        vec![
            banish_enemy_follower_if_own_amulet(Fanfare),
            banish_enemy_follower_if_own_amulet(SuperEvolve),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:11023110》
    r.script(
        11023110,
        &[],
        vec![
            Ability::new(
                // 証拠のアミュレットにだけ働く [rule:evidence.type]。
                Watch::on(Event::Engaged)
                    .by(Actor::Ally)
                    .at(Zone::HAND)
                    .kind(CardKind::Amulet)
                    .tribe(Tribes::CLUE),
                swap_stats_then_buff(),
            ),
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(NEWSPAPER_SELLER, 2.into()),
                    SetStats {
                        target: Summoned,
                        atk: Some(Value::ThisAtk),
                        life: Some(Value::ThisLife),
                    },
                ]),
            ),
            Ability::new(Evolve, Grant(OtherAllyFollowers, Keywords::BANE.into())),
        ],
    );

    // 《文面:11024110》
    r.script(
        11024110,
        &[],
        vec![
            Ability::new(
                // 証拠のアミュレットにだけ働く [rule:evidence.type]。
                Watch::on(Event::Engaged)
                    .by(Actor::Ally)
                    .at(Zone::HAND)
                    .kind(CardKind::Amulet)
                    .tribe(Tribes::CLUE),
                swap_stats_then_buff(),
            ),
            Ability::new(
                Fanfare,
                Seq(vec![
                    CopyToBoard(This, 1.into()),
                    If(
                        Cond::ThisAtkLessThanLife,
                        Box::new(Seq(vec![
                            Grant(Summoned, Keywords::BANE.into()),
                            Grant(This, Keywords::DRAIN.into()),
                        ])),
                    ),
                    If(
                        Cond::ThisAtkGreaterThanLife,
                        Box::new(Seq(vec![
                            Grant(Summoned, Keywords::WARD.into()),
                            Grant(This, Keywords::STORM.into()),
                        ])),
                    ),
                ]),
            ),
        ],
    )
    .keywords(Keywords::RUSH);

    // 《文面:11021310》
    r.script(
        11021310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Summon(STEEL_KNIGHT, 2.into()),
                EvolveTargets(Summoned, EvolveKind::Evolve),
                Grant(Summoned, Keywords::BARRIER.into()),
            ]),
        )],
    );

    // 《文面:11022310》
    r.script(
        11022310,
        &[],
        vec![
            Ability::new(
                Spell,
                Damage(
                    Chosen(0),
                    Value::when(Cond::ActedAmuletThisTurn(Tribes::CLUE), 10, 5),
                ),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:11023310》
    r.script(
        11023310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Summon(CLUE, 1.into()),
                If(
                    Cond::ActedAmuletThisTurn(Tribes::CLUE),
                    Box::new(Summon(NEWSPAPER_SELLER, 1.into())),
                ),
            ]),
        )],
    );

    // 《文面:11121110》
    r.script(
        11121110,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                AddToHand(GOLDEN_SHOES, 1.into()),
                AddToHand(GOLDEN_NECKLACE, 1.into()),
                AddToOpponentHand(SHINING_COIN, 1.into()),
            ]),
        )],
    );

    // 《文面:11121120》
    r.script(
        11121120,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                Draw(1.into()),
                DrawForOpponent(1),
                Heal(AllLeaders, 2.into()),
            ]),
        )],
    );

    // 《文面:11121310》
    r.script(
        11121310,
        &[2],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Draw(1.into()),
                If(
                    Cond::Enhanced(2),
                    Box::new(AddToHand(GOLDEN_SWORD, 1.into())),
                ),
            ]),
        )],
    );

    // 《文面:11122110》
    r.script(
        11122110,
        &[3],
        vec![Ability::new(
            Fanfare,
            Summon(SNOWMAN, Value::when(Cond::Enhanced(3), 2, 1)),
        )],
    );

    // 《文面:11122120》
    r.script(
        11122120,
        &[7],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(SNOW_KNIGHT, Value::when(Cond::Enhanced(7), 2, 1)),
                    EvolveTargets(Summoned, EvolveKind::Evolve),
                ]),
            ),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::SNOWMAN),
                Draw(1.into()),
            ),
        ],
    )
    .keywords(Keywords::BANE);

    // 《文面:11122310》
    r.script(
        11122310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![Destroy(Chosen(0)), Summon(NINJA_MASTER, 1.into())]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:11123110》
    r.script(
        11123110,
        &[4, 6],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::Enhanced(4),
                Box::new(Seq(vec![
                    RecoverPp(Value::when(Cond::Enhanced(6), 3, 1)),
                    AddToHand(SNOW_KNIGHT, 1.into()),
                    If(
                        Cond::Enhanced(6),
                        Box::new(AddToHand(WILD_SNOWMAN, 1.into())),
                    ),
                ])),
            ),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:11123310》
    r.script(
        11123310,
        &[3, 5],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Summon(SNOWMAN, Value::when(Cond::Enhanced(5), 2, 1)),
                If(
                    Cond::Enhanced(3),
                    Box::new(EvolveTargets(Summoned, EvolveKind::Evolve)),
                ),
                If(
                    Cond::Enhanced(5),
                    Box::new(Buff(AllyFollowersOfTribe(Tribes::SNOWMAN), 1, 1)),
                ),
            ]),
        )],
    );

    // 《文面:11124110》
    r.script(
        11124110,
        &[9],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::Enhanced(9),
                    Box::new(Seq(vec![
                        Summon(WILD_SNOWMAN, 1.into()),
                        Summon(SNOW_KNIGHT, 1.into()),
                        GrantText(This, 1),
                    ])),
                ),
            ),
            // 【エンハンス_9】で自身に付与する能力。
            Ability::granted(Trigger::strike(), Damage(EnemyFollowers, Value::ThisAtk)),
        ],
    )
    .keywords(Keywords::STORM)
    .rewrite(Rewrite::IgnoreWard);

    // 《文面:11124120》
    r.script(
        11124120,
        &[4],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::Enhanced(4),
                    Box::new(GainCrest {
                        crest: LECIA_NANO_CREST,
                        enemy: false,
                    }),
                ),
            ),
            Ability::new(Evolve, Summon(SNOWMAN, 1.into())),
        ],
    )
    .keywords(Keywords::BANE);

    // 《文面:11124122》
    r.script(
        LECIA_NANO_CREST.raw(),
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::SNOWMAN),
                AddCrestCountdown(LECIA_NANO_CREST, 1),
            ),
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Damage(RandomEnemyFollowers(1), Value::ThisCountdown),
            ),
        ],
    )
    .countdown(2);

    register_crests(r);
}
/// クレスト自体のスクリプトと、クレストを持つカード。
fn register_crests(r: &mut impl Registry) {
    // 《文面:10124130》
    r.script(
        KAGEMITSU.raw(),
        &[],
        vec![
            Ability::new(
                Trigger::last_words(),
                GainCrest {
                    crest: KAGEMITSU_CREST,
                    enemy: false,
                },
            ),
            Ability::new(SuperEvolve, Grant(This, Keywords::STORM.into())),
        ],
    );
    // 《文面:10124132》
    r.script(
        KAGEMITSU_CREST.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Summon(KAGEMITSU, 1.into()),
        )],
    )
    .countdown(2);

    // 《文面:10622310》
    r.script(
        10622310,
        &[3],
        vec![Ability::new(
            Spell,
            Seq(vec![
                GainCrest {
                    crest: MARCH_CREST,
                    enemy: false,
                },
                If(
                    Cond::Enhanced(3),
                    Box::new(AddCrestCountdown(MARCH_CREST, 2)),
                ),
            ]),
        )],
    );
    // 《文面:10622312》
    r.script(
        MARCH_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::Played).by(Actor::Ally).enhanced(),
            Summon(VALIANT_SOLDIER, 1.into()),
        )],
    )
    .countdown(2);

    // 《文面:10524120》
    r.script(
        10524120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![Banish(Chosen(0)), AddToHand(SHINING_COIN, 1.into())]),
            )
            .choose(EnemyFollower, 1),
            Ability::new(
                SuperEvolve,
                GainCrest {
                    crest: UNKEI_CREST,
                    enemy: false,
                },
            ),
        ],
    );
    // 《文面:10524122》
    r.script(
        UNKEI_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            AddToHand(SHINING_COIN, 1.into()),
        )],
    )
    .countdown(4);

    // 《文面:10724110》
    r.script(
        10724110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::RallyAtLeast(20),
                    Box::new(Seq(vec![
                        GainCrest {
                            crest: GILDARIA_CREST,
                            enemy: false,
                        },
                        EvolveTargets(This, EvolveKind::Evolve),
                    ])),
                ),
            ),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::OtherAlly)
                    .kind(CardKind::Follower),
                If(
                    Cond::OwnTurn,
                    Box::new(Grant(Entering, Keywords::RUSH.into())),
                ),
            ),
            Ability::new(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either,
                }),
                Summon(STEEL_KNIGHT, 2.into()),
            ),
        ],
    );
    // 《文面:10724112》
    r.script(
        GILDARIA_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::Entered)
                .by(Actor::OtherAlly)
                .kind(CardKind::Follower),
            If(Cond::OwnTurn, Box::new(Damage(EnemyLeader, 1.into()))),
        )],
    )
    .countdown(1);

    // 《文面:11024120》
    r.script(
        11024120,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(SHINING_COIN, 1.into())),
            Ability::new(
                Evolve,
                GainCrest {
                    crest: ALMERIZE_CREST,
                    enemy: false,
                },
            ),
            Ability::new(SuperEvolve, AddCrestCountdown(ALMERIZE_CREST, 2)),
        ],
    );

    // 《文面:11024122》
    r.script(
        ALMERIZE_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            InTurn(vec![
                Seq(vec![AddToHand(GOLDEN_SWORD, 1.into()), SetCost(Added, 0)]),
                Seq(vec![AddToHand(GOLDEN_CUP, 1.into()), SetCost(Added, 0)]),
            ]),
        )],
    )
    .countdown(2);
}

/// 過去の版（パッチを戻したときの姿）。
/// 今の版は `register` にあり、旧版は丸ごと書く（`Ability` の木構造の差分は表現できない）。
/// コメントには旧版で変わった文の文面とパッチの定数だけを書く。
pub(crate) fn register_environments(r: &mut impl Registry) {
    // 《文面:10423110》
    // `PATCH_9_1` の変更前。コスト6 → 7は数値のパッチが戻す。モードは今の版と同じ。
    r.environment(
        PATCH_9_1,
        10423110,
        &[9],
        vec![
            Ability::new(
                Fanfare,
                Modes(vec![
                    EvolveTargets(This, EvolveKind::SuperEvolve),
                    Damage(EnemyFollowers, 4.into()),
                    Heal(OwnLeader, 4.into()),
                ]),
            )
            .choose(Mode(3), Value::when(Cond::Enhanced(9), 3, 1)),
        ],
    );
}

/// 「【融合】財宝・カード」は財宝のタイプを持つ手札のカード（`Tribes::LOOT`）。
fn fusion_loot() -> ChoiceFilter {
    FusionMaterial(FusionFilter::Kind {
        kind: None,
        class: None,
        tribe: Tribes::LOOT,
    })
}

/// 相手の場のフォロワー全部と相手のリーダーに、融合した種類の数だけダメージ。
/// フォロワーとリーダーは同じ段 [rule:damage.followers-and-leader]。
fn damage_by_fused_kinds() -> cardsim_core::Effect {
    Damage(EnemyFollowersAndLeader, Value::FusedKinds)
}

/// 証拠アミュレットの【アクト】で手札のカードに働く効果。攻撃力と体力を入れ替えてから+1/+0する。
fn swap_stats_then_buff() -> cardsim_core::Effect {
    Seq(vec![SwapStats(This), Buff(This, 1, 0)])
}

/// 【融合】の素材に選べる上限。手札は9枚で、融合するカード自身は選べないので8枚。
const MAX_FUSION_MATERIALS: i32 = 8;

// クレスト：クレストを持つカードの id の末尾を2にしたもの。
const UNKEI_CREST: CardId = CardId::new(10524122);
const LECIA_NANO_CREST: CardId = CardId::new(11124122);
const NINJA_MASTER: CardId = CardId::new(10221120);
const MARCH_CREST: CardId = CardId::new(10622312);
const GILDARIA_CREST: CardId = CardId::new(10724112);
const KAGEMITSU_CREST: CardId = CardId::new(10124132);

const KAGEMITSU: CardId = CardId::new(10124130);
const VALIANT_SOLDIER: CardId = CardId::new(10621110);
const MILITARY_DOG: CardId = CardId::new(10121140);
const ARTHUR: CardId = CardId::new(10421120);
const MORDRED: CardId = CardId::new(10421130);
const MUSASABI: CardId = CardId::new(10122140);
const ZETA_BEATRIX: CardId = CardId::new(10424110);
const BUNNY_BARON: CardId = CardId::new(10824110);
const BURNING_TIES: CardId = CardId::new(10922310);
const ABYSS_OF_HEAVENLY_SWORD: CardId = CardId::new(90024320);
const HOLIDAY_PRINCESS_PRIM: CardId = CardId::new(10223120);
const QUIET_MAID_NONYA: CardId = CardId::new(90023110);

const SWORD_FOLLOWER: CardFilter = CardFilter {
    kind: Some(CardKind::Follower),
    class: Some(Class::Sword),
    ..CardFilter::ANY
};

const OCTRICE_CREST: CardId = CardId::new(10324122);
const VOID_AFTERGLOW: CardId = CardId::new(90024310);
const ALMERIZE_CREST: CardId = CardId::new(11024122);
/// (card:11021110)。
/// (card:11022110)・(card:11023110)・(card:11023310) が出す。
const NEWSPAPER_SELLER: CardId = CardId::new(11021110);
