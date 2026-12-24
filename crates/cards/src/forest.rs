//! エルフ（Forest）のカード。

use alloc::boxed::Box;
use alloc::vec;

use cardsim_core::effect::{Event, EvolveKind, FaithGain, Target::*};
use cardsim_core::{
    Ability, Actor, CardDb, CardFilter, CardId, CardKind, ChoiceFilter::*, Class, Cond, Effect::*,
    EvolutionKind, EvolutionMethod, FusionFilter, Keywords, Rewrite, Tribes, Trigger, Trigger::*,
    TurnSide, Until, Value, Watch, Zone,
};

use crate::Registry;
use crate::revision::{PATCH_4_2, PATCH_5_2, PATCH_6_2, PATCH_10_1};
use crate::tokens::{CLUE, SNOW_KNIGHT, SNOWMAN, WILD_SNOWMAN};

pub(crate) fn install(db: &mut CardDb) {
    register(db);
}

pub(crate) fn register(r: &mut impl Registry) {
    // 《文面:10114120》
    r.script(
        10114120,
        &[],
        vec![Ability::new(
            Fanfare,
            Transform(
                AllyHandCardsMatching(CardFilter {
                    class: Some(Class::Forest),
                    max_cost: Some(2),
                    ..Default::default()
                }),
                ROSE_STRIKE,
            ),
        )],
    )
    .keywords(Keywords::WARD)
    .rewrite(Rewrite::AttacksPerTurn(2));

    // 《文面:10111140》
    r.script(
        10111140,
        &[],
        vec![Ability::new(
            Fanfare,
            DrawFiltered(
                CardFilter {
                    kind: Some(CardKind::Follower),
                    cost: Some(Box::new(Value::Combo)),
                    ..Default::default()
                },
                1,
            ),
        )],
    );

    // 《文面:10011120》
    r.script(10011120, &[], vec![Ability::new(Fanfare, AddCombo(1))]);

    // 《文面:10011130》
    r.script(
        10011130,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::ComboAtLeast(3),
                    Box::new(EvolveTargets(This, EvolveKind::Evolve)),
                ),
            ),
            Ability::new(Trigger::strike(), Heal(OwnLeader, 2.into())),
        ],
    );

    // 《文面:10012110》
    r.script(
        10012110,
        &[],
        vec![
            Ability::new(Fanfare, Damage(Chosen(0), 3.into()))
                .choose(EnemyFollower, Value::when(Cond::ComboAtLeast(3), 1, 0)),
        ],
    );

    // 《文面:10412310》
    r.script(
        10412310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Damage(RandomEnemyFollowers(1), 2.into()),
                If(Cond::ComboAtLeast(5), Box::new(gain(KIRABOSHI_CREST))),
            ]),
        )],
    );
    // 《文面:10412312》
    r.script(
        KIRABOSHI_CREST.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Seq(vec![
                Damage(EnemyLeader, 1.into()),
                AddToHand(KIRABOSHI, 1.into()),
            ]),
        )],
    )
    .countdown(1);

    // 《文面:10512110》
    r.script(
        10512110,
        &[],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::ComboAtLeast(5),
                Box::new(Seq(vec![
                    Summon(BUDDING_BUDDIES, 1.into()),
                    EvolveTargets(Summoned, EvolveKind::Evolve),
                    EvolveTargets(This, EvolveKind::Evolve),
                ])),
            ),
        )],
    );

    // 《文面:10512310》
    r.script(
        10512310,
        &[],
        vec![Ability::new(
            Spell,
            Damage(
                EnemyFollowersAndLeader,
                Value::when(Cond::ComboAtLeast(3), 2, 1),
            ),
        )],
    );

    // 《文面:10513310》
    r.script(10513310, &[], vec![Ability::new(Spell, Draw(Value::Combo))]);

    // 《文面:10611120》
    r.script(
        10611120,
        &[],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::ComboAtLeast(3),
                Box::new(EvolveTargets(This, EvolveKind::Evolve)),
            ),
        )],
    );

    // 《文面:10712110》
    r.script(
        10712110,
        &[],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::ComboAtLeast(3),
                Box::new(Grant(This, Keywords::STORM.into())),
            ),
        )],
    );

    // 《文面:10712120》
    r.script(
        10712120,
        &[],
        vec![
            Ability::new(Fanfare, Seq(vec![Damage(Chosen(0), 4.into()), AddCombo(1)]))
                .choose(EnemyFollower, 1),
            Ability::new(Evolve, Seq(vec![Damage(Chosen(0), 4.into()), AddCombo(1)]))
                .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10712310》
    r.script(
        10712310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Heal(OwnLeader, 1.into()),
                If(Cond::ComboAtLeast(3), Box::new(gain(ANXIETY_CREST))),
            ]),
        )],
    );
    // 《文面:10712312》
    r.script(
        ANXIETY_CREST.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            AddToHand(MALICE_EXPANSION, 1.into()),
        )],
    )
    .countdown(1);

    // 《文面:10713110》
    r.script(
        10713110,
        &[],
        vec![
            Ability::new(Fanfare, Damage(Chosen(0), Value::ThisAtk)).choose(EnemyFollower, 1),
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                If(Cond::ComboAtLeast(3), Box::new(Draw(1.into()))),
            ),
        ],
    );

    // 《文面:10713310》
    r.script(
        10713310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Damage(RandomEnemyFollowers(1), 2.into()),
                If(Cond::ComboAtLeast(3), Box::new(gain(MALICE_CREST))),
            ]),
        )],
    );
    // 《文面:10713312》
    r.script(
        MALICE_CREST.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            AddToHand(ANXIETY_REDUCTION, 1.into()),
        )],
    )
    .countdown(1);

    // 《文面:10911110》
    r.script(
        10911110,
        &[],
        vec![Ability::new(
            Fanfare,
            If(Cond::ComboAtLeast(3), Box::new(Draw(1.into()))),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10912310》
    r.script(
        10912310,
        &[],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    Damage(RandomEnemyFollowers(1), 4.into()),
                    Seq(vec![
                        AddToHand(FOREST_MYSTERY, 1.into()),
                        AddToHand(FAIRY, 1.into()),
                    ]),
                ]),
            )
            .choose(Mode(2), Value::when(Cond::ComboAtLeast(3), 2, 1)),
        ],
    );

    // 《文面:10913110》
    r.script(
        10913110,
        &[],
        vec![
            Ability::new(Fanfare, If(Cond::ComboAtLeast(3), Box::new(Draw(2.into())))),
            Ability::new(
                Evolve,
                Seq(vec![
                    Buff(Chosen(0), 1, 1),
                    Grant(Chosen(0), Keywords::RUSH.into()),
                ]),
            )
            .choose(OtherAllyFollower, 1),
        ],
    );

    // 《文面:10914110》
    r.script(
        10914110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Damage(Chosen(0), 4.into()),
                    If(
                        Cond::ComboAtLeast(3),
                        Box::new(Damage(EnemyFollowers, 4.into())),
                    ),
                ]),
            )
            .choose(EnemyFollower, Value::when(Cond::ComboAtLeast(3), 0, 1)),
            Ability::new(SuperEvolve, Grant(This, Keywords::STORM.into())),
        ],
    );

    // 《文面:10011110》
    r.script(
        10011110,
        &[],
        vec![Ability::new(Fanfare, AddToHand(FAIRY, 2.into()))],
    );

    // 《文面:10011210》
    r.script(
        10011210,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(FAIRY, 1.into())),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::PIXIE),
                Damage(RandomEnemyFollowers(1), 1.into()),
            ),
        ],
    )
    .countdown(2);

    // 《文面:10411110》
    // フォロワーとリーダーは同じ段で回復する [rule:damage.heal-followers-and-leader]。
    r.script(
        10411110,
        &[],
        vec![Ability::new(
            Trigger::strike(),
            Heal(AllyFollowersAndLeader, 3.into()),
        )],
    )
    .rewrite(Rewrite::AttacksPerTurn(2));

    // 《文面:10411120》
    r.script(
        10411120,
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
                Damage(EnemyFollowers, 1.into()),
            ),
        ],
    );

    // 《文面:10411310》
    r.script(
        10411310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Damage(Chosen(0), 4.into()),
                    If(Cond::OwnEvolvedFollower, Box::new(Draw(1.into()))),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10412120》
    r.script(
        10412120,
        &[],
        vec![Ability::new(
            Fanfare,
            Grant(AllyFollowers, Keywords::BARRIER.into()),
        )],
    );

    // 《文面:10413110》
    r.script(
        10413110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    If(
                        Cond::GaugeAtLeast(10),
                        Box::new(EvolveTargets(This, EvolveKind::Evolve)),
                    ),
                    If(
                        Cond::GaugeAtLeast(15),
                        Box::new(Damage(EnemyLeader, 3.into())),
                    ),
                ]),
            ),
            Ability::new(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either,
                }),
                Repeat(7, Box::new(Damage(RandomEnemyFollowers(1), 1.into()))),
            ),
        ],
    );

    // 《文面:10413310》
    r.script(
        10413310,
        &[],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    Seq(vec![Draw(1.into()), Heal(OwnLeader, 1.into())]),
                    Seq(vec![
                        Buff(AllyFollowers, 1, 0),
                        Grant(AllyFollowers, Keywords::RUSH.into()),
                    ]),
                    Seq(vec![
                        Buff(AllyFollowers, 0, 1),
                        Grant(AllyFollowers, Keywords::WARD.into()),
                    ]),
                ]),
            )
            .choose(Mode(3), Value::when(Cond::GaugeAtLeast(15), 3, 1)),
        ],
    );

    // 《文面:10511110》
    r.script(10511110, &[], vec![Ability::new(Evolve, Draw(1.into()))])
        .keywords(Keywords::AMBUSH);

    // 《文面:10511120》
    r.script(
        10511120,
        &[],
        vec![
            Ability::new(Fanfare, Summon(FAIRY, 1.into())),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::PIXIE),
                Damage(EnemyLeader, 1.into()),
            ),
            Ability::new(Evolve, Summon(FAIRY, 1.into())),
        ],
    );

    // 《文面:10512120》
    r.card(10512120)
        .keywords(Keywords::RUSH | Keywords::BANE | Keywords::DRAIN);

    // 《文面:10513110》
    r.script(
        10513110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(FAIRY, 3.into())),
            Ability::new(Evolve, Summon(FAIRY, 3.into())),
            Ability::new(
                SuperEvolve,
                Grant(AllyFollowersOfTribe(Tribes::PIXIE), Keywords::BANE.into()),
            ),
        ],
    );

    // 《文面:10611110》
    r.script(
        10611110,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(VERDANT_FAIRY, 1.into())),
            Ability::new(Evolve, Summon(VERDANT_FAIRY, 1.into())),
        ],
    );

    // 《文面:10611310》
    r.script(
        10611310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Damage(EnemyFollowers, 4.into()),
                Summon(VERDANT_FAIRY, 2.into()),
            ]),
        )],
    );

    // 《文面:10612110》
    r.script(
        10612110,
        &[],
        vec![Ability::new(Fanfare, AddToHand(VERDANT_FAIRY, 1.into()))],
    );

    // 《文面:10612120》
    r.card(10612120).keywords(Keywords::STORM);

    // 《文面:10613310》
    r.script(
        10613310,
        &[],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    Destroy(RandomEnemyMaxAtk(1)),
                    Summon(VERDANT_FAIRY, 1.into()),
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:10614110》
    r.script(
        10614110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(VERDANT_FAIRY, 3.into())),
            Ability::new(SuperEvolve, Destroy(Chosen(0))).choose(EnemyFollower, 1),
        ],
    )
    .rewrite(Rewrite::AttacksPerTurn(2));

    // 《文面:10811120》
    r.script(
        10811120,
        &[],
        vec![
            Ability::new(Fanfare, Summon(FAIRY, 2.into())),
            Ability::new(Evolve, Summon(FAIRY, 2.into())),
        ],
    );

    // 《文面:10812120》
    r.script(
        10812120,
        &[],
        vec![Ability::new(Fanfare, Summon(MITZELL, 1.into()))],
    )
    .keywords(Keywords::RUSH | Keywords::BANE);

    // 《文面:10812310》
    r.script(
        10812310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![Destroy(Chosen(0)), Heal(OwnLeader, 2.into())]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10813110》
    r.script(
        10813110,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                Summon(LYCORIS, 1.into()),
                Grant(AllyFollowers, Keywords::BARRIER.into()),
            ]),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:10814110》
    r.script(
        10814110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![Destroy(Chosen(0)), Buff(OtherAllyFollowers, 1, 1)]),
            )
            .choose(EnemyFollower, 1),
        ],
    )
    .keywords(Keywords::WARD | Keywords::STORM);

    // 《文面:10911120》
    r.card(10911120).keywords(Keywords::INTIMIDATE);

    // 《文面:10911210》
    r.script(
        10911210,
        &[],
        vec![Ability::new(
            Watch::on(Event::Entered)
                .by(Actor::Enemy)
                .kind(CardKind::Follower),
            Seq(vec![Destroy(Entering), Destroy(This)]),
        )],
    );

    // 《文面:10511310》
    r.script(
        10511310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                SplitDamage(EnemyFollowers, 3.into()),
                AddToHand(FAIRY, 1.into()),
            ]),
        )],
    );

    // 《文面:10514120》
    let miroku_modes = Modes(vec![
        AddToHand(FAIRY, 2.into()),
        RecoverPp(2.into()),
        SplitDamage(EnemyFollowers, 3.into()),
    ]);
    r.script(
        10514120,
        &[],
        vec![
            Ability::new(Fanfare, miroku_modes.clone()).choose(Mode(3), 1),
            Ability::new(Evolve, miroku_modes).choose(Mode(3), 1),
        ],
    );

    // 《文面:10714120》
    r.script(
        10714120,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(FOREST_MYSTERY, 2.into())),
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                SplitDamage(EnemyFollowers, Value::ThisAtk),
            ),
            Ability::new(SuperEvolve, gain(ROKUOU_CREST)),
        ],
    );
    // 《文面:10714122》
    r.script(
        ROKUOU_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            If(
                Cond::ComboAtLeast(3),
                Box::new(AddToHand(FOREST_MYSTERY, 1.into())),
            ),
        )],
    )
    .countdown(3);

    // 《文面:10012120》
    r.script(
        10012120,
        &[],
        vec![Ability::new(SuperEvolve, ReturnToHand(Chosen(0))).choose(EnemyFollower, 1)],
    )
    .keywords(Keywords::STORM);

    // 《文面:10012310》
    r.script(
        10012310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    ReturnToHand(Chosen(0)),
                    Damage(RandomEnemyFollowers(1), 2.into()),
                ]),
            )
            .choose(AllyCard, 1),
        ],
    );

    // 《文面:10412110》
    r.script(
        10412110,
        &[8],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::Enhanced(8),
                    Box::new(Seq(vec![PutFromHand(0), ReturnToHand(This)])),
                ),
            )
            .choose(AllyHandFollower, Value::when(Cond::Enhanced(8), 1, 0)),
        ],
    );

    // 《文面:10711120》
    r.script(
        10711120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![HandToDeck(0), AddToHand(FAIRY, 2.into())]),
            )
            .choose(AllyHandCard, 1),
        ],
    );

    // 《文面:10711310》
    r.script(
        10711310,
        &[],
        vec![Ability::new(Spell, Seq(vec![HandToDeck(0), Draw(2.into())])).choose(AllyHandCard, 2)],
    );

    // 《文面:10811130》
    r.script(
        10811130,
        &[],
        vec![
            Ability::new(Fanfare, Seq(vec![HandToDeck(0), Draw(1.into())])).choose(AllyHandCard, 1),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10913310》
    r.script(
        10913310,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)).at(Zone::HAND),
                If(Cond::ComboAtLeast(3), Box::new(ModifyCost(This, -1))),
            ),
            Ability::new(Spell, Seq(vec![Destroy(Chosen(0)), Draw(1.into())]))
                .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10612310》
    r.script(
        10612310,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either,
                })
                .by(Actor::Ally)
                .at(Zone::HAND)
                .kind(CardKind::Follower),
                ModifyCost(This, -1),
            ),
            Ability::new(Spell, Draw(2.into())),
        ],
    );

    // 《文面:10914120》
    r.script(
        HIEN.raw(),
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Played).by(Actor::Ally).at(Zone::HAND),
                ModifyCostUntilEndOfTurn(This, -1),
            ),
            Ability::new(Fanfare, Damage(Chosen(0), 4.into())).choose(EnemyFollower, 1),
            Ability::new(Trigger::last_words(), Summon(HIEN, 1.into())),
        ],
    );

    // 《文面:10812110》
    r.script(
        10812110,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::StatRaised),
                OncePerTurn(Box::new(Summon(FAIRY, 1.into()))),
            ),
            Ability::new(Trigger::last_words(), AddToHand(FAIRY, 1.into())),
        ],
    );

    // 《文面:10814120》
    r.script(
        10814120,
        &[4],
        vec![
            Ability::new(
                Fanfare,
                If(Cond::Enhanced(4), Box::new(Buff(AllyFollowers, 1, 1))),
            ),
            Ability::new(
                Watch::on(Event::StatRaised),
                OncePerTurn(Box::new(AddToHand(EVE, 1.into()))),
            ),
        ],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10813310》
    r.script(
        10813310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                SummonFromDeck {
                    filter: CardFilter {
                        kind: Some(CardKind::Follower),
                        max_cost: Some(2),
                        ..Default::default()
                    },
                    count: 2,
                    distinct: true,
                },
                Buff(AllyFollowers, 1, 1),
            ]),
        )],
    );

    // 《文面:10912120》
    r.script(
        10912120,
        &[],
        vec![
            Ability::new(Fanfare, CopyEnemyHand(1)),
            Ability::new(Evolve, CopyEnemyHand(1)),
        ],
    );

    // 《文面:10514110》
    // 「それ」は同じ超進化の【進化時】で加えたコピー [rule:referent.evolve-and-super]。
    r.script(
        10514110,
        &[],
        vec![
            Ability::new(Fanfare, BuffX(This, Value::Combo, Value::Combo)),
            Ability::new(Evolve, Seq(vec![DiscardHand, CopyEnemyDeck(6)])),
            Ability::new(SuperEvolve, ModifyCost(AddedThisActivation, -1)),
        ],
    );

    // 《文面:10912110》
    r.script(
        10912110,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                AddToHand(FAIRY, 1.into()),
                If(
                    Cond::ComboAtLeast(3),
                    Box::new(Grant(Added, Keywords::BANE.into())),
                ),
            ]),
        )],
    );

    // 《文面:90011310》
    r.script(
        FOREST_MYSTERY.raw(),
        &[],
        vec![Ability::new(Spell, Heal(OwnLeader, 1.into()))],
    );

    // 《文面:90011110》
    r.card(FAIRY.raw()).keywords(Keywords::RUSH);

    // 《文面:90011120》
    r.script(
        VERDANT_FAIRY.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            EvolveTargets(This, EvolveKind::Evolve),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:90014110》
    r.card(EVE.raw()).keywords(Keywords::WARD | Keywords::STORM);

    // 《文面:10414120》
    r.script(
        10414120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Repeat(2, Box::new(Damage(RandomEnemyFollowers(1), 4.into()))),
            ),
            Ability::new(SuperEvolve, gain(YUELSOCIE_CREST)),
        ],
    );

    // 《文面:10414122》
    r.script(
        YUELSOCIE_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::Played)
                .by(Actor::OtherAlly)
                .kind(CardKind::Follower),
            OncePerTurn(Box::new(EvolveTargets(Entering, EvolveKind::Evolve))),
        )],
    )
    .countdown(4);

    // 《文面:90014310》
    r.script(
        90014310,
        &[],
        vec![Ability::new(Spell, Damage(Chosen(0), 3.into())).choose(EnemyFollowerOrLeader, 1)],
    );

    // 《文面:90014320》
    r.script(
        DEATH_STRIKE.raw(),
        &[],
        vec![
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)).at(Zone::HAND),
                ModifyCost(This, -1),
            ),
            Ability::new(
                Spell,
                Damage(
                    EnemyLeader,
                    Value::when(Cond::OwnNamedOnBoard(EZDEA), 20, 6),
                ),
            ),
        ],
    );

    // 《文面:10711110》
    // コピーはかかっている効果を引き継ぎ、手札での強化もコピーする 《用語集:コピー》。`CopyToBoard(This)` で作る。
    r.script(
        10711110,
        &[],
        vec![Ability::new(Fanfare, CopyToBoard(This, 1.into()))],
    )
    .keywords(Keywords::WARD | Keywords::RUSH)
    .rewrite(Rewrite::DamageCap { at_least: 4, to: 3 });

    // 《文面:10414110》
    // EPは最初のEP（2）を超えない [rule:zones.ep-recover-cap]。
    r.script(
        10414110,
        &[],
        vec![Ability::new(
            Fanfare,
            If(Cond::GaugeAtLeast(10), Box::new(RecoverEp(1))),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10613110》
    r.script(
        10613110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(VERDANT_FAIRY, 1.into())),
            // 「味方のフォロワーが進化した」ときの効果。
            // EP・SEP・効果のどの進化でも働き、超進化も進化として数える [rule:evolve.ally-evolved-any]。
            Ability::new(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either,
                })
                .by(Actor::Ally)
                .kind(CardKind::Follower),
                Heal(OwnLeader, 1.into()),
            ),
        ],
    );

    // 《文面:10614120》
    r.script(
        10614120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                PayFaith {
                    cost: 10,
                    then: Box::new(Seq(vec![
                        AddToHand(ABYSS_OF_HEAVENLY_SPEAR, 1.into()),
                        GrantFaith(1),
                    ])),
                },
            ),
            // 信仰に付与する（index 1）。
            // カードの上では働かない（`AbilityHome::Faith`）。
            // リーダーエリアの信仰からだけ働く。
            Ability::faith(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either,
                })
                .by(Actor::Ally)
                .kind(CardKind::Follower),
                Damage(EnemyLeader, 1.into()),
            ),
        ],
    )
    .keywords(Keywords::DRAIN)
    .faith(0, FaithGain::AllyEvolved);

    // 《文面:90014330》
    // 効果による進化なので【進化時】は働かない [rule:evolve.on-evolve-triggers]。
    r.script(
        ABYSS_OF_HEAVENLY_SPEAR.raw(),
        &[],
        vec![
            Ability::new(Spell, EvolveTargets(Chosen(0), EvolveKind::Evolve))
                .choose(OtherAllyUnevolvedFollower, 1),
        ],
    );

    // 《文面:10714110》
    r.script(
        10714110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    BuffX(Chosen(0), 0.into(), Value::Neg(Box::new(Value::ThisAtk))),
                    AddCombo(1),
                ]),
            )
            .choose(EnemyFollower, 1),
            Ability::new(Evolve, gain(DUST_DAZE_CREST)),
        ],
    );

    // 《文面:10714112》
    // デッキのカードは変更を持ち、引いたときに引き継ぐ [rule:deck.buff-followers]。
    r.script(
        DUST_DAZE_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            If(Cond::ComboAtLeast(3), Box::new(BuffDeckFollowers(1, 1))),
        )],
    )
    .countdown(3);

    // 《文面:10811110》
    // 解決時に数える。Xが0以下なら何も破壊しない。自分の場の枚数にはこのカード自身も含む [rule:cond.board-difference-at-resolve]。
    r.script(
        10811110,
        &[],
        vec![Ability::new(
            Fanfare,
            DestroyRandomEnemyFollowers(Value::EnemyMinusAllyFollowerCount),
        )],
    );

    // 《文面:10111110》
    r.script(
        10111110,
        &[],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::ComboAtLeast(3),
                Box::new(Buff(OtherAllyFollowers, 1, 1)),
            ),
        )],
    );

    // 《文面:10111120》
    r.script(
        10111120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![Summon(FAIRY, 1.into()), AddToHand(FAIRY, 1.into())]),
            ),
            Ability::new(
                Evolve,
                Seq(vec![Summon(FAIRY, 1.into()), AddToHand(FAIRY, 1.into())]),
            ),
        ],
    );

    // 《文面:10111130》
    // 《カードQ&A:10111130》 手札9枚でプレイすると9回復。
    // プレイしたカードは抜け、この能力で引いたカードは数える。
    r.script(
        10111130,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                Draw(1.into()),
                Heal(OwnLeader, Value::HandCount(CardFilter::default())),
            ]),
        )],
    );

    // 《文面:10111150》
    r.script(
        10111150,
        &[],
        vec![Ability::new(
            Fanfare,
            IfElse(
                Cond::ComboAtLeast(3),
                Box::new(Damage(RandomEnemyFollowers(3), 3.into())),
                Box::new(Damage(RandomEnemyFollowers(1), 3.into())),
            ),
        )],
    );

    // 《文面:10111310》
    r.script(
        10111310,
        &[],
        vec![Ability::new(Spell, AddToHand(FAIRY, 2.into()))],
    );

    // 《文面:10112110》
    r.script(
        10112110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![Destroy(Chosen(0)), Heal(OwnLeader, 2.into())]),
            )
            .choose(EnemyFollower, 1),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10112120》
    r.script(
        10112120,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            AddToHand(FAIRY, 1.into()),
        )],
    );

    // 《文面:10112130》
    r.script(
        10112130,
        &[],
        vec![
            Ability::new(Fanfare, ReturnToHand(Chosen(0))).choose(AllyCard, 1),
            Ability::new(SuperEvolve, RecoverPp(3.into())),
        ],
    );

    // 《文面:10112210》
    r.script(
        10112210,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    AddToHand(FAIRY, 1.into()),
                    If(
                        Cond::ComboAtLeast(3),
                        Box::new(AddToHand(FOREST_MYSTERY, 1.into())),
                    ),
                ]),
            ),
            // 文面にコストの記載が無い【アクト】は0 [rule:amulet.act-free]。
            Ability::new(Engage(0), Seq(vec![Destroy(This), Buff(Chosen(0), 1, 1)]))
                .choose(AllyFollower, 1),
        ],
    );

    // 《文面:10112310》
    r.script(
        10112310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![AddToHand(FOREST_MYSTERY, 1.into()), Draw(1.into())]),
        )],
    );

    // 《文面:10113110》
    // 《カードQ&A:10113110》 体力1になったフォロワーを進化させると+2/+2、超進化なら+3/+3。
    // 体力は今の体力と最大値の両方を1にする [rule:stats.set-life]。
    r.script(
        10113110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::ComboAtLeast(3),
                    Box::new(SetStats {
                        target: Chosen(0),
                        atk: None,
                        life: Some(1.into()),
                    }),
                ),
            )
            .choose(EnemyFollower, Value::when(Cond::ComboAtLeast(3), 1, 0)),
            Ability::new(
                Evolve,
                Seq(vec![Draw(1.into()), Damage(Chosen(0), 1.into())]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10113120》
    // 《カードQ&A:10113120》 右のフォロワーから順に、体力と同じ数までダメージを振り分ける。
    // 相手が体力3・3・2の3枚でXが7なら、右から3・3・1ダメージ。
    r.script(
        10113120,
        &[],
        vec![
            Ability::new(Fanfare, Draw(2.into())),
            Ability::new(
                Evolve,
                SplitDamage(EnemyFollowers, Value::HandCount(CardFilter::default())),
            ),
        ],
    );

    // 《文面:10113130》
    // 《用語集:場を離れる》 破壊・消滅・手札やデッキへの移動を含み、変身は含まない。
    // 《カードQ&A:10113130》 相手のターン中に破壊されても-1。
    r.script(
        10113130,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Left)
                    .by(Actor::Ally)
                    .at(Zone::FIELD.union(Zone::HAND))
                    .kind(CardKind::Follower),
                ModifyCost(This, -1),
            ),
            Ability::new(Fanfare, Damage(Chosen(0), 4.into())).choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10113140》
    r.script(
        10113140,
        &[],
        vec![Ability::new(Fanfare, BuffX(This, Value::Combo, 0.into()))],
    )
    .keywords(Keywords::STORM);

    // 《文面:10113210》
    r.script(
        10113210,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                If(Cond::ComboAtLeast(3), Box::new(Draw(1.into()))),
            ),
            Ability::new(Engage(0), Seq(vec![Destroy(This), ReturnToHand(Chosen(0))]))
                .choose(AllyCard, 1),
        ],
    );

    // 《文面:10114110》
    r.script(
        10114110,
        &[],
        vec![
            Ability::new(Fanfare, gain(ARIA_CREST)),
            Ability::new(Evolve, Summon(FAIRY, 3.into())),
        ],
    );

    // 《文面:10114112》
    r.script(
        ARIA_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::Entered)
                .by(Actor::Ally)
                .kind(CardKind::Follower)
                .tribe(Tribes::PIXIE),
            Grant(Entering, Keywords::STORM.into()),
        )],
    );

    // 《文面:10114130》
    // （Xは2回とも解決のときに数え直す。）
    r.script(
        10114130,
        &[],
        vec![
            Ability::new(Fanfare, BuffX(This, fairy_hand(), fairy_hand())),
            Ability::new(
                Evolve,
                RepeatX(
                    fairy_hand(),
                    Box::new(Damage(RandomEnemyFollowers(1), 1.into())),
                ),
            ),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10211110》
    r.card(10211110).keywords(Keywords::RUSH);

    // 《文面:10211120》
    r.script(
        10211120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Damage(Chosen(0), 4.into()),
                    If(
                        Cond::ComboAtLeast(3),
                        Box::new(Damage(EnemyFollowers, 4.into())),
                    ),
                ]),
            )
            .choose(EnemyFollower, Value::when(Cond::ComboAtLeast(3), 0, 1)),
        ],
    );

    // 《文面:10211310》
    r.script(
        10211310,
        &[],
        vec![Ability::new(Spell, Summon(GENTLE_TRENT, 3.into()))],
    );

    // 《文面:10212110》
    r.script(
        10212110,
        &[],
        vec![Ability::new(Fanfare, Summon(BABY_CARBUNCLE, 2.into()))],
    )
    .keywords(Keywords::WARD);

    // 《文面:10212120》
    r.script(
        10212120,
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
            Ability::new(Fanfare, AddToHand(FAIRY, 1.into())),
        ],
    );

    // 《文面:10212310》
    // （回数を1と2で切り替える `RepeatX`。同じ形の文面の(card:10952310) も `RepeatX`。）
    r.script(
        10212310,
        &[],
        vec![Ability::new(
            Spell,
            RepeatX(
                Value::when(Cond::ComboAtLeast(3), 2, 1),
                Box::new(Damage(RandomEnemyFollowers(1), 2.into())),
            ),
        )],
    );

    // 《文面:10213110》
    r.script(
        10213110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(FAIRY, 2.into())),
            Ability::new(Evolve, Buff(AllyFollowersOfTribe(Tribes::PIXIE), 1, 0)),
        ],
    );

    // 《文面:10213310》
    r.script(
        10213310,
        &[],
        vec![
            Ability::new(Fused, Seq(vec![])).choose(
                FusionMaterial(FusionFilter::Kind {
                    kind: None,
                    class: Some(Class::Forest),
                    tribe: Tribes::NONE,
                }),
                MAX_FUSION_MATERIALS,
            ),
            Ability::new(Spell, Draw(Value::when(Cond::FusedKindsAtLeast(1), 2, 1))),
        ],
    );

    // 《文面:10214110》
    r.script(
        10214110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![Summon(FAIRY, 1.into()), gain(TITANIA_CREST)]),
            ),
            Ability::new(Evolve, Transform(Chosen(0), FAIRY)).choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10214112》
    r.script(
        TITANIA_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnStart(TurnSide::Own)),
            AddToHand(FAIRY, 1.into()),
        )],
    );

    // 《文面:10311110》
    r.script(
        10311110,
        &[],
        vec![
            Ability::new(Fanfare, Buff(Chosen(0), 0, -1)).choose(EnemyFollower, 1),
            Ability::new(Evolve, Buff(Chosen(0), 0, -1)).choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10311120》
    r.script(
        10311120,
        &[],
        vec![Ability::new(
            Watch::on(Event::Entered)
                .by(Actor::Ally)
                .kind(CardKind::Follower)
                .tribe(Tribes::PIXIE),
            Buff(This, 1, 0),
        )],
    );

    // 《文面:10311310》
    r.script(
        10311310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Damage(Chosen(0), 4.into()),
                    If(Cond::ComboAtLeast(3), Box::new(Draw(1.into()))),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10312110》
    r.script(
        10312110,
        &[],
        vec![
            Ability::new(Fanfare, Buff(EnemyFollowers, 0, -3)),
            Ability::new(SuperEvolve, Buff(EnemyFollowers, 0, -3)),
        ],
    );

    // 《文面:10312120》
    r.script(
        10312120,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Seq(vec![
                AddToHand(FOREST_MYSTERY, 1.into()),
                AddToHand(FAIRY, 1.into()),
            ]),
        )],
    );

    // 《文面:10312210》
    r.script(
        10312210,
        &[],
        vec![
            Ability::new(Fanfare, Seq(vec![Discard(0), Draw(2.into())])).choose(AllyHandCard, 1),
            Ability::new(Engage(0), Seq(vec![Destroy(This), Buff(Chosen(0), 0, -2)]))
                .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10313110》
    // 《FAQ:bf7m_i6su》 コピーは作った時点のステータスをコピーするので4/6 → 4/5 → 4/4 …と積み重なり、コピー自身の「これが場に出たとき」も働く。
    // 場の上限5まで。
    r.script(
        10313110,
        &[],
        vec![Ability::new(
            Watch::on(Event::Entered),
            Seq(vec![CopyToBoard(This, 1.into()), Buff(Summoned, 0, -1)]),
        )],
    )
    .keywords(Keywords::RUSH | Keywords::WARD);

    // 《文面:10313310》
    r.script(
        10313310,
        &[],
        vec![Ability::new(
            Spell,
            RepeatX(Value::Combo, Box::new(Buff(RandomEnemyFollowers(1), 0, -1))),
        )],
    );

    // 《文面:10314110》
    // 体力が「-された」は、-X/-Yの効果だけ。
    // ダメージは別の出来事なので働かない [rule:stat-down.life-only]。
    // 相手の場で下がったときだけ働き、自分のフォロワーが下がっても働かない。
    r.script(
        10314110,
        &[],
        vec![
            Ability::new(Fanfare, Buff(EnemyFollowers, 0, -2)),
            Ability::new(
                Watch::on(Event::LifeLowered)
                    .by(Actor::Enemy)
                    .kind(CardKind::Follower),
                OncePerTurn(Box::new(Heal(OwnLeader, 1.into()))),
            ),
            Ability::new(
                SuperEvolve,
                GainCrest {
                    crest: KURURU_CREST,
                    enemy: true,
                },
            ),
        ],
    )
    .keywords(Keywords::AMBUSH);

    // 《文面:10314112》
    r.script(
        KURURU_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::Entered)
                .by(Actor::OtherAlly)
                .kind(CardKind::Follower),
            Buff(Entering, -1, -1),
        )],
    )
    .countdown(2);

    // 《文面:10314120》
    // 加えるのは(card:90014320)。
    r.script(
        EZDEA.raw(),
        &[],
        vec![
            Ability::new(Fanfare, Buff(Chosen(0), 0, -6)).choose(EnemyFollower, 1),
            Ability::new(Evolve, AddToHand(DEATH_STRIKE, 1.into())),
        ],
    );

    // 《文面:10214120》
    // 与えたテキストの「ターン終了時」はお互いのターン終了時に働く 《カードQ&A:10214120》。
    r.script(
        10214120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Grant(
                    Chosen(0),
                    Rewrite::CannotAttack.until(Until::OpponentTurnEnd),
                ),
            )
            .choose(EnemyFollower, 2),
            Ability::new(SuperEvolve, GrantText(Chosen(0), 2)).choose(EnemyFollower, 2),
            // 与えるテキスト（このカード自身は働かない）。「自分」は与えられたカードの持ち主。
            Ability::granted(
                Watch::on(Event::TurnEnd(TurnSide::Either)),
                Seq(vec![Damage(OwnLeader, 1.into()), Damage(This, 2.into())]),
            ),
        ],
    );

    // 《文面:11011110》
    r.script(
        11011110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(CLUE, 1.into())),
            Ability::new(
                Evolve,
                If(
                    Cond::OwnCardsOfOriginalCostAtLeast {
                        cost: 1,
                        count: 2,
                        other: false,
                    },
                    Box::new(Heal(OwnLeader, 2.into())),
                ),
            ),
        ],
    );

    // 《文面:11011120》
    fn summon_pack_servant() -> cardsim_core::Effect {
        Summon(PACK_SERVANT, 2.into())
    }
    r.script(
        PACK_SERVANT.raw(),
        &[],
        vec![
            Ability::new(Fanfare, summon_pack_servant()),
            Ability::new(Evolve, summon_pack_servant()),
        ],
    )
    .keywords(Keywords::RUSH);

    // 《文面:11011310》
    r.script(
        11011310,
        &[6],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Summon(FAIRY, Value::when(Cond::Enhanced(6), 3, 1)),
                EvolveTargets(Summoned, EvolveKind::Evolve),
            ]),
        )],
    );

    // 《文面:11012110》
    r.script(
        CURIOUS_RAT.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::Entered),
            If(
                Cond::OwnCardsOfOriginalCostAtLeast {
                    cost: 1,
                    count: 2,
                    other: true,
                },
                Box::new(Buff(This, 2, 1)),
            ),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:11012120》
    r.script(
        11012120,
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Seq(vec![
                AddToHand(FOREST_MYSTERY, 1.into()),
                AddToHand(FAIRY, 1.into()),
            ]),
        )],
    );

    // 《文面:11012310》
    r.script(
        11012310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![Summon(CLUE, 1.into()), gain(BEAST_MEMOIR_CREST)]),
        )],
    );
    // 《文面:11012312》
    r.script(
        BEAST_MEMOIR_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnStart(TurnSide::Own)),
            Summon(CURIOUS_RAT, 1.into()),
        )],
    )
    .countdown(2);

    // 《文面:11013110》
    r.script(
        PARTNER_DOG.raw(),
        &[],
        vec![
            Ability::new(Fanfare, Summon(CLUE, 1.into())),
            Ability::new(
                Evolve,
                If(
                    Cond::OwnCardsOfOriginalCostAtLeast {
                        cost: 1,
                        count: 2,
                        other: false,
                    },
                    Box::new(Summon(CURIOUS_RAT, 1.into())),
                ),
            ),
        ],
    )
    .keywords(Keywords::STORM);

    // 《文面:11013310》
    r.script(
        11013310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Damage(RandomEnemyFollowers(1), 5.into()),
                AddToHand(CURIOUS_RAT, 1.into()),
                If(
                    Cond::OwnCardsOfOriginalCostAtLeast {
                        cost: 1,
                        count: 2,
                        other: false,
                    },
                    Box::new(Grant(Added, Keywords::STORM.into())),
                ),
            ]),
        )],
    );

    // 《文面:11014110》
    r.script(
        11014110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(PARTNER_DOG, 1.into()),
                    Summon(CURIOUS_RAT, 1.into()),
                ]),
            ),
            Ability::new(SuperEvolve, Buff(OtherAllyFollowers, 2, 0)),
        ],
    );

    // 《文面:11014120》
    r.script(
        11014120,
        &[],
        vec![
            Ability::new(Fanfare, draw_and_put_forest_followers()),
            Ability::new(SuperEvolve, draw_and_put_forest_followers()),
        ],
    );

    // 《文面:11111110》
    r.script(
        11111110,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(FAIRY, 2.into())),
            Ability::new(
                Evolve,
                BuffX(This, Value::OtherAllyCardCount, Value::OtherAllyCardCount),
            ),
        ],
    );

    // 《文面:11111120》
    r.script(
        11111120,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Damage(EnemyLeader, 6.into()),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:11111310》
    r.script(
        11111310,
        &[],
        vec![Ability::new(Spell, gain(SCALE_SPREAD_CREST))],
    );

    // 《文面:11111312》
    r.script(
        SCALE_SPREAD_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Buff(EnemyFollowers, 0, -5),
        )],
    )
    .countdown(2);

    // 《文面:11112110》
    r.script(
        11112110,
        &[],
        vec![
            Ability::new(Fanfare, Grant(Chosen(0), Keywords::BARRIER.into()))
                .choose(OtherAllyFollower, 1),
        ],
    );

    // 《文面:11112120》
    r.script(
        11112120,
        &[2],
        vec![Ability::new(
            Fanfare,
            If(Cond::Enhanced(2), Box::new(Summon(SNOWMAN, 1.into()))),
        )],
    );

    // 《文面:11112310》
    r.script(
        11112310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Damage(Chosen(0), 4.into()),
                    DrawFiltered(
                        CardFilter {
                            kind: Some(CardKind::Spell),
                            ..CardFilter::ANY
                        },
                        1,
                    ),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:11113110》
    r.script(
        11113110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(SNOWMAN, 1.into())),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(Tribes::SNOWMAN),
                Seq(vec![
                    Buff(Entering, 1, 0),
                    Grant(Entering, Keywords::RUSH.into()),
                ]),
            ),
            Ability::new(
                Evolve,
                Seq(vec![
                    AddToHand(WILD_SNOWMAN, 1.into()),
                    AddToHand(SNOW_KNIGHT, 1.into()),
                ]),
            ),
        ],
    );

    // 《文面:11113310》
    r.script(
        11113310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    ReturnToHand(Chosen(0)),
                    If(Cond::ComboAtLeast(3), Box::new(Draw(1.into()))),
                ]),
            )
            .choose(AllyCard, 1),
        ],
    );

    // 《文面:11114110》
    r.script(
        11114110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(SNOWMAN, 1.into()),
                    EvolveTargets(Summoned, EvolveKind::Evolve),
                ]),
            ),
            Ability::new(Evolve, gain(RAYNE_CREST)),
            Ability::new(SuperEvolve, AddCrestCountdown(RAYNE_CREST, -2)),
        ],
    );

    // 《文面:11114112》
    r.script(
        RAYNE_CREST.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Seq(vec![
                Summon(SNOWMAN, 1.into()),
                EvolveTargets(Summoned, EvolveKind::Evolve),
                Grant(Summoned, Keywords::STORM.into()),
            ]),
        )],
    )
    .countdown(2);

    // 《文面:11114120》
    r.script(
        11114120,
        &[],
        vec![
            Ability::new(Fanfare, Seq(vec![Draw(2.into()), RecoverPp(2.into())])),
            Ability::new(
                Watch::on(Event::Played).by(Actor::OtherAlly),
                Damage(RandomEnemyFollowers(1), 2.into()),
            ),
        ],
    );
}

