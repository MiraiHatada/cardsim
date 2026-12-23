//! リーダーを含む割りふり・変身・リーダーのバリアなどのテストのカード。

pub(crate) use crate::common::*;
use cardsim_core::effect::Target;
use cardsim_core::{
    Ability, Action, CardDb, CardDef, CardFilter, CardId, CardKind, ChoiceFilter, CostChange,
    Effect, Game, InstanceId, Keywords, Pick, Seat, Tribes, Trigger, Value,
};

/// (card:90004310)：相手のリーダーの最大体力を1にする。
pub(crate) const ASTATOTH: u32 = 750;

/// (card:90024310)：相手フォロワー全部とリーダーへ4ダメージを割りふる。
pub(crate) const AFTERGLOW: u32 = 751;

/// 仮のカード（破壊した枚数とリーダーを含む割りふりを合わせた形）：場に出たとき自分のアミュレットをすべて破壊し、相手フォロワー全部とリーダーへXダメージを割りふる（Xはこの効果で破壊した枚数）。
/// (card:10163110)の文面は割りふりではなく「Xダメージ」で、そちらは各対象への `Damage` として値のテストが確かめる。
pub(crate) const SKULLFAIN: u32 = 752;

/// (card:10114120)：場に出たとき、手札にあるコスト2以下のエルフクラスのカードをすべて(card:90014310)に変身させる。
pub(crate) const ROSE_QUEEN: u32 = 753;

/// (card:90014310)（変身先）。
pub(crate) const ROSE_FLASH: u32 = 754;

/// (card:10272110)：場に出たとき、手札の人形フォロワーを1枚選び、(card:90072130)に変身させる。
pub(crate) const FEAR: u32 = 755;

/// (card:90072130)（変身先）。
pub(crate) const DOLL_SLAUGHTER: u32 = 756;

/// (card:10334120)：場に出ると、自分のデッキにいるフォロワーのコストをすべて3下げ、手札にあるスペルからランダムに1枚を(card:90034310)に変身させる。
/// ターン終了までそのコストは0。
pub(crate) const LEO: u32 = 757;

/// (card:90034310)（変身先）。
pub(crate) const FALSE_PROOF: u32 = 758;

/// (card:10272310)：手札にあるアーティファクトフォロワーを1枚選び、そのフォロワーに【突進】と「破壊されたときデッキから1枚引く」能力を与える。
pub(crate) const ICAROS: u32 = 759;

/// (card:10362210)：破壊されたとき自分のリーダーを2回復し、自分のリーダーに【バリア】を与える。
pub(crate) const TEMPLE: u32 = 760;

/// アーティファクトフォロワー（手札の【ラストワード】付与で選ぶ対象）。
pub(crate) const ARTIFACT: u32 = 761;

/// 人形フォロワー（手札の変身で選ぶ対象）。
pub(crate) const PUPPET: u32 = 762;

/// エルフ・フォロワー。コスト2（手札の変身の条件に適合する）。
pub(crate) const FOREST_LOW: u32 = 763;

/// エルフ・フォロワー。コスト0（手札の変身の条件に適合する）《カードQ&A:10114120》。
pub(crate) const FOREST_ZERO: u32 = 764;

/// エルフ・フォロワー。コスト3（手札の変身の条件に適合しない）。
pub(crate) const FOREST_HIGH: u32 = 765;

/// ニュートラル・フォロワー。コスト2（クラスが違うので手札の変身の条件に適合しない）。
pub(crate) const NEUTRAL_TWO: u32 = 766;

/// スペル。コスト1（手札のランダムな変身の対象）。
pub(crate) const SPELL_ONE: u32 = 767;

/// スペル。コスト2（手札のランダムな変身の対象）。
pub(crate) const SPELL_TWO: u32 = 768;

/// デッキから1枚引くだけのスペル。コスト1（付与したラストワードの確かめに使う）。
pub(crate) const DRAW_ONE: u32 = 769;

