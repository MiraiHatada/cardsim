//! テストが共有する自作のカードとデッキ。
//!
//! 公式のカード名・文面・カードIDを持たず、名前と文面も自前で持つ。
//! カードIDテーブルの本物のカードは取得したデータが無いと名前も文面も無いので、画面や記録に出る名前は、このカードで確かめる。
//! 数値は調整で動かない。
//! スクリプトの全体を回す検査は、本物のカードが受け持つ。
//!
//! 新しく足すカードの名前は英語にする。
//! 記録やビューに名前が漏れると、文字列の検査で分かる。
//! どの名前も別の名前の部分文字列にならない。

use cardsim_cards::{CardIdTable, TableCard, TablePrinting};
use cardsim_core::effect::{Event, FaithDef, FaithGain, FusionFilter, Target};
use cardsim_core::{
    Ability, Actor, AttackTargetKind, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Class,
    Effect, EvolutionKind, EvolutionMethod, Keywords, OptionReveal, Tribes, Trigger, Value, Watch,
    Zone,
};
use cardsim_data::{CardCatalog, CardMeta, CardText};

/// カタログの印刷に設定する弾。下2桁が弾の番号で、記録の環境に使える。
const CARD_SET_ID: u32 = 10010;

/// 1枚引くスペル。
pub const DRAW_SPELL: CardId = CardId::new(401);
/// 手札を1枚選んでコストを-1し、`TOKEN` を1枚場に出すスペル。場が増えるので貪欲法もプレイする。
pub const PICK_HAND_SPELL: CardId = CardId::new(402);
/// 相手のフォロワーを1体選んで2ダメージを与えるスペル。
pub const PICK_ENEMY_SPELL: CardId = CardId::new(403);
/// 【モード】のスペル。選択肢はドローとリーダーへのダメージ。デッキに入れない。
pub const MODE_SPELL: CardId = CardId::new(404);
/// 手札のどのカードでも【融合】できるスペル。デッキに入れない。
pub const FUSE_SPELL: CardId = CardId::new(406);
/// 結果を隠す選択肢の当て先が、手札に加えたカードではないスペル。わざと候補が引き直せない形にしてある。
/// `cardsim_belief::option_effect_is_replayable` が偽を返す形（当て先が `Target::This`）の見本。
/// `crates/belief` の単体テストは同じ形を手で組み立てて確かめる。
pub const UNREPLAYABLE_OPTION_SPELL: CardId = CardId::new(405);
/// デッキに入れない、バトルの始めに【信仰】を置くフォロワー。
pub const FAITH_FOLLOWER: CardId = CardId::new(901);
/// どのデッキにも入らないトークンのフォロワー。
pub const TOKEN: CardId = CardId::new(902);
/// 名前に公式の接頭辞を持つクレスト。
pub const CREST: CardId = CardId::new(903);
/// 自分のフォロワーの攻撃を見張り、攻撃したフォロワーの体力を+1するクレスト。
pub const ATTACK_WATCH_CREST: CardId = CardId::new(904);
/// 自分のフォロワーの攻撃を見張り、攻撃したフォロワーに1ダメージを与え、自分のリーダーを3回復するフォロワー。
pub const ATTACK_WATCH_FOLLOWER: CardId = CardId::new(905);
/// 自分が【エンハンス】でカードをプレイしたとき、そのカードを+1/+1するクレスト。
pub const ENHANCED_PLAY_CREST: CardId = CardId::new(906);
/// 自分の他のフォロワーが破壊されたとき、自身を+1/+1するフォロワー。
pub const ALLY_DESTROYED_WATCH: CardId = CardId::new(907);
/// 自分がフォロワーをプレイしたとき、手札で自身を+1/+1するフォロワー。
pub const HAND_FOLLOWER_WATCHER: CardId = CardId::new(501);
/// 自分がフォロワーを【エンハンス】でプレイしたとき、手札で自身を+1/+1するフォロワー。
pub const HAND_ENHANCED_WATCHER: CardId = CardId::new(502);
/// 場に出たときに自身を手札に戻すフォロワー。
pub const SELF_RETURNING_FOLLOWER: CardId = CardId::new(503);
/// 安いスペルとしてもプレイできるフォロワー。
pub const ALT_FORM_BASE: CardId = CardId::new(504);
/// `ALT_FORM_BASE` の、元の形よりコストが低いスペル。
pub const ALT_FORM_SPELL: CardId = CardId::new(505);
/// 自分が `ALT_FORM_SPELL` をプレイしたとき、手札で自身を+1/+1するフォロワー。
pub const HAND_FORM_WATCHER: CardId = CardId::new(506);
/// 自分のタイプIDが1のフォロワーが進化したとき、手札で自身を+1/+1するフォロワー。
pub const HAND_TRIBE_EVOLUTION_WATCHER: CardId = CardId::new(507);
/// 自分の元のコスト3のフォロワーが進化したとき、手札で自身を+1/+1するフォロワー。
pub const HAND_COST_EVOLUTION_WATCHER: CardId = CardId::new(508);
/// 相手の元のコスト2のフォロワーが超進化したとき、手札で自身を+1/+1するフォロワー。
pub const HAND_ENEMY_EVOLUTION_WATCHER: CardId = CardId::new(509);
/// 自分のタイプIDが1のフォロワーが進化したとき、場で自身を+1/+1するフォロワー。
pub const FIELD_TRIBE_EVOLUTION_WATCHER: CardId = CardId::new(510);
/// 相手のタイプIDが1のフォロワーが超進化したとき、手札で自身を+1/+1するフォロワー。
pub const HAND_ENEMY_TRIBE_EVOLUTION_WATCHER: CardId = CardId::new(511);

