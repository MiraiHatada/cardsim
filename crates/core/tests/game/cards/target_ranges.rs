//! 対象の範囲（`Target`）のテストのカード。

pub(crate) use crate::common::*;
use cardsim_core::effect::Event;
use cardsim_core::effect::Target;
use cardsim_core::{
    Ability, Action, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Cond, Crest, Effect, Game,
    InstanceId, Keywords, Pick, Rewrite, Seat, Tribes, Trigger, TurnSide, Value, Watch,
};

/// (card:10371110)：場に出たとき+X/+Xする（Xは自分の場にある他のカードの数）。
/// さらに自分の場にある他のカードをすべて破壊する。
pub(crate) const DESTROYER: u32 = 720;

/// (card:90044310)（【モード】の（2））：相手のターンが終わるまで、相手の手札にあるカードすべてのコストを1上げる。
pub(crate) const ICE_BREATH: u32 = 721;

/// (card:10263110)：攻撃したとき、アミュレットが自分の場に2枚以上あれば、相手のフォロワーのうち交戦中でない1枚をランダムに破壊する。
pub(crate) const AGNES: u32 = 722;

/// (card:10364112) の対象の絞り方を模したテスト用クレスト。
/// 攻撃力4以下の相手フォロワーからクレスト数だけ選び、攻撃できないことと、持ち主のターンの終わりに自身を消滅させることを与える。
/// 同じ対象へ続けて付与することを検査する。
pub(crate) const HIMEKA_CREST: u32 = 723;

/// (card:10334110)：進化したとき相手フォロワー1枚を消滅させ、超進化したときは相手の場の同じ名前のフォロワーをすべて消滅させる。
pub(crate) const VEHARIYA: u32 = 724;

/// (card:10172130)：場に出たとき(card:90071110)を3枚手札に加え、手札にある人形フォロワーすべてを+1/+0する。
pub(crate) const NOA: u32 = 725;

/// (card:90071110)：人形フォロワー。
pub(crate) const PUPPET: u32 = 726;

/// クレストの数を増やすために置く、能力の無いクレスト。
pub(crate) const PLAIN_CREST: u32 = 727;

/// 人形のタイプ（タイプID 15）。
pub(crate) const PUPPET_TRIBE: Tribes = Tribes::from_id(15);

/// スペル。場の古い順の2枚を+1/+0する。
pub(crate) const BUFF_LEFTMOST_TWO: u32 = 728;

/// スペル。相手のフォロワー1枚を選び、同名のものをすべて破壊する。
pub(crate) const DESTROY_SAME_NAME: u32 = 729;

/// カード2と同じ名前で、カードIDの違うフォロワー。同名の判定がカードIDでないことを見る。
pub(crate) const SAME_NAME_TWIN: u32 = 730;

