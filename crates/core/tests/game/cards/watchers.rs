//! 場を離れた・超進化した・体力が下がった・ダメージを受けて生き残った・財宝などを見張る能力のテストのカード。

pub(crate) use crate::common::*;
use cardsim_core::effect::Event;
use cardsim_core::effect::Target;
use cardsim_core::{
    Ability, Actor, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Cond, Effect, EvolutionKind,
    EvolutionMethod, FusionFilter, Game, InstanceId, Keywords, Seat, SubjectKind, Tribes, Trigger,
    Value, Watch, Zone,
};

/// (card:10113130)：手札にある間も働く。フォロワーが場から去るたび、自身のコストを1下げる。
pub(crate) const BALE: u32 = 800;

/// (card:10302110)：手札で働く。相手フォロワーが超進化するたび、【必殺】を得る。
pub(crate) const MOURNER: u32 = 801;

/// (card:10314110)：相手フォロワーの体力が場で下がるたび、自分のターンに1回だけ自分のリーダーを1回復する。
pub(crate) const KURURU: u32 = 802;

/// (card:10341110)：ダメージを受けて生き残るたび、自分のターンならデッキからフォロワーを1枚引く。
pub(crate) const SCORNFUL_YES: u32 = 803;

/// (card:10344122)：自分のフォロワーが、ダメージの後も場に残ったとき、自分のターンに1回だけ自分のリーダーを1回復する。
pub(crate) const GALMIEUX_CREST: u32 = 804;

/// (card:10162110)：自分の【守護】持ちフォロワーが破壊されるたび、自身を+1/+1する。
pub(crate) const SALISSA: u32 = 805;

/// (card:10323110)：自分が財宝カードをプレイまたは融合したとき、相手フォロワー1枚をランダムに選んで3ダメージ。
pub(crate) const USURPER: u32 = 806;

/// (card:10332210)：コストが変化した自分のフォロワーをプレイするたび、1枚引いて自身のカウントを1下げる。
pub(crate) const LAB: u32 = 807;

/// (card:90021320)（財宝のスペル）。
pub(crate) const LOOT_CARD: u32 = 808;

/// 財宝のカードを【融合】の素材にできる手札のカード。
pub(crate) const LOOT_FUSER: u32 = 809;

/// 何もしない1コストのスペル。
pub(crate) const NOTHING: u32 = 810;

/// 相手フォロワーすべてを-0/-2するスペル。
pub(crate) const SHRINK_ENEMY: u32 = 811;

/// 自分のフォロワーすべてを-0/-2するスペル（逆側）。
pub(crate) const SHRINK_ALLY: u32 = 812;

/// 相手フォロワー全部に1ダメージのスペル。
pub(crate) const PING_ENEMY: u32 = 813;

/// 両方の盤面のフォロワーに1ダメージのスペル。
pub(crate) const PING_ALLY: u32 = 814;

/// 両方の盤面のフォロワーに0ダメージのスペル。
pub(crate) const PING_ZERO: u32 = 816;

/// 自分の【守護】持ちフォロワー1枚を破壊するスペル。
pub(crate) const KILL_WARD: u32 = 815;

/// 自分のカードが場で消滅するたび、1枚引く。
pub(crate) const BANISH_DRAWER: u32 = 830;

/// 相手のフォロワーが場から消滅するたび、そのコピーを自分の場に出す。
pub(crate) const BANISH_COPIER: u32 = 831;

/// 自分の場のアミュレットを全部消滅させるスペル。
pub(crate) const BANISH_MY_AMULETS: u32 = 832;

/// 相手の場のカードを1枚選び、消滅させるスペル。
pub(crate) const BANISH_ENEMY_CARD: u32 = 833;

/// 手札で与えるテキストの出所（コピーが手札の分を公開するかのテスト用）。
pub(crate) const GRANTED_TEXT: u32 = 842;

/// 相手の場のフォロワーを全部消滅させるスペル。
pub(crate) const BANISH_ALL_ENEMY_FOLLOWERS: u32 = 834;

/// 手札のコストが最小のカードを1枚、乱数で消滅させるスペル。
pub(crate) const BANISH_CHEAPEST: u32 = 835;

/// 自分の場の証拠アミュレットを全部消滅させるスペル。
pub(crate) const BANISH_MY_EVIDENCE: u32 = 836;

/// 自分のカードが場で消滅するたび、墓場を+1するアミュレット。
pub(crate) const BANISH_AMULET_WATCHER: u32 = 837;

/// 証拠タイプを持つアミュレット（消滅の対象）。
pub(crate) const EVIDENCE_AMULET: u32 = 838;

/// 証拠タイプを持たないアミュレット（消滅の対象外）。
pub(crate) const PLAIN_AMULET: u32 = 839;

/// 自分の場のカードを1枚選び、破壊するスペル。
pub(crate) const DESTROY_MY_CARD: u32 = 840;

/// 相手のフォロワーを1枚選んで破壊するスペル。
pub(crate) const DESTROY_ENEMY_CARD: u32 = 841;