/// フォロワー。コスト5（デッキのコスト）。
pub(crate) const COST_FIVE: u32 = 770;

/// フォロワー。コスト1（デッキのコスト）。
pub(crate) const COST_ONE: u32 = 772;

/// 何もしないスペル。コスト1（死の確認を起こすためだけに使う）。
pub(crate) const FILLER: u32 = 771;

/// 人形のタイプ（タイプID 15）。
pub(crate) const PUPPET_TRIBE: Tribes = Tribes::from_id(15);

/// アーティファクトのタイプ（タイプID 14）。
pub(crate) const ARTIFACT_TRIBE: Tribes = Tribes::from_id(14);

pub(crate) fn follower(id: u32, cost: u8, atk: i32, life: i32, abilities: Vec<Ability>) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: format!("effect test {id}"),
        kind: CardKind::Follower,
        cost,
        atk,
        life,
        abilities,
        ..Default::default()
    }
}

pub(crate) fn spell(id: u32, cost: u8, abilities: Vec<Ability>) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: format!("effect test {id}"),
        kind: CardKind::Spell,
        cost,
        abilities,
        ..Default::default()
    }
}

pub(crate) fn splits_and_transforms_db() -> CardDb {
    let mut db = db();
    db.insert(spell(
        ASTATOTH,
        10,
        vec![Ability::new(
            Trigger::Spell,
            Effect::SetEnemyLeaderMaxLife(1),
        )],
    ));
    db.insert(spell(
        AFTERGLOW,
        1,
        vec![Ability::new(
            Trigger::Spell,
            Effect::SplitDamage(Target::EnemyFollowersAndLeader, 4.into()),
        )],
    ));
    db.insert(follower(
        SKULLFAIN,
        6,
        4,
        4,
        vec![Ability::new(
            Trigger::Fanfare,
            Effect::Seq(vec![
                Effect::Destroy(Target::AllyAmulets),
                Effect::SplitDamage(Target::EnemyFollowersAndLeader, Value::DestroyedCount),
            ]),
        )],
    ));
    db.insert(follower(
        ROSE_QUEEN,
        9,
        6,
        6,
        vec![Ability::new(
            Trigger::Fanfare,
            Effect::Transform(
                Target::AllyHandCardsMatching(CardFilter {
                    class: Some(cardsim_core::Class::Forest),
                    max_cost: Some(2),
                    ..CardFilter::ANY
                }),
                CardId::new(ROSE_FLASH),
            ),
        )],
    ));
    db.insert(spell(ROSE_FLASH, 1, Vec::new()));
    db.insert(follower(
        FEAR,
        2,
        1,
        1,
        vec![
            Ability::new(
                Trigger::Fanfare,
                Effect::Transform(Target::Chosen(0), CardId::new(DOLL_SLAUGHTER)),
            )
            .choose(
                ChoiceFilter::AllyHandFollowerOfTribe {
                    tribe: PUPPET_TRIBE,
                    max_cost: None,
                },
                1,
            ),
        ],
    ));
    db.insert(follower(DOLL_SLAUGHTER, 1, 3, 1, Vec::new()));
    // (card:10334120)の効果（デッキのコストを下げ、手札のスペル1枚を変身させてコスト0にする）。
    db.insert(follower(
        LEO,
        9,
        9,
        9,
        vec![Ability::new(
            Trigger::Fanfare,
            Effect::Seq(vec![
                Effect::ModifyDeckCosts {
                    filter: CardFilter {
                        kind: Some(CardKind::Follower),
                        ..CardFilter::ANY
                    },
                    change: CostChange::Add(-3),
                },
                Effect::Remember(Target::RandomAllyHandCardsMatching(
                    CardFilter {
                        kind: Some(CardKind::Spell),
                        ..CardFilter::ANY
                    },
                    1,
                )),
                Effect::Transform(Target::Remembered, CardId::new(FALSE_PROOF)),
                Effect::SetCostUntilEndOfTurn(Target::Remembered, 0),
            ]),
        )],
    ));
    db.insert(spell(FALSE_PROOF, 4, Vec::new()));
    // (card:10272310)：付与するラストワードはこのスペルの2番目の能力（`AbilityHome::Granted`）。
    db.insert(spell(
        ICAROS,
        1,
        vec![
            Ability::new(
                Trigger::Spell,
                Effect::Seq(vec![
                    Effect::Grant(Target::Chosen(0), Keywords::RUSH.into()),
                    Effect::GrantText(Target::Chosen(0), 1),
                ]),
            )
            .choose(
                ChoiceFilter::AllyHandFollowerOfTribe {
                    tribe: ARTIFACT_TRIBE,
                    max_cost: None,
                },
                1,
            ),
            Ability::granted(Trigger::last_words(), Effect::Draw(1.into())),
        ],
    ));
    db.insert(CardDef {
        id: CardId::new(TEMPLE),
        name: format!("effect test {TEMPLE}"),
        kind: CardKind::Amulet,
        cost: 3,
        abilities: vec![Ability::new(
            Trigger::last_words(),
            Effect::Seq(vec![
                Effect::Heal(Target::OwnLeader, 2.into()),
                Effect::Grant(Target::OwnLeader, Keywords::BARRIER.into()),
            ]),
        )],
        countdown: Some(2),
        ..Default::default()
    });
    let mut artifact = follower(ARTIFACT, 2, 2, 2, Vec::new());
    artifact.tribes = ARTIFACT_TRIBE;
    db.insert(artifact);
    let mut puppet = follower(PUPPET, 1, 2, 2, Vec::new());
    puppet.tribes = PUPPET_TRIBE;
    db.insert(puppet);
    let mut forest_low = follower(FOREST_LOW, 2, 1, 1, Vec::new());
    forest_low.class = cardsim_core::Class::Forest;
    db.insert(forest_low);
    let mut forest_zero = follower(FOREST_ZERO, 0, 1, 1, Vec::new());
    forest_zero.class = cardsim_core::Class::Forest;
    db.insert(forest_zero);
    let mut forest_high = follower(FOREST_HIGH, 3, 1, 1, Vec::new());
    forest_high.class = cardsim_core::Class::Forest;
    db.insert(forest_high);
    db.insert(follower(NEUTRAL_TWO, 2, 1, 1, Vec::new()));
    db.insert(spell(SPELL_ONE, 1, Vec::new()));
    db.insert(spell(SPELL_TWO, 2, Vec::new()));
    db.insert(spell(
        DRAW_ONE,
        1,
        vec![Ability::new(Trigger::Spell, Effect::Draw(1.into()))],
    ));
    db.insert(follower(COST_FIVE, 5, 5, 5, Vec::new()));
    db.insert(follower(COST_ONE, 1, 1, 1, Vec::new()));
    db.insert(spell(FILLER, 1, Vec::new()));
    db
}

/// `hand` と10 PPを持つ先攻のメインの段階。
pub(crate) fn start(db: &CardDb, hand: &[u32]) -> Game {
    let mut g = build_game(db, [deck(1, 30), deck(1, 30)], 17);
    let me = player_mut(&mut g, Seat::First);
    me.hand = hand
        .iter()
        .enumerate()
        .map(|(i, &c)| make_hand_card(100 + i as u32, c))
        .collect();
    me.pp = 10;
    me.max_pp = 10;
    g
}

pub(crate) fn enemy_unit(g: &mut Game, id: u32, card: u32, atk: i32, life: i32) -> InstanceId {
    let unit = make_unit(id, card, CardKind::Follower, atk, life, Keywords::NONE, 0);
    let u = unit.id;
    player_mut(g, Seat::Second).board.push(unit);
    u
}

/// 選択中の候補（`Phase::Choosing`）。
pub(crate) fn picks(g: &Game, db: &CardDb) -> Vec<Pick> {
    g.legal_actions(db)
        .into_iter()
        .filter_map(|a| match a {
            Action::Choose(p) => Some(p),
            _ => None,
        })
        .collect()
}
