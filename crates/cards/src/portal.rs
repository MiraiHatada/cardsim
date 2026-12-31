//! ネメシス（Portal）のカード。

use alloc::boxed::Box;
use alloc::vec;

use cardsim_core::effect::{Event, EvolveKind, Target::*};
use cardsim_core::{
    Ability, Actor, AllyFilter, AttackTargetKind, CardDb, CardFilter, CardId, CardKind,
    ChoiceFilter, ChoiceFilter::*, Cond, Effect, Effect::*, EvolutionKind, EvolutionMethod,
    FusionFilter, Keywords, OptionReveal, Rewrite, SigilKind, Tribes, Trigger, Trigger::*,
    TurnSide, Value, Watch, Zone,
};

use crate::Registry;
use crate::revision::{PATCH_3_1, PATCH_7_2, PATCH_9_1};
use crate::tokens::{CLUE, SNOW_KNIGHT};

pub(crate) fn install(db: &mut CardDb) {
    register(db);
}

pub(crate) fn register(r: &mut impl Registry) {
    // 《文面:10071120》
    r.script(
        10071120,
        &[],
        vec![Ability::new(Fanfare, AddToHand(IMPROVED_PUPPET, 1.into()))],
    );

    // 《文面:10071130》
    r.card(10071130).keywords(Keywords::WARD | Keywords::BANE);

    // 《文面:10072120》
    r.script(
        10072120,
        &[],
        vec![Ability::new(
            Evolve,
            Summon(STEELCLAD_HORSEMAN, Value::when(Cond::SuperEvolving, 2, 1)),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:10072210》
    r.script(
        10072210,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(PUPPET, 1.into())),
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                AddToHand(PUPPET, 1.into()),
            ),
        ],
    )
    .countdown(2);

    // 《文面:10171110》
    r.script(
        10171110,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            AddToHand(PAST_CORE, 1.into()),
        )],
    );

    // 《文面:10171120》
    r.script(
        10171120,
        &[],
        vec![Ability::new(Fanfare, Summon(CASTLE_ARTIFACT, 1.into()))],
    );

    // 《文面:10171130》
    r.script(
        10171130,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(FUTURE_CORE, 1.into())),
            Ability::new(Evolve, Damage(Chosen(0), 3.into())).choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10171140》
    // (card:10171310) で2枚出ても【必殺】は1枚目だけ《カードQ&A:10171140》。
    r.script(
        10171140,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(IMPROVED_PUPPET, 1.into())),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::PUPPETRY),
                OncePerTurn(Box::new(Grant(Entering, Keywords::BANE.into()))),
            ),
        ],
    );

    // 《文面:10171310》
    r.script(
        10171310,
        &[],
        vec![Ability::new(Spell, Summon(IMPROVED_PUPPET, 2.into()))],
    );

    // 《文面:10171320》
    r.script(
        10171320,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                AddToHand(FUTURE_CORE, 1.into()),
                AddToHand(PAST_CORE, 1.into()),
            ]),
        )],
    );

    // 《文面:10172110》
    r.script(
        10172110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    AddToHand(FUTURE_CORE, 1.into()),
                    AddToHand(PAST_CORE, 1.into()),
                ]),
            ),
            Ability::new(Evolve, Summon(ATTACK_ARTIFACT, 1.into())),
        ],
    );

    // 《文面:10172120》
    r.script(
        10172120,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(PUPPET, 1.into())),
            Ability::new(Evolve, AddToHand(PUPPET, 1.into())),
        ],
    );

    // 《文面:10172130》
    // （加えた3枚も、先に手札にあった人形フォロワーも+1/+0）
    r.script(
        10172130,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                AddToHand(PUPPET, 3.into()),
                Buff(AllyHandFollowersOfTribe(Tribes::PUPPETRY), 1, 0),
            ]),
        )],
    );

    // 《文面:10172310》
    // 相手の場にフォロワーがいなければプレイできない《カードQ&A:10172310》。
    r.script(
        10172310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Damage(Chosen(0), 3.into()),
                    AddToHand(PAST_CORE, 1.into()),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10173110》
    r.script(
        10173110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    AddToHand(FUTURE_CORE, 1.into()),
                    AddToHand(PAST_CORE, 1.into()),
                ]),
            ),
            Ability::new(
                Evolve,
                Seq(vec![
                    AddToHand(FUTURE_CORE, 1.into()),
                    AddToHand(PAST_CORE, 1.into()),
                ]),
            ),
        ],
    );

    // 《文面:10173120》
    r.script(
        10173120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Modes(vec![Draw(2.into()), Heal(OwnLeader, 4.into())]),
            )
            .choose(Mode(2), 1),
            Ability::new(Evolve, Destroy(Chosen(0)))
                .choose(EnemyFollower, Value::when(Cond::SuperEvolving, 2, 1)),
        ],
    );

    // 《文面:10173130》
    r.script(
        10173130,
        &[],
        vec![
            Ability::new(Fanfare, Summon(IMPROVED_PUPPET, 3.into())),
            Ability::new(
                Evolve,
                Seq(vec![
                    Grant(
                        AllyFollowersOfTribe(Tribes::PUPPETRY),
                        Keywords::WARD.into(),
                    ),
                    GrantText(AllyFollowersOfTribe(Tribes::PUPPETRY), 2),
                ]),
            ),
            Ability::granted(Trigger::last_words(), Damage(EnemyLeader, 2.into())),
        ],
    );

    // 《文面:10173140》
    r.script(
        10173140,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    AddToHand(FUTURE_CORE, 1.into()),
                    AddToHand(PAST_CORE, 1.into()),
                ]),
            ),
            Ability::new(Evolve, CopyChosenToBoard(0)).choose(
                AllyHandFollowerOfTribe {
                    tribe: Tribes::ARTIFACT,
                    max_cost: Some(5),
                },
                1,
            ),
        ],
    );

    // 《文面:10174110》
    // 既に持っていれば2つ目は持たない《カードQ&A:10174110》。
    r.script(
        10174110,
        &[],
        vec![
            Ability::new(Fanfare, Draw(1.into())),
            Ability::new(
                Evolve,
                GainCrest {
                    crest: ACE_CREST,
                    enemy: false,
                },
            ),
        ],
    );

    // 《文面:10174112》
    r.script(
        ACE_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Seq(vec![
                If(
                    Cond::Not(Box::new(Cond::HandCountAtLeast(6))),
                    Box::new(Draw(1.into())),
                ),
                If(
                    Cond::HandCountAtLeast(6),
                    Box::new(Heal(OwnLeader, 1.into())),
                ),
            ]),
        )],
    )
    .countdown(3);

    // 《文面:10174120》
    r.script(
        10174120,
        &[],
        vec![
            Ability::new(Fanfare, Summon(LOID, 1.into())),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::PUPPETRY),
                Grant(Entering, (Keywords::STORM | Keywords::BANE).into()),
            ),
            Ability::new(SuperEvolve, Summon(IMPROVED_PUPPET, 2.into())),
        ],
    );

    // 《文面:10174130》
    // 選べるのが2枚以下なら選べるだけ《カードQ&A:10174130》。
    r.script(
        10174130,
        &[],
        vec![
            Ability::new(Fanfare, CopyChosenToBoard(0)).choose(
                AllyHandFollowerOfTribe {
                    tribe: Tribes::ARTIFACT,
                    max_cost: Some(5),
                },
                3,
            ),
            Ability::new(
                SuperEvolve,
                Buff(AllyFollowersOfTribe(Tribes::ARTIFACT), 1, 1),
            ),
        ],
    );

    // 《文面:10271110》
    r.script(
        10271110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(ATTACK_ARTIFACT, 1.into()),
                    AddToHand(PAST_CORE, 1.into()),
                ]),
            ),
            Ability::new(
                Evolve,
                Seq(vec![
                    Summon(ATTACK_ARTIFACT, 1.into()),
                    AddToHand(PAST_CORE, 1.into()),
                ]),
            ),
        ],
    );

    // 《文面:10271120》
    // （加えた(card:90071110) だけが+3/+0。「それは」は直前に加えた手札のカード）
    r.script(
        10271120,
        &[],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::OwnSuperEvolvedFollower,
                Box::new(Seq(vec![AddToHand(PUPPET, 1.into()), Buff(Added, 3, 0)])),
            ),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10274110》
    r.script(
        10274110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(VICTORIA, 1.into())),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::PUPPETRY),
                Grant(Entering, Keywords::WARD.into()),
            ),
            Ability::new(Evolve, Summon(IMPROVED_PUPPET, 1.into())),
        ],
    );

    // 《文面:10272110》
    r.script(
        10272110,
        &[],
        vec![
            Ability::new(Fanfare, Transform(Chosen(0), DOLL_SLAUGHTER)).choose(
                AllyHandFollowerOfTribe {
                    tribe: Tribes::PUPPETRY,
                    max_cost: None,
                },
                1,
            ),
        ],
    )
    .keywords(Keywords::BANE);

    // 《文面:10272120》
    // コピーは進化・超進化の状態もコピーする《カードQ&A:10272120》。
    r.script(
        10272120,
        &[],
        vec![Ability::new(Evolve, StealCopy(Chosen(0))).choose(EnemyFollowerAtkAtMost(4), 1)],
    );

    // 《文面:10272310》
    r.script(
        10272310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Grant(Chosen(0), Keywords::RUSH.into()),
                    GrantText(Chosen(0), 1),
                ]),
            )
            .choose(
                AllyHandFollowerOfTribe {
                    tribe: Tribes::ARTIFACT,
                    max_cost: None,
                },
                1,
            ),
            Ability::granted(Trigger::last_words(), Draw(1.into())),
        ],
    );

    // 《文面:10273110》
    // 能力による破壊を防いでも、体力が0になった破壊は止まらない《カードQ&A:10273110》。
    r.script(
        10273110,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(PAST_CORE, 1.into())),
            Ability::new(
                Evolve,
                Grant(
                    Chosen(0),
                    Keywords::WARD.and(Rewrite::IndestructibleByAbilities),
                ),
            )
            .choose(
                AllyHandFollowerOfTribe {
                    tribe: Tribes::ARTIFACT,
                    max_cost: None,
                },
                1,
            ),
        ],
    );

    // 《文面:10273310》
    r.script(
        10273310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![Summon(LOID, 1.into()), Summon(VICTORIA, 1.into())]),
        )],
    );

    // 《文面:10274120》
    r.script(
        10274120,
        &[],
        vec![
            Ability::new(Fanfare, CopyChosenToBoard(0)).choose(
                AllyHandFollowerOfTribe {
                    tribe: Tribes::ARTIFACT,
                    max_cost: Some(5),
                },
                1,
            ),
            Ability::new(SuperEvolve, Grant(This, Rewrite::AttacksPerTurn(2).into())),
        ],
    );

    // 《文面:10371110》
    r.script(
        10371110,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                BuffX(This, Value::OtherAllyCardCount, Value::OtherAllyCardCount),
                Destroy(OtherAllyCards),
            ]),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:10371120》
    r.script(
        10371120,
        &[],
        vec![
            Ability::new(Fanfare, Summon(DESTROY_ARTIFACT_GAMMA, 1.into())),
            Ability::new(Evolve, Buff(Chosen(0), 3, 3))
                .choose(AllyFollowerOfTribe(Tribes::ARTIFACT), 1),
        ],
    );

    // 《文面:10371310》
    r.script(
        10371310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![Destroy(Chosen(0)), AddToHand(PUPPET, 2.into())]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10372110》
    // 選んだカードが破壊されなくても2ダメージは働く《カードQ&A:10372110》。
    // 「選んだなら、」は続く2ダメージにもかかる [rule:resolve.if-covers-rest]。
    // 選ぶものが無ければ破壊も2ダメージも働かない。
    r.script(
        10372110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::Chose(0),
                    Box::new(Seq(vec![
                        Destroy(Chosen(0)),
                        Damage(RandomEnemyFollowers(1), 2.into()),
                    ])),
                ),
            )
            .choose(AllyCard, 1),
            Ability::new(
                Evolve,
                If(
                    Cond::Chose(0),
                    Box::new(Seq(vec![
                        Destroy(Chosen(0)),
                        Damage(RandomEnemyFollowers(1), 2.into()),
                    ])),
                ),
            )
            .choose(AllyCard, 1),
        ],
    );

    // 《文面:10372120》
    r.script(
        10372120,
        &[],
        vec![Ability::new(Fanfare, Seq(vec![Discard(0), Draw(3.into())])).choose(AllyHandCard, 1)],
    );

    // 《文面:10372210》
    // 「選んだなら、」は続く2枚の引きにもかかる [rule:resolve.if-covers-rest]。
    r.script(
        10372210,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::Chose(0),
                    Box::new(Seq(vec![Destroy(Chosen(0)), Draw(2.into())])),
                ),
            )
            .choose(AllyCard, 1),
            Ability::new(Trigger::last_words(), Draw(1.into())),
        ],
    );

    // 《文面:10373110》
    // （Xは他のカードを破壊する前の枚数）
    r.script(
        10373110,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                DestroyRandomEnemyFollowers(Value::OtherAllyCardCount),
                Destroy(OtherAllyCards),
            ]),
        )],
    );

    // 《文面:10373310》
    r.script(
        10373310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![Destroy(Chosen(0)), Summon(WHITE_CHAPTER, 1.into())]),
            )
            .choose(AllyCard, 1),
        ],
    );

    // 《文面:10374110》
    r.script(
        10374110,
        &[],
        vec![Ability::new(
            SuperEvolve,
            Seq(vec![
                Damage(EnemyLeader, Value::OtherAllyCardCount),
                Destroy(OtherAllyCards),
            ]),
        )],
    )
    .keywords(Keywords::WARD)
    .rewrite(Rewrite::IndestructibleByAbilities);

    // 《文面:10374120》
    r.script(
        10374120,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(SOUL_SOLO, 1.into())),
            Ability::new(Evolve, Summon(WHITE_CHAPTER, 1.into())),
        ],
    )
    .rewrite(Rewrite::IndestructibleByAbilities);

    // 《文面:10471110》
    r.script(
        10471110,
        &[],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::SuperEvolveTurn,
                Box::new(Grant(This, Keywords::BARRIER.into())),
            ),
        )],
    )
    .keywords(Keywords::STORM);

    // 《文面:10471120》
    r.script(
        10471120,
        &[],
        vec![Ability::new(Fanfare, AddGaugeToHand(1))],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10471130》
    r.script(
        10471130,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            AddToHand(ATTACK_ARTIFACT, 1.into()),
        )],
    );

    // 《文面:10472110》
    r.script(
        10472110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::GaugeAtLeast(10),
                    Box::new(Seq(vec![
                        EvolveTargets(Chosen(0), EvolveKind::Evolve),
                        EvolveTargets(This, EvolveKind::Evolve),
                    ])),
                ),
            )
            .choose(
                OtherAllyUnevolvedFollower,
                Value::when(Cond::GaugeAtLeast(10), 1, 0),
            ),
            Ability::new(Trigger::clash(), Damage(Engaged, 3.into())),
        ],
    );

    // 《文面:10472120》
    r.script(
        10472120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Modes(vec![
                    Repeat(3, Box::new(Damage(RandomEnemyFollowers(1), 4.into()))),
                    Damage(EnemyLeader, 4.into()),
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:10472310》
    r.script(
        10472310,
        &[],
        vec![Ability::new(
            Spell,
            Repeat(6, Box::new(Damage(RandomEnemyFollowers(1), 1.into()))),
        )],
    );

    // 《文面:10473310》
    r.script(
        10473310,
        &[],
        vec![Ability::new(
            Spell,
            Damage(
                EnemyFollowersAndLeader,
                Value::when(Cond::GaugeAtLeast(15), 6, 3),
            ),
        )],
    );

    // 《文面:10571110》
    r.script(
        10571110,
        &[7],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                Summon(IMPROVED_PUPPET, 1.into()),
                Summon(PUPPET, 1.into()),
                If(
                    Cond::Enhanced(7),
                    Box::new(Grant(Summoned, Keywords::STORM.into())),
                ),
            ]),
        )],
    );

    // 《文面:10571120》
    r.script(
        10571120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                DrawFiltered(
                    CardFilter {
                        kind: Some(CardKind::Spell),
                        ..CardFilter::default()
                    },
                    1,
                ),
            ),
            Ability::new(
                Watch::on(Event::Played)
                    .by(Actor::Ally)
                    .kind(CardKind::Spell),
                Damage(EnemyFollowers, 3.into()),
            ),
        ],
    );

    // 《文面:10571310》
    r.script(10571310, &[], vec![Ability::new(Spell, Draw(1.into()))]);

    // 《文面:10572120》
    r.script(
        10572120,
        &[],
        vec![Ability::new(
            Watch::on(Event::Played)
                .by(Actor::Ally)
                .kind(CardKind::Spell),
            EvolveTargets(This, EvolveKind::Evolve),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:10572310》
    r.script(
        10572310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Discard(0),
                    AddDestroyedCopies {
                        tribe: Tribes::NONE,
                        count: 2,
                        distinct: true,
                    },
                ]),
            )
            .choose(AllyHandCard, 1),
        ],
    );

    // 《文面:10573110》
    r.script(
        10573110,
        &[],
        vec![
            Ability::new(Fanfare, RecoverPp(Value::OtherAllyFollowerCount)),
            Ability::new(Trigger::last_words(), Draw(2.into())),
        ],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10671110》
    r.script(10671110, &[], vec![Ability::new(Fanfare, Draw(3.into()))])
        .keywords(Keywords::WARD);

    // 《文面:10671120》
    r.script(
        10671120,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                Summon(DESTROY_ARTIFACT_ALPHA, 1.into()),
                Grant(Summoned, (Keywords::BANE | Keywords::WARD).into()),
            ]),
        )],
    );

    // 《文面:10671310》
    r.script(
        10671310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Damage(Chosen(0), 4.into()),
                    If(
                        Cond::OwnFollowerOriginalCostAtLeast(5),
                        Box::new(Draw(1.into())),
                    ),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10672110》
    r.script(
        10672110,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                Summon(CLUMSY_PUPPET, 1.into()),
                EvolveTargets(Summoned, EvolveKind::Evolve),
                EvolveTargets(This, EvolveKind::Evolve),
            ]),
        )],
    );

    // 《文面:10672120》
    r.script(
        10672120,
        &[],
        vec![Ability::new(Fanfare, Banish(Chosen(0))).choose(EnemyFollowerLifeAtMost(3), 1)],
    )
    .keywords(Keywords::AMBUSH);

    // 《文面:10672310》
    r.script(
        10672310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Summon(FOOLISH_WEAPON, 1.into()),
                Summon(INFERIOR_TOY, 1.into()),
                Summon(CLUMSY_PUPPET, 1.into()),
                Buff(Summoned, 0, 1),
            ]),
        )],
    );

    // 《文面:10673110》
    r.script(
        10673110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(FOOLISH_WEAPON, 2.into())),
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                SplitDamage(EnemyFollowers, 3.into()),
            ),
            Ability::new(Evolve, SplitDamage(EnemyFollowers, 3.into())),
        ],
    );

    // 《文面:10674120》
    r.script(
        10674120,
        &[],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::OwnFollowerOriginalCostAtLeast(5),
                Box::new(AddToHand(ABYSS_OF_HEAVENLY_AXE, 1.into())),
            ),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10771110》
    r.script(
        10771110,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::ARTIFACT),
                Heal(OwnLeader, 1.into()),
            ),
            Ability::new(Evolve, Summon(MYSTIC_ARTIFACT, 1.into())),
        ],
    );

    // 《文面:10771120》
    r.script(
        10771120,
        &[],
        vec![Ability::new(
            Fanfare,
            Summon(
                DOPE_DANCER,
                Value::when(Cond::ArtifactKindsAtLeast(3), 2, 1),
            ),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10771310》
    r.script(
        10771310,
        &[],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    AddToHand(ANALYZE_ARTIFACT, 1.into()),
                    AddToHand(ANCIENT_ARTIFACT, 1.into()),
                ]),
            )
            .choose(Mode(2), Value::when(Cond::ArtifactKindsAtLeast(3), 2, 1)),
        ],
    );

    // 《文面:10772110》
    r.script(
        10772110,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(ANCIENT_ARTIFACT, 1.into())),
            Ability::new(Evolve, AddToHand(ANCIENT_ARTIFACT, 1.into())),
        ],
    );

    // 《文面:10772120》
    r.script(
        10772120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Destroy(Chosen(0)),
                    If(
                        Cond::ArtifactKindsAtLeast(3),
                        Box::new(Seq(vec![
                            Summon(ANCIENT_ARTIFACT, 1.into()),
                            Summon(MYSTIC_ARTIFACT, 1.into()),
                        ])),
                    ),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10772310》
    r.script(
        10772310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Buff(AllyFollowers, 1, 0),
                If(
                    Cond::SuperEvolveTurn,
                    Box::new(Buff(AllyHandFollowers, 1, 0)),
                ),
            ]),
        )],
    );

    // 《文面:10773110》
    r.script(
        10773110,
        &[5],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(ANALYZE_ARTIFACT, 1.into()),
                    If(
                        Cond::Enhanced(5),
                        Box::new(Summon(MYSTIC_ARTIFACT, 1.into())),
                    ),
                ]),
            ),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::ARTIFACT),
                Grant(Entering, Keywords::RUSH.into()),
            ),
        ],
    );

    // 《文面:10773310》
    r.script(
        10773310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Damage(EnemyFollowers, Value::ArtifactKinds),
                Damage(EnemyLeader, 1.into()),
            ]),
        )],
    );

    // 《文面:10774110》
    r.script(
        10774110,
        &[],
        vec![Ability::new(
            Fanfare,
            Damage(EnemyFollowers, Value::ArtifactKinds),
        )],
    )
    .keywords(Keywords::WARD | Keywords::STORM);

    // 《文面:10774120》
    r.script(
        10774120,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::ARTIFACT),
                Damage(RandomEnemyFollowers(1), 3.into()),
            ),
            Ability::new(Evolve, Summon(ANCIENT_ARTIFACT, 1.into())),
            Ability::new(
                SuperEvolve,
                // 「その後、」に続く条件は直前の処理が終わってから判定する [rule:resolve.afterwards]。
                Afterwards(Box::new(If(
                    Cond::ArtifactKindsAtLeast(3),
                    Box::new(Grant(This, Keywords::STORM.into())),
                ))),
            ),
        ],
    );

    // 《文面:10871110》
    r.script(
        10871110,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Seq(vec![Summon(KRATOS, 1.into()), LoseLastWords(Summoned)]),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:10871120》
    r.script(
        10871120,
        &[],
        vec![
            Ability::new(SuperEvolve, Grant(Chosen(0), Keywords::AMBUSH.into()))
                .choose(OtherAllyFollower, 1),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10871130》
    r.script(
        10871130,
        &[],
        vec![Ability::new(
            Fanfare,
            AddDestroyedCopies {
                tribe: Tribes::ARTIFACT,
                count: 1,
                distinct: false,
            },
        )],
    );

    // 《文面:10872110》
    r.script(
        10872110,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            AddToHand(ANCIENT_ARTIFACT, 1.into()),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10872120》
    r.script(
        10872120,
        &[],
        vec![Ability::new(Fanfare, AddToHand(RADIANT_ARTIFACT, 1.into()))],
    );

    // 《文面:10872310》
    r.script(
        10872310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Draw(2.into()),
                If(Cond::SuperEvolveTurn, Box::new(Heal(OwnLeader, 2.into()))),
            ]),
        )],
    );

    // 《文面:10873110》
    r.script(
        10873110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![Destroy(Chosen(0)), Summon(RADIANT_ARTIFACT, 1.into())]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10874110》
    r.script(
        10874110,
        &[9],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Grant(Chosen(0), Keywords::WARD.into()),
                    If(
                        Cond::Enhanced(9),
                        Box::new(Seq(vec![
                            EvolveTargets(This, EvolveKind::Evolve),
                            Grant(This, Keywords::STORM.into()),
                        ])),
                    ),
                ]),
            )
            .choose(EnemyFollower, 1),
            Ability::new(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either,
                }),
                Destroy(RandomEnemyFollowersWith(Keywords::WARD, 2)),
            ),
        ],
    );

    // 《文面:10874120》
    r.script(
        10874120,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(ANALYZE_ARTIFACT, 1.into())),
            Ability::new(Evolve, EvolveTargets(Chosen(0), EvolveKind::Evolve))
                .choose(OtherAllyUnevolvedFollower, 1),
        ],
    );

    // 《文面:10971110》
    r.script(
        10971110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(Cond::DeckHighlander, Box::new(Damage(Chosen(0), 5.into()))),
            )
            .choose(EnemyFollower, Value::when(Cond::DeckHighlander, 1, 0)),
        ],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10971120》
    r.script(
        10971120,
        &[],
        vec![
            Ability::new(Fanfare, Summon(ANALYZE_ARTIFACT, 1.into())),
            Ability::new(Evolve, Summon(ANALYZE_ARTIFACT, 1.into())),
        ],
    );

    // 《文面:10971310》
    r.script(
        10971310,
        &[],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    Damage(EnemyFollowers, 5.into()),
                    Summon(MYSTIC_ARTIFACT, 2.into()),
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:10972110》
    r.script(
        10972110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::DeckHighlander,
                    Box::new(Seq(vec![
                        Damage(Chosen(0), 4.into()),
                        Heal(OwnLeader, 4.into()),
                    ])),
                ),
            )
            .choose(EnemyFollower, Value::when(Cond::DeckHighlander, 1, 0)),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10972120》
    r.script(
        10972120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(IMPROVED_PUPPET, 1.into()),
                    Summon(PUPPET, 1.into()),
                ]),
            ),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::PUPPETRY),
                Damage(EnemyLeader, 1.into()),
            ),
        ],
    );

    // 《文面:10973110》
    r.script(
        10973110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Destroy(Chosen(0)),
                    If(
                        Cond::DeckHighlanderAtPlay,
                        Box::new(Grant(This, Keywords::STORM.into())),
                    ),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10973310》
    r.script(
        10973310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Destroy(Chosen(0)),
                    If(
                        Cond::DeckHighlanderAtPlay,
                        Box::new(Destroy(EnemyFollowers)),
                    ),
                ]),
            )
            .choose(EnemyFollower, Value::when(Cond::DeckHighlanderAtPlay, 0, 1)),
        ],
    );

    // 《文面:10974120》
    r.script(
        10974120,
        &[],
        vec![
            Ability::new(Fanfare, Summon(FIRING_PIN_JAILER, 1.into())),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::ARTIFACT),
                Destroy(RandomEnemyFollowers(1)),
            ),
            Ability::new(SuperEvolve, Summon(FIRING_PIN_JAILER, 1.into())),
        ],
    );

    // 《文面:10071110》
    r.script(
        10071110,
        &[],
        vec![Ability::new(Fanfare, AddToHand(FUTURE_CORE, 1.into()))],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10071310》
    r.script(
        10071310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Destroy(Chosen(0)),
                    AddToHand(FUTURE_CORE, 1.into()),
                    AddToHand(PAST_CORE, 1.into()),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10072110》
    r.script(
        10072110,
        &[],
        vec![Ability::new(Fanfare, AddToHand(PAST_CORE, 1.into()))],
    );

    // 《文面:90071210》
    r.script(
        FUTURE_CORE.raw(),
        &[],
        vec![fusion(
            artifact(Some(CardKind::Amulet)),
            TransformThis(ATTACK_ARTIFACT),
        )],
    )
    .rewrite(Rewrite::Unplayable);

    // 《文面:90071220》
    r.script(
        PAST_CORE.raw(),
        &[],
        vec![fusion(
            artifact(Some(CardKind::Amulet)),
            TransformThis(CASTLE_ARTIFACT),
        )],
    )
    .rewrite(Rewrite::Unplayable);

    // 《文面:90072110》
    r.script(
        ATTACK_ARTIFACT.raw(),
        &[],
        vec![fusion(artifact(None), transform_by_fused_cost())],
    )
    .keywords(Keywords::RUSH);

    // 《文面:90072120》
    // （変身の仕方は(card:90072110) と同じ）
    r.script(
        CASTLE_ARTIFACT.raw(),
        &[],
        vec![fusion(artifact(None), transform_by_fused_cost())],
    )
    .keywords(Keywords::WARD);

    // 《文面:90073110》
    r.script(
        DESTROY_ARTIFACT_ALPHA.raw(),
        &[],
        vec![
            fusion(
                FusionMaterial(FusionFilter::Names(
                    DESTROY_ARTIFACT_BETA,
                    DESTROY_ARTIFACT_GAMMA,
                )),
                If(
                    Cond::FusedKindsAtLeast(2),
                    Box::new(TransformThis(EXCEED_ARTIFACT)),
                ),
            ),
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Heal(OwnLeader, 3.into()),
            ),
        ],
    );

    // 《文面:90073130》
    r.script(
        DESTROY_ARTIFACT_GAMMA.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Damage(EnemyFollowers, 3.into()),
        )],
    );

    // 《文面:90074110》
    r.script(
        EXCEED_ARTIFACT.raw(),
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                Damage(EnemyFollowers, 5.into()),
                Heal(OwnLeader, 5.into()),
            ]),
        )],
    )
    .keywords(Keywords::WARD | Keywords::STORM | Keywords::AURA);

    // 《文面:90071110》
    r.script(
        PUPPET.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Opponent)),
            Destroy(This),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:90071120》
    r.script(
        IMPROVED_PUPPET.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Opponent)),
            Destroy(This),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:90071130》
    r.script(
        ANALYZE_ARTIFACT.raw(),
        &[],
        vec![Ability::new(Watch::on(Event::Entered), Draw(1.into()))],
    );

    // 《文面:90071140》
    r.card(ANCIENT_ARTIFACT.raw()).keywords(Keywords::RUSH);

    // 《文面:90071150》
    r.card(MYSTIC_ARTIFACT.raw()).keywords(Keywords::WARD);

    // 《文面:90071160》
    r.card(RADIANT_ARTIFACT.raw()).keywords(Keywords::STORM);

    // 《文面:90072130》
    r.script(
        DOLL_SLAUGHTER.raw(),
        &[],
        vec![Ability::new(Trigger::last_words(), Summon(FIA, 1.into()))],
    )
    .keywords(Keywords::AMBUSH);

    // 《文面:90073120》
    r.script(
        DESTROY_ARTIFACT_BETA.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Damage(EnemyLeader, 3.into()),
        )],
    );

    // 《文面:90074150》
    r.script(
        FIRING_PIN_JAILER.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Heal(OwnLeader, 2.into()),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:90074120》
    // 1枚目を選ぶまでは、候補に含まれる間だけ他の候補を選べない《カードQ&A:10201310》《カードQ&A:10261110》《カードQ&A:90074120》。
    r.script(LOID.raw(), &[], vec![])
        .keywords(Keywords::WARD)
        .rewrite(Rewrite::ChoiceLock);

    // 《文面:90074130》
    r.script(
        VICTORIA.raw(),
        &[],
        vec![Ability::new(
            Trigger::strike(),
            If(
                Cond::AttackingFollower,
                Box::new(Damage(Engaged, Value::ThisAtk)),
            ),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:90074210》
    r.script(
        WHITE_CHAPTER.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Seq(vec![
                Heal(OwnLeader, 1.into()),
                Summon(BLACK_CHAPTER, 1.into()),
            ]),
        )],
    )
    .countdown(1);

    // 《文面:90074220》
    r.script(
        BLACK_CHAPTER.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Seq(vec![
                Damage(EnemyLeader, 1.into()),
                Summon(WHITE_CHAPTER, 1.into()),
            ]),
        )],
    )
    .countdown(1);

    // 《文面:90074310》
    // 選んだカードが破壊されなくても4ダメージは働く《カードQ&A:90074310》。
    r.script(
        SOUL_SOLO.raw(),
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Destroy(Chosen(0)),
                    Damage(RandomEnemyFollowers(1), 4.into()),
                ]),
            )
            .choose(AllyCard, 1),
        ],
    );

    // 《文面:10974110》
    r.script(
        10974110,
        &[],
        vec![Ability::new(
            Evolve,
            Seq(vec![
                DrawFiltered(PORTAL_BANE_FOLLOWER, 1),
                Afterwards(Box::new(If(
                    Cond::DeckHighlander,
                    Box::new(GainCrest {
                        crest: CUTTHROAT_CREST,
                        enemy: false,
                    }),
                ))),
            ]),
        )],
    )
    .keywords(Keywords::BANE);

    // 《文面:10974112》
    r.script(
        CUTTHROAT_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::Played)
                .by(Actor::OtherAlly)
                .kind(CardKind::Follower),
            OncePerTurn(Box::new(EvolveTargets(Entering, EvolveKind::Evolve))),
        )],
    );

    // 《文面:10972310》
    r.script(
        10972310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Discard(0),
                    DrawFiltered(PORTAL_BANE_FOLLOWER, 1),
                    Afterwards(Box::new(If(Cond::DeckHighlander, Box::new(Draw(2.into()))))),
                ]),
            )
            .choose(AllyHandCard, 1),
        ],
    );

    // 《文面:10474120》
    // この付与が重なると受けるダメージの増加量を足す 《カードQ&A:10474120#1》。
    r.script(
        10474120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    LoseAbilities(Chosen(0)),
                    Damage(Chosen(0), 9.into()),
                    Grant(EnemyLeader, Rewrite::DamageTakenPlus(1).into()),
                ]),
            )
            .choose(EnemyFollower, 2),
        ],
    );

    // 《文面:10573310》
    r.script(
        10573310,
        &[],
        vec![Ability::new(Spell, Transform(Chosen(0), IMARI_GOBLIN)).choose(BoardCard, 1)],
    );

    // 《文面:90074140》
    r.card(IMARI_GOBLIN.raw()).keywords(Keywords::RUSH);

    // 《文面:10672112》
    r.script(
        10672112,
        &[],
        vec![Ability::new(Spell, Summon(CLUMSY_PUPPET, 2.into()))],
    );

    // 《文面:10671112》
    r.script(
        10671112,
        &[],
        vec![Ability::new(Spell, Summon(INFERIOR_TOY, 1.into()))],
    );

    // 《文面:10673112》
    r.script(
        10673112,
        &[],
        vec![Ability::new(Spell, Summon(FOOLISH_WEAPON, 1.into()))],
    );

    // 《文面:10473110》
    // 手札にアーティファクトフォロワーが無ければ `X = 0` で0ダメージ 《FAQ:v3qfe8owh》。
    r.script(
        10473110,
        &[],
        vec![
            Ability::new(Fanfare, Damage(EnemyFollowers, Value::ChosenAttack(0))).choose(
                AllyHandFollowerOfTribe {
                    tribe: Tribes::ARTIFACT,
                    max_cost: None,
                },
                1,
            ),
            Ability::new(Trigger::last_words(), AddToHand(CASTLE_ARTIFACT, 1.into())),
        ],
    );

    // 《文面:10474110》
    r.script(
        10474110,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                Repeat(6, Box::new(Damage(RandomEnemyFollowers(1), 1.into()))),
                Buff(EnemyHandFollowers, 1, 0),
                If(
                    Cond::GaugeAtLeast(10),
                    Box::new(GainCrest {
                        crest: LO_CREST,
                        enemy: false,
                    }),
                ),
            ]),
        )],
    );

    // 《文面:10474112》
    // （クレストを持つ側が攻撃される側で、相手のターン中に働く）
    r.script(
        LO_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::Attacked {
                target: AttackTargetKind::Leader,
            })
            .by(Actor::Enemy)
            .kind(CardKind::Follower)
            .keyword(Keywords::STORM),
            BuffUntilEndOfTurn(Entering, -3),
        )],
    )
    .countdown(2);

    // 《文面:10572110》
    // コストは手札での今のコストで判定する《FAQ:c3tyt-ib2f》。コピーは手札での変更を引き継ぐ [rule:hand-to-board.copy]。
    r.script(
        10572110,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(DESTROY_ARTIFACT_BETA, 1.into())),
            Ability::new(SuperEvolve, CopyChosenToBoard(0)).choose(
                AllyHandFollowerOfTribe {
                    tribe: Tribes::ARTIFACT,
                    max_cost: Some(5),
                },
                1,
            ),
        ],
    );

    // 《文面:10574110》
    // 3つとも働いた後は何も働かない [rule:random.unused-option]。
    r.script(
        10574110,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                If(
                    Cond::ThisEvolved,
                    Box::new(Seq(vec![
                        GainCrest {
                            crest: SLOW_CREST,
                            enemy: true,
                        },
                        Banish(This),
                    ])),
                ),
            ),
            Ability::new(
                Watch::on(Event::TurnStart(TurnSide::Own)),
                // 働いた能力は詳細のグレーアウトで相手にも見える [rule:visible.random-option]。
                RandomUnusedOption(vec![
                    ModifyCostUntilEndOfTurn(AllyHandCards, -1),
                    Buff(AllyFollowers, 2, 2),
                    Heal(OwnLeader, 3.into()),
                ]),
            ),
        ],
    )
    .keywords(Keywords::AMBUSH);

    // 《文面:10574112》
    // （ターン開始時のドローより先に働く《FAQ:uv26oo1h1els》）
    r.script(
        SLOW_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnStart(TurnSide::Own)),
            // 働いた能力は詳細のグレーアウトで相手にも見える [rule:visible.random-option]。
            RandomUnusedOption(vec![
                ModifyCostUntilEndOfTurn(AllyHandCards, 1),
                Buff(AllyFollowers, -2, -2),
                Damage(OwnLeader, 3.into()),
            ]),
        )],
    )
    .countdown(3);

    // 《文面:10574120》
    r.script(
        10574120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Discard(0),
                    DrawFiltered(
                        CardFilter {
                            kind: Some(CardKind::Spell),
                            ..CardFilter::default()
                        },
                        1,
                    ),
                ]),
            )
            .choose(AllyHandCard, 1),
            Ability::new(
                Watch::on(Event::Played)
                    .by(Actor::Ally)
                    .kind(CardKind::Spell),
                If(Cond::ThisEvolved, Box::new(Summon(IMARI_GOBLIN, 1.into()))),
            ),
            Ability::new(
                SuperEvolve,
                DrawFilteredDistinct(
                    CardFilter {
                        kind: Some(CardKind::Spell),
                        min_cost: Some(1),
                        max_cost: Some(1),
                        ..CardFilter::default()
                    },
                    2,
                ),
            ),
        ],
    );

    // 《文面:10673310》
    // 元のコストはコスト変更を無視する [rule:cond.original-cost]。
    r.script(
        10673310,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .at(Zone::HAND)
                    .kind(CardKind::Follower)
                    .min_original_cost(5),
                ModifyCostUntilEndOfTurn(This, -1),
            ),
            Ability::new(
                Spell,
                Seq(vec![
                    EvolveTargets(
                        RandomAllyWhere(
                            AllyFilter {
                                unevolved: true,
                                min_original_cost: Some(5),
                                ..AllyFilter::default()
                            },
                            1,
                        ),
                        EvolveKind::Evolve,
                    ),
                    Damage(RandomEnemyFollowers(1), 6.into()),
                ]),
            ),
        ],
    );

    // 《文面:10674110》
    // （(card:10671110) はコスト6、(card:10672110) はコスト5。この2体も進化する）
    r.script(
        10674110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(INFERIOR_TOY, 1.into()),
                    Summon(CLUMSY_PUPPET, 1.into()),
                ]),
            ),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::OtherAlly)
                    .kind(CardKind::Follower)
                    .min_original_cost(5),
                EvolveTargets(Entering, EvolveKind::Evolve),
            ),
            Ability::new(
                SuperEvolve,
                Damage(EnemyLeader, Value::AllyFollowersOfOriginalCostAtLeast(5)),
            ),
        ],
    );

    // 《文面:10873310》
    r.script(
        10873310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Damage(Chosen(0), 6.into()),
                    If(Cond::ArtifactKindsAtLeast(3), Box::new(RecoverEp(1))),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:90074320》
    r.script(
        ABYSS_OF_HEAVENLY_AXE.raw(),
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![AddChosenCardToHand(0), ModifyCost(Added, -3)]),
            )
            .choose(AllyFollowerOfOriginalCostAtLeast(5), 1),
        ],
    );

    // 《文面:10172320》
    // （候補が1枚以下ならプレイできない《カードQ&A:10172320》。コストは手札での今のコストで判定する）
    r.script(
        10172320,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![CopyChosenToBoard(0), GrantText(Summoned, 1)]),
            )
            .choose(
                AllyHandFollowerOfTribe {
                    tribe: Tribes::ARTIFACT,
                    max_cost: Some(5),
                },
                2,
            ),
            // 与えるテキスト（このカード自身は働かない）。
            Ability::granted(Watch::on(Event::TurnEnd(TurnSide::Opponent)), Destroy(This)),
        ],
    );

    // 《文面:10271210》
    r.script(
        10271210,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    AddToHand(FUTURE_CORE, 1.into()),
                    AddToHand(PAST_CORE, 1.into()),
                ]),
            ),
            Ability::new(
                Engage(3),
                Seq(vec![
                    Destroy(This),
                    CopyChosenToBoard(0),
                    GrantText(Summoned, 2),
                ]),
            )
            .choose(
                AllyHandFollowerOfTribe {
                    tribe: Tribes::ARTIFACT,
                    max_cost: Some(5),
                },
                1,
            ),
            // 与えるテキスト（このカード自身は働かない）。
            Ability::granted(Watch::on(Event::TurnEnd(TurnSide::Opponent)), Destroy(This)),
        ],
    );

    // 《文面:10173210》
    r.script(
        10173210,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(FUTURE_CORE, 1.into())),
            Ability::new(
                Watch::on(Event::Fused).by(Actor::Ally),
                Damage(RandomEnemyFollowers(1), 2.into()),
            ),
        ],
    );

    // 《文面:11071110》
    r.script(
        11071110,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            AddToHand(CLUE, 2.into()),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:11071120》
    r.card(11071120).keywords(Keywords::STORM | Keywords::AURA);

    // 《文面:11071310》
    r.script(
        11071310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                AddToHand(IMPROVED_PUPPET, 1.into()),
                // 加えたカードのキーワードは手札の中なので持ち主だけが知る [rule:visible.random-option-hidden] [rule:visible.hand-events]。
                RandomOptions(
                    OptionReveal::Owner,
                    1,
                    vec![
                        Grant(Added, Keywords::BANE.into()),
                        Grant(Added, Keywords::WARD.into()),
                    ],
                ),
            ]),
        )],
    );

    // 《文面:11072110》
    r.script(
        11072110,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(CLUE, 2.into())),
            Ability::new(
                Watch::on(Event::Fused).by(Actor::Ally).amulet_material(),
                Damage(EnemyFollowers, 1.into()),
            ),
            Ability::new(Evolve, DrawFiltered(FUSION_CARD, 1)),
        ],
    );

    // 《文面:11072120》
    r.script(
        11072120,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                Summon(ATTACK_ARTIFACT, 1.into()),
                Summon(ANCIENT_ARTIFACT, 1.into()),
            ]),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:11072310》
    r.script(
        11072310,
        &[],
        vec![
            fusion(amulet_material(), Summon(CLUE, 1.into())),
            Ability::new(
                Spell,
                Damage(
                    EnemyFollowers,
                    Value::when(Cond::FusedKindsAtLeast(1), 8, 4),
                ),
            ),
        ],
    );

    // 《文面:11073110》
    r.script(
        11073110,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(CLUE, 2.into())),
            Ability::new(
                Watch::on(Event::Fused).by(Actor::Ally).amulet_material(),
                Seq(vec![
                    Destroy(RandomEnemyFollowers(1)),
                    Heal(OwnLeader, 2.into()),
                ]),
            ),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:11073310》
    r.script(
        11073310,
        &[],
        vec![
            fusion(amulet_material(), Summon(CLUE, 1.into())),
            Ability::new(
                Spell,
                Seq(vec![
                    Heal(OwnLeader, 2.into()),
                    ConsumeSigil {
                        kind: SigilKind::Clue,
                        count: 2,
                        then: Some(Box::new(Destroy(RandomEnemyMaxAtk(1)))),
                    },
                ]),
            ),
        ],
    );

    // 《文面:11074110》
    r.script(
        11074110,
        &[],
        vec![
            fusion(amulet_material(), Summon(CLUE, 1.into())),
            Ability::new(
                Fanfare,
                Seq(vec![
                    Destroy(EnemySameNameAsChosen),
                    If(
                        Cond::FusedKindsAtLeast(1),
                        Box::new(HalveEnemyLeaderMaxLife),
                    ),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:11074120》
    r.script(
        DIMENSION_STRANGER.raw(),
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Fused).by(Actor::Ally),
                Grant(This, Keywords::RUSH.into()),
            ),
            Ability::new(
                Trigger::last_words(),
                GainCrest {
                    crest: DIMENSION_STRANGER_CREST,
                    enemy: false,
                },
            ),
            Ability::new(SuperEvolve, Grant(This, Keywords::STORM.into())),
        ],
    );

    // 《文面:11074122》
    r.script(
        DIMENSION_STRANGER_CREST.raw(),
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Fused).by(Actor::Ally),
                AddCrestCountdown(DIMENSION_STRANGER_CREST, -1),
            ),
            Ability::new(Trigger::last_words(), Summon(DIMENSION_STRANGER, 1.into())),
        ],
    )
    .countdown(2);

    // 《文面:11171110》
    r.script(
        11171110,
        &[],
        vec![Ability::new(
            Fanfare,
            BuffX(This, 0.into(), Value::ArtifactKinds),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:11171120》
    r.script(
        11171120,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(MYSTIC_ARTIFACT, 1.into())),
            Ability::new(Evolve, Summon(SNOW_KNIGHT, 1.into())),
        ],
    );

    // 《文面:11171310》
    r.script(
        11171310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Summon(RADIANT_ARTIFACT, 1.into()),
                Summon(ANCIENT_ARTIFACT, 1.into()),
                Summon(MYSTIC_ARTIFACT, 1.into()),
            ]),
        )],
    );

    // 《文面:11172110》
    r.script(
        11172110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(IMPROVED_PUPPET, 1.into()),
                    AddToHand(IMPROVED_PUPPET, 1.into()),
                ]),
            ),
            Ability::new(
                Evolve,
                Grant(
                    AllyFollowersOfTribe(Tribes::PUPPETRY),
                    Keywords::WARD.into(),
                ),
            ),
        ],
    )
    .keywords(Keywords::AURA);

    // 《文面:11172120》
    r.script(
        11172120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    AddToHand(CASTLE_ARTIFACT, 1.into()),
                    Grant(Added, Keywords::BARRIER.into()),
                ]),
            ),
            Ability::new(SuperEvolve, CopyChosenToBoard(0)).choose(
                AllyHandFollowerOfTribe {
                    tribe: Tribes::ARTIFACT,
                    max_cost: Some(5),
                },
                1,
            ),
        ],
    );

    // 《文面:11172310》
    r.script(
        11172310,
        &[],
        vec![Ability::new(Spell, AddToHand(PUPPET, 3.into()))],
    );

    // 《文面:11173110》
    r.script(
        11173110,
        &[4, 10],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                If(
                    Cond::Enhanced(4),
                    Box::new(EvolveTargets(This, EvolveKind::Evolve)),
                ),
                If(
                    Cond::Enhanced(10),
                    Box::new(Seq(vec![
                        DrawHighestCost(CardFilter {
                            kind: Some(CardKind::Follower),
                            ..CardFilter::ANY
                        }),
                        SetCostUntilEndOfTurn(Added, 0),
                    ])),
                ),
            ]),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:11173310》
    // 両リーダーの体力が等しければダメージも回復もない 《カードQ&A:11173310》。
    r.script(
        11173310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                If(
                    Cond::OwnLifeAboveEnemy,
                    Box::new(Damage(EnemyLeader, 2.into())),
                ),
                If(Cond::OwnLifeBelowEnemy, Box::new(Heal(OwnLeader, 3.into()))),
            ]),
        )],
    );

    // 《文面:11174110》
    r.script(
        11174110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    GainCrest {
                        crest: WINTRY_HEARTS_CREST,
                        enemy: false,
                    },
                    Summon(LOID, 1.into()),
                    Summon(VICTORIA, 1.into()),
                ]),
            ),
            Ability::new(
                SuperEvolve,
                Seq(vec![
                    AddToHand(IMPROVED_PUPPET, 1.into()),
                    AddToHand(PUPPET, 1.into()),
                    Grant(Added, Keywords::BANE.into()),
                ]),
            ),
        ],
    );

    // 《文面:11174112》
    r.script(
        WINTRY_HEARTS_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::Entered)
                .by(Actor::Ally)
                .kind(CardKind::Follower)
                .tribe(Tribes::PUPPETRY),
            Grant(Entering, (Keywords::STORM | Keywords::WARD).into()),
        )],
    );

    // 《文面:11174120》
    r.script(
        VESHA.raw(),
        &[],
        vec![
            Ability::new(Fanfare, DiscardHand),
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Destroy(EnemyFollowers),
            ),
            Ability::new(Trigger::last_words(), Summon(VESHA, 1.into())),
        ],
    )
    .keywords(Keywords::AURA);
}