/// ロイヤルのフォロワー：カードID・名前・コスト・攻撃力・体力。
const SWORD_FOLLOWERS: [(u32, &str, u8, i32, i32); 7] = [
    (101, "試験剣士イ", 1, 1, 2),
    (102, "試験剣士ロ", 2, 2, 2),
    (103, "試験剣士ハ", 2, 1, 3),
    (104, "試験剣士ニ", 3, 3, 2),
    (105, "試験剣士ホ", 4, 3, 5),
    (106, "試験剣士ヘ", 5, 4, 5),
    (107, "試験剣士ト", 6, 5, 6),
];

/// ドラゴンのフォロワー：カードID・名前・コスト・攻撃力・体力。
const DRAGON_FOLLOWERS: [(u32, &str, u8, i32, i32); 7] = [
    (201, "試験飛竜イ", 1, 1, 1),
    (202, "試験飛竜ロ", 2, 2, 3),
    (203, "試験飛竜ハ", 3, 2, 4),
    (204, "試験飛竜ニ", 4, 4, 3),
    (205, "試験飛竜ホ", 5, 5, 4),
    (206, "試験飛竜ヘ", 6, 6, 6),
    (207, "試験飛竜ト", 7, 7, 7),
];

/// ニュートラルのフォロワー：カードID・名前・コスト・攻撃力・体力。
const NEUTRAL_FOLLOWERS: [(u32, &str, u8, i32, i32); 4] = [
    (301, "試験歩兵イ", 1, 2, 1),
    (302, "試験歩兵ロ", 2, 1, 4),
    (303, "試験歩兵ハ", 3, 2, 3),
    (304, "試験歩兵ニ", 4, 4, 4),
];

/// 両デッキのカードの絵のキー。カードの定義から作らず、確かめる側の期待値として手で書く。
pub const DECK_ART_KEYS: [&str; 29] = [
    "test-art-101",
    "test-art-102",
    "test-art-103",
    "test-art-104",
    "test-art-105",
    "test-art-106",
    "test-art-107",
    "test-art-201",
    "test-art-202",
    "test-art-203",
    "test-art-204",
    "test-art-205",
    "test-art-206",
    "test-art-207",
    "test-art-301",
    "test-art-302",
    "test-art-303",
    "test-art-304",
    "test-art-401",
    "test-art-402",
    "test-art-403",
    "test-evo-art-102",
    "test-evo-art-104",
    "test-evo-art-106",
    "test-evo-art-202",
    "test-evo-art-204",
    "test-evo-art-206",
    "test-evo-art-302",
    "test-evo-art-304",
];

/// デッキの見出しとカード。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestDeck {
    pub name: &'static str,
    pub class: &'static str,
    pub cards: Vec<(CardId, usize)>,
}

impl TestDeck {
    /// カードIDを枚数の分だけ並べる。
    pub fn ids(&self) -> Vec<CardId> {
        self.cards
            .iter()
            .flat_map(|&(id, count)| std::iter::repeat_n(id, count))
            .collect()
    }
}

