//! ウィッチ（Rune）のカード。【スペルブースト】と【土の印】・【土の秘術】。
//!
//! スペルをプレイすると、その時点の手札すべてのスペルブーストの回数が1増える [rule:spellboost.each-spell]。
//! 回数は `ReserveState::spellboosts` に持ち、デッキに戻しても引き継ぐ。
//! 【スペルブースト時】の `RaiseX` でXの増加分を `ReserveState::x_raised` に加算する [rule:spellboost.x-raised]。
//! `Value::XFrom` は初期値と増加分の和を返し、`Cond::XRaisedAtLeast` は増加分だけを参照する。
//! カードの【スペルブースト時】の有無（`CardDef::has_spellboost`）も各カードのスクリプトが書き込む。
//!
//! 【土の印】はタイプID 8（`CardDef::sigil_kind`）と場に出たときの規則で決まり、スクリプトには書かない。
//! 印を+nするのは `sigils(n)`（`Effect::AddEarthSigils`）、消費するのは `EarthRite`（【土の秘術】）。

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use cardsim_core::effect::{Event, EvolveKind, FaithGain, Target::*};
use cardsim_core::{
    Ability, Actor, AttackTargetKind, CardDb, CardFilter, CardId, CardKind, ChoiceFilter,
    ChoiceFilter::*, Cond, CostChange, Effect, Effect::*, EvolutionKind, EvolutionMethod,
    FusionFilter, Keywords, OptionReveal, Rewrite, SigilKind, Tribes, Trigger, Trigger::*,
    TurnSide, Until, Value, Watch, Zone,
};

use crate::Registry;
use crate::revision::{PATCH_9_0, PATCH_9_1, PATCH_10_1};
use crate::tokens::{SNOW_KNIGHT, SNOWMAN, WILD_SNOWMAN};

pub(crate) fn install(db: &mut CardDb) {
    register(db);
}

