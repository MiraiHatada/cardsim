//! ウィッチ（ルーン）のカードのテスト。話題ごとのモジュール。

mod amulet_act;
mod buff;
mod cost;
mod crest;
mod damage;
mod draw;
mod earth_sigil;
mod evolve;
mod faith;
mod fusion;
mod heal;
mod keywords;
mod last_words;
mod modes;
mod play_condition;
mod spellboost;
mod stats;
mod summon;
mod transform;
mod tribes;

use std::collections::BTreeMap;

use crate::common;
use crate::common::test_id;
use crate::common::{QUICKBLADER, WISDOM};
use cardsim_core::effect::Target as EffectTarget;
use cardsim_core::{
    Ability, Action, CardDb, CardDef, CardId, CardKind, Cond, Crest, Effect, Game, InstanceId,
    Keywords, Phase, Pick, ReserveCard, Seat, Trigger, Unit, Value,
};

const CAULDRON: u32 = 10031210; // (card:10031210)
const SIGIL_SHARD: u32 = 90031210; // (card:90031210)
const GUARDIAN_GOLEM: u32 = 90031120; // (card:90031120)
const CLAY_GOLEM: u32 = 90031110; // (card:90031110)
const VALIANT_FALCON: u32 = 90061130; // (card:90061130)
const REMIRAMI: u32 = 10032110; // (card:10032110)
const PAMELA_CREST: u32 = 10233312; // (card:10233312)
const KITTY: u32 = 10532310; // (card:10532310)
const FLOWER: u32 = 10533310; // (card:10533310)
const RINKLE: u32 = 10534110; // (card:10534110)
const RINKLE_CREST: u32 = 10534112; // (card:10534112)
const ARA: u32 = 10534120; // (card:10534120)
const CELESTIAL_HAND: u32 = 10631110; // (card:10631110)
const CELESTIAL_GIFT: u32 = 10631310; // (card:10631310)
const NORMAL_EROSION: u32 = 10632310; // (card:10632310)
const KARGADENSRA: u32 = 10634120; // (card:10634120)
const AVATAR_OF_GLUTTONY: u32 = 10734110; // (card:10734110)
const GLUTTONY_CREST: u32 = 10734112; // (card:10734112)
const HAPPY: u32 = 10832110; // (card:10832110)
const TICO: u32 = 10833110; // (card:10833110)
const TICO_CREST: u32 = 10833112; // (card:10833112)
const IMMERSIVE_SUBJECT: u32 = 10931110; // (card:10931110)
const RESEARCHER: u32 = 10932110; // (card:10932110)
const COURTESAN: u32 = 10933110; // (card:10933110)
const SEFIE: u32 = 10934110; // (card:10934110)
const MANARIA_MISSILE: u32 = 90031310; // (card:90031310)
const CELESTIAL_ABYSS: u32 = 90034330; // (card:90034330)
const ANALYZE: u32 = 90071130; // (card:90071130)
const ANCIENT: u32 = 90071140; // (card:90071140)
const MYSTIC: u32 = 90071150; // (card:90071150)
const DINKY: u32 = 10731110; // (card:10731110)
const PRETTY: u32 = 10732120; // (card:10732120)
const LITTLE_BEAST: u32 = 10731120; // (card:10731120)
const GOVERNOR: u32 = 10533110; // (card:10533110)
const FLASH: u32 = 10031110; // (card:10031110)
const SLAVE_CALL: u32 = 10731310; // (card:10731310)
const ERUPTION: u32 = 10032310; // (card:10032310)
const NOVA: u32 = 10433310; // (card:10433310)
const NONO: u32 = 10133110; // (card:10133110)
const ABOMINATION: u32 = 10804110; // (card:10804110)
const ABYSS: u32 = 90064320; // (card:90064320)
const ORMERIO: u32 = 10964120; // (card:10964120)
const KANDIMA: u32 = 10664110; // (card:10664110)
const RUNEBLADE_CONDUCTOR: u32 = 10131110; // (card:10131110)
const DREAMY_PENGUIN_WIZARD: u32 = 10131140; // (card:10131140)
const TEACHER_MIRA: u32 = 10132110; // (card:10132110)
const WONDERWITCH_EMIL: u32 = 10132120; // (card:10132120)
const MANARIA_APPRENTICE_WILLIAM: u32 = 10132130; // (card:10132130)
const SNOWAWAKE: u32 = 10132320; // (card:10132320)
const HOMEWORK: u32 = 10133310; // (card:10133310)
const GROWN_DESU: u32 = 90033310; // (card:90033310)
const OVER_DIMENSION: u32 = 10134310; // (card:10134310)
const ONI_CALL: u32 = 10133320; // (card:10133320)
const QUON: u32 = 10134110; // (card:10134110)
const KATASHIRO: u32 = 90031130; // (card:90031130)
const TENKOU: u32 = 90034110; // (card:90034110)
const KIJIN: u32 = 90034120; // (card:90034120)
const ANN_AND_GREA: u32 = 10134120; // (card:10134120)
const ANN_GREAT_SPIRIT: u32 = 90034130; // (card:90034130)
const MAGIC_LIBRARIAN: u32 = 10231120; // (card:10231120)
const FANTASY_LIBRARIAN: u32 = 10631120; // (card:10631120)
const BARZENT: u32 = 10232110; // (card:10232110)
const ONION_CORPS: u32 = 90032110; // (card:90032110)
const BARZENT_CREST: u32 = 10232112; // (card:10232112)
const CHAOS_FLAME: u32 = 10232310; // (card:10232310)
const TRUTH_AFFIRMER: u32 = 10331110; // (card:10331110)
const FIVE_ELEMENT_ASCETIC: u32 = 10331120; // (card:10331120)
const CRYSTAL_GAGING: u32 = 10331310; // (card:10331310)
const CRYSTAL_GAGING_CREST: u32 = 10331312; // (card:10331312)
const TRUTH_PRAYER: u32 = 10332110; // (card:10332110)
const TRUTH_RESEARCH_LAB: u32 = 10332210; // (card:10332210)
const DUAL_CREATE: u32 = 10332310; // (card:10332310)
const TRUTH_UNITER: u32 = 10333110; // (card:10333110)
const FALSE_RITUAL: u32 = 10333310; // (card:10333310)
const VEHARIYA: u32 = 10334110; // (card:10334110)
const WORLD_DEVOURER_LEO: u32 = 10334120; // (card:10334120)
const FALSE_PROOF: u32 = 90034310; // (card:90034310)
const STORM_BLAST: u32 = 10131320; // (card:10131320)
const HOMEROOM: u32 = 10431120; // (card:10431120)
const WINGED_STATUE: u32 = 10062210; // (card:10062210)
const RAVAGE_ONI: u32 = 90031140; // (card:90031140)
const GOLIATH: u32 = 10001130; // (card:10001130)
const INSECT: u32 = 10012310; // (card:10012310)
const GODDESS: u32 = 10502110; // (card:10502110)
const CHANGE: u32 = 10642310; // (card:10642310)
const BLAZE: u32 = 10032120; // (card:10032120)
const FEELING: u32 = 10934120; // (card:10934120)
const WAMDUZ: u32 = 10434110; // (card:10434110)
const KEY: u32 = 10931120; // (card:10931120)
const MIRACLE: u32 = 10131310; // (card:10131310)
const MIND_SHIFT: u32 = 10711310; // (card:10711310)
const TETRA: u32 = 10834110; // (card:10834110)
const GINGER: u32 = 10834120; // (card:10834120)
const DROWSY: u32 = 10833310; // (card:10833310)
const READ_HAND_COSTS: u32 = 502;
const TEN_COST_BOOSTED: u32 = 500;
const TEN_COST_PLAIN: u32 = 501;
const DISCARD_OBSERVER: u32 = 520;
const RUNE_RITUAL: u32 = 10431310; // (card:10431310)
const UNLEASH: u32 = 10432310; // (card:10432310)
const ELMOTT: u32 = 10433110; // (card:10433110)
const ELMOTT_CREST: u32 = 10433112; // (card:10433112)
const FLOW_SHIFT: u32 = 10531310; // (card:10531310)
const INSOMNIA_WITCH: u32 = 10532110; // (card:10532110)
const INSOMNIA_WITCH_CREST: u32 = 10532112; // (card:10532112)
const CELESTIAL_STUDENT: u32 = 10632110; // (card:10632110)
const CELESTIAL_TEACHER: u32 = 10633110; // (card:10633110)
const CELESTIAL_LOVE: u32 = 10633310; // (card:10633310)
const SHIIMU: u32 = 10634110; // (card:10634110)
const SHIIMU_CREST: u32 = 10634112; // (card:10634112)
const POPPY: u32 = 10831120; // (card:10831120)
const OVERREACTION: u32 = 10931310; // (card:10931310)
const NOBLE_PHILOSOPHER: u32 = 10932120; // (card:10932120)
const HUMAN_LOVE: u32 = 10932310; // (card:10932310)
const RAVEN_NIRVANA: u32 = 10933310; // (card:10933310)
const SEPHIE_CREST: u32 = 10934112; // (card:10934112)
const ARS_MAGNA: u32 = 90034320; // (card:90034320)
const SONIC_FOUR: u32 = 90034340; // (card:90034340)
const GREAT_RETURN: u32 = 90034350; // (card:90034350)
const CARAVAN_MAMMOTH: u32 = 10002120; // (card:10002120)
const SUMMON_TRUTH: u32 = 10031320; // (card:10031320)
const PHILOSOPHER: u32 = 10431110; // (card:10431110)
const CLUE: u32 = 90001210; // (card:90001210)
const SHATTERED_ERRAND: u32 = 11031110; // (card:11031110)
const TRICK_WITCH: u32 = 11031120; // (card:11031120)
const WORKSHOP_MOVE: u32 = 11031310; // (card:11031310)
const BORED_COUNSELOR: u32 = 11032110; // (card:11032110)
const TEMPEST_RULER: u32 = 11032120; // (card:11032120)
const RIDDLE_MELODY: u32 = 11032310; // (card:11032310)
const OPERA_ASSISTANT: u32 = 11033110; // (card:11033110)
const INTERROGATION: u32 = 11033310; // (card:11033310)
const INTERROGATION_CREST: u32 = 11033312; // (card:11033312)
const NOIN_DETECTIVE: u32 = 11034110; // (card:11034110)
const NOIN_CREST: u32 = 11034112; // (card:11034112)
const CHIMERA: u32 = 11034120; // (card:11034120)

