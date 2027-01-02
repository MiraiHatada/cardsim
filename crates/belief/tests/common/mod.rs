//! 知識・検査器・生成のテストが共有する小さなカードと盤面。

#![expect(
    dead_code,
    reason = "the shared test helpers are not used by every test binary"
)]

use cardsim_belief::{Candidate, DeckPrior, GenerateError, Generator, PlayerKnowledge, check};
use cardsim_core::effect::{Event, Target as EffectTarget};
use cardsim_core::{
    Ability, Action, CardDb, CardDef, CardFilter, CardId, CardKind, ChoiceFilter, CostChange,
    Effect, FusionFilter, Game, InstanceId, Keywords, OptionReveal, Phase, Pick, RandomValue,
    ReserveCard, Seat, Tribes, Trigger, TurnSide, Value, Watch,
};

/// 何もしない1コストのフォロワー。番号 `1..=FOLLOWERS`。
pub(crate) const FOLLOWERS: u32 = 6;
/// 自分の手札を1枚選んで、コストを-1する1コストのスペル。
pub(crate) const PICK_SPELL: u32 = 7;
/// デッキのフォロワーを1枚場に出す1コストのスペル（候補の集まりが秘密の乱数）。
pub(crate) const SUMMON_SPELL: u32 = 8;
/// 手札のカードを1枚ランダムに選んで、コストを-1する1コストのスペル。
pub(crate) const RANDOM_PICK_SPELL: u32 = 9;
/// 手札のカードを素材にできる【融合】のスペル。融合すると1枚引く。
pub(crate) const FUSE_SPELL: u32 = 10;
/// 何もしない2コストのスペル。
pub(crate) const BLANK_SPELL: u32 = 11;
/// コスト0のスペル：自分の手札とデッキのフォロワー `1` をすべて何もしないスペルに変身させる。
pub(crate) const TO_SPELL_TRANSFORM_SPELL: u32 = 123;
/// 1枚引く1コストのスペル。
pub(crate) const DRAW_SPELL: u32 = 12;
/// 手札のフォロワーを最大3枚ランダムに選んで、コストを-1する1コストのスペル（選ぶ数が手札の中身で決まる）。
pub(crate) const RANDOM_FOLLOWERS_SPELL: u32 = 13;
/// デッキからフォロワーを1枚引く1コストのスペル（絞って引く）。
pub(crate) const DRAW_FOLLOWER_SPELL: u32 = 14;
/// コスト5のフォロワー。PPが3以上あると【エンハンス】3でプレイできる。
pub(crate) const ENHANCED: u32 = 21;
/// コスト1の3/3のフォロワー。
pub(crate) const FAT: u32 = 22;
/// 自分のデッキで重複するカードを、カードIDごとに1枚残して消滅させる1コストのスペル。
pub(crate) const DEDUPE_SPELL: u32 = 15;
/// コスト4のフォロワー。
pub(crate) const HEAVY: u32 = 20;
/// 印刷のコストが5のフォロワー。
pub(crate) const COSTLY: u32 = 30;
/// 印刷のコストが2のフォロワー。
pub(crate) const CHEAP: u32 = 31;
/// コスト0のスペル：デッキの `COSTLY` のコストを3下げる。
pub(crate) const DECK_DOWN_SPELL: u32 = 32;
/// コスト0のスペル：デッキの `CHEAP` のコストを3上げる。
pub(crate) const DECK_UP_SPELL: u32 = 33;
/// コスト0のスペル：1枚引く。
pub(crate) const FREE_DRAW_SPELL: u32 = 34;
/// コスト0のスペル：コスト2以下のカードを1枚引く。
pub(crate) const CHEAP_DRAW_SPELL: u32 = 35;
/// 【ラストワード】を印刷した1コストのフォロワー。
pub(crate) const LAST_WORDS_FOLLOWER: u32 = 40;
/// コスト0のスペル：手札から選んだフォロワーに【ラストワード】を付与する。
pub(crate) const HAND_GRANT_SPELL: u32 = 41;
/// コスト0のスペル：手札から選んだフォロワーに【ラストワード】以外のテキストを付与する。
pub(crate) const HAND_OTHER_GRANT_SPELL: u32 = 88;
/// コスト0のスペル：相手のフォロワー1体を選んで破壊する。
pub(crate) const DESTROY_SPELL: u32 = 89;
/// コスト4のフォロワー。PPが足りないとき、結晶の形のアミュレットとして出る。
pub(crate) const CRYSTAL_FOLLOWER: u32 = 90;
/// `CRYSTAL_FOLLOWER` の結晶の形。コスト1のアミュレット。
pub(crate) const CRYSTAL_AMULET: u32 = 91;
/// コスト0のスペル：選んだ味方のユニットに、与える `AbilityHome::Granted` のテキストを書き込む。
pub(crate) const BOARD_GRANT_SPELL: u32 = 42;
/// コスト0のスペル：選んだ敵のユニットに `Effect::LoseLastWords`。
pub(crate) const BOARD_LOSE_WORDS_SPELL: u32 = 43;
/// コスト0のスペル：選んだ敵のユニットに `Effect::LoseAbilities`。
pub(crate) const BOARD_SILENCE_SPELL: u32 = 44;
/// コスト0のスペル：選んだ手札のフォロワーに `Effect::LoseLastWords`。
pub(crate) const HAND_LOSE_WORDS_SPELL: u32 = 45;
/// 1コストのフォロワー。プレイすると自身のコピーを1枚場に出す。
pub(crate) const SELF_COPIER: u32 = 46;
/// コスト0のスペル：選んだ敵のユニットに `Effect::StealCopy`。
pub(crate) const STEAL_SPELL: u32 = 47;
/// コスト0のスペル：選んだ手札のフォロワーのコピーを場に出す。
pub(crate) const HAND_COPY_SPELL: u32 = 48;
/// スペルブーストすると手札で `GROWN_TOKEN` に変身する1コストのスペル。
pub(crate) const GROWING_SPELL: u32 = 49;
/// `GROWING_SPELL` の変身先のトークン。1コストのスペルでデッキには入らない。
pub(crate) const GROWN_TOKEN: u32 = 50;
/// コスト0のスペル：自分の手札をスペルブーストする。
pub(crate) const BOOST_SPELL: u32 = 51;
/// 5回スペルブーストすると手札で `STUDIED_TOKEN` に変身する3コストのスペル。
pub(crate) const STUDY_SPELL: u32 = 110;
/// `STUDY_SPELL` の変身先のトークン。1コストのスペルでデッキには入らない。
pub(crate) const STUDIED_TOKEN: u32 = 111;
/// コスト0のスペル：相手の場のカード1枚を消滅させ、同名のカード1枚を手札に加える。
pub(crate) const TAKE_SPELL: u32 = 112;
/// スペルブーストするとコストが1下がる3コストのフォロワー。
pub(crate) const DISCOUNT_FOLLOWER: u32 = 52;
/// コスト0のスペル：自分の手札のコスト1以下のカードすべてを `GROWN_TOKEN` に変身させる。
pub(crate) const ZONE_TRANSFORM_SPELL: u32 = 53;
/// コスト0のスペル：自分の手札とデッキの番号2のフォロワーすべてを番号3のフォロワーに変身させる。
pub(crate) const KIND_TRANSFORM_SPELL: u32 = 54;
/// コスト0のフォロワー。【ファンファーレ】で手札のフォロワーを1枚選び、+1/+1する。
pub(crate) const CHOOSE_BUFF_FOLLOWER: u32 = 55;
/// コスト0のフォロワー。【ファンファーレ】で手札のフォロワーを1枚選び、`GROWN_TOKEN` に変身させる。
pub(crate) const CHOOSE_TRANSFORM_FOLLOWER: u32 = 56;
/// コスト0のスペル：手札のフォロワーを1枚選び、+1/+1する。選べなければプレイできない。
pub(crate) const CHOOSE_BUFF_SPELL: u32 = 57;
/// コスト0のスペル：`FUSE_SPELL` を1枚手札に加える。
pub(crate) const ADD_FUSE_SPELL: u32 = 60;
/// コスト0のスペル：相手のデッキのカードをランダムに1枚コピーする。
pub(crate) const COPY_DECK_SPELL: u32 = 58;
/// コスト0のスペル：相手の手札のカードをランダムに1枚コピーする。
pub(crate) const COPY_HAND_SPELL: u32 = 59;
/// コスト0のスペル：手札のコストが最小のカードを1枚、乱数で消滅させる（どのカードかは持ち主だけが知る）。
pub(crate) const BANISH_HAND_SPELL: u32 = 61;
/// コスト0のスペル：手札の証拠アミュレットを1枚、乱数で捨てる（候補と結果は持ち主だけが知る）。
pub(crate) const DISCARD_CLUE_SPELL: u32 = 62;
/// 証拠タイプのアミュレット。
pub(crate) const CLUE_AMULET: u32 = 63;
/// コスト0のスペル：手札の証拠アミュレットをすべて捨てる（どれを捨てたかは持ち主だけが知る）。
pub(crate) const DISCARD_ALL_CLUES_SPELL: u32 = 64;
/// コスト1のアミュレット。融合すると `FUSED_TOKEN` に変わる（変身先は観測者に知られない）。
pub(crate) const FUSING_AMULET: u32 = 65;
/// `FUSING_AMULET` の変身先のトークン。デッキには入らない。
pub(crate) const FUSED_TOKEN: u32 = 66;
/// コスト0のスペル：手札のカードを1枚選び、相手のデッキのランダムなカードのコピーに変身させる。
pub(crate) const DYNAMIC_TRANSFORM_SPELL: u32 = 67;
/// 手札のカード2枚を素材にできる【融合】のスペル。融合すると1枚引く。
pub(crate) const DOUBLE_FUSE_SPELL: u32 = 68;
/// コスト0のスペル：手札のカードを2枚選び、それぞれを相手のデッキのランダムなカードのコピーに変身させる。
pub(crate) const DOUBLE_TRANSFORM_SPELL: u32 = 126;
/// コスト0のスペル：手札のカードを1枚選び、相手のデッキのランダムなカードのコピーに変身させる。
pub(crate) const SINGLE_TRANSFORM_SPELL: u32 = 127;
/// コスト0のスペル：手札から1枚を乱数で選んで覚え、その後デッキのカードのうち、元のコストが9以下のものを消滅させる。
pub(crate) const CROSS_ZONE_SPELL: u32 = 69;
/// コスト0のスペル：手札のカードを1枚ランダムに捨てる。
pub(crate) const RANDOM_DISCARD_SPELL: u32 = 70;
/// コスト0のフォロワー。【ファンファーレ】で手札のスペルを1枚ランダムに選び、`GROWN_TOKEN` に変身させる。
pub(crate) const PROOF_FOLLOWER: u32 = 71;
/// 手札の `FAT` 以外をすべて捨てるスペル。
pub(crate) const DISCARD_EXCEPT_FAT_SPELL: u32 = 131;
/// 捨てると能力が働いて、両者に何を捨てたかが分かるスペル。
pub(crate) const LOUD_SPELL: u32 = 132;
/// コスト0のスペル：自分の手札に `ADDED_TOKEN` を1枚加える。
pub(crate) const ADD_TOKEN_SPELL: u32 = 72;
/// `ADD_TOKEN_SPELL` が加えるコスト0のフォロワー。
pub(crate) const ADDED_TOKEN: u32 = 73;
/// コスト0のスペル：`ADDED_TOKEN` を1枚手札に加え、それに【必殺】【守護】からランダム1つを与える（結果は両者が知る）。
pub(crate) const PUBLIC_OPTION_SPELL: u32 = 78;
/// コスト0のスペル：`ADDED_TOKEN` を1枚手札に加え、それに【必殺】【守護】からランダム1つを与える（結果は持ち主だけが知る）。
pub(crate) const PRIVATE_OPTION_SPELL: u32 = 79;
/// コスト0のスペル：自分の手札のフォロワー1枚を選び、それに【必殺】を与える。
/// 公開なのは与えたキーワード（`Mutate` の `op`）だけで、選んだ手札のカードは隠れたまま [rule:choose.hand-hidden]。
pub(crate) const HAND_KEYWORD_SPELL: u32 = 80;
/// コスト0のスペル：`ADDED_TOKEN` を2枚手札に加え、それらに【必殺】【守護】からランダム1つを与える（結果は持ち主だけが知る）。
pub(crate) const DOUBLE_OPTION_SPELL: u32 = 81;
/// コスト0のスペル：1枚引き、引いたカードに【必殺】【守護】からランダム1つを与える（結果は持ち主だけが知る）。
pub(crate) const DRAW_OPTION_SPELL: u32 = 82;
/// コスト0のアミュレット。【自分のターン終了時】に `ADDED_TOKEN` を1枚加え、それに【必殺】【守護】からランダム1つを与える（結果は持ち主だけ）。
pub(crate) const END_OPTION_AMULET: u32 = 83;
/// コスト0のスペル：`ADDED_TOKEN` を2枚手札に加える。
pub(crate) const ADD_TWO_SPELL: u32 = 84;
/// コスト0のスペル：`ADDED_TOKEN` を1枚手札に加え、それに【必殺】【守護】からランダム1つを与え、
/// 続けて+1/+1か+2/+2のどちらかを与える。同じ文に結果を隠す選択肢が2つあり、2つ目は同じまとまりを読む。
pub(crate) const TWO_OPTION_SPELL: u32 = 85;
/// コスト0のスペル：`ADDED_TOKEN` を1枚手札に加え、手札をすべてデッキに戻してから、それに+1/+1か+2/+2のどちらかを与える。
/// 当て先の個体は選択肢の前にデッキへ戻る（`mutate_reserve` はデッキの個体にも変化を当てる）。
pub(crate) const RETURN_OPTION_SPELL: u32 = 86;
/// コスト0のスペル。1つ目の能力で `ADDED_TOKEN` を1枚加え、2つ目の能力でさらに1枚加えて【必殺】を与え、
/// 同じ発動の前の能力が加えたカードに【守護】を与えてから、結果を隠す選択肢で加えたカードにキーワードをさらに与える。
/// 選択肢のまとまりの後に、別のまとまり（`Target::AddedThisActivation`）の `Gathered` が積まれる。
pub(crate) const ACTIVATION_OPTION_SPELL: u32 = 87;
/// コスト0のスペル。1つ目の能力で1枚引き、2つ目の能力でさらに1枚引いて、後の1枚だけのコストを-1する。
pub(crate) const TWO_DRAWS_SPELL: u32 = 128;
/// 手札のカード1枚を素材にできる【融合】のスペル。素材のコストが3以上なら `GROWN_TOKEN` に、そうでなければ `FUSED_TOKEN` に変身する。
pub(crate) const COST_FUSE_SPELL: u32 = 129;
/// コスト0のスペル。1枚引き、それがフォロワーなら場に出す。
pub(crate) const DRAW_AND_PUT_SPELL: u32 = 130;
/// コスト0のスペル：手札のカードを1枚ランダムにデッキに戻す。
pub(crate) const HAND_TO_DECK_SPELL: u32 = 74;
/// コスト0のフォロワー。【ファンファーレ】で手札のフォロワーのうちコストが2以下のものを1枚ランダムに選び、`GROWN_TOKEN` に変身させる。
pub(crate) const PROOF_CHEAP_FOLLOWER: u32 = 75;
/// コスト10のフォロワー。`CROSS_ZONE_SPELL` のデッキの消滅（元のコストが9以下）を受けない。
pub(crate) const BIG: u32 = 76;
/// コスト0のスペル：手札のカードを1枚選び、捨てる（選んだ個体と種類は両者に見える）。
pub(crate) const DISCARD_CHOICE_SPELL: u32 = 77;
/// コスト0のフォロワー。【ファンファーレ】で手札のスペルを1枚選び、`GROWN_TOKEN` に変身させる（選んだ個体は持ち主だけが知る）。
pub(crate) const SPELL_TRANSFORM_FOLLOWER: u32 = 120;
/// コスト0のスペル：手札のスペルすべてを `GROWN_TOKEN` に変身させる（何枚変身したかは持ち主だけが知る）。
pub(crate) const SPELLS_TRANSFORM_SPELL: u32 = 121;
/// コスト0のスペル：手札のフォロワーを1枚選び、場に出す（選んだ個体は持ち主だけが知る）。
pub(crate) const PUT_HAND_SPELL: u32 = 93;
/// コスト0のスペル：デッキからコストが最大のフォロワーを1枚引く。
pub(crate) const HIGHEST_DRAW_SPELL: u32 = 94;
/// コスト0のスペル：デッキの `COSTLY` のコストを1にする。
pub(crate) const DECK_SET_SPELL: u32 = 95;
/// コスト0のスペル：式が指定するコストに適合するカードをデッキから1枚引く。
pub(crate) const COST_VALUE_DRAW_SPELL: u32 = 96;
/// コスト0のスペル：デッキ内で式が指定するコストに適合するカードのうち、コストが最大のものを1枚引く。
pub(crate) const COST_VALUE_HIGHEST_DRAW_SPELL: u32 = 97;