/// (card:11014120) で、デッキから引いたエルフ・フォロワーを場に出すことを2回行う効果。
/// 回ごとに引いたカードだけが対象。
fn draw_and_put_forest_followers() -> cardsim_core::Effect {
    Repeat(
        2,
        Box::new(Seq(vec![
            Draw(1.into()),
            PutOnBoard(
                Added,
                CardFilter {
                    kind: Some(CardKind::Follower),
                    class: Some(Class::Forest),
                    ..Default::default()
                },
            ),
        ])),
    )
}

/// 過去の版（パッチを戻したときの姿）。
/// 調整後の版は `register` にあり、旧版は丸ごと書く（`Ability` の木構造の差分は表現できない）。
/// コメントには旧版で変わった文の文面とパッチの定数だけを書く。
pub(crate) fn register_environments(r: &mut impl Registry) {
    // 《文面:10114120》
    // `PATCH_4_2` の変更前。2回攻撃の性質も無い。
    r.environment(
        PATCH_4_2,
        10114120,
        &[],
        vec![Ability::new(
            Fanfare,
            Transform(
                AllyHandCardsMatching(CardFilter {
                    class: Some(Class::Forest),
                    max_cost: Some(1),
                    ..Default::default()
                }),
                ROSE_STRIKE,
            ),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:10413110》
    // `PATCH_4_2` の変更前。
    // 調整後の版は【奥義】(ゲージ10) で進化し、【解放奥義】(15) で3ダメージ。
    // 旧版では進化する能力も【解放奥義】の中にあり、15で進化とダメージの両方を行う。
    r.environment(
        PATCH_4_2,
        10413110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::GaugeAtLeast(15),
                    Box::new(Seq(vec![
                        EvolveTargets(This, EvolveKind::Evolve),
                        Damage(EnemyLeader, 3.into()),
                    ])),
                ),
            ),
            // 進化したときの能力は変わらない。
            Ability::new(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either,
                }),
                Repeat(7, Box::new(Damage(RandomEnemyFollowers(1), 1.into()))),
            ),
        ],
    );

    // (card:10414110)：`PATCH_4_2` の変更前は【突進】が無い。能力は調整後の版と同じ。
    r.environment(
        PATCH_4_2,
        10414110,
        &[],
        vec![Ability::new(
            Fanfare,
            If(Cond::GaugeAtLeast(10), Box::new(RecoverEp(1))),
        )],
    );
    // キーワードを書かないので、この版は【突進】を持たない（`CardDef::default()` の `Keywords::NONE`。キーワードもスクリプトが書き込む）。

    // 《文面:10114110》
    // `PATCH_5_2` の変更前。【ファンファーレ】は変わらない。
    r.environment(
        PATCH_5_2,
        10114110,
        &[],
        vec![
            Ability::new(Fanfare, gain(ARIA_CREST)),
            // 調整後の版は【進化時】。旧版では【超進化時】だけが働く。
            Ability::new(SuperEvolve, Summon(FAIRY, 3.into())),
        ],
    );

    // 《文面:10614120》
    // `PATCH_6_2` の変更前。
    // 変わるのは信仰に付与する能力（index 1）の文だけ。
    // ファンファーレの `GrantFaith(1)` が指す所を変えないため、index もそのまま。
    r.environment(
        PATCH_6_2,
        10614120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                PayFaith {
                    cost: 10,
                    then: Box::new(Seq(vec![
                        AddToHand(ABYSS_OF_HEAVENLY_SPEAR, 1.into()),
                        GrantFaith(1),
                    ])),
                },
            ),
            Ability::faith(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either,
                })
                .by(Actor::Ally)
                .kind(CardKind::Follower),
                Damage(EnemyFollowersAndLeader, 1.into()),
            ),
        ],
    )
    .keywords(Keywords::DRAIN)
    .faith(0, FaithGain::AllyEvolved);

    // 《文面:10514110》
    // `PATCH_10_1` の変更前。
    // 6枚ではなく5枚で、【超進化時】のコストの変更も無い。
    // 【ファンファーレ】は調整後の版と同じ。
    r.environment(
        PATCH_10_1,
        10514110,
        &[],
        vec![
            Ability::new(Fanfare, BuffX(This, Value::Combo, Value::Combo)),
            Ability::new(Evolve, Seq(vec![DiscardHand, CopyEnemyDeck(5)])),
        ],
    );
}