/// テストの盤面。`Default` は1ターン目・10 PP・EP 2・SEP 2。
pub(super) struct Setup {
    /// 手札。先頭から `test_id(900 + i)` を割り当てる。
    pub hand: Vec<u32>,
    pub pp: u8,
    pub turns_taken: u32,
    pub ep: u8,
    pub sep: u8,
    pub seed: u64,
    pub deck: u32,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            hand: Vec::new(),
            pp: 10,
            turns_taken: 1,
            ep: 2,
            sep: 2,
            seed: 42,
            deck: QUICKBLADER,
        }
    }
}

impl Setup {
    /// 手札 `hand`、`pp` PPの盤面。1ターン目。
    pub(super) fn new(hand: Vec<u32>, pp: u8) -> Self {
        Self {
            hand,
            pp,
            ..Default::default()
        }
    }

    /// 5ターン目・`pp` PPの標準の盤面。
    pub(super) fn main(hand: Vec<u32>, pp: u8) -> Self {
        Self {
            turns_taken: 5,
            ..Self::new(hand, pp)
        }
    }

    /// `turns_taken` ターン目で、EP 2・SEP 1の進化できる盤面。
    pub(super) fn evolve(hand: Vec<u32>, pp: u8, turns_taken: u32) -> Self {
        Self {
            turns_taken,
            ep: 2,
            sep: 1,
            ..Self::new(hand, pp)
        }
    }
}