/// コスト0のスペル：`ADDED_TOKEN` を9枚手札に加え、手札を上限にする。
pub(crate) const FILL_SPELL: u32 = 98;
/// コスト0のスペル：`ADDED_TOKEN` を1枚手札に加え、デッキからフォロワーを1枚引く。手札が9枚の状態で使うと、引いたカードは燃える。
pub(crate) const BURN_FOLLOWER_SPELL: u32 = 99;
/// コスト0のスペル：`ADDED_TOKEN` を1枚手札に加え、デッキからコストが最大のフォロワーを1枚引く。手札が9枚の状態で使うと、引いたカードは燃える。
pub(crate) const BURN_HIGHEST_SPELL: u32 = 100;
/// コスト0のスペル：デッキからフォロワーを2枚引く。
pub(crate) const TWO_FOLLOWERS_SPELL: u32 = 101;
/// コスト0のスペル：`ADDED_TOKEN` を1枚手札に加え、式が指定するコストに適合するカードをデッキから1枚引く。
/// 手札が9枚の状態で使うと、引いたカードは燃える。
pub(crate) const BURN_COST_VALUE_SPELL: u32 = 102;
/// コスト0のスペル：手札のフォロワー1枚を選び、コストを+1してデッキに戻す。
pub(crate) const RAISE_BACK_SPELL: u32 = 103;
/// コスト0のスペル：2枚引き、引いたカードのコストを-1する。
pub(crate) const DRAW_TWO_DISCOUNT_SPELL: u32 = 104;
/// コスト0のスペル：`ADDED_TOKEN` を1枚デッキに加える（どのカードかは持ち主だけが知る）。
pub(crate) const ADD_TO_DECK_SPELL: u32 = 106;
/// コスト0のスペル：破壊された味方のフォロワーのうちコストが最大の1枚と同じカードをデッキに加える（どのカードかは持ち主だけが知る）。
pub(crate) const ADD_DESTROYED_TO_DECK_SPELL: u32 = 107;
/// コスト0のスペル：味方のフォロワー1体を選んで手札に戻す。
pub(crate) const BOUNCE_SPELL: u32 = 108;
/// コスト0のスペル：自分のデッキを、トークン1枚と何もしないスペル5枚に置き換える。
pub(crate) const REPLACE_DECK_SPELL: u32 = 109;
/// コスト0のスペル：手札のカードを2枚ランダムにデッキに戻す。
pub(crate) const TWO_HAND_TO_DECK_SPELL: u32 = 113;
/// コスト0のスペル：相手の手札のカードをランダムに1枚コピーする能力を2つ持つ。
pub(crate) const TWO_COPIES_SPELL: u32 = 114;
/// コスト0のスペル：自分の手札すべてのコストを-1する。
pub(crate) const HAND_DOWN_SPELL: u32 = 115;
/// コスト0のスペル：最初の能力で1枚引き、次の能力で `ADDED_TOKEN` を1枚手札に加えてコストを1下げる。
pub(crate) const DRAW_ADD_DISCOUNT_SPELL: u32 = 122;
/// コスト0のスペル：手札の左端の札をコピーして手札に加え、1枚引く。
pub(crate) const COPY_LEFT_DRAW_SPELL: u32 = 124;
/// コスト0のスペル：手札の左から2枚のコピーを手札に加える。
pub(crate) const COPY_LEFT_TWO_SPELL: u32 = 125;
/// 【ラストワード】を持つ4コストのフォロワー。
pub(crate) const HEAVY_LAST_WORDS: u32 = 116;
/// コスト0のスペル：自分の山札の、元のコストが3以下のカードをすべて消滅させる。
pub(crate) const BANISH_CHEAP_DECK_SPELL: u32 = 117;
/// コスト0のスペル：自分の手札に `GROWING_SPELL` を1枚加える。
pub(crate) const ADD_GROWING_SPELL: u32 = 118;
/// コスト0のスペル：相手の場のカード1枚を選んで手札に戻す。
pub(crate) const BOUNCE_ENEMY_SPELL: u32 = 119;