pub(crate) fn register(r: &mut impl Registry) {
    // 《文面:90031120》
    r.card(GUARDIAN_GOLEM.raw()).keywords(Keywords::WARD);

    // 《文面:90031140》
    r.script(
        RAVAGE_ONI.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Spellboost(AllyHandCards, 1.into()),
        )],
    )
    .keywords(Keywords::RUSH);

    // (card:90031110) 1コスト2/2：文面なし。
    r.vanilla(CLAY_GOLEM.raw());

    // 《文面:10031110》
    r.script(
        10031110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Modes(vec![
                    Spellboost(AllyHandCards, 2.into()),
                    EarthRite {
                        cost: 1,
                        then: Box::new(Seq(vec![
                            Buff(This, 2, 2),
                            Grant(This, Keywords::WARD.into()),
                        ])),
                    },
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:10032120》
    r.script(
        10032120,
        &[],
        vec![Ability::new(Trigger::spellboosted(), ModifyCost(This, -1))],
    )
    .spellboost();

    // 《文面:10131320》
    fn storm_blast() -> Vec<Ability> {
        vec![
            Ability::new(Trigger::spellboosted(), RaiseX(1)),
            Ability::new(Spell, Damage(Chosen(0), Value::XFrom(2))).choose(EnemyFollower, 1),
        ]
    }
    r.script(10131320, &[], storm_blast()).spellboost();

    // 《文面:10431120》
    r.script(
        10431120,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Spellboost(AllyHandCards, Value::ThisAtk),
            ),
            Ability::new(Evolve, Grant(This, Rewrite::CannotAttack.into())),
        ],
    );

    // 《文面:10434110》
    r.script(
        10434110,
        &[],
        vec![
            Ability::new(Trigger::spellboosted(), Buff(This, 1, 1)),
            Ability::new(Fanfare, Spellboost(AllyHandCards, 1.into())),
            Ability::new(
                SuperEvolve,
                Modes(vec![
                    Grant(OtherAllyFollowers, Keywords::BARRIER.into()),
                    SplitDamage(EnemyFollowers, Value::ThisAtk),
                ]),
            )
            .choose(Mode(2), 1),
        ],
    )
    .spellboost();

    // 《文面:10531120》
    r.script(
        10531120,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                Damage(RandomEnemyFollowers(3), 3.into()),
                Spellboost(AllyHandCards, 3.into()),
            ]),
        )],
    );

    // 《文面:10532120》
    r.script(
        10532120,
        &[],
        vec![
            Ability::new(Trigger::spellboosted(), ModifyCost(This, -1)),
            Ability::new(Fanfare, Draw(1.into())),
            Ability::new(Trigger::last_words(), Spellboost(AllyHandCards, 1.into())),
        ],
    )
    .spellboost();

    // 《文面:10534120》
    // （「場の他のフォロワー」は両方の場。`ChoiceFilter::OtherFollower`）
    r.script(
        10534120,
        &[],
        vec![
            Ability::new(Trigger::spellboosted(), ModifyCost(This, -1)),
            Ability::new(Fanfare, Damage(Chosen(0), 10.into())).choose(EnemyFollower, 1),
            Ability::new(Evolve, Transform(Chosen(0), VALIANT_FALCON)).choose(OtherFollower, 1),
        ],
    )
    .spellboost();

    // 《文面:10533310》
    // デッキは減らない。
    // 変身なので「場に出たとき」の能力は働かない。
    // 変身は場を離れない [rule:leave.scope] 《FAQ:0b04ud-9ak》。
    r.script(
        10533310,
        &[],
        vec![Ability::new(Spell, TransformAllToDeckFollower)],
    );

    // 《文面:10632120》
    r.script(
        10632120,
        &[6],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::Enhanced(6),
                    Box::new(Summon(VENTURE_GRIMOIRE, 2.into())),
                ),
            ),
            Ability::new(Trigger::last_words(), Spellboost(AllyHandCards, 1.into())),
        ],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10831110》
    fn green_fortune() -> Effect {
        Seq(vec![
            Damage(Chosen(0), 1.into()),
            Spellboost(AllyHandCards, 1.into()),
        ])
    }
    r.script(
        10831110,
        &[],
        vec![
            Ability::new(Fanfare, green_fortune()).choose(EnemyFollower, 1),
            Ability::new(Evolve, green_fortune()).choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10832110》
    // 相手のドローも通常のドロー。
    // 相手のデッキが0枚なら相手の敗北 [rule:zones.deck-out]、手札が上限なら燃える [rule:zones.hand-limit]。
    // 相手の「これを引いたとき」も働く [rule:draw.when-drawn-by-opponent]。
    r.script(
        10832110,
        &[],
        vec![
            Ability::new(Trigger::spellboosted(), ModifyCost(This, -1)),
            Ability::new(Fanfare, Seq(vec![Draw(2.into()), DrawForOpponent(1)])),
        ],
    )
    .spellboost();

    // 《文面:10832310》
    r.script(
        10832310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Heal(OwnLeader, 2.into()),
                Spellboost(AllyHandCards, 1.into()),
            ]),
        )],
    );

    // 《文面:10833310》
    r.script(
        10833310,
        &[],
        vec![
            Ability::new(Trigger::spellboosted(), RaiseX(1)),
            Ability::new(
                Spell,
                Seq(vec![
                    Draw(2.into()),
                    If(
                        Cond::XRaisedAtLeast(5),
                        Box::new(Seq(vec![Heal(OwnLeader, 2.into()), RecoverPp(2.into())])),
                    ),
                ]),
            ),
        ],
    )
    .spellboost();

    // 《文面:10834110》
    r.script(
        10834110,
        &[],
        vec![
            Ability::new(Trigger::spellboosted(), RaiseX(1)),
            Ability::new(
                Fanfare,
                Seq(vec![
                    If(
                        Cond::XRaisedAtLeast(10),
                        Box::new(AddToHand(SONIC_FOUR, 1.into())),
                    ),
                    If(
                        Cond::XRaisedAtLeast(20),
                        Box::new(AddToHand(GREAT_RETURN, 1.into())),
                    ),
                ]),
            ),
        ],
    )
    .keywords(Keywords::STORM)
    .spellboost();

    // 《文面:10834120》
    r.script(
        10834120,
        &[],
        vec![
            Ability::new(Fanfare, Summon(GUARDIAN_GOLEM, 2.into())),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::OtherAlly)
                    .kind(CardKind::Follower),
                Seq(vec![
                    Grant(Entering, Keywords::RUSH.into()),
                    Spellboost(AllyHandCards, 1.into()),
                ]),
            ),
            Ability::new(Evolve, Summon(GUARDIAN_GOLEM, 1.into())),
        ],
    );

    // 《文面:10931120》
    r.script(
        10931120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Damage(Chosen(0), 7.into()),
                    Damage(EnemyLeader, 4.into()),
                ]),
            )
            .choose(EnemyFollower, 1),
            Ability::new(Evolve, Spellboost(Chosen(0), 4.into())).choose(AllyHandSpellboost, 1),
        ],
    );

    // 《文面:10934120》
    r.script(
        10934120,
        &[],
        vec![Ability::new(Trigger::spellboosted(), ModifyCost(This, -1))],
    )
    .keywords(Keywords::WARD | Keywords::BANE | Keywords::AURA)
    .spellboost();

    // 《文面:10134310》
    r.script(
        10134310,
        &[],
        vec![
            Ability::new(Trigger::spellboosted(), ModifyCost(This, -1)),
            Ability::new(
                Spell,
                Seq(vec![
                    HandAllToDeck,
                    Draw(5.into()),
                    Spellboost(AllyHandCards, 5.into()),
                    RecoverPp(10.into()),
                ]),
            ),
        ],
    )
    .spellboost();

    // 《文面:10133320》
    r.script(
        10133320,
        &[],
        vec![
            Ability::new(Trigger::spellboosted(), ModifyCost(This, -1)),
            Ability::new(Spell, Summon(RAVAGE_ONI, 1.into())),
        ],
    )
    .spellboost();

    // 《文面:10131310》
    r.script(
        10131310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![Spellboost(Chosen(0), 1.into()), Draw(1.into())]),
            )
            .choose(AllyHandSpellboost, 1),
        ],
    );

    // 《文面:10233110》
    r.script(
        10233110,
        &[],
        vec![
            Ability::new(Trigger::clash(), Spellboost(AllyHandCards, 1.into())),
            Ability::new(
                Evolve,
                DrawFiltered(
                    CardFilter {
                        kind: Some(CardKind::Follower),
                        ..Default::default()
                    },
                    2,
                ),
            ),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10031310》
    r.script(10031310, &[], vec![Ability::new(Spell, Draw(1.into()))]);

    // 《文面:10031320》
    r.script(
        10031320,
        &[],
        vec![Ability::new(Spell, Summon(CLAY_GOLEM, 1.into()))],
    );

    // 《文面:10431110》
    r.script(
        10431110,
        &[],
        vec![Ability::new(
            Fanfare,
            DrawFiltered(
                CardFilter {
                    kind: Some(CardKind::Spell),
                    ..Default::default()
                },
                1,
            ),
        )],
    );

    // 《文面:10431310》
    r.script(
        10431310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Damage(EnemyFollowers, 6.into()),
                Heal(OwnLeader, 3.into()),
            ]),
        )],
    );

    // 《文面:10432310》
    r.script(
        10432310,
        &[],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    Seq(vec![
                        Draw(1.into()),
                        Damage(RandomEnemyFollowers(1), 4.into()),
                    ]),
                    Seq(vec![
                        Draw(2.into()),
                        Damage(RandomEnemyFollowers(2), 4.into()),
                        Damage(OwnLeader, 2.into()),
                    ]),
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:10433110》
    r.script(
        10433110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![LoseAbilities(Chosen(0)), Damage(Chosen(0), 3.into())]),
            )
            .choose(EnemyFollower, 1),
            Ability::new(
                SuperEvolve,
                GainCrest {
                    crest: ELMOTT_CREST,
                    enemy: false,
                },
            ),
        ],
    );

    // 《文面:10433112》
    r.script(
        10433112,
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnStart(TurnSide::Own)),
            Damage(EnemyLeader, 1.into()),
        )],
    );

    // 《文面:10531310》
    r.script(
        10531310,
        &[],
        vec![Ability::new(Spell, Seq(vec![Discard(0), Draw(2.into())])).choose(AllyHandCard, 1)],
    );

    // 《文面:10532110》
    r.script(
        10532110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                GainCrest {
                    crest: INSOMNIA_WITCH_CREST,
                    enemy: false,
                },
            ),
            Ability::new(Evolve, DestroyOwnCrest(INSOMNIA_WITCH_CREST)),
        ],
    );

    // 《文面:10532112》
    r.script(
        10532112,
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Damage(AllFollowers, 3.into()),
        )],
    )
    .countdown(2);

    // 《文面:10534110》
    r.script(
        10534110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                GainCrest {
                    crest: RINKLE_CREST,
                    enemy: false,
                },
            ),
            Ability::new(SuperEvolve, AddToDeck(RINKLE, 10)),
        ],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10534112》
    r.script(
        10534112,
        &[],
        vec![Ability::new(
            Watch::on(Event::Entered)
                .by(Actor::OtherAlly)
                .kind(CardKind::Follower)
                .card(RINKLE),
            LowerEnemyLeaderMaxLife(2),
        )],
    );

    // 《文面:10631120》
    r.script(
        10631120,
        &[],
        vec![
            Ability::new(Fanfare, Summon(CARAVAN_MAMMOTH, 1.into())),
            Ability::new(
                SuperEvolve,
                Grant(OtherAllyFollowers, Keywords::RUSH.into()),
            ),
        ],
    );

    // 《文面:10631110》
    r.card(10631110).keywords(Keywords::RUSH);

    // 《文面:10631310》
    r.script(
        10631310,
        &[],
        vec![Ability::new(Spell, Summon(CELESTIAL_HAND, 2.into()))],
    );

    // 《文面:10632310》
    // 選べる(card:10631110) が無ければプレイできない [rule:choose.not-enough]。
    r.script(
        10632310,
        &[],
        vec![
            Ability::new(Spell, Seq(vec![Destroy(Chosen(0)), Draw(2.into())]))
                .choose(AllyFollowerNamed(CELESTIAL_HAND), 1),
        ],
    );

    // 《文面:10632110》
    r.script(
        10632110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(CELESTIAL_HAND, 2.into())),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::OtherAlly)
                    .kind(CardKind::Follower)
                    .card(CELESTIAL_HAND),
                Heal(OwnLeader, 1.into()),
            ),
        ],
    );

    // 《文面:10633110》
    r.script(
        10633110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(CELESTIAL_HAND, 2.into())),
            Ability::new(Evolve, Buff(AllyNamed(CELESTIAL_HAND), 1, 0)),
        ],
    );

    // 《文面:10633310》
    r.script(
        10633310,
        &[6],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    Seq(vec![
                        Summon(CELESTIAL_HAND, 1.into()),
                        Buff(Summoned, 1, 0),
                        Grant(Summoned, Keywords::STORM.into()),
                    ]),
                    Seq(vec![Summon(CELESTIAL_HAND, 2.into()), Buff(Summoned, 1, 0)]),
                ]),
            )
            .choose(Mode(2), Value::when(Cond::Enhanced(6), 2, 1)),
        ],
    );

    // 《文面:10634110》
    r.script(
        10634110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(CELESTIAL_HAND, 2.into())),
            Ability::new(
                SuperEvolve,
                GainCrest {
                    crest: SHIIMU_CREST,
                    enemy: false,
                },
            ),
        ],
    )
    .keywords(Keywords::DRAIN);

    // 《文面:10634112》
    r.script(
        10634112,
        &[],
        vec![Ability::new(
            Watch::on(Event::Attacked {
                target: AttackTargetKind::Either,
            })
            .by(Actor::Ally)
            .kind(CardKind::Follower)
            .tribe(Tribes::NONE)
            .card(CELESTIAL_HAND),
            Buff(Entering, 1, 0),
        )],
    );

    // 《文面:10634120》
    r.script(
        10634120,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .at(Zone::HAND)
                    .card(CELESTIAL_HAND),
                ModifyCost(This, -1),
            ),
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(CELESTIAL_HAND, 2.into()),
                    Grant(Summoned, Keywords::STORM.into()),
                ]),
            ),
            Ability::new(Evolve, AddToHand(CELESTIAL_DEPTHS, 1.into())),
        ],
    )
    .faith(0, FaithGain::CardEntered(CELESTIAL_HAND));

    // 《文面:90034330》
    // 信仰値の数だけ1点ずつ3つのどれかに割り当てる《カードQ&A:90034330》。
    r.script(
        90034330,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                SplitFaith,
                Summon(CELESTIAL_HAND, 1.into()),
                BuffX(Summoned, Value::FaithSplit(0), Value::FaithSplit(0)),
                Heal(OwnLeader, Value::FaithSplit(1)),
                Damage(EnemyLeader, Value::FaithSplit(2)),
            ]),
        )],
    );

    // 《文面:10833110》
    // （マナリア・スペルはタイプがマナリア（タイプID 11）のスペル）
    r.script(
        10833110,
        &[],
        vec![
            Ability::new(Fanfare, AddToHand(MANARIA_MISSILE, 2.into())),
            Ability::new(Evolve, ModifyCost(AllyHandSpellsOfTribe(MYSTERIA), -1)),
            Ability::new(
                SuperEvolve,
                GainCrest {
                    crest: TICO_CREST,
                    enemy: false,
                },
            ),
        ],
    );

    // 《文面:10833112》
    r.script(
        10833112,
        &[],
        vec![Ability::new(
            Watch::on(Event::Played)
                .by(Actor::Ally)
                .kind(CardKind::Spell)
                .tribe(MYSTERIA),
            Damage(EnemyLeader, 1.into()),
        )],
    );

    // 《文面:10831120》
    r.script(
        10831120,
        &[],
        vec![Ability::new(Fanfare, AddToHand(MANARIA_MISSILE, 1.into()))],
    );

    // 《文面:10931310》
    r.script(
        10931310,
        &[],
        vec![Ability::new(Spell, AddToHand(SUMMON_TRUTH, 3.into()))],
    );

    // 《文面:10932120》
    r.script(
        10932120,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![HandAllToDeck, Draw(Value::ReturnedCount)]),
        )],
    );

    // 《文面:10931110》
    // 「他の」なのでこのカード自身は数えない。
    // 効果で場に出たトークンも数える [rule:count.same-name-entered]。
    // 場の上限で出られなかったものと変身は数えない [rule:count.same-name-entered]。
    r.script(
        10931110,
        &[],
        vec![Ability::new(
            Watch::on(Event::Entered),
            If(
                Cond::EnteredThisBattleNamedAtLeast(IMMERSIVE_SUBJECT, 5),
                Box::new(Buff(This, 3, 3)),
            ),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10932110》
    r.script(
        10932110,
        &[8],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(IMMERSIVE_SUBJECT, Value::when(Cond::Enhanced(8), 3, 2)),
                    If(
                        Cond::Enhanced(8),
                        Box::new(Grant(Summoned, Keywords::WARD.into())),
                    ),
                ]),
            ),
            Ability::new(Evolve, Grant(Chosen(0), Keywords::BANE.into()))
                .choose(AllyFollowerNamed(IMMERSIVE_SUBJECT), 1),
        ],
    );

    // 《文面:10933110》
    r.script(
        10933110,
        &[],
        vec![
            Ability::new(Fused, Seq(vec![])).choose(fusion_any(), MAX_FUSION_MATERIALS),
            Ability::new(
                Fanfare,
                Seq(vec![Draw(2.into()), Summon(IMMERSIVE_SUBJECT, 1.into())]),
            ),
            Ability::new(SuperEvolve, Grant(Chosen(0), Keywords::DRAIN.into())).choose(
                AllyFollowerNamed(IMMERSIVE_SUBJECT),
                Value::when(Cond::FusedKindsAtLeast(1), 1, 0),
            ),
        ],
    );

    // 《文面:10934110》
    // PPが2未満なら融合はできるが出ない。エクストラPPも使える [rule:fusion.extra-pp-cost]。
    r.script(
        10934110,
        &[],
        vec![
            Ability::new(
                Fused,
                PayPp {
                    cost: 2,
                    then: Box::new(Summon(IMMERSIVE_SUBJECT, 1.into())),
                },
            )
            .choose(fusion_any(), MAX_FUSION_MATERIALS),
            Ability::new(Fanfare, Summon(IMMERSIVE_SUBJECT, 2.into())),
            Ability::new(
                SuperEvolve,
                GainCrest {
                    crest: SEFIE_CREST,
                    enemy: false,
                },
            ),
        ],
    );

    // 《文面:10932310》
    r.script(
        10932310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Summon(IMMERSIVE_SUBJECT, 1.into()),
                Buff(Summoned, 1, 0),
                AddToHand(IMMERSIVE_SUBJECT, 1.into()),
                Buff(Added, 1, 0),
            ]),
        )],
    );

    // 《文面:10933310》
    r.script(
        10933310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Summon(IMMERSIVE_SUBJECT, 1.into()),
                Repeat(2, Box::new(Damage(RandomEnemyFollowers(1), 7.into()))),
            ]),
        )],
    );

    // 《文面:10934112》
    r.script(
        10934112,
        &[],
        vec![Ability::new(
            Watch::on(Event::Entered)
                .by(Actor::OtherAlly)
                .kind(CardKind::Follower)
                .card(IMMERSIVE_SUBJECT),
            OncePerTurn(Box::new(Grant(Entering, Keywords::STORM.into()))),
        )],
    );

    // 《文面:90031310》
    r.script(
        90031310,
        &[],
        vec![Ability::new(
            Spell,
            Damage(RandomEnemyFollowers(1), 3.into()),
        )],
    );

    // 《文面:90034320》
    r.script(
        90034320,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![Damage(Chosen(0), 2.into()), Heal(OwnLeader, 1.into())]),
            )
            .choose(EnemyFollowerOrLeader, 1),
        ],
    );

    // 《文面:90034340》
    r.script(
        SONIC_FOUR.raw(),
        &[],
        vec![Ability::new(Spell, Damage(EnemyFollowers, 5.into()))],
    );

    // 《文面:90034350》
    r.script(
        GREAT_RETURN.raw(),
        &[],
        vec![
            Ability::new(Spell, Grant(Chosen(0), Rewrite::AttacksPerTurn(2).into()))
                .choose(AllyFollower, 1),
        ],
    );

    // 土の印であることと場に出たときの数はスクリプトに書かない（タイプID 8と、場に出たときの合算で決まる）。
    // (card:90031210)・(card:10031210) に「印を1にする」能力は書かない。

    // 《文面:10031210》
    r.script(
        10031210,
        &[],
        vec![
            Ability::new(Fanfare, Draw(1.into())),
            Ability::new(Engage(1), sigils(1)),
        ],
    );

    // 《文面:90031210》
    r.script(90031210, &[], vec![Ability::new(Engage(1), sigils(1))]);

    // 《文面:10032110》
    r.script(
        10032110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                EarthRite {
                    cost: 1,
                    then: Box::new(Summon(GUARDIAN_GOLEM, 1.into())),
                },
            ),
            Ability::new(
                SuperEvolve,
                Seq(vec![
                    EvolveTargets(Chosen(0), EvolveKind::Evolve),
                    Buff(Chosen(0), 3, 3),
                ]),
            )
            .choose(AllyFollowerOfTribe(GOLEM), 1),
        ],
    );

    // 《文面:10032310》
    r.script(
        10032310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Damage(AllFollowers, 2.into()),
                EarthRite {
                    cost: 1,
                    then: Box::new(Draw(1.into())),
                },
            ]),
        )],
    );

    // 《文面:10432110》
    r.script(
        10432110,
        &[],
        vec![
            Ability::new(Fanfare, Seq(vec![Damage(Chosen(0), 4.into()), sigils(2)]))
                .choose(EnemyFollower, 2),
        ],
    );

    // 《文面:10432120》
    r.script(
        10432120,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                Summon(MIREILLE_RIZET, 1.into()),
                EarthRite {
                    cost: 2,
                    then: Box::new(Seq(vec![
                        EvolveTargets(Summoned, EvolveKind::Evolve),
                        EvolveTargets(This, EvolveKind::Evolve),
                    ])),
                },
            ]),
        )],
    );

    // 《文面:10433310》
    r.script(
        10433310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Damage(Chosen(0), 4.into()),
                    sigils(1),
                    If(
                        Cond::GaugeAtLeast(10),
                        Box::new(Damage(EnemyLeader, 2.into())),
                    ),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10434120》
    r.script(
        10434120,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                sigils(2),
                AddToHand(ARS_MAGNA, 1.into()),
                If(
                    Cond::GaugeAtLeast(10),
                    Box::new(EvolveTargets(This, EvolveKind::Evolve)),
                ),
                If(
                    Cond::GaugeAtLeast(15),
                    Box::new(GainCrest {
                        crest: ALCHEMIST_CREST,
                        enemy: false,
                    }),
                ),
            ]),
        )],
    );

    // 《文面:10434122》
    r.script(
        10434122,
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnStart(TurnSide::Own)),
            EarthRite {
                cost: 1,
                then: Box::new(AddToHand(ARS_MAGNA, 1.into())),
            },
        )],
    );

    // 《文面:10531110》
    r.script(
        10531110,
        &[],
        vec![
            Ability::new(Fanfare, sigils(2)),
            Ability::new(SuperEvolve, Summon(GUARDIAN_GOLEM, 2.into())),
        ],
    );

    // 《文面:10532310》
    // 重複なしの2つを選び [rule:random.two-options]、文面の順に働かせる [rule:earth-rite.random-two-text-order]。
    r.script(
        10532310,
        &[],
        vec![Ability::new(
            Spell,
            EarthRite {
                cost: 2,
                // 選んだ結果はどれも見える [rule:visible.random-option]。
                then: Box::new(RandomOptions(
                    OptionReveal::Both,
                    2,
                    vec![
                        Summon(CLAY_GOLEM, 1.into()),
                        Heal(OwnLeader, 2.into()),
                        sigils(3),
                    ],
                )),
            },
        )],
    );

    // 《文面:10533110》
    r.script(
        10533110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(GUARDIAN_GOLEM, 2.into())),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(GOLEM),
                EarthRite {
                    cost: 1,
                    then: Box::new(EvolveTargets(Entering, EvolveKind::Evolve)),
                },
            ),
            Ability::new(SuperEvolve, Grant(Chosen(0), Keywords::STORM.into()))
                .choose(AllyFollowerOfTribe(GOLEM), 1),
        ],
    );

    // 《文面:10731110》
    r.script(
        10731110,
        &[],
        vec![Ability::new(
            Fanfare,
            EarthRite {
                cost: 1,
                then: Box::new(EvolveTargets(This, EvolveKind::Evolve)),
            },
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:10731120》
    fn little_beast() -> Effect {
        Seq(vec![Damage(Chosen(0), 1.into()), sigils(1)])
    }
    r.script(
        10731120,
        &[],
        vec![
            Ability::new(Fanfare, little_beast()).choose(EnemyFollower, 1),
            Ability::new(Evolve, little_beast()).choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10731310》
    r.script(
        10731310,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::EarthRite).by(Actor::Ally).at(Zone::HAND),
                ModifyCost(This, -1),
            ),
            Ability::new(Spell, Seq(vec![Draw(2.into()), sigils(1)])),
        ],
    );

    // 《文面:10732110》
    r.script(
        10732110,
        &[],
        vec![
            Ability::new(Trigger::last_words(), sigils(2)),
            Ability::new(
                SuperEvolve,
                EarthRite {
                    cost: 2,
                    then: Box::new(Summon(CHARMING_MONSTER, 2.into())),
                },
            ),
        ],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10732120》
    r.script(10732120, &[], vec![Ability::new(Fanfare, sigils(2))])
        .keywords(Keywords::WARD);

    // 《文面:10732310》
    r.script(
        10732310,
        &[],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    sigils(4),
                    EarthRite {
                        cost: 2,
                        then: Box::new(Damage(EnemyFollowers, 2.into())),
                    },
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:10733110》
    fn sweet_entity() -> Effect {
        EarthRite {
            cost: 1,
            then: Box::new(Modes(vec![
                Damage(EnemyFollowers, 3.into()),
                Draw(2.into()),
            ])),
        }
    }
    r.script(
        10733110,
        &[],
        vec![
            Ability::new(Fanfare, sweet_entity()).choose(Mode(2), 1),
            Ability::new(Evolve, sweet_entity()).choose(Mode(2), 1),
        ],
    );

    // 《文面:10733310》
    r.script(
        10733310,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::EarthRite).by(Actor::Ally).at(Zone::HAND),
                ModifyCost(This, -1),
            ),
            Ability::new(Spell, Seq(vec![Destroy(Chosen(0)), sigils(2)])).choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10734110》
    r.script(
        10734110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                EarthRite {
                    cost: 1,
                    then: Box::new(GainCrest {
                        crest: GLUTTONY_CREST,
                        enemy: false,
                    }),
                },
            ),
            Ability::new(
                Evolve,
                EarthRite {
                    cost: 1,
                    then: Box::new(Destroy(Chosen(0))),
                },
            )
            .choose(EnemyFollower, 1),
        ],
    )
    .keywords(Keywords::AURA);

    // 《文面:10734112》
    // クレストの「相手のターン終了時」は相手の場のカードより先に働き、クレストは付与順、場のカードは古い順 [rule:crest.turn-order] [rule:turn-end.enemy-crests]。
    r.script(
        10734112,
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Opponent)),
            Seq(vec![
                Summon(DEVOURING_ANATHEMA, 1.into()),
                EvolveTargets(Summoned, EvolveKind::Evolve),
            ]),
        )],
    )
    .countdown(1);

    // 《文面:10734120》
    r.script(
        10734120,
        &[],
        vec![
            Ability::new(Fanfare, Damage(EnemyFollowers, 6.into())),
            Ability::new(
                Trigger::last_words(),
                EarthRite {
                    cost: 2,
                    then: Box::new(Damage(EnemyLeader, 3.into())),
                },
            ),
            Ability::new(SuperEvolve, Summon(LOVELY_MASTERPIECE, 1.into())),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:10832320》
    r.script(
        10832320,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Damage(RandomEnemyMaxAtk(1), 8.into()),
                Damage(EnemyLeader, 2.into()),
                EarthRite {
                    cost: 2,
                    then: Box::new(AddToHand(THUNDERSTRIKE, 1.into())),
                },
            ]),
        )],
    );

    // 《文面:10131120》
    r.script(
        10131120,
        &[],
        vec![
            Ability::new(Fanfare, Seq(vec![HandToDeck(0), Draw(1.into()), sigils(1)]))
                .choose(AllyHandCard, 1),
        ],
    );

    // 《文面:10131130》
    r.script(
        10131130,
        &[],
        vec![
            Ability::new(Fanfare, sigils(1)),
            Ability::new(Evolve, Damage(Chosen(0), 5.into())).choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10132310》
    r.script(
        10132310,
        &[],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    sigils(4),
                    Heal(OwnLeader, 4.into()),
                    EarthRite {
                        cost: 3,
                        then: Box::new(Damage(EnemyFollowers, 4.into())),
                    },
                ]),
            )
            .choose(Mode(3), 1),
        ],
    );

    // 《文面:10133110》
    r.script(
        10133110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Damage(Chosen(0), Value::AllySigils(SigilKind::EarthSigil)),
            )
            .choose(EnemyFollower, 1),
            Ability::new(
                Evolve,
                GainCrest {
                    crest: NONO_CREST,
                    enemy: false,
                },
            ),
        ],
    );

    // 《文面:10133112》
    r.script(
        10133112,
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            EarthRite {
                cost: 1,
                then: Box::new(Summon(GUARDIAN_GOLEM, 1.into())),
            },
        )],
    )
    .countdown(3);

    // 《文面:10133120》
    r.script(
        10133120,
        &[],
        vec![
            Ability::new(Fanfare, sigils(2)),
            Ability::new(
                SuperEvolve,
                Seq(vec![Draw(2.into()), Heal(OwnLeader, 2.into()), sigils(2)]),
            ),
        ],
    );

    // 《文面:10133130》
    r.script(
        10133130,
        &[],
        vec![
            Ability::new(
                Fanfare,
                EarthRite {
                    cost: 2,
                    then: Box::new(EvolveTargets(This, EvolveKind::Evolve)),
                },
            ),
            Ability::new(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either,
                }),
                Seq(vec![
                    Damage(RandomEnemyFollowers(1), 4.into()),
                    RecoverPp(2.into()),
                ]),
            ),
        ],
    );

    // 《文面:10231110》
    r.script(
        10231110,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                AddToHand(WITCHS_CAULDRON, 1.into()),
                If(Cond::OwnSuperEvolvedFollower, Box::new(sigils(2))),
            ]),
        )],
    );

    // 《文面:10231310》
    r.script(
        10231310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Destroy(Chosen(0)),
                    EarthRite {
                        cost: 1,
                        then: Box::new(Damage(EnemyLeader, 2.into())),
                    },
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10232120》
    fn perfumer() -> Effect {
        Seq(vec![Damage(Chosen(0), 3.into()), sigils(1)])
    }
    r.script(
        10232120,
        &[],
        vec![
            Ability::new(Fanfare, perfumer()).choose(EnemyFollower, 1),
            Ability::new(Evolve, perfumer()).choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10233310》
    r.script(
        10233310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                sigils(1),
                GainCrest {
                    crest: PAMELA_CREST,
                    enemy: false,
                },
            ]),
        )],
    );

    // 《文面:10233312》
    // 現時点の攻撃力・体力と同じだけ+する。体力の分は最大値も上がる [rule:stats.double]。
    r.script(
        10233312,
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Seq(vec![
                Draw(1.into()),
                EarthRite {
                    cost: 10,
                    then: Box::new(DoubleStats(AllyFollowers)),
                },
            ]),
        )],
    )
    .countdown(1);

    // 《文面:10234110》
    r.script(
        10234110,
        &[],
        vec![
            Ability::new(
                Trigger::last_words(),
                EarthRite {
                    cost: 2,
                    then: Box::new(Summon(GLUTTONY_ANATHEMA, 1.into())),
                },
            ),
            Ability::new(SuperEvolve, Destroy(Chosen(0))).choose(EnemyFollower, 2),
        ],
    )
    .keywords(Keywords::AURA);

    // 《文面:10234120》
    // 【進化時】も同じ能力が働く。モードは選び直す《カードQ&A:10234120》。
    fn norman() -> Effect {
        EarthRite {
            cost: 1,
            then: Box::new(Modes(vec![
                Seq(vec![
                    Summon(GUARDIAN_GOLEM, 1.into()),
                    Grant(Summoned, Keywords::BARRIER.into()),
                ]),
                Draw(3.into()),
                Heal(OwnLeader, 4.into()),
            ])),
        }
    }
    r.script(
        10234120,
        &[],
        vec![
            Ability::new(Fanfare, norman()).choose(Mode(3), 1),
            Ability::new(Evolve, norman()).choose(Mode(3), 1),
        ],
    );

    // カードの id の順に並べ、そのカードが使うトークン・クレストは使うカードの直後に置く。

    // 《文面:10131110》
    r.script(
        10131110,
        &[],
        vec![
            Ability::new(Trigger::spellboosted(), Buff(This, 1, 1)),
            Ability::new(Fanfare, Damage(Chosen(0), Value::ThisAtk)).choose(EnemyFollower, 1),
        ],
    )
    .spellboost();

    // 《文面:10131140》
    r.script(
        10131140,
        &[],
        vec![
            Ability::new(Fanfare, Draw(2.into())),
            Ability::new(Evolve, Spellboost(AllyHandCards, 2.into())),
        ],
    );

    // 《文面:10132110》
    r.script(
        10132110,
        &[],
        vec![
            Ability::new(Fanfare, Spellboost(AllyHandCards, 1.into())),
            Ability::new(
                Evolve,
                Seq(vec![
                    Damage(Chosen(0), 3.into()),
                    Spellboost(AllyHandCards, 1.into()),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    );

    // 《文面:10132120》
    // （Xはこの進化時で出した(card:90031110) も数える）
    r.script(
        10132120,
        &[],
        vec![
            Ability::new(Trigger::spellboosted(), ModifyCost(This, -1)),
            Ability::new(
                Evolve,
                Seq(vec![
                    Summon(CLAY_GOLEM, 1.into()),
                    Damage(EnemyFollowers, Value::AllyFollowerCountOfTribe(GOLEM)),
                ]),
            ),
        ],
    )
    .spellboost();

    // 《文面:10132130》
    r.script(
        10132130,
        &[],
        vec![
            Ability::new(Trigger::spellboosted(), RaiseX(1)),
            Ability::new(Fanfare, Damage(EnemyFollowers, Value::XFrom(0))),
            Ability::new(Evolve, Spellboost(AllyHandCards, 2.into())),
        ],
    )
    .spellboost();

    // 《文面:10132320》
    // 体力は今の体力と最大値の両方を1にする [rule:stats.set-life]。
    // 《カードQ&A:10132320》の「進化させると6/3」の体力3は、最大値1に進化の+2が乗った値。
    r.script(
        10132320,
        &[],
        vec![
            Ability::new(Trigger::spellboosted(), ModifyCost(This, -1)),
            Ability::new(
                Spell,
                Seq(vec![
                    SetStats {
                        target: Chosen(0),
                        atk: None,
                        life: Some(1.into()),
                    },
                    Grant(
                        Chosen(0),
                        Rewrite::CannotAttack.until(Until::OpponentTurnEnd),
                    ),
                ]),
            )
            .choose(EnemyFollower, 1),
        ],
    )
    .spellboost();

    // 《文面:10133310》
    // 変身の処理を待つ間にデッキに戻っても変身する [rule:in-hand.held-at-resolve]。
    r.script(
        10133310,
        &[],
        vec![
            Ability::new(
                Trigger::spellboosted(),
                Seq(vec![
                    RaiseX(1),
                    Afterwards(Box::new(If(
                        Cond::XRaisedAtLeast(5),
                        Box::new(TransformThis(GROWN_DESU)),
                    ))),
                ]),
            ),
            Ability::new(Spell, Draw(2.into())),
        ],
    )
    .spellboost();

    // 《文面:90033310》
    r.script(
        GROWN_DESU.raw(),
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Draw(2.into()),
                Damage(RandomEnemyFollowers(1), 2.into()),
            ]),
        )],
    );

    // 《文面:10134110》
    // エンハンスは文面の順（ファンファーレの後）。
    // 破壊はこのファンファーレで出した式神フォロワーも含み、その元の攻撃力/体力が(card:90034120) の+X/+Yになる《FAQ:s99nerwk4》。
    r.script(
        10134110,
        &[10],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(TENKOU, 1.into()),
                    Summon(RAVAGE_ONI, 1.into()),
                    Summon(KATASHIRO, 1.into()),
                    If(
                        Cond::Enhanced(10),
                        Box::new(Seq(vec![
                            Destroy(AllyFollowersOfTribe(SHIKIGAMI)),
                            Summon(KIJIN, 1.into()),
                        ])),
                    ),
                ]),
            ),
            Ability::new(SuperEvolve, Grant(Chosen(0), Keywords::STORM.into()))
                .choose(AllyFollowerOfTribe(SHIKIGAMI), 1),
        ],
    );

    // 《文面:90031130》
    r.script(
        KATASHIRO.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Spellboost(AllyHandCards, 1.into()),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:90034110》
    r.script(
        TENKOU.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Spellboost(AllyHandCards, 3.into()),
        )],
    )
    .keywords(Keywords::WARD);

    // 《文面:90034120》
    // 《FAQ:s99nerwk4》の【例2】のとおり、破壊された(card:90034120) 自身も元の1/1で数える。
    r.script(
        KIJIN.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::Entered),
            BuffX(
                This,
                Value::DestroyedTribeAtkThisTurn(SHIKIGAMI),
                Value::DestroyedTribeLifeThisTurn(SHIKIGAMI),
            ),
        )],
    )
    .keywords(Keywords::WARD | Keywords::AURA);

    // 《文面:10134120》
    r.script(
        10134120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(ANN_GREAT_SPIRIT, 1.into()),
                    Spellboost(AllyHandCards, 3.into()),
                ]),
            ),
            Ability::new(Evolve, Damage(Chosen(0), 3.into())).choose(EnemyFollower, 1),
        ],
    );

    // 《文面:90034130》
    r.script(
        ANN_GREAT_SPIRIT.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Opponent)),
            Destroy(This),
        )],
    )
    .keywords(Keywords::RUSH | Keywords::WARD);

    // 《文面:10231120》
    // （戻すカードが無くても働く。(card:10101110) も戻さずに引く《カードQ&A:10101110》）
    r.script(
        10231120,
        &[],
        vec![
            Ability::new(Fanfare, Seq(vec![HandToDeck(0), DrawFiltered(spells(), 1)]))
                .choose(AllyHandCard, 1),
        ],
    );

    // 《文面:10232110》
    r.script(
        10232110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(ONION_CORPS, 2.into())),
            Ability::new(
                Evolve,
                GainCrest {
                    crest: BARZENT_CREST,
                    enemy: false,
                },
            ),
        ],
    );

    // 《文面:90032110》
    r.script(
        ONION_CORPS.raw(),
        &[],
        vec![Ability::new(
            Trigger::strike(),
            Spellboost(AllyHandCards, 1.into()),
        )],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10232112》
    r.script(
        BARZENT_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::TurnStart(TurnSide::Own)),
            Summon(ONION_CORPS, 1.into()),
        )],
    );

    // 《文面:10232310》
    r.script(
        10232310,
        &[],
        vec![
            Ability::new(Trigger::spellboosted(), RaiseX(1)),
            Ability::new(Spell, SplitDamage(EnemyFollowers, Value::XFrom(0))),
        ],
    )
    .spellboost();

    // 《文面:10331110》
    // （読むのはプレイしたときのコストで、コスト変更後。`Cond::ThisCostIs`）
    r.script(
        10331110,
        &[],
        vec![Ability::new(
            Fanfare,
            If(
                Cond::Not(Box::new(Cond::ThisCostIs(2))),
                Box::new(Heal(OwnLeader, 3.into())),
            ),
        )],
    );

    // 《文面:10331120》
    fn shikigami_disciple() -> Effect {
        Summon(KATASHIRO, 1.into())
    }
    r.script(
        10331120,
        &[],
        vec![
            Ability::new(Fanfare, shikigami_disciple()),
            Ability::new(Evolve, shikigami_disciple()),
        ],
    );

    // 《文面:10331310》
    r.script(
        10331310,
        &[],
        vec![Ability::new(
            Spell,
            GainCrest {
                crest: CRYSTAL_GAGING_CREST,
                enemy: false,
            },
        )],
    );

    // 《文面:10331312》
    r.script(
        CRYSTAL_GAGING_CREST.raw(),
        &[],
        vec![Ability::new(
            Trigger::last_words(),
            Seq(vec![Draw(2.into()), Damage(EnemyFollowers, 4.into())]),
        )],
    )
    .countdown(2);

    // 《文面:10332110》
    // （「場の他のフォロワー」は両方の場。`ChoiceFilter::OtherFollower` で表す）
    r.script(
        10332110,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                Damage(OtherFollowers, 3.into()),
                If(
                    Cond::Not(Box::new(Cond::ThisCostIs(5))),
                    Box::new(Draw(2.into())),
                ),
            ]),
        )],
    );

    // 《文面:10332210》
    // 文面にコストが無いのでアクトは0。
    // 「コストが変化している」はプレイした時点のコストが元のコストと違うこと。
    // 元のコストに戻っていれば働かない《カードQ&A:10332210#3》。
    r.script(
        10332210,
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Played)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .cost_changed(),
                Seq(vec![Draw(1.into()), AddCountdown((-1).into())]),
            ),
            Ability::new(
                Engage(0),
                Seq(vec![ModifyCost(Chosen(0), 1), Buff(Chosen(0), 1, 1)]),
            )
            .choose(AllyHandFollower, 1),
        ],
    )
    .countdown(5);

    // 《文面:10332310》
    r.script(
        10332310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Summon(GUARDIAN_GOLEM, 1.into()),
                Summon(CLAY_GOLEM, 1.into()),
            ]),
        )],
    );

    // 《文面:10333110》
    // （コピーは作った時点の状態をコピーするので、超進化したこのカードのコピーは超進化している《FAQ:h0bp1fbaf7qv》）
    r.script(
        10333110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                If(
                    Cond::Not(Box::new(Cond::ThisCostIs(3))),
                    Box::new(CopyToBoard(This, 2.into())),
                ),
            ),
            Ability::new(SuperEvolve, CopyToBoard(This, 1.into())),
        ],
    )
    .keywords(Keywords::RUSH);

    // 《文面:10333310》
    r.script(
        10333310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    ModifyCost(Chosen(0), 1),
                    Destroy(RandomEnemyFollowers(1)),
                ]),
            )
            .choose(AllyHandFollower, 1),
        ],
    );

    // 《文面:10334110》
    // （「それ」は同じ超進化の【進化時】が選んだカードで、選ぶのは1回だけ [rule:referent.evolve-and-super]）
    r.script(
        10334110,
        &[],
        vec![
            Ability::new(Fanfare, Draw(1.into())),
            Ability::new(Evolve, Banish(Chosen(0))).choose(EnemyFollower, 1),
            Ability::new(SuperEvolve, Banish(EnemySameNameAsChosen)),
        ],
    );

    // 《文面:10334120》
    // 変身したカードは新しいカードで、手札での変更を引き継がない [rule:transform.in-hand-new]。
    // 「それ」は変身したカードなので、変身前の位置を覚えておいて変身させ、その位置に0を置く。
    r.script(
        10334120,
        &[],
        vec![Ability::new(
            Fanfare,
            Seq(vec![
                ModifyDeckCosts {
                    filter: CardFilter {
                        kind: Some(CardKind::Follower),
                        ..CardFilter::ANY
                    },
                    change: CostChange::Add(-3),
                },
                Remember(RandomAllyHandCardsMatching(spells(), 1)),
                Transform(Remembered, FALSE_PROOF),
                SetCostUntilEndOfTurn(Remembered, 0),
            ]),
        )],
    );

    // 《文面:90034310》
    r.script(
        FALSE_PROOF.raw(),
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                ModifyCost(AllyHandFollowers, 1),
                Destroy(EnemyFollowers),
            ]),
        )],
    );

    // 《文面:11031110》
    r.script(
        11031110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(CLUE, 1.into())),
            Ability::new(
                Watch::on(Event::Engaged)
                    .by(Actor::Ally)
                    .kind(CardKind::Amulet),
                Buff(This, 1, 1),
            ),
        ],
    )
    .keywords(Keywords::WARD);

    // 《文面:11031120》
    r.script(
        11031120,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Modes(vec![
                    EarthRite {
                        cost: 1,
                        then: Box::new(Damage(RandomEnemyFollowers(1), 2.into())),
                    },
                    sigils(2),
                ]),
            )
            .choose(Mode(2), 1),
        ],
    );

    // 《文面:11032110》
    r.script(
        11032110,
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
            Ability::new(Fanfare, Summon(CLUE, 1.into())),
            Ability::new(
                Watch::on(Event::Engaged)
                    .by(Actor::Ally)
                    .kind(CardKind::Amulet),
                Heal(OwnLeader, 1.into()),
            ),
        ],
    );

    // 《文面:11032120》
    fn tempest_ruler() -> Effect {
        EarthRite {
            cost: 1,
            then: Box::new(Summon(GUARDIAN_GOLEM, 1.into())),
        }
    }
    r.script(
        11032120,
        &[],
        vec![
            Ability::new(Fanfare, tempest_ruler()),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(GOLEM),
                Damage(RandomEnemyFollowers(1), 3.into()),
            ),
            Ability::new(Evolve, tempest_ruler()),
        ],
    );

    // 《文面:11033110》
    r.script(
        11033110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(SHATTERED_ERRAND, 1.into())),
            Ability::new(
                Watch::on(Event::Engaged)
                    .by(Actor::Ally)
                    .kind(CardKind::Amulet),
                Damage(RandomEnemyFollowers(1), 5.into()),
            ),
            Ability::new(Evolve, RecoverPp(1.into())),
        ],
    );

    // 《文面:11034110》
    r.script(
        11034110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(CLUE, 1.into())),
            Ability::new(
                Watch::on(Event::Engaged)
                    .by(Actor::Ally)
                    .kind(CardKind::Amulet),
                Damage(RandomEnemyFollowers(1), 3.into()),
            ),
            Ability::new(
                Evolve,
                GainCrest {
                    crest: NOIN_CREST,
                    enemy: false,
                },
            ),
        ],
    );

    // 《文面:11034112》
    r.script(
        NOIN_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::Engaged)
                .by(Actor::Ally)
                .kind(CardKind::Amulet),
            OncePerTurn(Box::new(RecoverPp(1.into()))),
        )],
    );

    // 《文面:11034120》
    // Xが0なら何も割りふらない《カードQ&A:11034120》。
    r.script(
        11034120,
        &[],
        vec![Ability::new(
            Fanfare,
            SplitDamage(
                EnemyFollowersAndLeader,
                Value::AllySigils(SigilKind::EarthSigil),
            ),
        )],
    );

    // 《文面:11031310》
    r.script(
        11031310,
        &[8],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Summon(CLAY_GOLEM, 3.into()),
                If(
                    Cond::Enhanced(8),
                    Box::new(Grant(Summoned, Keywords::STORM.into())),
                ),
            ]),
        )],
    );

    // 《文面:11032310》
    r.script(
        11032310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                Summon(CLUE, 1.into()),
                If(
                    Cond::ActedAmuletThisTurn(Tribes::NONE),
                    Box::new(Damage(RandomEnemyFollowers(1), 3.into())),
                ),
            ]),
        )],
    );

    // 《文面:11033310》
    r.script(
        11033310,
        &[],
        vec![Ability::new(
            Spell,
            Seq(vec![
                AddToHand(CLUE, 1.into()),
                GainCrest {
                    crest: INTERROGATION_CREST,
                    enemy: false,
                },
            ]),
        )],
    );

    // 《文面:11033312》
    r.script(
        INTERROGATION_CREST.raw(),
        &[],
        vec![Ability::new(
            Watch::on(Event::Engaged)
                .by(Actor::Ally)
                .kind(CardKind::Amulet),
            NextUnusedOption(vec![
                Damage(RandomEnemyFollowers(1), 3.into()),
                Heal(OwnLeader, 2.into()),
                Seq(vec![RecoverEp(1), Destroy(This)]),
            ]),
        )],
    );

    // 《文面:11131110》
    r.script(
        11131110,
        &[],
        vec![
            Ability::new(Trigger::spellboosted(), RaiseX(1)),
            Ability::new(Fanfare, Summon(SNOWMAN, Value::XFrom(0))),
            Ability::new(Trigger::last_words(), Spellboost(AllyHandCards, 1.into())),
        ],
    )
    .spellboost();

    // 《文面:11131120》
    r.script(
        11131120,
        &[],
        vec![
            Ability::new(Fanfare, Summon(SNOWMAN, 2.into())),
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Spellboost(
                    AllyHandCards,
                    Value::AllyFollowerCountOfTribe(Tribes::SNOWMAN),
                ),
            ),
            Ability::new(Evolve, Summon(SNOW_KNIGHT, 1.into())),
        ],
    );

    // 《文面:11131310》
    r.script(
        11131310,
        &[],
        vec![
            Ability::new(Trigger::spellboosted(), ModifyCost(This, -1)),
            Ability::new(Spell, Destroy(Chosen(0))).choose(EnemyFollower, 1),
        ],
    )
    .spellboost();

    // 《文面:11132110》
    r.script(
        11132110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(WILD_SNOWMAN, 2.into()),
                    Summon(SNOW_KNIGHT, 2.into()),
                ]),
            ),
            Ability::new(
                SuperEvolve,
                Buff(AllyFollowersOfTribe(Tribes::SNOWMAN), 1, 1),
            ),
        ],
    );

    // 《文面:11132120》
    fn frozen_owl() -> Effect {
        Seq(vec![Draw(1.into()), Spellboost(AllyHandCards, 1.into())])
    }
    r.script(
        11132120,
        &[],
        vec![
            Ability::new(Fanfare, frozen_owl()),
            Ability::new(Evolve, frozen_owl()),
        ],
    );

    // 《文面:11132310》
    r.script(
        11132310,
        &[],
        vec![
            Ability::new(Trigger::spellboosted(), ModifyCost(This, -1)),
            Ability::new(Spell, Grant(Chosen(0), Rewrite::IgnoreWard.into()))
                .choose(AllyFollower, 1),
        ],
    )
    .spellboost();

    // 《文面:11133110》
    r.script(
        11133110,
        &[],
        vec![
            Ability::new(Trigger::last_words(), sigils(1)),
            Ability::new(
                SuperEvolve,
                EarthRite {
                    cost: 2,
                    then: Box::new(Seq(vec![Draw(2.into()), Heal(OwnLeader, 2.into())])),
                },
            ),
        ],
    );

    // 《文面:11133310》
    r.script(
        11133310,
        &[],
        vec![
            Ability::new(Trigger::spellboosted(), RaiseX(1)),
            Ability::new(
                Spell,
                IfElse(
                    Cond::XRaisedAtLeast(5),
                    Box::new(Summon(WILD_SNOWMAN, 1.into())),
                    Box::new(Summon(SNOW_KNIGHT, 1.into())),
                ),
            ),
        ],
    )
    .spellboost();

    // 《文面:11134110》
    r.script(
        11134110,
        &[],
        vec![
            Ability::new(
                Fanfare,
                Seq(vec![
                    Summon(ONION_CORPS, 3.into()),
                    GrantTribes(Summoned, Tribes::SNOWMAN),
                ]),
            ),
            Ability::new(
                Evolve,
                GainCrest {
                    crest: BERGENT_FESTIVAL_CREST,
                    enemy: false,
                },
            ),
        ],
    );

    // 《文面:11134112》
    r.script(
        BERGENT_FESTIVAL_CREST.raw(),
        &[],
        vec![
            Ability::new(
                Watch::on(Event::Attacked {
                    target: AttackTargetKind::Either,
                })
                .by(Actor::Ally)
                .kind(CardKind::Follower)
                .tribe(Tribes::SNOWMAN),
                Buff(Entering, 1, 0),
            ),
            Ability::new(
                Watch::on(Event::TurnStart(TurnSide::Own)),
                Seq(vec![
                    Summon(ONION_CORPS, 1.into()),
                    GrantTribes(Summoned, Tribes::SNOWMAN),
                ]),
            ),
        ],
    )
    .countdown(3);

    // 《文面:11134120》
    r.script(
        11134120,
        &[],
        vec![
            Ability::new(Trigger::spellboosted(), ModifyCost(This, -1)),
            Ability::new(
                Fanfare,
                Seq(vec![
                    HandAllToDeck,
                    Draw(6.into()),
                    Spellboost(AllyHandCards, 6.into()),
                ]),
            ),
        ],
    )
    .spellboost();
}