fn gain(crest: CardId) -> cardsim_core::Effect {
    GainCrest {
        crest,
        enemy: false,
    }
}

/// 手札にある妖精フォロワーの枚数を読む `Value`。読むたびに数え直す（【ファンファーレ】と【進化時】で同じ形）。
fn fairy_hand() -> Value {
    Value::HandCount(CardFilter {
        kind: Some(CardKind::Follower),
        tribe: Tribes::PIXIE,
        ..Default::default()
    })
}

// クレスト：クレストを持つカードの id の末尾を2にしたもの。
const KIRABOSHI_CREST: CardId = CardId::new(10412312);
const YUELSOCIE_CREST: CardId = CardId::new(10414122);
const ANXIETY_CREST: CardId = CardId::new(10712312);
const MALICE_CREST: CardId = CardId::new(10713312);
const ROKUOU_CREST: CardId = CardId::new(10714122);
const DUST_DAZE_CREST: CardId = CardId::new(10714112);
const ARIA_CREST: CardId = CardId::new(10114112);
const TITANIA_CREST: CardId = CardId::new(10214112);
const KURURU_CREST: CardId = CardId::new(10314112);

// 【融合】の素材に選べる上限。手札の上限は9枚で、融合するカード自身は選べないので8枚。
const MAX_FUSION_MATERIALS: i32 = 8;