/// 【必殺】か【守護】からランダム1つを、手札に加えたカードに与える [rule:visible.random-option-hidden]。
fn hidden_keyword(reveal: OptionReveal) -> Effect {
    Effect::RandomOptions(
        reveal,
        1,
        vec![
            Effect::Grant(EffectTarget::Added, Keywords::BANE.into()),
            Effect::Grant(EffectTarget::Added, Keywords::WARD.into()),
        ],
    )
}

pub(crate) fn db() -> CardDb {
    let mut db = CardDb::new();
    for id in 1..=FOLLOWERS {
        db.insert(CardDef {
            id: CardId::new(id),
            name: format!("belief test follower {id}"),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            ..Default::default()
        });
    }
    let spell = |id: u32, cost: u8, abilities: Vec<Ability>| CardDef {
        id: CardId::new(id),
        name: format!("belief test spell {id}"),
        kind: CardKind::Spell,
        cost,
        abilities,
        ..Default::default()
    };
    db.insert(spell(
        PICK_SPELL,
        1,
        vec![
            Ability::new(
                Trigger::Spell,
                Effect::ModifyCost(EffectTarget::Chosen(0), -1),
            )
            .choose(ChoiceFilter::AllyHandCard, 1),
        ],
    ));
    db.insert(spell(
        SUMMON_SPELL,
        1,
        vec![Ability::new(
            Trigger::Spell,
            Effect::SummonFromDeck {
                filter: CardFilter {
                    kind: Some(CardKind::Follower),
                    ..CardFilter::ANY
                },
                count: 1,
                distinct: false,
            },
        )],
    ));
    db.insert(spell(
        RANDOM_PICK_SPELL,
        1,
        vec![Ability::new(
            Trigger::Spell,
            Effect::ModifyCost(
                EffectTarget::RandomAllyHandCardsMatching(CardFilter::ANY, 1),
                -1,
            ),
        )],
    ));
    db.insert(spell(
        FUSE_SPELL,
        1,
        vec![
            Ability::new(Trigger::Fused, Effect::Draw(Value::Const(1))).choose(
                ChoiceFilter::FusionMaterial(FusionFilter::Kind {
                    kind: None,
                    class: None,
                    tribe: Tribes::NONE,
                }),
                1,
            ),
        ],
    ));
    db.insert(spell(
        RANDOM_FOLLOWERS_SPELL,
        1,
        vec![Ability::new(
            Trigger::Spell,
            Effect::ModifyCost(
                EffectTarget::RandomAllyHandCardsMatching(
                    CardFilter {
                        kind: Some(CardKind::Follower),
                        ..CardFilter::ANY
                    },
                    3,
                ),
                -1,
            ),
        )],
    ));
    db.insert(spell(
        DRAW_FOLLOWER_SPELL,
        1,
        vec![Ability::new(
            Trigger::Spell,
            Effect::DrawFiltered(
                CardFilter {
                    kind: Some(CardKind::Follower),
                    ..CardFilter::ANY
                },
                1,
            ),
        )],
    ));
    db.insert(CardDef {
        id: CardId::new(ENHANCED),
        name: "belief test enhanced".to_string(),
        kind: CardKind::Follower,
        cost: 5,
        atk: 1,
        life: 1,
        enhance: vec![3],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(FAT),
        name: "belief test fat".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 3,
        life: 3,
        ..Default::default()
    });
    db.insert(spell(
        DEDUPE_SPELL,
        1,
        vec![Ability::new(Trigger::Spell, Effect::DedupeDeck)],
    ));
    let only = |id: u32| CardFilter {
        card: Some(CardId::new(id)),
        ..CardFilter::ANY
    };
    for (id, card, n) in [(DECK_DOWN_SPELL, COSTLY, -3), (DECK_UP_SPELL, CHEAP, 3)] {
        db.insert(spell(
            id,
            0,
            vec![Ability::new(
                Trigger::Spell,
                Effect::ModifyDeckCosts {
                    filter: only(card),
                    change: CostChange::Add(n),
                },
            )],
        ));
    }
    db.insert(spell(
        FREE_DRAW_SPELL,
        0,
        vec![Ability::new(Trigger::Spell, Effect::Draw(Value::Const(1)))],
    ));
    db.insert(spell(
        HIGHEST_DRAW_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::DrawHighestCost(CardFilter {
                kind: Some(CardKind::Follower),
                ..CardFilter::ANY
            }),
        )],
    ));
    let cost_value = CardFilter {
        cost: Some(Box::new(Value::Const(1))),
        ..CardFilter::ANY
    };
    db.insert(spell(
        COST_VALUE_DRAW_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::DrawFiltered(cost_value.clone(), 1),
        )],
    ));
    db.insert(spell(
        COST_VALUE_HIGHEST_DRAW_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::DrawHighestCost(cost_value),
        )],
    ));
    db.insert(spell(
        DECK_SET_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::ModifyDeckCosts {
                filter: only(COSTLY),
                change: CostChange::Set(1),
            },
        )],
    ));
    db.insert(spell(
        CHEAP_DRAW_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::DrawFiltered(
                CardFilter {
                    max_cost: Some(2),
                    ..CardFilter::ANY
                },
                1,
            ),
        )],
    ));
    for (id, cost) in [(COSTLY, 5), (CHEAP, 2)] {
        db.insert(CardDef {
            id: CardId::new(id),
            name: format!("belief test follower of cost {cost}"),
            kind: CardKind::Follower,
            cost,
            atk: 1,
            life: 1,
            ..Default::default()
        });
    }
    db.insert(spell(BLANK_SPELL, 2, vec![]));
    db.insert(spell(
        TO_SPELL_TRANSFORM_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::TransformHandAndDeck {
                from: CardId::new(1),
                into: CardId::new(BLANK_SPELL),
            },
        )],
    ));
    db.insert(spell(
        DRAW_SPELL,
        1,
        vec![Ability::new(Trigger::Spell, Effect::Draw(Value::Const(1)))],
    ));
    db.insert(CardDef {
        id: CardId::new(LAST_WORDS_FOLLOWER),
        name: "belief test last words".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Trigger::last_words(),
            Effect::Draw(Value::Const(1)),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(HEAVY_LAST_WORDS),
        name: "belief test heavy last words".to_string(),
        kind: CardKind::Follower,
        cost: 4,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Trigger::last_words(),
            Effect::Draw(Value::Const(1)),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(SELF_COPIER),
        name: "belief test self copier".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Trigger::Fanfare,
            Effect::CopyToBoard(EffectTarget::This, Value::Const(1)),
        )],
        ..Default::default()
    });
    db.insert(spell(
        HAND_COPY_SPELL,
        0,
        vec![
            Ability::new(Trigger::Spell, Effect::CopyChosenToBoard(0))
                .choose(ChoiceFilter::AllyHandFollower, 1),
        ],
    ));
    db.insert(spell(
        STEAL_SPELL,
        0,
        vec![
            Ability::new(Trigger::Spell, Effect::StealCopy(EffectTarget::Chosen(0)))
                .choose(ChoiceFilter::EnemyFollower, 1),
        ],
    ));
    for (id, filter) in [
        (HAND_GRANT_SPELL, ChoiceFilter::AllyHandFollower),
        (BOARD_GRANT_SPELL, ChoiceFilter::OtherAllyFollower),
    ] {
        db.insert(spell(
            id,
            0,
            vec![
                Ability::new(
                    Trigger::Spell,
                    Effect::GrantText(EffectTarget::Chosen(0), 1),
                )
                .choose(filter, 1),
                Ability::granted(Trigger::last_words(), Effect::Draw(Value::Const(1))),
            ],
        ));
    }
    db.insert(spell(
        HAND_OTHER_GRANT_SPELL,
        0,
        vec![
            Ability::new(
                Trigger::Spell,
                Effect::GrantText(EffectTarget::Chosen(0), 1),
            )
            .choose(ChoiceFilter::AllyHandFollower, 1),
            Ability::granted(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Effect::Damage(EffectTarget::OwnLeader, Value::Const(1)),
            ),
        ],
    ));
    db.insert(spell(
        DESTROY_SPELL,
        0,
        vec![
            Ability::new(Trigger::Spell, Effect::Destroy(EffectTarget::Chosen(0)))
                .choose(ChoiceFilter::EnemyFollower, 1),
        ],
    ));
    for (id, effect, filter) in [
        (
            BOARD_LOSE_WORDS_SPELL,
            Effect::LoseLastWords(EffectTarget::Chosen(0)),
            ChoiceFilter::EnemyFollower,
        ),
        (
            BOARD_SILENCE_SPELL,
            Effect::LoseAbilities(EffectTarget::Chosen(0)),
            ChoiceFilter::EnemyFollower,
        ),
        (
            HAND_LOSE_WORDS_SPELL,
            Effect::LoseLastWords(EffectTarget::Chosen(0)),
            ChoiceFilter::AllyHandFollower,
        ),
    ] {
        db.insert(spell(
            id,
            0,
            vec![Ability::new(Trigger::Spell, effect).choose(filter, 1)],
        ));
    }
    db.insert(CardDef {
        has_spellboost: true,
        ..spell(
            GROWING_SPELL,
            1,
            vec![Ability::new(
                Trigger::spellboosted(),
                Effect::TransformThis(CardId::new(GROWN_TOKEN)),
            )],
        )
    });
    db.insert(spell(GROWN_TOKEN, 1, vec![]));
    db.insert(spell(STUDIED_TOKEN, 1, vec![]));
    db.insert(spell(
        TAKE_SPELL,
        0,
        vec![
            Ability::new(
                Trigger::Spell,
                Effect::Seq(vec![
                    Effect::Banish(cardsim_core::effect::Target::Chosen(0)),
                    Effect::AddChosenCardToHand(0),
                ]),
            )
            .choose(ChoiceFilter::EnemyBoardCard, 1),
        ],
    ));
    db.insert(CardDef {
        has_spellboost: true,
        ..spell(
            STUDY_SPELL,
            3,
            vec![Ability::new(
                Trigger::spellboosted(),
                Effect::Seq(vec![
                    Effect::RaiseX(1),
                    Effect::Afterwards(Box::new(Effect::If(
                        cardsim_core::Cond::XRaisedAtLeast(5),
                        Box::new(Effect::TransformThis(CardId::new(STUDIED_TOKEN))),
                    ))),
                ]),
            )],
        )
    });
    db.insert(CardDef {
        id: CardId::new(DISCOUNT_FOLLOWER),
        name: "belief test discount".to_string(),
        kind: CardKind::Follower,
        cost: 3,
        atk: 1,
        life: 1,
        has_spellboost: true,
        abilities: vec![Ability::new(
            Trigger::spellboosted(),
            Effect::ModifyCost(EffectTarget::This, -1),
        )],
        ..Default::default()
    });
    db.insert(spell(
        BANISH_CHEAP_DECK_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::BanishDeck(CardFilter {
                max_original_cost: Some(3),
                ..CardFilter::ANY
            }),
        )],
    ));
    db.insert(spell(
        HAND_DOWN_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::ModifyCost(EffectTarget::AllyHandCards, -1),
        )],
    ));
    db.insert(spell(
        BOOST_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Spellboost(EffectTarget::AllyHandCards, Value::Const(1)),
        )],
    ));
    db.insert(spell(
        ZONE_TRANSFORM_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Transform(
                EffectTarget::AllyHandCardsMatching(CardFilter {
                    max_cost: Some(1),
                    ..CardFilter::ANY
                }),
                CardId::new(GROWN_TOKEN),
            ),
        )],
    ));
    db.insert(spell(
        KIND_TRANSFORM_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::TransformHandAndDeck {
                from: CardId::new(2),
                into: CardId::new(3),
            },
        )],
    ));
    db.insert(spell(
        CHOOSE_BUFF_SPELL,
        0,
        vec![
            Ability::new(Trigger::Spell, Effect::Buff(EffectTarget::Chosen(0), 1, 1))
                .choose(ChoiceFilter::AllyHandFollower, 1),
        ],
    ));
    for (id, effect) in [
        (
            CHOOSE_BUFF_FOLLOWER,
            Effect::Buff(EffectTarget::Chosen(0), 1, 1),
        ),
        (
            CHOOSE_TRANSFORM_FOLLOWER,
            Effect::Transform(EffectTarget::Chosen(0), CardId::new(GROWN_TOKEN)),
        ),
    ] {
        db.insert(CardDef {
            id: CardId::new(id),
            name: format!("belief test chooser {id}"),
            kind: CardKind::Follower,
            cost: 0,
            atk: 1,
            life: 1,
            abilities: vec![
                Ability::new(Trigger::Fanfare, effect).choose(ChoiceFilter::AllyHandFollower, 1),
            ],
            ..Default::default()
        });
    }
    for (id, effect) in [
        (COPY_DECK_SPELL, Effect::CopyEnemyDeck(1)),
        (COPY_HAND_SPELL, Effect::CopyEnemyHand(1)),
        (
            ADD_GROWING_SPELL,
            Effect::AddToHand(CardId::new(GROWING_SPELL), Value::Const(1)),
        ),
        (
            ADD_FUSE_SPELL,
            Effect::AddToHand(CardId::new(FUSE_SPELL), Value::Const(1)),
        ),
        (BANISH_HAND_SPELL, Effect::BanishCheapestHandCard),
        (
            DISCARD_CLUE_SPELL,
            Effect::DiscardRandomHandMatching {
                filter: CardFilter {
                    kind: Some(CardKind::Amulet),
                    tribe: Tribes::CLUE,
                    ..CardFilter::ANY
                },
                then: Box::new(Effect::Seq(Vec::new())),
            },
        ),
        (
            DISCARD_ALL_CLUES_SPELL,
            Effect::DiscardHandMatching(CardFilter {
                kind: Some(CardKind::Amulet),
                tribe: Tribes::CLUE,
                ..CardFilter::ANY
            }),
        ),
    ] {
        db.insert(spell(id, 0, vec![Ability::new(Trigger::Spell, effect)]));
    }
    db.insert(CardDef {
        id: CardId::new(CLUE_AMULET),
        name: "belief test clue amulet".to_string(),
        kind: CardKind::Amulet,
        cost: 1,
        tribes: Tribes::CLUE,
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(FUSING_AMULET),
        name: "belief test fusing amulet".to_string(),
        kind: CardKind::Amulet,
        cost: 1,
        abilities: vec![
            Ability::new(
                Trigger::Fused,
                Effect::TransformThis(CardId::new(FUSED_TOKEN)),
            )
            .choose(
                ChoiceFilter::FusionMaterial(FusionFilter::Kind {
                    kind: None,
                    class: None,
                    tribe: Tribes::NONE,
                }),
                1,
            ),
        ],
        ..Default::default()
    });
    db.insert(spell(FUSED_TOKEN, 1, vec![]));
    db.insert(spell(
        DYNAMIC_TRANSFORM_SPELL,
        0,
        vec![
            Ability::new(Trigger::Spell, Effect::TransformChosenToEnemyDeckCopy(0))
                .choose(ChoiceFilter::AllyHandCard, 1),
        ],
    ));
    db.insert(spell(
        DOUBLE_TRANSFORM_SPELL,
        0,
        vec![
            Ability::new(Trigger::Spell, Effect::TransformChosenToEnemyDeckCopy(0))
                .choose(ChoiceFilter::AllyHandCard, 2),
        ],
    ));
    db.insert(spell(
        SINGLE_TRANSFORM_SPELL,
        0,
        vec![
            Ability::new(Trigger::Spell, Effect::TransformChosenToEnemyDeckCopy(0))
                .choose(ChoiceFilter::AllyHandCard, 1),
        ],
    ));
    db.insert(spell(
        DOUBLE_FUSE_SPELL,
        1,
        vec![
            Ability::new(Trigger::Fused, Effect::Draw(Value::Const(1))).choose(
                ChoiceFilter::FusionMaterial(FusionFilter::Kind {
                    kind: None,
                    class: None,
                    tribe: Tribes::NONE,
                }),
                2,
            ),
        ],
    ));
    db.insert(spell(
        COST_FUSE_SPELL,
        1,
        vec![
            Ability::new(
                Trigger::Fused,
                Effect::IfElse(
                    cardsim_core::Cond::FusedCostAtLeast(3),
                    Box::new(Effect::TransformThis(CardId::new(GROWN_TOKEN))),
                    Box::new(Effect::TransformThis(CardId::new(FUSED_TOKEN))),
                ),
            )
            .choose(
                ChoiceFilter::FusionMaterial(FusionFilter::Kind {
                    kind: None,
                    class: None,
                    tribe: Tribes::NONE,
                }),
                1,
            ),
        ],
    ));
    db.insert(spell(
        CROSS_ZONE_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::Remember(EffectTarget::RandomAllyHandCardsMatching(
                    CardFilter::ANY,
                    1,
                )),
                Effect::BanishDeck(CardFilter {
                    max_original_cost: Some(9),
                    ..CardFilter::ANY
                }),
            ]),
        )],
    ));
    db.insert(spell(
        RANDOM_DISCARD_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::DiscardRandomHandMatching {
                filter: CardFilter::ANY,
                then: Box::new(Effect::Seq(Vec::new())),
            },
        )],
    ));
    db.insert(spell(
        DISCARD_CHOICE_SPELL,
        0,
        vec![
            Ability::new(Trigger::Spell, Effect::Discard(0)).choose(ChoiceFilter::AllyHandCard, 1),
        ],
    ));
    db.insert(spell(
        DISCARD_EXCEPT_FAT_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::DiscardHandExcept(CardId::new(FAT)),
        )],
    ));
    db.insert(spell(
        LOUD_SPELL,
        3,
        vec![Ability::new(
            cardsim_core::Watch::on(cardsim_core::effect::Event::Discarded)
                .at(cardsim_core::Zone::HAND),
            Effect::Damage(cardsim_core::effect::Target::EnemyLeader, 1.into()),
        )],
    ));
    db.insert(CardDef {
        id: CardId::new(BIG),
        name: "belief test big follower".to_string(),
        kind: CardKind::Follower,
        cost: 10,
        atk: 10,
        life: 10,
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(PROOF_FOLLOWER),
        name: "belief test proof follower".to_string(),
        kind: CardKind::Follower,
        cost: 0,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Trigger::Fanfare,
            Effect::Transform(
                EffectTarget::RandomAllyHandCardsMatching(
                    CardFilter {
                        kind: Some(CardKind::Spell),
                        ..CardFilter::ANY
                    },
                    1,
                ),
                CardId::new(GROWN_TOKEN),
            ),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(SPELL_TRANSFORM_FOLLOWER),
        name: "belief test spell transform follower".to_string(),
        kind: CardKind::Follower,
        cost: 0,
        atk: 1,
        life: 1,
        abilities: vec![
            Ability::new(
                Trigger::Fanfare,
                Effect::Transform(EffectTarget::Chosen(0), CardId::new(GROWN_TOKEN)),
            )
            .choose(ChoiceFilter::AllyHandSpell, 1),
        ],
        ..Default::default()
    });
    db.insert(spell(
        SPELLS_TRANSFORM_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Transform(
                EffectTarget::AllyHandCardsMatching(CardFilter {
                    kind: Some(CardKind::Spell),
                    ..CardFilter::ANY
                }),
                CardId::new(GROWN_TOKEN),
            ),
        )],
    ));
    db.insert(spell(
        ADD_TOKEN_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::AddToHand(CardId::new(ADDED_TOKEN), Value::Const(1)),
        )],
    ));
    let option_spell = |id: u32, reveal: OptionReveal| {
        spell(
            id,
            0,
            vec![Ability::new(
                Trigger::Spell,
                Effect::Seq(vec![
                    Effect::AddToHand(CardId::new(ADDED_TOKEN), Value::Const(1)),
                    hidden_keyword(reveal),
                ]),
            )],
        )
    };
    db.insert(option_spell(PUBLIC_OPTION_SPELL, OptionReveal::Both));
    db.insert(option_spell(PRIVATE_OPTION_SPELL, OptionReveal::Owner));
    db.insert(spell(
        DOUBLE_OPTION_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::AddToHand(CardId::new(ADDED_TOKEN), Value::Const(2)),
                hidden_keyword(OptionReveal::Owner),
            ]),
        )],
    ));
    db.insert(spell(
        DRAW_OPTION_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::Draw(Value::Const(1)),
                hidden_keyword(OptionReveal::Owner),
            ]),
        )],
    ));
    db.insert(CardDef {
        id: CardId::new(END_OPTION_AMULET),
        name: "belief test end option amulet".to_string(),
        kind: CardKind::Amulet,
        cost: 0,
        abilities: vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Effect::Seq(vec![
                Effect::AddToHand(CardId::new(ADDED_TOKEN), Value::Const(1)),
                hidden_keyword(OptionReveal::Owner),
            ]),
        )],
        ..Default::default()
    });
    db.insert(spell(
        ADD_TWO_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::AddToHand(CardId::new(ADDED_TOKEN), Value::Const(2)),
        )],
    ));
    db.insert(spell(
        TWO_OPTION_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::AddToHand(CardId::new(ADDED_TOKEN), Value::Const(1)),
                hidden_keyword(OptionReveal::Owner),
                Effect::RandomOptions(
                    OptionReveal::Owner,
                    1,
                    vec![
                        Effect::Buff(EffectTarget::Added, 1, 0),
                        Effect::Buff(EffectTarget::Added, 2, 0),
                    ],
                ),
            ]),
        )],
    ));
    db.insert(spell(
        RETURN_OPTION_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::AddToHand(CardId::new(ADDED_TOKEN), Value::Const(1)),
                Effect::HandAllToDeck,
                Effect::RandomOptions(
                    OptionReveal::Owner,
                    1,
                    vec![
                        Effect::Buff(EffectTarget::Added, 1, 0),
                        Effect::Buff(EffectTarget::Added, 2, 0),
                    ],
                ),
            ]),
        )],
    ));
    db.insert(spell(
        ACTIVATION_OPTION_SPELL,
        0,
        vec![
            Ability::new(
                Trigger::Spell,
                Effect::AddToHand(CardId::new(ADDED_TOKEN), Value::Const(1)),
            ),
            Ability::new(
                Trigger::Spell,
                Effect::Seq(vec![
                    Effect::AddToHand(CardId::new(ADDED_TOKEN), Value::Const(1)),
                    Effect::Grant(EffectTarget::Added, Keywords::BANE.into()),
                    Effect::Grant(EffectTarget::AddedThisActivation, Keywords::WARD.into()),
                    hidden_keyword(OptionReveal::Owner),
                ]),
            ),
        ],
    ));
    db.insert(spell(
        TWO_DRAWS_SPELL,
        0,
        vec![
            Ability::new(Trigger::Spell, Effect::Draw(Value::Const(1))),
            Ability::new(
                Trigger::Spell,
                Effect::Seq(vec![
                    Effect::Draw(Value::Const(1)),
                    Effect::ModifyCost(EffectTarget::Added, -1),
                ]),
            ),
        ],
    ));
    db.insert(spell(
        DRAW_AND_PUT_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::Draw(Value::Const(1)),
                Effect::PutOnBoard(
                    EffectTarget::Added,
                    CardFilter {
                        kind: Some(CardKind::Follower),
                        ..CardFilter::ANY
                    },
                ),
            ]),
        )],
    ));
    db.insert(spell(
        HAND_KEYWORD_SPELL,
        0,
        vec![
            Ability::new(
                Trigger::Spell,
                Effect::Grant(EffectTarget::Chosen(0), Keywords::BANE.into()),
            )
            .choose(ChoiceFilter::AllyHandFollower, 1),
        ],
    ));
    db.insert(spell(
        PUT_HAND_SPELL,
        0,
        vec![
            Ability::new(Trigger::Spell, Effect::PutFromHand(0))
                .choose(ChoiceFilter::AllyHandFollower, 1),
        ],
    ));
    db.insert(CardDef {
        id: CardId::new(ADDED_TOKEN),
        name: "belief test added token".to_string(),
        kind: CardKind::Follower,
        cost: 0,
        atk: 1,
        life: 1,
        ..Default::default()
    });
    db.insert(spell(
        HAND_TO_DECK_SPELL,
        0,
        vec![Ability::new(Trigger::Spell, Effect::RandomHandToDeck(1))],
    ));
    db.insert(spell(
        COPY_LEFT_DRAW_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![Effect::CopyHandLeft(1), Effect::Draw(Value::Const(1))]),
        )],
    ));
    db.insert(spell(
        COPY_LEFT_TWO_SPELL,
        0,
        vec![Ability::new(Trigger::Spell, Effect::CopyHandLeft(2))],
    ));
    db.insert(spell(
        DRAW_ADD_DISCOUNT_SPELL,
        0,
        vec![
            Ability::new(Trigger::Spell, Effect::Draw(Value::Const(1))),
            Ability::new(
                Trigger::Spell,
                Effect::Seq(vec![
                    Effect::AddToHand(CardId::new(ADDED_TOKEN), Value::Const(1)),
                    Effect::ModifyCost(EffectTarget::Added, -1),
                ]),
            ),
        ],
    ));
    db.insert(CardDef {
        id: CardId::new(PROOF_CHEAP_FOLLOWER),
        name: "belief test cheap proof follower".to_string(),
        kind: CardKind::Follower,
        cost: 0,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Trigger::Fanfare,
            Effect::Transform(
                EffectTarget::RandomAllyHandCardsMatching(
                    CardFilter {
                        kind: Some(CardKind::Follower),
                        max_cost: Some(2),
                        ..CardFilter::ANY
                    },
                    1,
                ),
                CardId::new(GROWN_TOKEN),
            ),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(HEAVY),
        name: "belief test heavy".to_string(),
        kind: CardKind::Follower,
        cost: 4,
        atk: 1,
        life: 1,
        ..Default::default()
    });
    db.insert(spell(
        FILL_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::AddToHand(CardId::new(ADDED_TOKEN), Value::Const(9)),
        )],
    ));
    let followers = CardFilter {
        kind: Some(CardKind::Follower),
        ..CardFilter::ANY
    };
    let cost_value = CardFilter {
        cost: Some(Box::new(Value::Const(1))),
        ..CardFilter::ANY
    };
    for (id, draw) in [
        (
            BURN_FOLLOWER_SPELL,
            Effect::DrawFiltered(followers.clone(), 1),
        ),
        (
            BURN_HIGHEST_SPELL,
            Effect::DrawHighestCost(followers.clone()),
        ),
        (BURN_COST_VALUE_SPELL, Effect::DrawFiltered(cost_value, 1)),
    ] {
        db.insert(spell(
            id,
            0,
            vec![Ability::new(
                Trigger::Spell,
                Effect::Seq(vec![
                    Effect::AddToHand(CardId::new(ADDED_TOKEN), Value::Const(1)),
                    draw,
                ]),
            )],
        ));
    }
    db.insert(spell(
        TWO_FOLLOWERS_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::DrawFiltered(followers, 2),
        )],
    ));
    db.insert(spell(
        RAISE_BACK_SPELL,
        0,
        vec![
            Ability::new(
                Trigger::Spell,
                Effect::Seq(vec![
                    Effect::ModifyCost(EffectTarget::Chosen(0), 1),
                    Effect::HandToDeck(0),
                ]),
            )
            .choose(ChoiceFilter::AllyHandFollower, 1),
        ],
    ));
    db.insert(spell(
        DRAW_TWO_DISCOUNT_SPELL,
        0,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::Draw(Value::Const(2)),
                Effect::ModifyCost(EffectTarget::Added, -1),
            ]),
        )],
    ));
    for (id, effect) in [
        (
            ADD_TO_DECK_SPELL,
            Effect::AddToDeck(CardId::new(ADDED_TOKEN), 1),
        ),
        (
            ADD_DESTROYED_TO_DECK_SPELL,
            Effect::AddDestroyedHighestCostToDeck,
        ),
        (
            REPLACE_DECK_SPELL,
            Effect::ReplaceDeck(
                [ADDED_TOKEN]
                    .into_iter()
                    .chain([BLANK_SPELL; 5])
                    .map(CardId::new)
                    .collect(),
            ),
        ),
    ] {
        db.insert(spell(id, 0, vec![Ability::new(Trigger::Spell, effect)]));
    }
    db.insert(spell(
        TWO_HAND_TO_DECK_SPELL,
        0,
        vec![Ability::new(Trigger::Spell, Effect::RandomHandToDeck(2))],
    ));
    let copy_hand = || Ability::new(Trigger::Spell, Effect::CopyEnemyHand(1));
    db.insert(spell(TWO_COPIES_SPELL, 0, vec![copy_hand(), copy_hand()]));
    db.insert(spell(
        BOUNCE_SPELL,
        0,
        vec![
            Ability::new(
                Trigger::Spell,
                Effect::ReturnToHand(EffectTarget::Chosen(0)),
            )
            .choose(ChoiceFilter::OtherAllyFollower, 1),
        ],
    ));
    db.insert(spell(
        BOUNCE_ENEMY_SPELL,
        0,
        vec![
            Ability::new(
                Trigger::Spell,
                Effect::ReturnToHand(EffectTarget::Chosen(0)),
            )
            .choose(ChoiceFilter::EnemyBoardCard, 1),
        ],
    ));
    db.insert(CardDef {
        id: CardId::new(CRYSTAL_AMULET),
        name: "belief test crystal amulet".to_string(),
        kind: CardKind::Amulet,
        cost: 1,
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(CRYSTAL_FOLLOWER),
        name: "belief test crystal follower".to_string(),
        kind: CardKind::Follower,
        cost: 4,
        atk: 2,
        life: 2,
        alt_forms: vec![CardId::new(CRYSTAL_AMULET)],
        ..Default::default()
    });
    db
}