/// 過去の版（パッチを戻したときの姿）。
/// 今の版は `register` にあり、旧版は丸ごと書く（`Ability` の木構造の差分は表現できない）。
/// コメントには旧版で変わった文の文面とパッチの定数だけを書く。
pub(crate) fn register_environments(r: &mut impl Registry) {
    // 《文面:10632310》
    // `PATCH_9_0` の変更前。
    // 今の版が引く2枚はクラスも種類も問わない。
    // 選べる(card:10631110)が無ければプレイできないのは今の版と同じ [rule:choose.not-enough]。
    r.environment(
        PATCH_9_0,
        10632310,
        &[],
        vec![
            Ability::new(
                Spell,
                Seq(vec![
                    Destroy(Chosen(0)),
                    DrawFiltered(
                        CardFilter {
                            kind: Some(CardKind::Follower),
                            class: Some(cardsim_core::Class::Rune),
                            ..CardFilter::ANY
                        },
                        2,
                    ),
                ]),
            )
            .choose(AllyFollowerNamed(CELESTIAL_HAND), 1),
        ],
    );

    // 《文面:10633310》
    // `PATCH_9_1` の変更前。
    // 今の版は【エンハンス_6】。
    // コスト3は数値のパッチが戻す。
    // 能力そのものは今の版と同じ（モードと、「それは」が指す直前に出した(card:10631110)）。
    r.environment(
        PATCH_9_1,
        10633310,
        &[5],
        vec![
            Ability::new(
                Spell,
                Modes(vec![
                    Seq(vec![
                        Summon(CELESTIAL_HAND, 1.into()),
                        Buff(Summoned, 1, 0),
                        Grant(Summoned, Keywords::STORM.into()),
                    ]),
                    Seq(vec![Summon(CELESTIAL_HAND, 2.into()), Buff(Summoned, 1, 0)]),
                ]),
            )
            .choose(Mode(2), Value::when(Cond::Enhanced(5), 2, 1)),
        ],
    );

    // 《文面:10533110》
    // `PATCH_10_1` の変更前。【超進化時】の能力が無い。
    r.environment(
        PATCH_10_1,
        10533110,
        &[],
        vec![
            Ability::new(Fanfare, Summon(GUARDIAN_GOLEM, 2.into())),
            Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower)
                    .tribe(GOLEM),
                EarthRite {
                    cost: 1,
                    then: Box::new(EvolveTargets(Entering, EvolveKind::Evolve)),
                },
            ),
        ],
    );
}