const KIRABOSHI: CardId = CardId::new(10412310);
const BUDDING_BUDDIES: CardId = CardId::new(10512110);
const ANXIETY_REDUCTION: CardId = CardId::new(10712310);
const MALICE_EXPANSION: CardId = CardId::new(10713310);
const LYCORIS: CardId = CardId::new(10812120);
const MITZELL: CardId = CardId::new(10813110);
const GENTLE_TRENT: CardId = CardId::new(10011130);
const BABY_CARBUNCLE: CardId = CardId::new(10112130);
const FOREST_MYSTERY: CardId = CardId::new(90011310);
const SCALE_SPREAD_CREST: CardId = CardId::new(11111312);
const RAYNE_CREST: CardId = CardId::new(11114112);
const FAIRY: CardId = CardId::new(90011110);
const VERDANT_FAIRY: CardId = CardId::new(90011120);
const ABYSS_OF_HEAVENLY_SPEAR: CardId = CardId::new(90014330);
const DEATH_STRIKE: CardId = CardId::new(90014320);
const EZDEA: CardId = CardId::new(10314120);
const HIEN: CardId = CardId::new(10914120);
const EVE: CardId = CardId::new(90014110);
const ROSE_STRIKE: CardId = CardId::new(90014310);

// スクリプトが参照するカード。
const PACK_SERVANT: CardId = CardId::new(11011120);
/// (card:11012110)。ドラゴンの(card:11043310) も場に出す。
pub(crate) const CURIOUS_RAT: CardId = CardId::new(11012110);
const PARTNER_DOG: CardId = CardId::new(11013110);
const BEAST_MEMOIR_CREST: CardId = CardId::new(11012312);