/// 過去の版（パッチを戻したときの姿）。
/// 今の版は `register` にあり、旧版は丸ごと書く（`Ability` の木構造の差分は表現できない）。
/// コメントには旧版で変わった文の文面とパッチの定数だけを書く。
pub(crate) fn register_environments(r: &mut impl Registry) {
    // (card:10271120)：`PATCH_3_1` の変更前は【突進】が無い。
    // 能力は今の版と同じ。
    // 2コスト2/2は数値のパッチが戻す。
    r.environment(
        PATCH_3_1,
        10271120,
        &[],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::OwnSuperEvolvedFollower,
                Box::new(Seq(vec![AddToHand(PUPPET, 1.into()), Buff(Added, 3, 0)])),
            ),
        )],
    );
    // キーワードを書かないので、この版は【突進】を持たない（`CardDef::default()` の `Keywords::NONE`。キーワードもスクリプトが書き込む）。

    // (card:10274110)：`PATCH_3_1` の変更前は【進化時】の能力が無い。
    // 他の2つの能力は今の版と同じ。
    r.environment(
        PATCH_3_1,
        10274110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(VICTORIA, 1.into())),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::PUPPETRY),
                Grant(Entering, Keywords::WARD.into()),
            ),
        ],
    );

    // 《文面:10972310》
    // `PATCH_9_1` の変更前（文面はマガジンから）。
    // 今の版は「その後、」だが、旧版は引く枚数を置き換える。
    // 重複の判定は引く前に1度だけで、1枚か3枚を引く [rule:cond.highlander-at-play]。
    r.environment(
        PATCH_9_1,
        10972310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Discard(0),
                    Draw(Value::when(Cond::DeckHighlander, 3, 1)),
                ]),
            )
            .choose(AllyHandCard, 1),
        ],
    );

    // 《文面:10974110》
    // `PATCH_9_1` の変更前（文面はマガジンから）。2コスト2/2は数値のパッチが戻す。
    r.environment(
        PATCH_9_1,
        10974110,
        &[],
        vec![Ability::new(
            Evolve,
            Seq(vec![
                BanishDeck(CardFilter {
                    card: Some(CardId::new(10974110)),
                    ..CardFilter::ANY
                }),
                Afterwards(Box::new(If(
                    Cond::DeckHighlander,
                    Box::new(GainCrest {
                        crest: CUTTHROAT_CREST,
                        enemy: false,
                    }),
                ))),
            ]),
        )],
    )
    .keywords(Keywords::BANE);

    // 《文面:10271210》
    // `PATCH_7_2` の変更前。今の版との違いは【ファンファーレ】で加えるカードだけ。コスト2は数値のパッチが戻す。
    r.environment(
        PATCH_7_2,
        10271210,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(FUTURE_CORE, 1.into())),
            Ability::new(
                Engage(3),
                Seq(vec![
                    Destroy(This),
                    CopyChosenToBoard(0),
                    GrantText(Summoned, 2),
                ]),
            )
            .choose(
                AllyHandFollowerOfTribe {
                    tribe: Tribes::ARTIFACT,
                    max_cost: Some(5),
                },
                1,
            ),
            Ability::granted(Watch::on(Event::TurnEnd(TurnSide::Opponent)), Destroy(This)),
        ],
    );
}