/// 自分の場の土の印をn増やす [rule:earth-sigil.add]。
/// 印が無ければ(card:90031210) 1枚を出してその印をnにする。
fn sigils(n: u8) -> Effect {
    AddEarthSigils {
        token: SIGIL_SHARD,
        count: n,
    }
}

/// 【融合】カード：手札のどのカードも素材にできる（枚数の指定は無い）。
fn fusion_any() -> ChoiceFilter {
    FusionMaterial(FusionFilter::Kind {
        kind: None,
        class: None,
        tribe: Tribes::NONE,
    })
}

/// カードの種類がスペル。
fn spells() -> CardFilter {
    CardFilter {
        kind: Some(CardKind::Spell),
        ..CardFilter::ANY
    }
}

/// 【融合】の素材に選べる上限。手札は9枚で、融合するカード自身は選べないので8枚。
const MAX_FUSION_MATERIALS: i32 = 8;

const CLUE: CardId = CardId::new(90001210);
const SHATTERED_ERRAND: CardId = CardId::new(11031110);

// クレスト：クレストを持つカードの id の末尾を2にしたもの。
const ELMOTT_CREST: CardId = CardId::new(10433112);
const RINKLE_CREST: CardId = CardId::new(10534112);
const INSOMNIA_WITCH_CREST: CardId = CardId::new(10532112);
const SHIIMU_CREST: CardId = CardId::new(10634112);
const TICO_CREST: CardId = CardId::new(10833112);
const SEFIE_CREST: CardId = CardId::new(10934112);
const INTERROGATION_CREST: CardId = CardId::new(11033312);
const NOIN_CREST: CardId = CardId::new(11034112);