/// `spec` の手札・PP・ターン数にして、両者の場を空にしたゲーム。
pub(super) fn setup(db: &CardDb, spec: &Setup) -> Game {
    let mut g = common::build_game(
        db,
        [common::deck(spec.deck, 40), common::deck(QUICKBLADER, 40)],
        spec.seed,
    );
    let me = common::player_mut(&mut g, Seat::First);
    me.hand = spec
        .hand
        .iter()
        .enumerate()
        .map(|(i, &card)| common::make_hand_card(900 + i as u32, card))
        .collect();
    me.board.clear();
    me.max_pp = spec.pp;
    me.pp = spec.pp;
    me.turns_taken = spec.turns_taken;
    me.ep = spec.ep;
    me.sep = spec.sep;
    let op = common::player_mut(&mut g, Seat::Second);
    op.board.clear();
    op.ep = spec.ep;
    op.sep = spec.sep;
    g
}

/// 行動を進める。失敗したらその行動とエラーを出す。
pub(super) fn step(g: &mut Game, db: &CardDb, action: Action) {
    g.step(db, action)
        .unwrap_or_else(|e| panic!("step {action:?}: {e:?}"));
}

/// 先攻の手札にある `card` の位置。
pub(super) fn hand_index(g: &Game, card: u32) -> usize {
    g.player(Seat::First)
        .hand
        .iter()
        .position(|h| h.card() == CardId::new(card))
        .unwrap_or_else(|| panic!("card {card} is not in the hand"))
}