/// ロイヤルとドラゴンの40枚のデッキ。同じカードは3枚まで。
pub fn decks() -> [TestDeck; 2] {
    let deck = |name, class, followers: &[(u32, &str, u8, i32, i32)]| {
        let mut cards: Vec<(CardId, usize)> = followers
            .iter()
            .chain(&NEUTRAL_FOLLOWERS)
            .map(|&(id, ..)| (CardId::new(id), 3))
            .collect();
        cards.extend([(DRAW_SPELL, 2), (PICK_HAND_SPELL, 3), (PICK_ENEMY_SPELL, 2)]);
        TestDeck { name, class, cards }
    };
    [
        deck("test sword", "Sword", &SWORD_FOLLOWERS),
        deck("test dragon", "Dragon", &DRAGON_FOLLOWERS),
    ]
}

/// すべてのカードの定義。
pub fn db() -> CardDb {
    let mut db = CardDb::new();
    let followers = [
        (Class::Sword, SWORD_FOLLOWERS.as_slice()),
        (Class::Dragon, DRAGON_FOLLOWERS.as_slice()),
        (Class::Neutral, NEUTRAL_FOLLOWERS.as_slice()),
    ];
    for (class, rows) in followers {
        for &(id, name, cost, atk, life) in rows {
            db.insert(follower(id, name, class, cost, atk, life));
        }
    }
    db.insert(spell(
        DRAW_SPELL,
        "試験の引札",
        Ability::new(Trigger::Spell, Effect::Draw(Value::Const(1))),
    ));
    db.insert(spell(
        PICK_HAND_SPELL,
        "試験の手選び",
        Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::ModifyCost(Target::Chosen(0), -1),
                Effect::Summon(TOKEN, 1.into()),
            ]),
        )
        .choose(ChoiceFilter::AllyHandCard, 1),
    ));
    db.insert(spell(
        PICK_ENEMY_SPELL,
        "試験の一撃",
        Ability::new(Trigger::Spell, Effect::Damage(Target::Chosen(0), 2.into()))
            .choose(ChoiceFilter::EnemyFollower, 1),
    ));
    db.insert(spell(
        FUSE_SPELL,
        "試験の融合",
        Ability::new(Trigger::Fused, Effect::Seq(Vec::new())).choose(
            ChoiceFilter::FusionMaterial(FusionFilter::Kind {
                kind: None,
                class: None,
                tribe: Tribes::NONE,
            }),
            8,
        ),
    ));
    db.insert(spell(
        MODE_SPELL,
        "試験の二択",
        Ability::new(
            Trigger::Spell,
            Effect::Modes(vec![
                Effect::Draw(Value::Const(1)),
                Effect::Damage(Target::EnemyLeader, 1.into()),
            ]),
        )
        .choose(ChoiceFilter::Mode(2), 1),
    ));
    // 結果を隠す選択肢の当て先が `Target::This` なので、候補は結果を引き直せない。
    db.insert(spell(
        UNREPLAYABLE_OPTION_SPELL,
        "試験の組み直し",
        Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::AddToHand(TOKEN, Value::Const(1)),
                Effect::RandomOptions(
                    OptionReveal::Owner,
                    1,
                    vec![
                        Effect::Buff(Target::This, 1, 0),
                        Effect::Grant(Target::This, Keywords::BANE.into()),
                    ],
                ),
            ]),
        ),
    ));
    db.insert(CardDef {
        faith: Some(FaithDef {
            start: 0,
            gain: FaithGain::AllyEvolved,
        }),
        faith_link: Some(FAITH_FOLLOWER),
        ..follower(FAITH_FOLLOWER.raw(), "試験の信徒", Class::Haven, 2, 2, 2)
    });
    db.insert(follower(TOKEN.raw(), "試験の分身", Class::Neutral, 1, 1, 1));
    db.insert(CardDef {
        id: CREST,
        name: "クレスト：試験の紋".to_string(),
        class: Class::Neutral,
        kind: CardKind::Crest,
        ..Default::default()
    });
    db.insert(CardDef {
        id: ATTACK_WATCH_CREST,
        name: "クレスト：試験の号令".to_string(),
        class: Class::Neutral,
        kind: CardKind::Crest,
        abilities: vec![Ability::new(
            attack_watch(),
            Effect::Buff(Target::Entering, 0, 1),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: ATTACK_WATCH_FOLLOWER,
        name: "試験の見張り番".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 2,
        atk: 1,
        life: 3,
        abilities: vec![Ability::new(
            attack_watch(),
            Effect::Seq(vec![
                Effect::Damage(Target::Entering, 1.into()),
                Effect::Heal(Target::OwnLeader, 3.into()),
            ]),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: ENHANCED_PLAY_CREST,
        name: "クレスト：試験の増幅".to_string(),
        class: Class::Neutral,
        kind: CardKind::Crest,
        abilities: vec![Ability::new(
            Watch::on(Event::Played).by(Actor::Ally).enhanced(),
            Effect::Buff(Target::Entering, 1, 1),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: ALLY_DESTROYED_WATCH,
        name: "試験の弔い手".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 2,
        atk: 1,
        life: 3,
        abilities: vec![Ability::new(
            Watch::on(Event::Destroyed)
                .by(Actor::OtherAlly)
                .kind(CardKind::Follower),
            Effect::Buff(Target::This, 1, 1),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: HAND_FOLLOWER_WATCHER,
        name: "hand follower watch".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(Event::Played)
                .by(Actor::Ally)
                .at(Zone::HAND)
                .kind(CardKind::Follower),
            Effect::Buff(Target::This, 1, 1),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: HAND_ENHANCED_WATCHER,
        name: "hand enhanced watch".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(Event::Played)
                .by(Actor::Ally)
                .at(Zone::HAND)
                .kind(CardKind::Follower)
                .enhanced(),
            Effect::Buff(Target::This, 1, 1),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: SELF_RETURNING_FOLLOWER,
        name: "self returning follower".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(Event::Entered),
            Effect::ReturnToHand(Target::This),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: ALT_FORM_BASE,
        name: "alternate form base".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 3,
        atk: 2,
        life: 2,
        alt_forms: vec![ALT_FORM_SPELL],
        ..Default::default()
    });
    db.insert(CardDef {
        id: ALT_FORM_SPELL,
        name: "alternate form spell".to_string(),
        class: Class::Neutral,
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(Trigger::Spell, Effect::Seq(vec![]))],
        ..Default::default()
    });
    db.insert(CardDef {
        id: HAND_FORM_WATCHER,
        name: "hand form watch".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(Event::Played)
                .by(Actor::Ally)
                .at(Zone::HAND)
                .kind(CardKind::Spell)
                .card(ALT_FORM_SPELL),
            Effect::Buff(Target::This, 1, 1),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: HAND_TRIBE_EVOLUTION_WATCHER,
        name: "hand tribe evolution watch".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(Event::Evolved {
                kind: EvolutionKind::Either,
                method: EvolutionMethod::Either,
            })
            .by(Actor::Ally)
            .at(Zone::HAND)
            .kind(CardKind::Follower)
            .tribe(Tribes::from_id(1)),
            Effect::Buff(Target::This, 1, 1),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: HAND_COST_EVOLUTION_WATCHER,
        name: "hand cost evolution watch".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(Event::Evolved {
                kind: EvolutionKind::Either,
                method: EvolutionMethod::Either,
            })
            .by(Actor::Ally)
            .at(Zone::HAND)
            .kind(CardKind::Follower)
            .original_cost(3),
            Effect::Buff(Target::This, 1, 1),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: HAND_ENEMY_EVOLUTION_WATCHER,
        name: "hand enemy evolution watch".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(Event::Evolved {
                kind: EvolutionKind::SuperEvolved,
                method: EvolutionMethod::Either,
            })
            .by(Actor::Enemy)
            .at(Zone::HAND)
            .kind(CardKind::Follower)
            .original_cost(2),
            Effect::Buff(Target::This, 1, 1),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: FIELD_TRIBE_EVOLUTION_WATCHER,
        name: "field tribe evolution watch".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(Event::Evolved {
                kind: EvolutionKind::Either,
                method: EvolutionMethod::Either,
            })
            .by(Actor::Ally)
            .kind(CardKind::Follower)
            .tribe(Tribes::from_id(1)),
            Effect::Buff(Target::This, 1, 1),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: HAND_ENEMY_TRIBE_EVOLUTION_WATCHER,
        name: "hand enemy tribe evolution watch".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(Event::Evolved {
                kind: EvolutionKind::SuperEvolved,
                method: EvolutionMethod::Either,
            })
            .by(Actor::Enemy)
            .at(Zone::HAND)
            .kind(CardKind::Follower)
            .tribe(Tribes::from_id(1)),
            Effect::Buff(Target::This, 1, 1),
        )],
        ..Default::default()
    });
    db
}

/// 自分のフォロワーの攻撃を見張る、クレストと場のフォロワーに共通の誘発。
fn attack_watch() -> Watch {
    Watch::on(Event::Attacked {
        target: AttackTargetKind::Either,
    })
    .by(Actor::Ally)
    .kind(CardKind::Follower)
}

/// `db` と同じカードのカタログ。文面と絵のキーはカードIDから作る。
pub fn catalog_of(db: &CardDb) -> CardCatalog {
    CardCatalog::from_metas(CARD_SET_ID, db.iter().map(meta)).expect("the card ids are distinct")
}

/// `db` と同じカードを持つカードIDテーブル。全カードを `CARD_SET_ID` の印刷1つで持つ。
pub fn table_of(db: &CardDb) -> CardIdTable {
    CardIdTable::from_parts(
        db.iter().map(|def| TableCard {
            def: def.clone(),
            is_token: def.id == TOKEN || def.id == CREST,
        }),
        db.iter().map(|def| TablePrinting {
            id: def.id.raw(),
            card: def.id,
            card_set_id: CARD_SET_ID,
        }),
    )
    .expect("the test cards have distinct ids")
}

fn follower(id: u32, name: &str, class: Class, cost: u8, atk: i32, life: i32) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: name.to_string(),
        class,
        kind: CardKind::Follower,
        cost,
        atk,
        life,
        // 偶数のフォロワーは目録のタイプ名も持つ。ビットは公式のタイプIDに無い1を使う。
        tribes: if id.is_multiple_of(2) {
            Tribes::from_id(1)
        } else {
            Tribes::NONE
        },
        ..Default::default()
    }
}

fn spell(id: CardId, name: &str, ability: Ability) -> CardDef {
    CardDef {
        id,
        name: name.to_string(),
        class: Class::Neutral,
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![ability],
        ..Default::default()
    }
}

/// カードの定義に文面と絵のキーを足す。
/// カードIDが偶数のフォロワーは、タイプと進化後の絵を持つ。
/// カードIDが奇数のフォロワーは、タイプと進化後の絵が無い場合のビューを確かめる。
pub fn meta(def: &CardDef) -> CardMeta {
    let id = def.id.raw();
    let is_follower = def.kind == CardKind::Follower;
    let has_extras = is_follower && id.is_multiple_of(2);
    let is_token = def.id == TOKEN || def.id == CREST;
    CardMeta {
        def: def.clone(),
        tribes: if has_extras {
            vec!["試験団".to_string()]
        } else {
            Vec::new()
        },
        is_token,
        rotation: !is_token,
        text: if def.id == MODE_SPELL {
            CardText::plain_lines("（1）カードを引く\n（2）リーダーを打つ")
        } else {
            CardText::plain_lines(&format!("試験の文面{id}"))
        },
        evo_text: is_follower.then(|| CardText::plain_lines(&format!("試験の進化後の文面{id}"))),
        image_hash: format!("test-art-{id}"),
        evo_image_hash: has_extras.then(|| format!("test-evo-art-{id}")),
        text_fingerprint: 0,
        styles: Vec::new(),
        faith_text: def
            .faith
            .map(|_| CardText::plain_lines(&format!("試験の信仰の文面{id}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_decks_hold_forty_cards_of_at_most_three_copies() {
        let db = db();
        for deck in decks() {
            assert_eq!(deck.ids().len(), 40, "{}", deck.name);
            assert!(deck.cards.iter().all(|&(_, count)| count <= 3));
            assert!(deck.ids().iter().all(|&id| db.contains(id)));
        }
    }

    #[test]
    fn no_name_is_a_part_of_another() {
        let db = db();
        let names: Vec<&str> = db.iter().map(|def| def.name.as_str()).collect();
        for (i, a) in names.iter().enumerate() {
            for (j, b) in names.iter().enumerate() {
                assert!(i == j || !a.contains(b), "{a} contains {b}");
            }
        }
    }

    #[test]
    fn the_catalog_holds_the_cards_of_the_definitions() {
        let db = db();
        let catalog = catalog_of(&db);
        assert_eq!(catalog.iter().count(), db.iter().count());
        for def in db.iter() {
            assert_eq!(&catalog.get(def.id).expect("the card").def, def);
        }
        assert!(
            !catalog.card_set(10).contains(&TOKEN),
            "a token belongs to no card set"
        );
        assert!(catalog.card_set(10).contains(&DRAW_SPELL));
    }
}