const CLAY_GOLEM: CardId = CardId::new(90031110);
const RINKLE: CardId = CardId::new(10534110);
const CARAVAN_MAMMOTH: CardId = CardId::new(10002120);
const CELESTIAL_HAND: CardId = CardId::new(10631110);
const CELESTIAL_DEPTHS: CardId = CardId::new(90034330);
const VALIANT_FALCON: CardId = CardId::new(90061130);
const MANARIA_MISSILE: CardId = CardId::new(90031310);
const SUMMON_TRUTH: CardId = CardId::new(10031320);
const IMMERSIVE_SUBJECT: CardId = CardId::new(10931110);
const VENTURE_GRIMOIRE: CardId = CardId::new(10632120);
const GUARDIAN_GOLEM: CardId = CardId::new(90031120);
const SONIC_FOUR: CardId = CardId::new(90034340);
const GREAT_RETURN: CardId = CardId::new(90034350);
const RAVAGE_ONI: CardId = CardId::new(90031140);
const ARS_MAGNA: CardId = CardId::new(90034320);
const SIGIL_SHARD: CardId = CardId::new(90031210);
const WITCHS_CAULDRON: CardId = CardId::new(10031210);
const MIREILLE_RIZET: CardId = CardId::new(10432120);
const CHARMING_MONSTER: CardId = CardId::new(10732110);
const LOVELY_MASTERPIECE: CardId = CardId::new(10734120);
const THUNDERSTRIKE: CardId = CardId::new(10832320);
const GLUTTONY_ANATHEMA: CardId = CardId::new(10234110);
const DEVOURING_ANATHEMA: CardId = CardId::new(10734110);
const ALCHEMIST_CREST: CardId = CardId::new(10434122);
const GLUTTONY_CREST: CardId = CardId::new(10734112);
const NONO_CREST: CardId = CardId::new(10133112);
const PAMELA_CREST: CardId = CardId::new(10233312);
const KATASHIRO: CardId = CardId::new(90031130);
const ONION_CORPS: CardId = CardId::new(90032110);
const BERGENT_FESTIVAL_CREST: CardId = CardId::new(11134112);
const GROWN_DESU: CardId = CardId::new(90033310);
const TENKOU: CardId = CardId::new(90034110);
const KIJIN: CardId = CardId::new(90034120);
const ANN_GREAT_SPIRIT: CardId = CardId::new(90034130);
const FALSE_PROOF: CardId = CardId::new(90034310);
const BARZENT_CREST: CardId = CardId::new(10232112);
const CRYSTAL_GAGING_CREST: CardId = CardId::new(10331312);
const GOLEM: Tribes = Tribes::from_id(12);
const SHIKIGAMI: Tribes = Tribes::from_id(13);
const MYSTERIA: Tribes = Tribes::from_id(11);