/// 先攻の手札にある `card`。
pub(super) fn hand_card(g: &Game, card: u32) -> &ReserveCard {
    g.player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(card))
        .unwrap_or_else(|| panic!("card {card} is not in the hand"))
}

/// 先攻の手札にある `card`（可変）。
pub(super) fn hand_card_mut(g: &mut Game, card: u32) -> &mut ReserveCard {
    g.players[Seat::First.index()]
        .hand
        .iter_mut()
        .find(|h| h.card() == CardId::new(card))
        .unwrap_or_else(|| panic!("card {card} is not in the hand"))
}

/// 先攻の手札に `card` があるか。
pub(super) fn hand_has(g: &Game, card: u32) -> bool {
    g.player(Seat::First)
        .hand
        .iter()
        .any(|h| h.card() == CardId::new(card))
}

/// `seat` の手札のカードIDの並び。
pub(super) fn hand_ids(g: &Game, seat: Seat) -> Vec<u32> {
    g.player(seat).hand.iter().map(|h| h.card().raw()).collect()
}

/// 先攻の手札の `card` のコスト（コスト変更を含む）。
pub(super) fn hand_cost(db: &CardDb, g: &Game, card: u32) -> u8 {
    hand_card(g, card).cost(db.get(CardId::new(card)))
}

/// 先攻の手札の `card` のスペルブーストの回数。
pub(super) fn spellboosts(g: &Game, card: u32) -> u8 {
    hand_card(g, card).state().spellboosts
}

/// Xを持つカードを、`times` 回スペルブーストして能力も `times` 回働いた状態にする。
pub(super) fn set_boosted(card: &mut ReserveCard, times: u8) {
    let state = card.state_mut();
    state.spellboosts = times;
    state.x_raised = times;
}

/// キーワード `keywords` を持ち、`entered_turn` に場に出たフォロワー。
pub(super) fn unit(
    id: u32,
    card: u32,
    atk: i32,
    life: i32,
    keywords: Keywords,
    entered_turn: u32,
) -> Unit {
    unit_with_tribes(
        id,
        card,
        atk,
        life,
        keywords,
        entered_turn,
        cardsim_core::Tribes::NONE,
    )
}

pub(super) fn unit_with_tribes(
    id: u32,
    card: u32,
    atk: i32,
    life: i32,
    keywords: Keywords,
    entered_turn: u32,
    tribes: cardsim_core::Tribes,
) -> Unit {
    common::make_unit_with_tribes(
        id,
        card,
        CardKind::Follower,
        atk,
        life,
        keywords,
        entered_turn,
        tribes,
    )
}

/// カードデータどおりのフォロワー。前のターンから場にいる。
pub(super) fn unit_from_db(db: &CardDb, id: u32, card: u32) -> Unit {
    let def = db.get(CardId::new(card));
    unit_with_tribes(id, card, def.atk, def.life, def.marks(), 0, def.tribes)
}

/// 印 `sigils` 個の(card:10031210)。
pub(super) fn earth_sigil_amulet(id: u32, sigils: u8) -> Unit {
    let mut u = common::make_unit_with_tribes(
        id,
        CAULDRON,
        CardKind::Amulet,
        0,
        0,
        Keywords::NONE,
        0,
        cardsim_core::Tribes::EARTH_SIGIL,
    );
    u.sigils = sigils;
    u
}