/// 並びどおりのカードにする。個体のIDは並びの位置の順に振る。IDはデッキのリストの位置で決まり、カードの種類とは無関係。
pub(crate) fn reserve_cards(game: &mut Game, cards: &[u32]) -> Vec<ReserveCard> {
    cards
        .iter()
        .map(|&card| {
            let id = game.alloc_id();
            ReserveCard::new(id, CardId::new(card))
        })
        .collect()
}

/// 先攻のターンの始まりで、手札とデッキを与えられたものにした、封をした盤面。山札は順の無い集まり。
/// 個体のIDは、先攻の手札・先攻のデッキ・後攻の手札・後攻のデッキの順に、並びの位置で振る。
pub(crate) fn world(
    db: &CardDb,
    first_hand: &[u32],
    first_deck: &[u32],
    second_hand: &[u32],
    second_deck: &[u32],
    seed: u64,
) -> Game {
    let mut game = Game::new(
        db,
        [vec![CardId::new(1); 10], vec![CardId::new(1); 10]],
        seed,
    )
    .expect("a valid setup");
    game.phase = Phase::Main(Seat::First);
    game.turn = 1;
    game.players[0].max_pp = 10;
    game.players[0].pp = 10;
    game.players[0].turns_taken = 1;
    // 後攻のターンの始まりに、PPが10になる。
    game.players[1].max_pp = 9;
    // 乱数の状態を seed から作り直す。
    game.detach_with_seed(seed);
    let mut next = 0;
    for (seat, hand, deck) in [
        (Seat::First, first_hand, first_deck),
        (Seat::Second, second_hand, second_deck),
    ] {
        let mut make = |cards: &[u32]| -> Vec<ReserveCard> {
            cards
                .iter()
                .map(|&card| {
                    next += 1;
                    ReserveCard::new(InstanceId(1000 + next), CardId::new(card))
                })
                .collect()
        };
        let hand = make(hand);
        let deck = make(deck);
        game.players[seat.index()].hand = hand;
        game.players[seat.index()].deck = deck.into();
    }
    game.seal_setup(db).expect("initial states seal");
    game
}