/// デッキの【必殺】持ちネメシス・フォロワー。
const PORTAL_BANE_FOLLOWER: CardFilter = CardFilter {
    kind: Some(CardKind::Follower),
    class: Some(cardsim_core::Class::Portal),
    keywords: Keywords::BANE,
    ..CardFilter::ANY
};

/// 【融合】の能力：好きな枚数の素材を選ぶ（`Pick::Done` で選び終える）。
fn fusion(materials: ChoiceFilter, on_fused: Effect) -> Ability {
    Ability::new(Fused, on_fused).choose(materials, MAX_MATERIALS)
}

/// アーティファクトフォロワーかアーティファクトのアミュレット。
fn artifact(kind: Option<CardKind>) -> ChoiceFilter {
    FusionMaterial(FusionFilter::Kind {
        kind,
        class: None,
        tribe: Tribes::ARTIFACT,
    })
}

/// 【融合】アミュレット：素材はアミュレット（タイプは問わない）。
fn amulet_material() -> ChoiceFilter {
    FusionMaterial(FusionFilter::Kind {
        kind: Some(CardKind::Amulet),
        class: None,
        tribe: Tribes::NONE,
    })
}

/// 【融合】を持つカード（(card:11072110) の【進化時】）。
const FUSION_CARD: CardFilter = CardFilter {
    fusion: true,
    ..CardFilter::ANY
};