/// 場の `card` のユニット。
pub(super) fn board_unit(g: &Game, seat: Seat, card: u32) -> Option<&Unit> {
    g.player(seat)
        .board
        .iter()
        .find(|u| u.card == CardId::new(card))
}

/// `seat` にクレスト `card` をカウントダウン `countdown` で置く。
pub(super) fn push_crest(g: &mut Game, seat: Seat, card: u32, countdown: Option<u8>) {
    let p = common::player_mut(g, seat);
    let id = test_id(9000 + p.leader_area.crests.len() as u32);
    p.leader_area.crests.push(Crest {
        id,
        card: CardId::new(card),
        countdown,
        once_used: false,
        options_used: 0,
        seq_step: 0,
    });
}

/// `seat` のクレスト `card` のカウントダウン。
pub(super) fn crest_countdown(g: &Game, seat: Seat, card: u32) -> Option<u8> {
    g.player(seat)
        .leader_area
        .crests
        .iter()
        .find(|c| c.card == CardId::new(card))
        .unwrap_or_else(|| panic!("crest {card} is not held"))
        .countdown
}

/// 4回スペルブーストした(card:10032120) を(card:10711310) でデッキに戻して引き直す。
pub(super) fn return_blaze_to_deck(db: &CardDb) -> Game {
    let mut g = setup(db, &Setup::main(vec![MIND_SHIFT, BLAZE, WISDOM], 10));
    common::player_mut(&mut g, Seat::First).deck.clear();
    let blaze = hand_card_mut(&mut g, BLAZE);
    blaze.state_mut().spellboosts = 4;
    blaze.state_mut().cost = cardsim_core::Timed::settled(-4); // 4回ぶんのコスト-1

    step(&mut g, db, Action::Play { hand: 0 });
    step(&mut g, db, Action::Choose(Pick::Hand(0)));
    step(&mut g, db, Action::Choose(Pick::Hand(1)));
    g
}

/// スペルブーストの処理待ちの順番を確かめるための架空のカードを足したデータ。
pub(super) fn order_db() -> CardDb {
    let mut db = common::card_db();
    let follower = |id: u32, abilities: Vec<Ability>| CardDef {
        id: CardId::new(id),
        name: format!("order test follower {id}"),
        kind: CardKind::Follower,
        cost: 10,
        atk: 1,
        life: 1,
        abilities,
        ..Default::default()
    };
    db.insert(follower(
        TEN_COST_BOOSTED,
        vec![Ability::new(
            Trigger::spellboosted(),
            Effect::ModifyCost(EffectTarget::This, -1),
        )],
    ));
    db.insert(follower(TEN_COST_PLAIN, vec![]));
    db.insert(CardDef {
        id: CardId::new(READ_HAND_COSTS),
        name: "order test spell".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::Damage(
                EffectTarget::EnemyLeader,
                Value::when(Cond::HandSameCostAtLeast(2), 5, 1),
            ),
        )],
        ..Default::default()
    });
    db
}

/// 素材n枚でたどる順番の数（非空の組すべての順列 = Σ_{k=1..n} P(n,k)）。
pub(super) fn order_count(n: usize) -> usize {
    (1..=n).map(|k| (n - k + 1..=n).product::<usize>()).sum()
}

/// `items` の順列。
pub(super) fn permutations(items: &[usize]) -> Vec<Vec<usize>> {
    if items.is_empty() {
        return vec![Vec::new()];
    }
    let mut out = Vec::new();
    for (i, &first) in items.iter().enumerate() {
        let mut rest = items.to_vec();
        rest.remove(i);
        for tail in permutations(&rest) {
            out.push(std::iter::once(first).chain(tail).collect());
        }
    }
    out
}

/// 非空の組すべての順列を並べたもの。
pub(super) fn all_orders(candidates: &[usize]) -> Vec<Vec<usize>> {
    (1..1usize << candidates.len())
        .flat_map(|mask| {
            let subset: Vec<usize> = (0..candidates.len())
                .filter(|i| mask & (1 << i) != 0)
                .map(|i| candidates[i])
                .collect();
            permutations(&subset)
        })
        .collect()
}