/// 乱数シード0〜63で作った候補。64件とも作れて検査を通ることを確かめる。
pub(crate) fn walked(
    db: &CardDb,
    knowledge: &PlayerKnowledge,
    prior: &dyn DeckPrior,
) -> Vec<Candidate> {
    let generator = Generator::new(db, knowledge);
    (0..64)
        .map(|seed| {
            let candidate = generator
                .generate(prior, seed)
                .unwrap_or_else(|e| panic!("seed {seed}: {e}"));
            let report = check(db, knowledge, &candidate.hypothesis);
            assert!(report.passed(), "seed {seed}: {report:?}");
            candidate
        })
        .collect()
}

/// 乱数シード0〜63のうち上限内で作れた候補。上限以外の失敗が無く、56件以上作れてすべて検査を通ることを確かめる。
pub(crate) fn walked_within_limit(
    db: &CardDb,
    knowledge: &PlayerKnowledge,
    prior: &dyn DeckPrior,
) -> Vec<Candidate> {
    let generator = Generator::new(db, knowledge);
    let candidates: Vec<Candidate> = (0..64)
        .filter_map(|seed| match generator.generate(prior, seed) {
            Ok(candidate) => {
                let report = check(db, knowledge, &candidate.hypothesis);
                assert!(report.passed(), "seed {seed}: {report:?}");
                Some(candidate)
            }
            Err(GenerateError::LimitReached) => None,
            Err(e) => panic!("seed {seed}: {e}"),
        })
        .collect();
    assert!(
        candidates.len() >= 56,
        "only {} of 64 candidates were made",
        candidates.len()
    );
    candidates
}