pub(crate) fn target_ranges_db() -> CardDb {
    let mut db = db();
    let follower = |id: u32, cost: u8, atk: i32, life: i32, abilities: Vec<Ability>| CardDef {
        id: CardId::new(id),
        name: format!("target test {id}"),
        kind: CardKind::Follower,
        cost,
        atk,
        life,
        abilities,
        ..Default::default()
    };
    db.insert(follower(
        DESTROYER,
        4,
        4,
        4,
        vec![Ability::new(
            Trigger::Fanfare,
            Effect::Seq(vec![
                Effect::BuffX(
                    Target::This,
                    Value::OtherAllyCardCount,
                    Value::OtherAllyCardCount,
                ),
                Effect::Destroy(Target::OtherAllyCards),
            ]),
        )],
    ));
    let mut ice = follower(
        ICE_BREATH,
        3,
        0,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::ModifyCostUntilOpponentTurnEnd(Target::EnemyHandCards, 1),
        )],
    );
    ice.kind = CardKind::Spell;
    db.insert(ice);
    db.insert(follower(
        AGNES,
        5,
        3,
        4,
        vec![Ability::new(
            Trigger::strike(),
            Effect::If(
                Cond::OwnAmuletsAtLeast(2),
                Box::new(Effect::Destroy(Target::RandomEnemyFollowersExceptEngaged(
                    1,
                ))),
            ),
        )],
    ));
    let mut crest = follower(
        HIMEKA_CREST,
        0,
        0,
        0,
        vec![
            Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Effect::Seq(vec![
                    Effect::Remember(Target::RandomEnemyFollowersAtkAtMost(4, Value::CrestCount)),
                    Effect::Grant(Target::Remembered, Rewrite::CannotAttack.into()),
                    Effect::GrantText(Target::Remembered, 1),
                ]),
            ),
            // 与えるテキスト（このカード自身は働かない）。受け取ったカードは持ち主のターンの終わりに消滅する。
            Ability::granted(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Effect::Banish(Target::This),
            ),
        ],
    );
    crest.kind = CardKind::Crest;
    crest.countdown = Some(4);
    db.insert(crest);
    let mut plain = follower(PLAIN_CREST, 0, 0, 0, Vec::new());
    plain.kind = CardKind::Crest;
    db.insert(plain);
    db.insert(follower(
        VEHARIYA,
        2,
        1,
        1,
        vec![
            Ability::new(Trigger::Evolve, Effect::Banish(Target::Chosen(0)))
                .choose(ChoiceFilter::EnemyFollower, 1),
            Ability::new(
                Trigger::SuperEvolve,
                Effect::Banish(Target::EnemySameNameAsChosen),
            ),
        ],
    ));
    db.insert(follower(
        NOA,
        6,
        5,
        6,
        vec![Ability::new(
            Trigger::Fanfare,
            Effect::Seq(vec![
                Effect::AddToHand(CardId::new(PUPPET), 3.into()),
                Effect::BuffX(
                    Target::AllyHandFollowersOfTribe(PUPPET_TRIBE),
                    Value::Const(1),
                    Value::Const(0),
                ),
            ]),
        )],
    ));
    let mut puppet = follower(PUPPET, 1, 2, 2, Vec::new());
    puppet.tribes = PUPPET_TRIBE;
    db.insert(puppet);
    let spell = |id: u32, effect: Effect, choose: Option<(ChoiceFilter, u8)>| CardDef {
        id: CardId::new(id),
        name: format!("target test spell {id}"),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![match choose {
            Some((filter, n)) => Ability::new(Trigger::Spell, effect).choose(filter, i32::from(n)),
            None => Ability::new(Trigger::Spell, effect),
        }],
        ..Default::default()
    };
    db.insert(spell(
        BUFF_LEFTMOST_TWO,
        Effect::Buff(Target::LeftmostAllyFollowers(2), 1, 0),
        None,
    ));
    db.insert(spell(
        DESTROY_SAME_NAME,
        Effect::Destroy(Target::EnemySameNameAsChosen),
        Some((ChoiceFilter::EnemyFollower, 1)),
    ));
    // カード2と同じ名前で、カードIDの違うフォロワー。
    let mut twin = follower(SAME_NAME_TWIN, 2, 2, 2, Vec::new());
    twin.name = "follower cost 2, 2/2".to_string();
    db.insert(twin);
    db
}

/// `hand` と10 PPを持つ先攻のメインの段階。
pub(crate) fn start(db: &CardDb, hand: &[u32]) -> Game {
    let mut g = build_game(db, [deck(1, 30), deck(1, 30)], 11);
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

pub(crate) fn my_unit(g: &mut Game, id: u32, card: u32, atk: i32, life: i32) -> InstanceId {
    let unit = make_unit(id, card, CardKind::Follower, atk, life, Keywords::NONE, 0);
    let u = unit.id;
    player_mut(g, Seat::First).board.push(unit);
    u
}

pub(crate) fn my_amulet(g: &mut Game, id: u32) -> InstanceId {
    let unit = make_unit(id, 9, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
    let u = unit.id;
    player_mut(g, Seat::First).board.push(unit);
    u
}

pub(crate) fn enemy_unit(g: &mut Game, id: u32, card: u32, atk: i32, life: i32) -> InstanceId {
    let unit = make_unit(id, card, CardKind::Follower, atk, life, Keywords::NONE, 0);
    let u = unit.id;
    player_mut(g, Seat::Second).board.push(unit);
    u
}

pub(crate) fn crest(id: u32, card: u32, countdown: Option<u8>) -> Crest {
    Crest {
        id: test_id(id),
        card: CardId::new(card),
        countdown,
        once_used: false,
        options_used: 0,
    }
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