pub(crate) fn watchers_db() -> CardDb {
    let mut db = db();
    let follower = |id: u32, cost: u8, atk: i32, life: i32, abilities: Vec<Ability>| CardDef {
        id: CardId::new(id),
        name: format!("trigger test {id}"),
        kind: CardKind::Follower,
        cost,
        atk,
        life,
        abilities,
        ..Default::default()
    };
    let spell = |id: u32, cost: u8, abilities: Vec<Ability>| CardDef {
        id: CardId::new(id),
        name: format!("trigger test {id}"),
        kind: CardKind::Spell,
        cost,
        abilities,
        ..Default::default()
    };
    let amulet = |id: u32, cost: u8, abilities: Vec<Ability>, countdown: u8| CardDef {
        id: CardId::new(id),
        name: format!("trigger test {id}"),
        kind: CardKind::Amulet,
        cost,
        abilities,
        countdown: Some(countdown),
        ..Default::default()
    };
    db.insert(follower(
        BALE,
        8,
        4,
        4,
        vec![Ability::new(
            Watch::on(Event::Left)
                .by(Actor::Ally)
                .at(Zone::FIELD.union(Zone::HAND))
                .kind(CardKind::Follower),
            Effect::ModifyCost(Target::This, -1),
        )],
    ));
    db.insert(follower(
        MOURNER,
        2,
        1,
        3,
        vec![Ability::new(
            Watch::on(Event::Evolved {
                kind: EvolutionKind::SuperEvolved,
                method: EvolutionMethod::Either,
            })
            .by(Actor::Enemy)
            .at(Zone::HAND)
            .kind(CardKind::Follower),
            Effect::Grant(Target::This, Keywords::BANE.into()),
        )],
    ));
    db.insert(follower(
        KURURU,
        4,
        1,
        3,
        vec![Ability::new(
            Watch::on(Event::LifeLowered)
                .by(Actor::Enemy)
                .kind(CardKind::Follower),
            Effect::OncePerTurn(Box::new(Effect::Heal(Target::OwnLeader, 1.into()))),
        )],
    ));
    db.insert(follower(
        SCORNFUL_YES,
        2,
        2,
        5,
        vec![Ability::new(
            Watch::on(Event::SurvivedDamage),
            Effect::If(
                Cond::OwnTurn,
                Box::new(Effect::DrawFiltered(
                    cardsim_core::CardFilter {
                        kind: Some(CardKind::Follower),
                        ..Default::default()
                    },
                    1,
                )),
            ),
        )],
    ));
    db.insert(CardDef {
        id: CardId::new(GALMIEUX_CREST),
        name: "trigger test 804".to_string(),
        kind: CardKind::Crest,
        abilities: vec![Ability::new(
            Watch::on(Event::SurvivedDamage)
                .by(Actor::Ally)
                .kind(CardKind::Follower),
            Effect::OncePerTurn(Box::new(Effect::Heal(Target::OwnLeader, 1.into()))),
        )],
        ..Default::default()
    });
    db.insert(follower(
        SALISSA,
        2,
        2,
        2,
        vec![Ability::new(
            Watch::on(Event::Destroyed)
                .by(Actor::Ally)
                .kind(CardKind::Follower)
                .keyword(Keywords::WARD),
            Effect::Buff(Target::This, 1, 1),
        )],
    ));
    db.insert(amulet(
        USURPER,
        3,
        vec![Ability::new(
            Watch::on(Event::PlayedOrFused).by(Actor::Ally).loot(),
            Effect::Damage(Target::RandomEnemyFollowers(1), 3.into()),
        )],
        5,
    ));
    db.insert(amulet(
        LAB,
        3,
        vec![Ability::new(
            Watch::on(Event::Played)
                .by(Actor::Ally)
                .kind(CardKind::Follower)
                .cost_changed(),
            Effect::Seq(vec![
                Effect::Draw(1.into()),
                Effect::AddCountdown((-1).into()),
            ]),
        )],
        5,
    ));
    let mut loot = spell(LOOT_CARD, 1, Vec::new());
    loot.tribes = Tribes::LOOT;
    db.insert(loot);
    db.insert(follower(
        LOOT_FUSER,
        2,
        2,
        2,
        vec![
            Ability::new(Trigger::Fused, Effect::Seq(Vec::new())).choose(
                ChoiceFilter::FusionMaterial(FusionFilter::Kind {
                    kind: None,
                    class: None,
                    tribe: Tribes::LOOT,
                }),
                8,
            ),
        ],
    ));
    db.insert(spell(NOTHING, 1, Vec::new()));
    db.insert(spell(
        SHRINK_ENEMY,
        1,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Buff(Target::EnemyFollowers, 0, -2),
        )],
    ));
    db.insert(spell(
        SHRINK_ALLY,
        1,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Buff(Target::AllyFollowers, 0, -2),
        )],
    ));
    db.insert(spell(
        PING_ENEMY,
        1,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Damage(Target::EnemyFollowers, 1.into()),
        )],
    ));
    db.insert(spell(
        PING_ALLY,
        1,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Damage(Target::AllFollowers, Value::Const(1)),
        )],
    ));
    db.insert(spell(
        PING_ZERO,
        1,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Damage(Target::AllFollowers, Value::Const(0)),
        )],
    ));
    db.insert(spell(
        KILL_WARD,
        1,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Destroy(Target::RandomAllyWhere(
                cardsim_core::AllyFilter {
                    keywords: Keywords::WARD,
                    ..Default::default()
                },
                1,
            )),
        )],
    ));
    db.insert(follower(
        BANISH_DRAWER,
        2,
        1,
        3,
        vec![Ability::new(
            Watch::on(Event::Banished)
                .by(Actor::OtherAlly)
                .kinds(SubjectKind::FollowerOrAmulet),
            Effect::Draw(1.into()),
        )],
    ));
    db.insert(follower(
        BANISH_COPIER,
        2,
        1,
        3,
        vec![Ability::new(
            Watch::on(Event::Banished)
                .by(Actor::Enemy)
                .kind(CardKind::Follower),
            Effect::CopyBanishedToBoard,
        )],
    ));
    db.insert(spell(
        BANISH_MY_AMULETS,
        1,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Banish(Target::AllyAmulets),
        )],
    ));
    db.insert(spell(
        BANISH_ENEMY_CARD,
        1,
        vec![
            Ability::new(Trigger::Spell, Effect::Banish(Target::Chosen(0)))
                .choose(ChoiceFilter::EnemyBoardCard, 1),
        ],
    ));
    db.insert(spell(
        BANISH_ALL_ENEMY_FOLLOWERS,
        1,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Banish(Target::EnemyFollowers),
        )],
    ));
    db.insert(spell(
        BANISH_CHEAPEST,
        1,
        vec![Ability::new(Trigger::Spell, Effect::BanishCheapestHandCard)],
    ));
    db.insert(spell(
        BANISH_MY_EVIDENCE,
        1,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Banish(Target::AllyAmuletsOfTribe(Tribes::CLUE)),
        )],
    ));
    db.insert(CardDef {
        id: CardId::new(BANISH_AMULET_WATCHER),
        name: "trigger test 837".to_string(),
        kind: CardKind::Amulet,
        cost: 2,
        abilities: vec![Ability::new(
            Watch::on(Event::Banished)
                .by(Actor::OtherAlly)
                .kinds(SubjectKind::FollowerOrAmulet),
            Effect::AddCemetery(1),
        )],
        ..Default::default()
    });
    let mut evidence = amulet(EVIDENCE_AMULET, 1, Vec::new(), 3);
    evidence.tribes = Tribes::CLUE;
    db.insert(evidence);
    db.insert(amulet(PLAIN_AMULET, 1, Vec::new(), 3));
    db.insert(spell(
        DESTROY_MY_CARD,
        1,
        vec![
            Ability::new(Trigger::Spell, Effect::Destroy(Target::Chosen(0)))
                .choose(ChoiceFilter::AllyCard, 1),
        ],
    ));
    db.insert(spell(
        DESTROY_ENEMY_CARD,
        1,
        vec![
            Ability::new(Trigger::Spell, Effect::Destroy(Target::Chosen(0)))
                .choose(ChoiceFilter::EnemyFollower, 1),
        ],
    ));
    db.insert(follower(
        GRANTED_TEXT,
        1,
        1,
        1,
        vec![Ability::granted(
            Trigger::last_words(),
            Effect::Draw(1.into()),
        )],
    ));
    db
}