/// 席の手札のうち、番号 `card` のカードがある位置。
pub(crate) fn hand_index(game: &Game, seat: Seat, card: u32) -> usize {
    game.player(seat)
        .hand
        .iter()
        .position(|h| h.card() == CardId::new(card))
        .expect("the card is in the hand")
}

pub(crate) fn end_turn(game: &mut Game, db: &CardDb) {
    game.step(db, Action::EndTurn).expect("end the turn");
}

/// 指し手で使う乱数の値の列。`seat` が引くカードを順に並べ、続けて選択肢の番号を並べる。
pub(crate) fn draw_values(seat: Seat, draws: &[u32], choices: &[u8]) -> Vec<RandomValue> {
    let draws = draws.iter().map(|&card| RandomValue::DeckCard {
        seat,
        card: CardId::new(card),
        state: None,
    });
    let choices = choices.iter().map(|&choice| RandomValue::Choice(choice));
    draws.chain(choices).collect()
}

/// `seat` の山札から `card` を引く値。山札は順の無い集まりなので、特定のカードを引かせたいテストは値で選ぶ。
/// 値は、山札にあるそのカードの状態も持つ。
pub(crate) fn next_draw_value(game: &Game, seat: Seat, card: u32) -> Vec<RandomValue> {
    let state = game
        .player(seat)
        .deck
        .iter()
        .find(|h| h.card() == CardId::new(card))
        .map(|h| {
            (*h.state() != cardsim_core::ReserveState::default())
                .then(|| Box::new(h.state().clone()))
        })
        .expect("the card is in the deck");
    vec![RandomValue::DeckCard {
        seat,
        card: CardId::new(card),
        state,
    }]
}