/// `order` の順番で素材を選んだのと同じ `picked` を作り、確定した後の盤面を返す（合法かどうかは確かめない）。
pub(super) fn settle(db: &CardDb, hand: &[u32], fuser: usize, order: &[usize]) -> Game {
    let mut g = setup(db, &Setup::new(hand.to_vec(), 10));
    step(&mut g, db, Action::Fuse { hand: fuser });
    // 枠に直接書き込むと選択が記録されないので、先に封を解く。
    g.detach_with_seed(0);
    let ids: Vec<InstanceId> = order
        .iter()
        .map(|&i| g.player(Seat::First).hand[i].id)
        .collect();
    let slot = g
        .pending
        .as_mut()
        .expect("choosing")
        .slots
        .first_mut()
        .expect("a material slot");
    slot.picked = ids;
    step(&mut g, db, Action::Choose(Pick::Done));
    assert_eq!(g.phase, Phase::Main(Seat::First), "{order:?}");
    assert!(g.pending.is_none(), "{order:?}");
    g
}

/// 正規化した順番（手札の番号の小さい順）で、合法手だけで選ぶ。
pub(super) fn settle_normalized(db: &CardDb, hand: &[u32], fuser: usize, subset: &[usize]) -> Game {
    let mut g = setup(db, &Setup::new(hand.to_vec(), 10));
    step(&mut g, db, Action::Fuse { hand: fuser });
    // 乱数生成器の状態を `settle` とそろえる。
    g.detach_with_seed(0);
    for &i in subset {
        assert!(
            g.legal_actions(db).contains(&Action::Choose(Pick::Hand(i))),
            "{subset:?}: hand {i} is not legal"
        );
        step(&mut g, db, Action::Choose(Pick::Hand(i)));
    }
    if g.phase == Phase::Choosing(Seat::First) {
        assert!(
            g.legal_actions(db).contains(&Action::Choose(Pick::Done)),
            "{subset:?}: cannot finish choosing"
        );
        step(&mut g, db, Action::Choose(Pick::Done));
    }
    assert!(g.pending.is_none());
    g
}

/// 組ごとの確定後の盤面。
/// すべての順番（`picked` に直書き）と、正規化した順番（合法手）の両方でたどり、同じ組なら同じ盤面（`==` と `state_hash`）になることを確かめる。
pub(super) fn boards_by_subset(
    db: &CardDb,
    hand: &[u32],
    fuser: usize,
    candidates: &[usize],
) -> BTreeMap<Vec<usize>, Game> {
    let orders = all_orders(candidates);
    assert_eq!(
        orders.len(),
        order_count(candidates.len()),
        "all orders for {} materials",
        candidates.len()
    );
    let mut boards: BTreeMap<Vec<usize>, Game> = BTreeMap::new();
    let mut counts: BTreeMap<Vec<usize>, usize> = BTreeMap::new();
    for order in &orders {
        let settled = settle(db, hand, fuser, order);
        let mut key = order.clone();
        key.sort_unstable();
        match boards.get(&key) {
            Some(first) => {
                assert_eq!(&settled, first, "{order:?}: the board depends on the order");
                assert_eq!(settled.state_hash(), first.state_hash(), "{order:?}");
            }
            None => {
                boards.insert(key.clone(), settled);
            }
        }
        *counts.entry(key).or_default() += 1;
    }
    assert_eq!(boards.len(), (1usize << candidates.len()) - 1);
    for (key, n) in &counts {
        assert_eq!(
            *n,
            (1..=key.len()).product::<usize>(),
            "{key:?}: all orders of the subset"
        );
    }
    // 正規化した順番だけでも、すべての組について同じ盤面に届く。
    let mut reached = 0;
    for mask in 1..1usize << candidates.len() {
        let subset: Vec<usize> = (0..candidates.len())
            .filter(|i| mask & (1 << i) != 0)
            .map(|i| candidates[i])
            .collect();
        let g = settle_normalized(db, hand, fuser, &subset);
        let first = boards.get(&subset).expect("every subset is reached");
        assert_eq!(
            &g, first,
            "{subset:?}: the normalized order reaches the same board"
        );
        assert_eq!(g.state_hash(), first.state_hash(), "{subset:?}");
        reached += 1;
    }
    assert_eq!(reached, boards.len());
    boards
}