pub(crate) fn start(db: &CardDb, hand: &[u32]) -> Game {
    let mut g = build_game(db, [deck(1, 30), deck(1, 30)], 5);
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

pub(crate) fn add_unit(
    g: &mut Game,
    seat: Seat,
    id: u32,
    card: u32,
    atk: i32,
    life: i32,
) -> InstanceId {
    let unit = make_unit(id, card, CardKind::Follower, atk, life, Keywords::NONE, 0);
    let u = unit.id;
    player_mut(g, seat).board.push(unit);
    u
}

pub(crate) fn add_amulet(g: &mut Game, seat: Seat, id: u32, card: u32, countdown: u8) {
    let tribes = if card == EVIDENCE_AMULET {
        Tribes::CLUE
    } else {
        Tribes::NONE
    };
    let mut unit =
        make_unit_with_tribes(id, card, CardKind::Amulet, 0, 0, Keywords::NONE, 0, tribes);
    unit.countdown = Some(countdown);
    player_mut(g, seat).board.push(unit);
}

pub(crate) fn cost_in_hand(g: &Game, db: &CardDb, seat: Seat, card: u32) -> u8 {
    let h = g
        .player(seat)
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(card))
        .expect("the card is in the hand");
    h.cost(db.get(h.card()))
}

pub(crate) fn give_crest(g: &mut Game, id: u32, card: u32) {
    player_mut(g, Seat::First)
        .leader_area
        .crests
        .push(cardsim_core::Crest {
            id: test_id(id),
            card: CardId::new(card),
            countdown: Some(4),
            once_used: false,
            options_used: 0,
            seq_step: 0,
        });
}