/// 先攻の手札の `position` 番のカード `card` を選ぶ値。
pub(crate) fn first_hand_value(position: u8, card: u32) -> Vec<RandomValue> {
    vec![RandomValue::HandCard {
        seat: Seat::First,
        position,
        card: CardId::new(card),
    }]
}

/// 乱数の代わりに `values` を与えて `action` を指す。
pub(crate) fn deal(game: &mut Game, db: &CardDb, action: Action, values: Vec<RandomValue>) {
    let (values, result) = game.step_with_values(db, action, values);
    result.unwrap_or_else(|error| panic!("{action:?}: {error:?} {values:?}"));
}

/// 乱数の値を指定してターンを終える。
pub(crate) fn end_turn_with(game: &mut Game, db: &CardDb, values: Vec<RandomValue>) {
    deal(game, db, Action::EndTurn, values);
}

/// 乱数の値を指定して `card` をプレイする。
pub(crate) fn play_with(
    game: &mut Game,
    db: &CardDb,
    seat: Seat,
    card: u32,
    values: Vec<RandomValue>,
) {
    let hand = hand_index(game, seat, card);
    deal(game, db, Action::Play { hand }, values);
}

/// 乱数の値を指定して手札の `index` 番のカードを選ぶ。
pub(crate) fn choose_hand_with(
    game: &mut Game,
    db: &CardDb,
    index: usize,
    values: Vec<RandomValue>,
) {
    deal(game, db, Action::Choose(Pick::Hand(index)), values);
}

/// 後攻の手札のカード `card` をプレイする。
pub(crate) fn play(game: &mut Game, db: &CardDb, seat: Seat, card: u32) {
    let hand = hand_index(game, seat, card);
    game.step(db, Action::Play { hand }).expect("play");
}

/// 後攻が手札の `index` 番へ、最後の手札のカードを素材に融合する。
pub(crate) fn fuse(game: &mut Game, db: &CardDb, index: usize) {
    game.step(db, Action::Fuse { hand: index }).expect("fuse");
    let material = game.player(Seat::Second).hand.len() - 1;
    game.step(db, Action::Choose(Pick::Hand(material)))
        .expect("choose the material");
    if matches!(game.phase, Phase::Choosing(_)) {
        game.step(db, Action::Choose(Pick::Done)).expect("done");
    }
}

pub(crate) fn choose_hand(game: &mut Game, db: &CardDb, index: usize) {
    game.step(db, Action::Choose(Pick::Hand(index)))
        .expect("choose a hand card");
}