/// (card:90072110)・(card:90072120) の変身。
/// 融合に使ったカードのコストの合計が1なら α、2なら β、3以上なら γ になる。
///
/// 文面は `1 ⇒ α・2 ⇒ β・3以上 ⇒ γ` の表で、行を順に実行する文ではない。
/// そこで条件を大きい方から `IfElse` で入れ子にし、条件を1度だけ判定して、ちょうど1枚に変身させる。
/// 合計には、能力が始まったときに `Ctx::fused_cost` が記録した値を使う。
/// 変身で手札のカードが置き換わり（`Ctx::source` も移る）、変身後のカードは何を融合したかを知らないため。
fn transform_by_fused_cost() -> Effect {
    IfElse(
        Cond::FusedCostAtLeast(3),
        Box::new(TransformThis(DESTROY_ARTIFACT_GAMMA)),
        Box::new(IfElse(
            Cond::FusedCostAtLeast(2),
            Box::new(TransformThis(DESTROY_ARTIFACT_BETA)),
            Box::new(TransformThis(DESTROY_ARTIFACT_ALPHA)),
        )),
    )
}

/// 1回の【融合】の素材の上限（手札は9枚で、融合するカード自身は選べない）。
const MAX_MATERIALS: i32 = 8;

// クレスト：クレストを持つカードの id の末尾を2にしたもの。
const WINTRY_HEARTS_CREST: CardId = CardId::new(11174112);
const VESHA: CardId = CardId::new(11174120);
const CUTTHROAT_CREST: CardId = CardId::new(10974112);
const LO_CREST: CardId = CardId::new(10474112);
const SLOW_CREST: CardId = CardId::new(10574112);
const ACE_CREST: CardId = CardId::new(10174112);
const DIMENSION_STRANGER: CardId = CardId::new(11074120);
const DIMENSION_STRANGER_CREST: CardId = CardId::new(11074122);

const FUTURE_CORE: CardId = CardId::new(90071210);
const PAST_CORE: CardId = CardId::new(90071220);
const CASTLE_ARTIFACT: CardId = CardId::new(90072120);
const DESTROY_ARTIFACT_GAMMA: CardId = CardId::new(90073130);
const EXCEED_ARTIFACT: CardId = CardId::new(90074110);
const STEELCLAD_HORSEMAN: CardId = CardId::new(10072120);
const CLUMSY_PUPPET: CardId = CardId::new(10672110);
const INFERIOR_TOY: CardId = CardId::new(10671110);
const FOOLISH_WEAPON: CardId = CardId::new(10673110);
const DOPE_DANCER: CardId = CardId::new(10771120);
const KRATOS: CardId = CardId::new(10871110);
const PUPPET: CardId = CardId::new(90071110);
const IMPROVED_PUPPET: CardId = CardId::new(90071120);
const ANALYZE_ARTIFACT: CardId = CardId::new(90071130);
const ANCIENT_ARTIFACT: CardId = CardId::new(90071140);
const MYSTIC_ARTIFACT: CardId = CardId::new(90071150);
const RADIANT_ARTIFACT: CardId = CardId::new(90071160);
const ATTACK_ARTIFACT: CardId = CardId::new(90072110);
const DESTROY_ARTIFACT_ALPHA: CardId = CardId::new(90073110);
const DESTROY_ARTIFACT_BETA: CardId = CardId::new(90073120);
const ABYSS_OF_HEAVENLY_AXE: CardId = CardId::new(90074320);
const FIRING_PIN_JAILER: CardId = CardId::new(90074150);
const IMARI_GOBLIN: CardId = CardId::new(90074140);
const DOLL_SLAUGHTER: CardId = CardId::new(90072130);
const LOID: CardId = CardId::new(90074120);
const VICTORIA: CardId = CardId::new(90074130);
const WHITE_CHAPTER: CardId = CardId::new(90074210);
const BLACK_CHAPTER: CardId = CardId::new(90074220);
const SOUL_SOLO: CardId = CardId::new(90074310);
const FIA: CardId = CardId::new(10272110);
