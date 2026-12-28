//! [`Game`] の状態を固定長のニューラルネットワークの入力に写す観測の数値化。
//!
//! カードの特徴は [`CardDef`] と [`Effect`] の木構造から自動で作る。
//! 列挙の `match` は網羅的（ワイルドカードのケースなし）なので、`cardsim-core` に新しい型を足すと特徴を更新するまでこのクレートはコンパイルエラーになる。

#![no_std]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

use cardsim_core::effect::{Event, Target as EffectTarget};
use cardsim_core::{
    Action, Actor, AtTrigger, AttackTargetKind, CardDb, CardDef, CardId, CardKind, ChoiceFilter,
    Class, Cond, DeckBottom, Effect, Evolution, EvolutionKind, EvolutionMethod, Game, Gift,
    GrantReceiver, GrantShape, Keywords, LeaderMarks, Phase, Pick, Rewrite, Seat, SigilKind,
    SubjectKind, Target as ActionTarget, Tribes, Trigger, TurnSide, Unit, UnordMap, Until, Value,
    Watch, Zone,
    effect::MAX_MODES,
    state::{Activation, MAX_BOARD, MAX_HAND, Pending},
};

/// 観測の配置の版。欄の意味か、カードIDの添え字の対応が変わったら上げる。
///
/// `lost_last_words` は印刷された【ラストワード】の喪失、`lost_abilities` は印刷された能力すべての喪失を表す。
/// 相手のユニットも手札と場で付与されたテキストをすべて数値化する [rule:copy.steal-reveals]。
/// 能力の喪失は公開された分だけを相手の観測に出す。
/// `option_0_used`…`option_7_used` は働いた選択肢（`Unit::options_used`・`Crest::options_used`）で、働いた能力の表示として両者に見える [rule:visible.random-option]。
/// `seq_step` は `InTurn` で次に働く選択肢の番号。場のカードとクレストのどちらも両者に公開する。
/// 能力が働いた回数を両者が数えられ、その回数から次の番号が分かる。
pub const ENCODING_VERSION: u32 = 60;

/// 場の枠を見る立場。行動の可否と非公開の能力喪失は自分のユニットだけに出す。
#[derive(Clone, Copy)]
struct SlotView {
    can_attack_leader: bool,
    can_attack_follower: bool,
    can_engage: bool,
    own: bool,
}

impl SlotView {
    const OPPONENT: Self = Self {
        can_attack_leader: false,
        can_attack_follower: false,
        can_engage: false,
        own: false,
    };
}

/// カード定義ごとの静的特徴の数。
pub const CARD_FEATS: usize = 282;

const ZERO_CARD_FEATS: [f32; CARD_FEATS] = [0.0; CARD_FEATS];

/// キーワードの欄の名前。並びは `Keywords::ALL` と同じビットの順。
///
/// 場で現在持っているキーワードの欄と、カード自体の特徴の欄。
const KEYWORD_TABLE: [(Keywords, &str, &str); Keywords::COUNT] = [
    (Keywords::WARD, "kw_ward", "card_kw_ward"),
    (Keywords::STORM, "kw_storm", "card_kw_storm"),
    (Keywords::RUSH, "kw_rush", "card_kw_rush"),
    (Keywords::BANE, "kw_bane", "card_kw_bane"),
    (Keywords::DRAIN, "kw_drain", "card_kw_drain"),
    (Keywords::AMBUSH, "kw_ambush", "card_kw_ambush"),
    (Keywords::INTIMIDATE, "kw_intimidate", "card_kw_intimidate"),
    (Keywords::AURA, "kw_aura", "card_kw_aura"),
    (Keywords::BARRIER, "kw_barrier", "card_kw_barrier"),
    (
        Keywords::DOUBLE_ATTACK,
        "kw_double_attack",
        "card_kw_double_attack",
    ),
    (
        Keywords::CANNOT_ATTACK,
        "kw_cannot_attack",
        "card_kw_cannot_attack",
    ),
    (
        Keywords::INDESTRUCTIBLE,
        "kw_indestructible",
        "card_kw_indestructible",
    ),
    (
        Keywords::TRIPLE_ATTACK,
        "kw_triple_attack",
        "card_kw_triple_attack",
    ),
    (
        Keywords::IGNORE_WARD,
        "kw_ignore_ward",
        "card_kw_ignore_ward",
    ),
    (
        Keywords::BANISH_ON_LEAVE,
        "kw_banish_on_leave",
        "card_kw_banish_on_leave",
    ),
    (
        Keywords::DAMAGE_CAP_3,
        "kw_damage_cap_3",
        "card_kw_damage_cap_3",
    ),
    // 相手の選択を狭める（(card:90074120)）。行動のマスクに出るので、このビットは `Agent` の入力にも対象選択の制限を含める。
    (
        Keywords::CHOICE_LOCK,
        "kw_choice_lock",
        "card_kw_choice_lock",
    ),
    (
        Keywords::CANNOT_ATTACK_WITHOUT_OVERFLOW,
        "kw_cannot_attack_without_overflow",
        "card_kw_cannot_attack_without_overflow",
    ),
];

/// 自分のターンの終わりに切れるキーワードの欄の名前。並びは [`KEYWORD_TABLE`] と同じ。
const OWN_TURN_END_KEYWORD_NAMES: [&str; Keywords::COUNT] = [
    "kw_until_own_turn_end_ward",
    "kw_until_own_turn_end_storm",
    "kw_until_own_turn_end_rush",
    "kw_until_own_turn_end_bane",
    "kw_until_own_turn_end_drain",
    "kw_until_own_turn_end_ambush",
    "kw_until_own_turn_end_intimidate",
    "kw_until_own_turn_end_aura",
    "kw_until_own_turn_end_barrier",
    "kw_until_own_turn_end_double_attack",
    "kw_until_own_turn_end_cannot_attack",
    "kw_until_own_turn_end_indestructible",
    "kw_until_own_turn_end_triple_attack",
    "kw_until_own_turn_end_ignore_ward",
    "kw_until_own_turn_end_banish_on_leave",
    "kw_until_own_turn_end_damage_cap_3",
    "kw_until_own_turn_end_choice_lock",
    "kw_until_own_turn_end_cannot_attack_without_overflow",
];

/// 相手のターンの終わりに切れるキーワードの欄の名前。並びは [`KEYWORD_TABLE`] と同じ。
const OPPONENT_TURN_END_KEYWORD_NAMES: [&str; Keywords::COUNT] = [
    "kw_until_opponent_turn_end_ward",
    "kw_until_opponent_turn_end_storm",
    "kw_until_opponent_turn_end_rush",
    "kw_until_opponent_turn_end_bane",
    "kw_until_opponent_turn_end_drain",
    "kw_until_opponent_turn_end_ambush",
    "kw_until_opponent_turn_end_intimidate",
    "kw_until_opponent_turn_end_aura",
    "kw_until_opponent_turn_end_barrier",
    "kw_until_opponent_turn_end_double_attack",
    "kw_until_opponent_turn_end_cannot_attack",
    "kw_until_opponent_turn_end_indestructible",
    "kw_until_opponent_turn_end_triple_attack",
    "kw_until_opponent_turn_end_ignore_ward",
    "kw_until_opponent_turn_end_banish_on_leave",
    "kw_until_opponent_turn_end_damage_cap_3",
    "kw_until_opponent_turn_end_choice_lock",
    "kw_until_opponent_turn_end_cannot_attack_without_overflow",
];

const MY_BOARD_SLOT_NAMES: [&str; MAX_BOARD] = [
    "my_board_0",
    "my_board_1",
    "my_board_2",
    "my_board_3",
    "my_board_4",
];

const OPP_BOARD_SLOT_NAMES: [&str; MAX_BOARD] = [
    "opp_board_0",
    "opp_board_1",
    "opp_board_2",
    "opp_board_3",
    "opp_board_4",
];

const MY_HAND_SLOT_NAMES: [&str; MAX_HAND] = [
    "my_hand_0",
    "my_hand_1",
    "my_hand_2",
    "my_hand_3",
    "my_hand_4",
    "my_hand_5",
    "my_hand_6",
    "my_hand_7",
    "my_hand_8",
];

/// プレイヤーごとに数えるクレストの枠。リーダーエリアは最大5枠で【信仰】と共有するので、クレストはすべて見える [rule:crest.shared-slots]。
pub const MAX_CRESTS: usize = 5;

const CREST_SLOT_NAMES: [&str; 2 * MAX_CRESTS] = [
    "my_crest_0",
    "my_crest_1",
    "my_crest_2",
    "my_crest_3",
    "my_crest_4",
    "opp_crest_0",
    "opp_crest_1",
    "opp_crest_2",
    "opp_crest_3",
    "opp_crest_4",
];

/// プレイヤーごとに数える【信仰】の枠。リーダーエリアの5枠をクレストと共有する [rule:crest.shared-slots]。
pub const MAX_FAITHS: usize = 5;

const FAITH_SLOT_NAMES: [&str; 2 * MAX_FAITHS] = [
    "my_faith_0",
    "my_faith_1",
    "my_faith_2",
    "my_faith_3",
    "my_faith_4",
    "opp_faith_0",
    "opp_faith_1",
    "opp_faith_2",
    "opp_faith_3",
    "opp_faith_4",
];

/// `CardId` から密な添え字への対応。添え字0はカード無し・パディング用。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vocab {
    ids: Vec<CardId>,
    to_idx: UnordMap<CardId, u32>,
}

impl Vocab {
    /// `db` の全カードIDに、昇順で `1..=len` の密な添え字を割り当てる。
    pub fn new(db: &CardDb) -> Self {
        let mut ids: Vec<CardId> = db.iter().map(|def| def.id).collect();
        ids.sort_unstable();
        let to_idx = ids
            .iter()
            .enumerate()
            .map(|(i, &id)| (id, (i + 1) as u32))
            .collect();
        Self { ids, to_idx }
    }

    /// カードIDの密な添え字。知らないカードIDなら `0`。
    pub fn index(&self, id: CardId) -> u32 {
        self.to_idx.get(&id).copied().unwrap_or(0)
    }

    /// 昇順のカードID。`ids()[k]` の添え字は `k + 1`。
    pub fn ids(&self) -> &[CardId] {
        &self.ids
    }
}

/// 観測ベクトルの長さ・区間・各欄の名前を定める配置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spec {
    pub float_len: usize,
    pub card_slots: usize,
    pub segments: Vec<Segment>,
    pub card_slot_names: Vec<String>,
}

/// 観測ベクトル内の名前付き連続区間。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub name: String,
    pub offset: usize,
    pub len: usize,
    /// 要素ごとの欄の名前（`my_board` のような繰り返しの区間では1枠分の名前）。
    pub fields: Vec<String>,
}

/// カードの静的特徴のキャッシュと観測ベクトルのエンコーダー。
#[derive(Clone, Debug)]
pub struct Encoder {
    vocab: Vocab,
    card_feats: UnordMap<CardId, [f32; CARD_FEATS]>,
    spec: Spec,
}

impl Encoder {
    /// `db` の全カードの静的特徴をあらかじめ計算し、配置 [`Spec`] を作る。
    pub fn new(db: &CardDb) -> Self {
        let vocab = Vocab::new(db);
        let mut card_feats = UnordMap::with_capacity(db.len());
        for def in db.iter() {
            card_feats.insert(def.id, compute_card_features(db, def));
        }

        let mut dummy_db = CardDb::new();
        dummy_db.insert(CardDef {
            id: CardId::new(1),
            ..Default::default()
        });
        let dummy_decks = [vec![CardId::new(1); 4], vec![CardId::new(1); 4]];
        let dummy_game =
            Game::new(&dummy_db, dummy_decks, 0).expect("dummy game setup is always valid");

        let mut enc = Self {
            vocab,
            card_feats,
            spec: Spec {
                float_len: 0,
                card_slots: 0,
                segments: Vec::new(),
                card_slot_names: Vec::new(),
            },
        };

        let mut builder = SpecBuilder::default();
        enc.encode_with_sink(&dummy_db, &dummy_game, Seat::First, &mut builder);
        enc.spec = builder.finish();
        enc
    }

    pub fn spec(&self) -> &Spec {
        &self.spec
    }

    pub fn vocab(&self) -> &Vocab {
        &self.vocab
    }

    /// カード `id` の静的特徴のスライス（長さ `CARD_FEATS`）。
    /// 未知のカードIDなら全要素が0のスライス。
    pub fn card_features(&self, id: CardId) -> &[f32] {
        self.card_feats
            .get(&id)
            .map(<[f32; CARD_FEATS]>::as_slice)
            .unwrap_or(&ZERO_CARD_FEATS)
    }

    fn card_features_array(&self, id: CardId) -> &[f32; CARD_FEATS] {
        self.card_feats.get(&id).unwrap_or(&ZERO_CARD_FEATS)
    }

    /// `viewer` の視点の観測を出力先に書き込む。
    ///
    /// `floats.len() != self.spec.float_len` または `cards.len() != self.spec.card_slots` ならパニックする。
    pub fn encode_into(
        &self,
        db: &CardDb,
        game: &Game,
        viewer: Seat,
        floats: &mut [f32],
        cards: &mut [i32],
    ) {
        assert_eq!(
            floats.len(),
            self.spec.float_len,
            "floats slice len {} != spec.float_len {}",
            floats.len(),
            self.spec.float_len
        );
        assert_eq!(
            cards.len(),
            self.spec.card_slots,
            "cards slice len {} != spec.card_slots {}",
            cards.len(),
            self.spec.card_slots
        );
        let mut sink = SliceSink {
            floats,
            cards,
            float_pos: 0,
            card_pos: 0,
        };
        self.encode_with_sink(db, game, viewer, &mut sink);
        debug_assert_eq!(sink.float_pos, self.spec.float_len);
        debug_assert_eq!(sink.card_pos, self.spec.card_slots);
    }

    fn encode_with_sink<S: Sink>(&self, db: &CardDb, game: &Game, viewer: Seat, sink: &mut S) {
        // 選んでいる席の相手には、成立の前の見え方で出す [rule:fusion.target-while-choosing] [rule:choose.pending-hidden]。
        let view;
        let game = if matches!(game.phase, Phase::Choosing(seat) if seat != viewer) {
            view = game.as_seen_by_opponent_during_choosing();
            &view
        } else {
            game
        };
        let viewer_to_move = game.deciding_seat() == Some(viewer);
        let phase_oh = match game.phase {
            Phase::Mulligan(_) => [1.0, 0.0, 0.0, 0.0],
            Phase::Main(_) => [0.0, 1.0, 0.0, 0.0],
            Phase::Choosing(_) => [0.0, 0.0, 1.0, 0.0],
            Phase::Over(_) => [0.0, 0.0, 0.0, 1.0],
        };

        // 1. 全体
        sink.begin_segment("global");
        sink.begin_elem(0);
        sink.push("turn", game.turn as f32 / 30.0);
        sink.push(
            "viewer_is_first",
            bool_f32(match viewer {
                Seat::First => true,
                Seat::Second => false,
            }),
        );
        sink.push("viewer_to_move", bool_f32(viewer_to_move));
        sink.push("phase_mulligan", phase_oh[0]);
        sink.push("phase_main", phase_oh[1]);
        sink.push("phase_choosing", phase_oh[2]);
        sink.push("phase_over", phase_oh[3]);

        let mut choosing_filter_oh = [0.0f32; CHOICE_FILTERS];
        let mut choosing_remaining = 0.0f32;
        if matches!(game.phase, Phase::Choosing(_))
            && let Some(pending) = &game.pending
            && let Some(slot) = pending.slots.iter().find(|s| !s.is_full())
        {
            choosing_filter_oh[choice_filter_index(slot.filter)] = 1.0;
            choosing_remaining = (slot.count
                - slot.picked.len()
                - usize::from(slot.picked_leader)
                - slot.modes.len()) as f32
                / 3.0;
        }
        sink.push("choosing_enemy_follower", choosing_filter_oh[0]);
        sink.push("choosing_other_ally_follower", choosing_filter_oh[1]);
        sink.push("choosing_ally_hand", choosing_filter_oh[2]);
        sink.push("choosing_ally_follower", choosing_filter_oh[3]);
        sink.push("choosing_mode", choosing_filter_oh[4]);
        sink.push("choosing_enemy_follower_or_leader", choosing_filter_oh[5]);
        sink.push("choosing_board_card", choosing_filter_oh[6]);
        sink.push("choosing_remaining", choosing_remaining);
        sink.end_segment();

        // 2. 自分
        let me = game.player(viewer);
        sink.begin_segment("me");
        sink.begin_elem(0);
        encode_player(me, viewer, me.extra_pp_armed, sink);
        sink.end_segment();

        // 3. 相手
        let opp = game.player(viewer.other());
        sink.begin_segment("opp");
        sink.begin_elem(0);
        // 有効化は消費が確定するまで相手に見えない [rule:extra-pp.arm-hidden]。
        encode_player(opp, viewer, false, sink);
        sink.end_segment();

        // 合法手の要約。viewer の手番のときだけ計算し、相手の手札は参照しない。
        let legal = if viewer_to_move {
            LegalSummary::from_game(db, game)
        } else {
            LegalSummary::default()
        };

        // 4. 行動
        sink.begin_segment("actions");
        sink.begin_elem(0);
        sink.push("any_play", bool_f32(legal.any_play));
        sink.push("any_attack", bool_f32(legal.any_attack));
        sink.push("any_evolve", bool_f32(legal.any_evolve));
        sink.push("any_super_evolve", bool_f32(legal.any_super_evolve));
        sink.push("can_arm_extra_pp", bool_f32(legal.can_arm_extra_pp));
        sink.end_segment();

        // 5. 自分の場（5枠）
        sink.begin_segment("my_board");
        for (i, &slot_name) in MY_BOARD_SLOT_NAMES.iter().enumerate() {
            sink.begin_elem(i);
            let unit = me.board.get(i);
            let can_leader = legal.can_attack_leader[i];
            let can_follower = legal.can_attack_follower[i];
            let can_engage = legal.can_engage[i];
            self.encode_board_slot(
                db,
                game.turn,
                viewer,
                unit,
                SlotView {
                    can_attack_leader: can_leader,
                    can_attack_follower: can_follower,
                    can_engage,
                    own: true,
                },
                slot_name,
                sink,
            );
        }
        sink.end_segment();

        // 6. 相手の場（5枠）
        sink.begin_segment("opp_board");
        for (i, &slot_name) in OPP_BOARD_SLOT_NAMES.iter().enumerate() {
            sink.begin_elem(i);
            let unit = opp.board.get(i);
            self.encode_board_slot(
                db,
                game.turn,
                viewer,
                unit,
                SlotView::OPPONENT,
                slot_name,
                sink,
            );
        }
        sink.end_segment();

        // 7. 自分の手札（9枠）
        sink.begin_segment("my_hand");
        for (i, &slot_name) in MY_HAND_SLOT_NAMES.iter().enumerate() {
            sink.begin_elem(i);
            if let Some(hc) = me.hand.get(i) {
                let (cost, raw_cost) = if db.contains(hc.card()) {
                    // 手札でのコスト変更を含む現在のコスト。生の値は負を残す（表示と支払いは0として扱う） [rule:cost.negative]。
                    let def = db.get(hc.card());
                    (
                        f32::from(hc.cost(def)) / 10.0,
                        hc.raw_cost(def) as f32 / 10.0,
                    )
                } else {
                    (0.0, 0.0)
                };
                sink.push("present", 1.0);
                sink.push("cost", cost);
                sink.push("raw_cost", raw_cost);
                sink.push(
                    "cost_until_own_turn_end",
                    hc.state().cost.until(viewer) as f32 / 10.0,
                );
                sink.push(
                    "cost_until_opponent_turn_end",
                    hc.state().cost.until(viewer.other()) as f32 / 10.0,
                );
                sink.push("atk_mod", hc.atk_mod_total() as f32 / 10.0);
                sink.push("life_mod", hc.life_mod_total() as f32 / 10.0);
                sink.push(
                    "gauge",
                    (me.turns_taken + u32::from(hc.state().evolutions_seen)) as f32 / 15.0,
                );
                // スペルブーストの回数は相手に見えないので、自分側の手札の欄にだけ出す [rule:spellboost.count-hidden]。
                sink.push("spellboosts", f32::from(hc.state().spellboosts) / 10.0);
                sink.push("playable", bool_f32(legal.playable_hand[i]));
                sink.push("choosable", bool_f32(legal.choosable_hand[i]));
                sink.push("can_fuse", bool_f32(legal.can_fuse[i]));
                sink.push("fused_kinds", hc.fused_kinds() as f32 / 3.0);
                sink.push_card_feats(self.card_features_array(hc.card()));
                sink.push_card(slot_name, self.vocab.index(hc.card()) as i32);
            } else {
                sink.push("present", 0.0);
                sink.push("cost", 0.0);
                sink.push("raw_cost", 0.0);
                sink.push("cost_until_own_turn_end", 0.0);
                sink.push("cost_until_opponent_turn_end", 0.0);
                sink.push("atk_mod", 0.0);
                sink.push("life_mod", 0.0);
                sink.push("gauge", 0.0);
                sink.push("spellboosts", 0.0);
                sink.push("playable", 0.0);
                sink.push("choosable", 0.0);
                sink.push("can_fuse", 0.0);
                sink.push("fused_kinds", 0.0);
                sink.push_card_feats(&ZERO_CARD_FEATS);
                sink.push_card(slot_name, 0);
            }
        }
        sink.end_segment();

        // 8. 保留中：対象や【モード】を選んでいる間の、プレイ中・進化中のカード。
        // 選んでいる間は行動が決まっていないので、相手には何も出さない [rule:fusion.target-while-choosing] [rule:choose.pending-hidden]。
        // 内側の `None` は「保留中だが、カードが場から見つからない」。
        sink.begin_segment("pending");
        sink.begin_elem(0);
        let mine = game.active() == Some(viewer);
        let pending = game
            .pending
            .as_ref()
            .filter(|_| mine)
            .map(|p| match &p.activation {
                // 【アクセラレート】・【結晶】の形でプレイされたカードは、その形で表れる。
                Activation::Play {
                    card,
                    enhance,
                    played_as,
                } => Some((
                    played_as.unwrap_or(card.card()),
                    true,
                    false,
                    *enhance,
                    mode_picked(p),
                )),
                // 手札のカードへの【融合】。
                Activation::Fuse { card } => game
                    .player(viewer)
                    .hand
                    .iter()
                    .find(|h| h.id == *card)
                    .map(|h| (h.card(), false, false, 0, mode_picked(p))),
                Activation::Engage { unit } => game.find_unit(*unit).map(|(s, i)| {
                    (
                        game.player(s).board[i].card,
                        false,
                        false,
                        0,
                        mode_picked(p),
                    )
                }),
                Activation::Evolve { unit, super_evolve } => game.find_unit(*unit).map(|(s, i)| {
                    (
                        game.player(s).board[i].card,
                        false,
                        *super_evolve,
                        0,
                        mode_picked(p),
                    )
                }),
            });
        match pending {
            Some(Some((card, is_play, super_evolve, enhance, modes))) => {
                sink.push("present", 1.0);
                sink.push("is_play", bool_f32(is_play));
                sink.push("is_super_evolve", bool_f32(super_evolve));
                sink.push("enhance", f32::from(enhance) / 10.0);
                for (m, name) in MODE_PICKED_NAMES.iter().enumerate() {
                    sink.push(name, bool_f32(modes[m]));
                }
                sink.push_card_feats(self.card_features_array(card));
                sink.push_card("pending_card", self.vocab.index(card) as i32);
            }
            Some(None) => {
                // 保留中であることは公開だが、カードは viewer に見えない。
                sink.push("present", 1.0);
                sink.push("is_play", 0.0);
                sink.push("is_super_evolve", 0.0);
                sink.push("enhance", 0.0);
                for name in MODE_PICKED_NAMES {
                    sink.push(name, 0.0);
                }
                sink.push_card_feats(&ZERO_CARD_FEATS);
                sink.push_card("pending_card", 0);
            }
            None => {
                sink.push("present", 0.0);
                sink.push("is_play", 0.0);
                sink.push("is_super_evolve", 0.0);
                sink.push("enhance", 0.0);
                for name in MODE_PICKED_NAMES {
                    sink.push(name, 0.0);
                }
                sink.push_card_feats(&ZERO_CARD_FEATS);
                sink.push_card("pending_card", 0);
            }
        }
        sink.end_segment();

        // 9. クレスト：viewer の分を先に、次に相手の分（両方に公開）。
        sink.begin_segment("crests");
        for (i, &slot_name) in CREST_SLOT_NAMES.iter().enumerate() {
            sink.begin_elem(i);
            let side = if i < MAX_CRESTS { me } else { opp };
            match side.leader_area.crests.get(i % MAX_CRESTS) {
                Some(c) => {
                    sink.push("present", 1.0);
                    sink.push("countdown", f32::from(c.countdown.unwrap_or(0)) / 10.0);
                    sink.push("once_used", bool_f32(c.once_used));
                    sink.push("seq_step", f32::from(c.seq_step) / 3.0);
                    // 働いた選択肢は、働いた能力の表示として両者に見える [rule:visible.random-option]。
                    for (i, name) in OPTION_USED_NAMES.iter().enumerate() {
                        sink.push(name, bool_f32(c.options_used & (1u8 << i) != 0));
                    }
                    sink.push_card_feats(self.card_features_array(c.card));
                    sink.push_card(slot_name, self.vocab.index(c.card) as i32);
                }
                None => {
                    sink.push("present", 0.0);
                    sink.push("countdown", 0.0);
                    sink.push("once_used", 0.0);
                    sink.push("seq_step", 0.0);
                    for &name in &OPTION_USED_NAMES {
                        sink.push(name, 0.0);
                    }
                    sink.push_card_feats(&ZERO_CARD_FEATS);
                    sink.push_card(slot_name, 0);
                }
            }
        }
        sink.end_segment();

        // 10. 信仰：viewer の分を先に、次に相手の分（両方に公開）。
        sink.begin_segment("faiths");
        for (i, &slot_name) in FAITH_SLOT_NAMES.iter().enumerate() {
            sink.begin_elem(i);
            let side = if i < MAX_FAITHS { me } else { opp };
            match side.leader_area.faiths.get(i % MAX_FAITHS) {
                Some(f) => {
                    sink.push("present", 1.0);
                    sink.push("value", f.value as f32 / 10.0);
                    // 表現の大きさを正確さと引き換える：得た能力の種類まで出すと枠ごとに可変長の特徴が要るので、数だけを出す。
                    sink.push("granted", f.granted.len() as f32 / 10.0);
                    sink.push_card_feats(self.card_features_array(f.source));
                    sink.push_card(slot_name, self.vocab.index(f.source) as i32);
                }
                None => {
                    sink.push("present", 0.0);
                    sink.push("value", 0.0);
                    sink.push("granted", 0.0);
                    sink.push_card_feats(&ZERO_CARD_FEATS);
                    sink.push_card(slot_name, 0);
                }
            }
        }
        sink.end_segment();
    }

    fn encode_board_slot<S: Sink>(
        &self,
        db: &CardDb,
        game_turn: u32,
        viewer: Seat,
        unit: Option<&Unit>,
        SlotView {
            can_attack_leader,
            can_attack_follower,
            can_engage,
            own,
        }: SlotView,
        slot_name: &'static str,
        sink: &mut S,
    ) {
        if let Some(u) = unit {
            sink.push("present", 1.0);
            sink.push("atk", u.atk.max(0) as f32 / 10.0);
            sink.push(
                "atk_until_own_turn_end",
                u.atk_parts.until(viewer) as f32 / 10.0,
            );
            sink.push(
                "atk_until_opponent_turn_end",
                u.atk_parts.until(viewer.other()) as f32 / 10.0,
            );
            sink.push("life", u.life as f32 / 10.0);
            sink.push("max_life", u.max_life as f32 / 10.0);
            for &(kw, field_name, _) in &KEYWORD_TABLE {
                sink.push(field_name, bool_f32(u.keywords.contains(kw)));
            }
            let (evo_none, evo_evolved, evo_super) = match u.evolution {
                Evolution::None => (1.0, 0.0, 0.0),
                Evolution::Evolved => (0.0, 1.0, 0.0),
                Evolution::SuperEvolved => (0.0, 0.0, 1.0),
            };
            sink.push("evo_none", evo_none);
            sink.push("evo_evolved", evo_evolved);
            sink.push("evo_super_evolved", evo_super);
            sink.push("out_of_attacks", bool_f32(u.out_of_attacks()));
            sink.push("entered_this_turn", bool_f32(u.entered_turn == game_turn));
            sink.push("can_attack_leader", bool_f32(can_attack_leader));
            sink.push("can_attack_follower", bool_f32(can_attack_follower));
            sink.push("is_follower", bool_f32(u.is_follower()));
            sink.push("countdown", f32::from(u.countdown.unwrap_or(0)) / 10.0);
            // 印の数はカードの右下に出る公開情報 [rule:sigil.enter]。
            sink.push("sigils", f32::from(u.sigils) / 10.0);
            // 印の種類も、場のカードを見れば分かる公開情報。土の印はタイプ8、証拠は21。
            let sigil_kind = db.get(u.card).sigil_kind();
            sink.push(
                "sigil_earth",
                bool_f32(sigil_kind == Some(SigilKind::EarthSigil)),
            );
            sink.push("sigil_clue", bool_f32(sigil_kind == Some(SigilKind::Clue)));
            // 印刷されていないタイプを持つか [rule:grant.tribe]。
            sink.push("added_tribes", bool_f32(u.tribes != db.get(u.card).tribes));
            sink.push("can_engage", bool_f32(can_engage));
            sink.push("seq_step", f32::from(u.seq_step) / 3.0);
            // 働いた選択肢は、働いた能力の表示として両者に見える [rule:visible.random-option]。
            for (i, name) in OPTION_USED_NAMES.iter().enumerate() {
                sink.push(name, bool_f32(u.options_used & (1u8 << i) != 0));
            }
            // ユニットに与えられたテキストと、それが働く時期。
            let (granted_count, granted_flags) = granted_texts(db, &u.granted);
            sink.push("granted_texts", granted_count);
            for (name, flag) in GRANTED_TEXT_NAMES.iter().zip(granted_flags) {
                sink.push(name, bool_f32(flag));
            }
            let (lost_last_words, lost_abilities) = if own {
                (u.lost_last_words(db), u.lost_all_abilities(db))
            } else {
                (
                    u.lost_last_words_on_board(db),
                    u.lost_all_abilities_on_board(db),
                )
            };
            sink.push("lost_last_words", bool_f32(lost_last_words));
            sink.push("lost_abilities", bool_f32(lost_abilities));
            // 観測者から見て自分のターン終了時に切れる分、相手のターン終了時に切れる分の順。
            for (i, &(kw, _, _)) in KEYWORD_TABLE.iter().enumerate() {
                sink.push(
                    OWN_TURN_END_KEYWORD_NAMES[i],
                    bool_f32(u.keyword_parts.until(viewer).contains(kw)),
                );
            }
            for (i, &(kw, _, _)) in KEYWORD_TABLE.iter().enumerate() {
                sink.push(
                    OPPONENT_TURN_END_KEYWORD_NAMES[i],
                    bool_f32(u.keyword_parts.until(viewer.other()).contains(kw)),
                );
            }
            sink.push_card_feats(self.card_features_array(u.card));
            sink.push_card(slot_name, self.vocab.index(u.card) as i32);
        } else {
            sink.push("present", 0.0);
            sink.push("atk", 0.0);
            sink.push("atk_until_own_turn_end", 0.0);
            sink.push("atk_until_opponent_turn_end", 0.0);
            sink.push("life", 0.0);
            sink.push("max_life", 0.0);
            for &(_, field_name, _) in &KEYWORD_TABLE {
                sink.push(field_name, 0.0);
            }
            sink.push("evo_none", 0.0);
            sink.push("evo_evolved", 0.0);
            sink.push("evo_super_evolved", 0.0);
            sink.push("out_of_attacks", 0.0);
            sink.push("entered_this_turn", 0.0);
            sink.push("can_attack_leader", 0.0);
            sink.push("can_attack_follower", 0.0);
            sink.push("is_follower", 0.0);
            sink.push("countdown", 0.0);
            sink.push("sigils", 0.0);
            sink.push("sigil_earth", 0.0);
            sink.push("sigil_clue", 0.0);
            sink.push("added_tribes", 0.0);
            sink.push("can_engage", 0.0);
            sink.push("seq_step", 0.0);
            for &name in &OPTION_USED_NAMES {
                sink.push(name, 0.0);
            }
            sink.push("granted_texts", 0.0);
            for &name in &GRANTED_TEXT_NAMES {
                sink.push(name, 0.0);
            }
            sink.push("lost_last_words", 0.0);
            sink.push("lost_abilities", 0.0);
            for &name in &OWN_TURN_END_KEYWORD_NAMES {
                sink.push(name, 0.0);
            }
            for &name in &OPPONENT_TURN_END_KEYWORD_NAMES {
                sink.push(name, 0.0);
            }
            sink.push_card_feats(&ZERO_CARD_FEATS);
            sink.push_card(slot_name, 0);
        }
    }
}

/// 場で働く付与テキストの誘発条件を表すフラグ名。`granted_texts` の出力順。
const GRANTED_TEXT_FEATS: usize = 9;
const GRANTED_TEXT_NAMES: [&str; GRANTED_TEXT_FEATS] = [
    "granted_event_destroyed",
    "granted_event_turn_end",
    "granted_actor_this",
    "granted_actor_nobody",
    "granted_zone_field",
    "granted_turn_end_own",
    "granted_turn_end_opponent",
    "granted_turn_end_either",
    "granted_other",
];

const MODE_PICKED_NAMES: [&str; MAX_MODES] = [
    "mode_0_picked",
    "mode_1_picked",
    "mode_2_picked",
    "mode_3_picked",
];

/// 働いた選択肢の欄の名前。`Unit::options_used`・`Crest::options_used` は選択肢ごとのビット（最大8つ）。
const OPTION_USED_NAMES: [&str; 8] = [
    "option_0_used",
    "option_1_used",
    "option_2_used",
    "option_3_used",
    "option_4_used",
    "option_5_used",
    "option_6_used",
    "option_7_used",
];

/// 保留中の行動で、どの【モード】の選択肢がすでに選ばれたか。
fn mode_picked(p: &Pending) -> [bool; MAX_MODES] {
    let mut out = [false; MAX_MODES];
    for m in p.slots.iter().flat_map(|s| &s.modes) {
        if let Some(b) = out.get_mut(usize::from(*m)) {
            *b = true;
        }
    }
    out
}

fn encode_player<S: Sink>(
    p: &cardsim_core::Player,
    viewer: Seat,
    extra_pp_armed: bool,
    sink: &mut S,
) {
    // デッキ・手札・墓場・消滅・場については、公開されている枚数だけを読む。
    sink.push("life", p.life as f32 / 20.0);
    sink.push("max_life", p.max_life as f32 / 20.0);
    sink.push("pp", f32::from(p.pp) / 10.0);
    sink.push("max_pp", f32::from(p.max_pp) / 10.0);
    sink.push("ep", f32::from(p.ep) / 2.0);
    sink.push("sep", f32::from(p.sep) / 2.0);
    sink.push("extra_pp", bool_f32(p.extra_pp));
    sink.push("extra_pp_armed", bool_f32(extra_pp_armed));
    sink.push("evolved_this_turn", bool_f32(p.evolved_this_turn));
    sink.push(
        "attacked_leader_this_turn",
        bool_f32(p.tally.attacked_leader_this_turn),
    );
    sink.push(
        "attacked_leader_last_turn",
        bool_f32(p.tally.attacked_leader_last_turn),
    );
    sink.push(
        "leader_damaged_this_turn",
        bool_f32(p.tally.leader_damaged_this_turn),
    );
    sink.push("deck", p.deck.len() as f32 / 40.0);
    sink.push("hand", p.hand.len() as f32 / 9.0);
    sink.push("cemetery", p.cemetery as f32 / 40.0);
    sink.push("banished", p.banished.len() as f32 / 40.0);
    sink.push("board", p.board.len() as f32 / 5.0);
    sink.push("turns_taken", p.turns_taken as f32 / 10.0);
    // 公開情報：デッキ全体のコストを半分にする効果をプレイした回数。
    sink.push("deck_cost_halvings", f32::from(p.deck_cost_halvings));
    sink.push(
        "followers_entered",
        f32::from(p.tally.followers_entered) / 20.0,
    );
    // 公開情報：ゲームが【コンボ】の数を表示する。
    sink.push("combo", f32::from(p.combo) / 5.0);
    // 公開情報：このターンに【アクト】したアミュレットがあるか、その中に証拠のアミュレットがあるか。
    sink.push(
        "engaged_amulet_this_turn",
        bool_f32(p.tally.engaged_amulets_this_turn.is_some()),
    );
    sink.push(
        "engaged_clue_this_turn",
        bool_f32(
            p.tally
                .engaged_amulets_this_turn
                .is_some_and(|tribes| tribes.matches(Tribes::CLUE)),
        ),
    );
    // 公開情報：アーティファクトが場に出たのを両プレイヤーが見た。
    sink.push(
        "artifact_kinds",
        p.tally.artifacts_entered.len() as f32 / 5.0,
    );
    // ダメージ無効は現在の値に加え、観測者とその相手のターン終了時に切れる分をそれぞれ出す。
    let marks = p.leader_marks.current(LeaderMarks::NONE);
    sink.push(
        "leader_damage_cap_0",
        bool_f32(marks.contains(LeaderMarks::DAMAGE_CAP_0)),
    );
    sink.push(
        "leader_damage_cap_0_until_own_turn_end",
        bool_f32(
            p.leader_marks
                .until(viewer)
                .contains(LeaderMarks::DAMAGE_CAP_0),
        ),
    );
    sink.push(
        "leader_damage_cap_0_until_opponent_turn_end",
        bool_f32(
            p.leader_marks
                .until(viewer.other())
                .contains(LeaderMarks::DAMAGE_CAP_0),
        ),
    );
    sink.push(
        "leader_damage_taken_bonus",
        f32::from(p.leader_damage_taken_bonus) / 3.0,
    );
    // リーダーが【バリア】を持つ（(card:10362210)）。公開情報で、フォロワーの【バリア】と同じ。
    sink.push(
        "leader_barrier",
        bool_f32(marks.contains(LeaderMarks::BARRIER)),
    );
    // デッキの下が勝利のカードかどうかは公開情報 [rule:zones.deck-out]。
    sink.push(
        "deck_bottom_victory",
        bool_f32(p.deck_bottom == DeckBottom::Victory),
    );
}

#[derive(Default)]
struct LegalSummary {
    any_play: bool,
    any_attack: bool,
    any_evolve: bool,
    any_super_evolve: bool,
    can_arm_extra_pp: bool,
    can_attack_leader: [bool; MAX_BOARD],
    can_attack_follower: [bool; MAX_BOARD],
    playable_hand: [bool; MAX_HAND],
    can_engage: [bool; MAX_BOARD],
    choosable_hand: [bool; MAX_HAND],
    can_fuse: [bool; MAX_HAND],
}

impl LegalSummary {
    fn from_game(db: &CardDb, game: &Game) -> Self {
        let mut s = Self::default();
        for action in game.legal_actions(db) {
            match action {
                Action::Mulligan { .. } | Action::EndTurn => {}
                Action::Play { hand } => {
                    s.any_play = true;
                    if hand < MAX_HAND {
                        s.playable_hand[hand] = true;
                    }
                }
                Action::Attack { attacker, target } => {
                    s.any_attack = true;
                    if attacker < MAX_BOARD {
                        match target {
                            ActionTarget::Leader => s.can_attack_leader[attacker] = true,
                            ActionTarget::Follower(_) => s.can_attack_follower[attacker] = true,
                        }
                    }
                }
                Action::Engage { unit } => {
                    if unit < MAX_BOARD {
                        s.can_engage[unit] = true;
                    }
                }
                Action::Fuse { hand } => {
                    if hand < MAX_HAND {
                        s.can_fuse[hand] = true;
                    }
                }
                Action::Evolve { .. } => {
                    s.any_evolve = true;
                }
                Action::SuperEvolve { .. } => {
                    s.any_super_evolve = true;
                }
                Action::ArmExtraPp => {
                    s.can_arm_extra_pp = true;
                }
                Action::Choose(pick) => match pick {
                    Pick::Enemy(_)
                    | Pick::EnemyLeader
                    | Pick::Ally(_)
                    | Pick::Mode(_)
                    | Pick::Done => {}
                    Pick::Hand(i) => {
                        if i < MAX_HAND {
                            s.choosable_hand[i] = true;
                        }
                    }
                },
            }
        }
        s
    }
}

#[inline(always)]
fn bool_f32(b: bool) -> f32 {
    if b { 1.0 } else { 0.0 }
}

/// 公開の付与能力を数え、3で正規化した値と誘発条件のフラグを返す。
fn granted_texts(db: &CardDb, granted: &[(CardId, u8)]) -> (f32, [bool; GRANTED_TEXT_FEATS]) {
    let mut flags = [false; GRANTED_TEXT_FEATS];
    for &(card, ai) in granted {
        let trigger = db.get(card).abilities[usize::from(ai)].trigger;
        let Some(watch) = trigger.watch() else {
            flags[8] = true;
            continue;
        };
        match watch.event {
            Event::Destroyed => flags[0] = true,
            Event::TurnEnd(side) => {
                flags[1] = true;
                match side {
                    TurnSide::Own => flags[5] = true,
                    TurnSide::Opponent => flags[6] = true,
                    TurnSide::Either => flags[7] = true,
                }
            }
            _ => flags[8] = true,
        }
        if watch.actor == Actor::This {
            flags[2] = true;
        }
        if watch.actor == Actor::Nobody {
            flags[3] = true;
        }
        if watch.zone == Zone::FIELD {
            flags[4] = true;
        }
    }
    (granted.len() as f32 / 3.0, flags)
}

// ----- カードの静的特徴 ---------------------------------------------------

fn choice_filter_index(filter: ChoiceFilter) -> usize {
    match filter {
        ChoiceFilter::EnemyFollower
        | ChoiceFilter::EnemyFollowerLifeAtMost(_)
        | ChoiceFilter::EnemyFollowerAtkAtMost(_)
        | ChoiceFilter::EnemySuperEvolvedFollower
        | ChoiceFilter::EnemyDamagedFollower => 0,
        ChoiceFilter::OtherAllyFollower
        | ChoiceFilter::OtherAllyUnevolvedFollower
        | ChoiceFilter::AllyFollowerWithKeyword(_) => 1,
        // 条件を満たす手札は行動マスクで表し、カードの特徴には選択対象の種類を含める。
        ChoiceFilter::AllyHandFollower
        | ChoiceFilter::AllyHandCard
        | ChoiceFilter::AllyHandSpell
        | ChoiceFilter::AllyHandAmulet
        | ChoiceFilter::AllyHandSpellboost
        | ChoiceFilter::AllyHandFollowerOfTribe { .. }
        | ChoiceFilter::FusionMaterial(_) => 2,
        // 自分の場の選択対象はフォロワー・アミュレットを区別せず同じ特徴にまとめる。
        ChoiceFilter::AllyFollower
        | ChoiceFilter::AllyCard
        | ChoiceFilter::AllyFollowerNamed(_)
        | ChoiceFilter::AllyFollowerOfTribe(_)
        | ChoiceFilter::AllyFollowerOfOriginalCostAtLeast(_) => 3,
        ChoiceFilter::Mode(_) => 4,
        ChoiceFilter::EnemyFollowerOrLeader => 5,
        // 場のカード・両方の場（アミュレットを含む）を選ぶ形。
        ChoiceFilter::BoardCard
        | ChoiceFilter::BoardFollower
        | ChoiceFilter::OtherFollower
        | ChoiceFilter::EnemyBoardCard => 6,
    }
}

const CHOICE_FILTERS: usize = 7;

const ACTION_TRIGGERS: [&str; 6] = [
    "card_trig_fanfare",
    "card_trig_spell",
    "card_trig_evolve",
    "card_trig_super_evolve",
    "card_trig_engage",
    "card_trig_fused",
];

const STATIC_TRIGGERS: [&str; 2] = [
    "card_static_no_follower_fanfare",
    "card_static_mode_count_plus_one",
];

const WATCH_EVENTS: [&str; 24] = [
    "card_watch_event_entered",
    "card_watch_event_direct_summoned",
    "card_watch_event_played",
    "card_watch_event_played_or_fused",
    "card_watch_event_fused",
    "card_watch_event_evolved",
    "card_watch_event_attacked",
    "card_watch_event_clashed",
    "card_watch_event_destroyed",
    "card_watch_event_left",
    "card_watch_event_banished",
    "card_watch_event_survived_damage",
    "card_watch_event_life_lowered",
    "card_watch_event_stat_raised",
    "card_watch_event_leader_healed",
    "card_watch_event_drawn",
    "card_watch_event_discarded",
    "card_watch_event_spellboosted",
    "card_watch_event_earth_rite",
    "card_watch_event_engaged",
    "card_watch_event_crest_gained",
    "card_watch_event_turn_start",
    "card_watch_event_turn_end",
    "card_watch_event_leader_damaged",
];

const WATCH_ACTORS: [&str; 6] = [
    "card_watch_actor_this",
    "card_watch_actor_ally",
    "card_watch_actor_other_ally",
    "card_watch_actor_enemy",
    "card_watch_actor_either",
    "card_watch_actor_nobody",
];

const WATCH_ZONES: [&str; 3] = [
    "card_watch_zone_field",
    "card_watch_zone_hand",
    "card_watch_zone_deck",
];

const WATCH_EVOLUTION_KINDS: [&str; 3] = [
    "card_watch_evolve_kind_evolved",
    "card_watch_evolve_kind_super_evolved",
    "card_watch_evolve_kind_either",
];

const WATCH_EVOLUTION_METHODS: [&str; 3] = [
    "card_watch_evolve_method_points",
    "card_watch_evolve_method_effect",
    "card_watch_evolve_method_either",
];

const WATCH_ATTACK_TARGETS: [&str; 3] = [
    "card_watch_attack_target_follower",
    "card_watch_attack_target_leader",
    "card_watch_attack_target_either",
];

const WATCH_TURN_SIDES: [&str; 3] = [
    "card_watch_turn_side_own",
    "card_watch_turn_side_opponent",
    "card_watch_turn_side_either",
];

const WATCH_SUBJECT_KINDS: [&str; 6] = [
    "card_watch_subject_kind_any",
    "card_watch_subject_kind_follower",
    "card_watch_subject_kind_spell",
    "card_watch_subject_kind_amulet",
    "card_watch_subject_kind_crest",
    "card_watch_subject_kind_follower_or_amulet",
];

const WATCH_FILTER_CLASSES: [&str; 8] = [
    "card_watch_filter_class_neutral",
    "card_watch_filter_class_forest",
    "card_watch_filter_class_sword",
    "card_watch_filter_class_rune",
    "card_watch_filter_class_dragon",
    "card_watch_filter_class_abyss",
    "card_watch_filter_class_haven",
    "card_watch_filter_class_portal",
];

const WATCH_FILTER_KEYWORDS: [&str; Keywords::COUNT] = [
    "card_watch_filter_kw_ward",
    "card_watch_filter_kw_storm",
    "card_watch_filter_kw_rush",
    "card_watch_filter_kw_bane",
    "card_watch_filter_kw_drain",
    "card_watch_filter_kw_ambush",
    "card_watch_filter_kw_intimidate",
    "card_watch_filter_kw_aura",
    "card_watch_filter_kw_barrier",
    "card_watch_filter_kw_double_attack",
    "card_watch_filter_kw_cannot_attack",
    "card_watch_filter_kw_indestructible",
    "card_watch_filter_kw_triple_attack",
    "card_watch_filter_kw_ignore_ward",
    "card_watch_filter_kw_banish_on_leave",
    "card_watch_filter_kw_damage_cap_3",
    "card_watch_filter_kw_choice_lock",
    "card_watch_filter_kw_cannot_attack_without_overflow",
];

fn event_index(event: Event) -> usize {
    match event {
        Event::Entered => 0,
        Event::DirectSummoned => 1,
        Event::Played => 2,
        Event::PlayedOrFused => 3,
        Event::Fused => 4,
        Event::Evolved { .. } => 5,
        Event::Attacked { .. } => 6,
        Event::Clashed => 7,
        Event::Destroyed => 8,
        Event::Left => 9,
        Event::Banished => 10,
        Event::SurvivedDamage => 11,
        Event::LifeLowered => 12,
        Event::StatRaised => 13,
        Event::LeaderHealed => 14,
        Event::Drawn => 15,
        Event::Discarded => 16,
        Event::Spellboosted => 17,
        Event::EarthRite => 18,
        Event::Engaged => 19,
        Event::CrestGained => 20,
        Event::TurnStart(_) => 21,
        Event::TurnEnd(_) => 22,
        Event::LeaderDamaged => 23,
    }
}

fn actor_index(actor: Actor) -> usize {
    match actor {
        Actor::This => 0,
        Actor::Ally => 1,
        Actor::OtherAlly => 2,
        Actor::Enemy => 3,
        Actor::Either => 4,
        Actor::Nobody => 5,
    }
}

fn subject_kind_index(kind: SubjectKind) -> usize {
    match kind {
        SubjectKind::Any => 0,
        SubjectKind::Card(CardKind::Follower) => 1,
        SubjectKind::Card(CardKind::Spell) => 2,
        SubjectKind::Card(CardKind::Amulet) => 3,
        SubjectKind::Card(CardKind::Crest) => 4,
        SubjectKind::FollowerOrAmulet => 5,
    }
}

#[derive(Clone, Copy)]
struct TriggerFeatures {
    action: [f32; 6],
    static_: [f32; 2],
    event: [f32; 24],
    actor: [f32; 6],
    zone: [f32; 3],
    evolution_kind: [f32; 3],
    evolution_method: [f32; 3],
    attack_target: [f32; 3],
    turn_side: [f32; 3],
    subject_kind: [f32; 6],
    class: [f32; 8],
    tribe: [f32; Tribes::ID_COUNT],
    keyword: [f32; Keywords::COUNT],
    card_named: f32,
    min_original_cost: f32,
    min_original_cost_value: f32,
    original_cost: f32,
    original_cost_value: f32,
    cost_in: [f32; 16],
    super_evolved: f32,
    cost_changed: f32,
    enhanced: f32,
    loot: f32,
    amulet_material: f32,
    at_trigger: f32,
}

impl Default for TriggerFeatures {
    fn default() -> Self {
        Self {
            action: [0.0; 6],
            static_: [0.0; 2],
            event: [0.0; 24],
            actor: [0.0; 6],
            zone: [0.0; 3],
            evolution_kind: [0.0; 3],
            evolution_method: [0.0; 3],
            attack_target: [0.0; 3],
            turn_side: [0.0; 3],
            subject_kind: [0.0; 6],
            class: [0.0; 8],
            tribe: [0.0; Tribes::ID_COUNT],
            keyword: [0.0; Keywords::COUNT],
            card_named: 0.0,
            min_original_cost: 0.0,
            min_original_cost_value: 0.0,
            original_cost: 0.0,
            original_cost_value: 0.0,
            cost_in: [0.0; 16],
            super_evolved: 0.0,
            cost_changed: 0.0,
            enhanced: 0.0,
            loot: 0.0,
            amulet_material: 0.0,
            at_trigger: 0.0,
        }
    }
}

impl TriggerFeatures {
    fn add(&mut self, trigger: Trigger) {
        match trigger {
            Trigger::Fanfare => self.action[0] = 1.0,
            Trigger::Spell => self.action[1] = 1.0,
            Trigger::Evolve => self.action[2] = 1.0,
            Trigger::SuperEvolve => self.action[3] = 1.0,
            Trigger::Engage(_) => self.action[4] = 1.0,
            Trigger::Fused => self.action[5] = 1.0,
            Trigger::On(watch) => self.add_watch(watch),
        }
    }

    fn add_watch(&mut self, watch: Watch) {
        self.event[event_index(watch.event)] = 1.0;
        self.actor[actor_index(watch.actor)] = 1.0;
        if watch.zone.contains(Zone::FIELD) {
            self.zone[0] = 1.0;
        }
        if watch.zone.contains(Zone::HAND) {
            self.zone[1] = 1.0;
        }
        if watch.zone.contains(Zone::DECK) {
            self.zone[2] = 1.0;
        }
        match watch.event {
            Event::Evolved { kind, method } => {
                self.evolution_kind[match kind {
                    EvolutionKind::Evolved => 0,
                    EvolutionKind::SuperEvolved => 1,
                    EvolutionKind::Either => 2,
                }] = 1.0;
                self.evolution_method[match method {
                    EvolutionMethod::Points => 0,
                    EvolutionMethod::Effect => 1,
                    EvolutionMethod::Either => 2,
                }] = 1.0;
            }
            Event::Attacked { target } => {
                self.attack_target[match target {
                    AttackTargetKind::Follower => 0,
                    AttackTargetKind::Leader => 1,
                    AttackTargetKind::Either => 2,
                }] = 1.0;
            }
            Event::TurnStart(side) | Event::TurnEnd(side) => {
                self.turn_side[match side {
                    TurnSide::Own => 0,
                    TurnSide::Opponent => 1,
                    TurnSide::Either => 2,
                }] = 1.0;
            }
            _ => {}
        }
        let filter = watch.filter;
        self.subject_kind[subject_kind_index(filter.kind)] = 1.0;
        if let Some(class) = filter.class {
            self.class[class_index(class)] = 1.0;
        }
        if filter.tribe != Tribes::NONE {
            for id in 0..Tribes::ID_COUNT {
                if filter.tribe.matches(Tribes::from_id(id as u32)) {
                    self.tribe[id] = 1.0;
                }
            }
        }
        if filter.keyword != Keywords::NONE {
            for (i, &(kw, _, _)) in KEYWORD_TABLE.iter().enumerate() {
                if filter.keyword.contains(kw) {
                    self.keyword[i] = 1.0;
                }
            }
        }
        if filter.card.is_some() {
            self.card_named = 1.0;
        }
        if let Some(cost) = filter.min_original_cost {
            self.min_original_cost = 1.0;
            self.min_original_cost_value = f32::from(cost) / 10.0;
        }
        if let Some(cost) = filter.original_cost {
            self.original_cost = 1.0;
            self.original_cost_value = f32::from(cost) / 10.0;
        }
        if let Some(mask) = filter.cost_in {
            for (cost, value) in self.cost_in.iter_mut().enumerate() {
                if mask & (1 << cost) != 0 {
                    *value = 1.0;
                }
            }
        }
        if filter.super_evolved {
            self.super_evolved = 1.0;
        }
        if filter.cost_changed {
            self.cost_changed = 1.0;
        }
        if filter.enhanced {
            self.enhanced = 1.0;
        }
        if filter.loot {
            self.loot = 1.0;
        }
        if filter.amulet_material {
            self.amulet_material = 1.0;
        }
        if watch.at_trigger == AtTrigger::AllyCardPlayedSameCostOnBoard {
            self.at_trigger = 1.0;
        }
    }
}

fn emit_trigger_features(f: &mut impl FnMut(&str, f32), t: &TriggerFeatures) {
    for (name, value) in ACTION_TRIGGERS.iter().zip(t.action) {
        f(name, value);
    }
    for (name, value) in STATIC_TRIGGERS.iter().zip(t.static_) {
        f(name, value);
    }
    for (name, value) in WATCH_EVENTS.iter().zip(t.event) {
        f(name, value);
    }
    for (name, value) in WATCH_ACTORS.iter().zip(t.actor) {
        f(name, value);
    }
    for (name, value) in WATCH_ZONES.iter().zip(t.zone) {
        f(name, value);
    }
    for (name, value) in WATCH_EVOLUTION_KINDS.iter().zip(t.evolution_kind) {
        f(name, value);
    }
    for (name, value) in WATCH_EVOLUTION_METHODS.iter().zip(t.evolution_method) {
        f(name, value);
    }
    for (name, value) in WATCH_ATTACK_TARGETS.iter().zip(t.attack_target) {
        f(name, value);
    }
    for (name, value) in WATCH_TURN_SIDES.iter().zip(t.turn_side) {
        f(name, value);
    }
    for (name, value) in WATCH_SUBJECT_KINDS.iter().zip(t.subject_kind) {
        f(name, value);
    }
    for (name, value) in WATCH_FILTER_CLASSES.iter().zip(t.class) {
        f(name, value);
    }
    for (id, value) in t.tribe.iter().enumerate() {
        let name = format!("card_watch_filter_tribe_{id}");
        f(&name, *value);
    }
    for (name, value) in WATCH_FILTER_KEYWORDS.iter().zip(t.keyword) {
        f(name, value);
    }
    f("card_watch_filter_card_named", t.card_named);
    f("card_watch_filter_min_original_cost", t.min_original_cost);
    f(
        "card_watch_filter_min_original_cost_value",
        t.min_original_cost_value,
    );
    f("card_watch_filter_original_cost", t.original_cost);
    f(
        "card_watch_filter_original_cost_value",
        t.original_cost_value,
    );
    for (cost, value) in t.cost_in.iter().enumerate() {
        let name = format!("card_watch_filter_cost_{cost}");
        f(&name, *value);
    }
    f("card_watch_filter_super_evolved", t.super_evolved);
    f("card_watch_filter_cost_changed", t.cost_changed);
    f("card_watch_filter_enhanced", t.enhanced);
    f("card_watch_filter_loot", t.loot);
    f("card_watch_filter_amulet_material", t.amulet_material);
    f("card_watch_at_trigger_same_cost_on_board", t.at_trigger);
}

fn class_index(class: Class) -> usize {
    match class {
        Class::Neutral => 0,
        Class::Forest => 1,
        Class::Sword => 2,
        Class::Rune => 3,
        Class::Dragon => 4,
        Class::Abyss => 5,
        Class::Haven => 6,
        Class::Portal => 7,
    }
}

#[derive(Default, Clone, Copy)]
struct EffectSummary {
    damage_total: f32,
    damage_to_enemy_leader: f32,
    aoe_damage: f32,
    buff_atk_total: f32,
    buff_life_total: f32,
    grant_keyword_count: f32,
    /// 付与する常時の書き換えの数を10で割った値。
    grant_rewrite_count: f32,
    /// `Target` が場を含む区分に入る付与の数。
    /// `Chosen` などは選択できる領域によらず場として数える。
    grant_to_field: f32,
    /// `Target` がリーダーを含む区分に入る付与の数。
    grant_to_leader: f32,
    /// `Target` が手札・デッキの区分に入る付与の数。
    grant_to_reserve: f32,
    /// 永続の付与の数。
    grant_permanent: f32,
    /// ターン終了までの付与の数。
    grant_until_end_of_turn: f32,
    /// 相手のターン終了までの付与の数。
    grant_until_opponent_turn_end: f32,
    heal_total: f32,
    summon_count: f32,
    summon_stats: f32,
    summon_for_opponent: f32,
    add_to_hand_count: f32,
    draw_total: f32,
    raise_max_pp_total: f32,
    evolve_this: f32,
    conditional: f32,
    random_damage: f32,
    destroy_count: f32,
    banish_count: f32,
    recover_pp_total: f32,
    discard_count: f32,
    countdown_change: f32,
    cost_change: f32,
    /// 与えるクレスト。自分に +、相手に -。
    gain_crest: f32,
    /// 【コンボ】の数を条件かXとして読む。
    combo: f32,
    /// 【コンボ】を増やす量の合計。
    combo_gain: f32,
    /// ダメージを割りふる量の合計（/10）。
    split_damage: f32,
    /// 手札に戻す段の数。
    bounce: f32,
    /// 手札から場に出す段の数。
    put_from_hand: f32,
    /// 「その中の…すべてを自分の場に出す」段の数。
    put_on_board: f32,
    /// 手札をデッキに戻す段の数。
    hand_to_deck: f32,
    /// 手札全部の奥義ゲージを増やす量の合計。
    gauge_gain: f32,
    /// 変身する段の数。
    transform: f32,
    /// 自分のリーダーへの変更（最大体力・ダメージの防護）。
    leader_change: f32,
    /// 【信仰】の段の数（支払い・付与）。
    faith: f32,
    /// 信仰への付与に【モード】の選択数を増やす書き換えがあれば1。
    faith_mode_count_plus: f32,
    /// 能力をすべて失わせる段の数。
    lose_abilities: f32,
    /// 相手のリーダーが受けるダメージを増やす量の合計。
    enemy_leader_damage_up: f32,
    /// 【ネクロマンス】のコストの合計（/10）。
    necromancy: f32,
    /// 【リアニメイト】の段の数。
    reanimate: f32,
    /// 墓場を増やす量の合計（/10）。
    cemetery_gain: f32,
    /// EPを回復する量の合計。
    recover_ep: f32,
    /// 消滅させてコピーを自分の場に出す段の数。
    steal_copy: f32,
    /// デッキに加えるカードの枚数（/10）。
    add_to_deck: f32,
    /// カードが手札に与えるスペルブーストの回数の合計（/10）。
    spellboost_total: f32,
    /// このカード自身のXを増やす量の合計（/10）。
    raise_x: f32,
    /// 自分の場の土の印を増やす量の合計（/10）。
    sigil_gain: f32,
    /// 自分の場の証拠を減らす量の合計（/10）。
    sigil_spend: f32,
    /// 相手プレイヤーに自身のデッキから引かせる枚数の合計（/10）。
    opponent_draw: f32,
    /// 相手プレイヤーのリーダーの最大体力を下げる量の合計（/10）。
    enemy_max_life_down: f32,
    /// 攻撃力と体力が2倍になる段の数。
    double_stats: f32,
    /// ランダムに働く能力の選択肢の数の合計（/3）。
    random_options: f32,
    /// 自分のPPを消費する量の合計（/10）。
    pp_cost: f32,
    /// デッキのフォロワー全体を強化する段の数。
    deck_buff: f32,
    /// デッキで重複するカードを1枚ずつに減らす段の数。
    deck_dedupe: f32,
    /// 選んだカードのコピーを自分の場に出す段の数。
    copy_to_board: f32,
    /// これの攻撃力が体力を下回る条件を持つ。
    this_atk_less_than_life: f32,
    /// これの攻撃力が体力を上回る条件を持つ。
    this_atk_greater_than_life: f32,
    /// このターンにアクトしたアミュレットを数える条件を持つ。
    acted_amulet_this_turn: f32,
    /// その条件を証拠のアミュレットに絞る（絞らない形は `acted_amulet_this_turn` だけ）。
    acted_clue_this_turn: f32,
    /// 手札のカードの攻撃力と体力を交換する段の数。
    swap_stats: f32,
    /// 手札のコストが最小のカードを乱数で1枚消滅させる段の数。
    banish_cheapest_hand_card: f32,
    /// 場で消滅したフォロワーのコピーを自分の場に出す段の数。
    copy_banished_to_board: f32,
    /// 「自分の場の（タイプ）・アミュレットすべて」を対象にする段の数。
    target_amulets_of_tribe: f32,
    /// 「アミュレットすべて／自分の場のアミュレット」を対象にする段の数。
    target_amulets: f32,
    /// タイプで絞った味方フォロワーからのランダムな選択の段の数。
    random_ally_of_tribe: f32,
    /// 自分の場の（他の）元のコストnのカードの枚数を数える条件を持つ。
    own_cards_of_original_cost: f32,
    /// 手札の（条件）・カードすべてを捨てる段の数。
    discard_hand_matching: f32,
    /// 手札の条件に適合するカードを1枚だけ乱数で捨てる段の数。
    discard_random_hand_matching: f32,
    /// 相手のリーダーの最大体力を半分にする段の数。
    halve_enemy_leader_max_life: f32,
    /// 【融合】を持つカードに絞るフィルターの数（引く段・捨てる段）。
    filter_fusion: f32,
    /// 元のコストで絞るフィルターの数（引く段・捨てる段）。
    filter_original_cost: f32,
    /// 元のコストで絞ったデッキのカードを消滅させる段の数。
    banish_deck_original_cost: f32,
    /// Xが「これで捨てた枚数」である。
    x_discarded_count: f32,
    /// Xが相手リーダーの失った体力である。
    x_enemy_leader_missing_life: f32,
    /// 場の古い順の先頭n枚を対象にする段の数。
    target_leftmost_followers: f32,
    /// 相手の手札に加える名指しのカードの枚数を10で割った値。
    add_to_opponent_hand: f32,
    /// 場のカードにタイプを与える段の数。
    grant_tribes: f32,
    /// 自分のリーダーが今のターンにダメージを受けたかを判定する条件の有無。
    leader_damaged_this_turn: f32,
}

impl EffectSummary {
    /// 排他的なケースの特徴を要素ごとの `max` でまとめる。
    /// `Effect::IfElse` の両ケースを同時に実行する特徴にしないため、和は取らない。
    fn merge_max(&mut self, other: &Self) {
        macro_rules! merge {
            ($($field:ident),* $(,)?) => {
                $(self.$field = self.$field.max(other.$field);)*
            };
        }
        merge!(
            damage_total,
            damage_to_enemy_leader,
            aoe_damage,
            buff_atk_total,
            buff_life_total,
            grant_keyword_count,
            grant_rewrite_count,
            grant_to_field,
            grant_to_leader,
            grant_to_reserve,
            grant_permanent,
            grant_until_end_of_turn,
            grant_until_opponent_turn_end,
            heal_total,
            summon_count,
            summon_stats,
            summon_for_opponent,
            add_to_hand_count,
            draw_total,
            raise_max_pp_total,
            evolve_this,
            conditional,
            random_damage,
            destroy_count,
            banish_count,
            recover_pp_total,
            discard_count,
            countdown_change,
            cost_change,
            gain_crest,
            combo,
            combo_gain,
            split_damage,
            bounce,
            put_from_hand,
            put_on_board,
            hand_to_deck,
            gauge_gain,
            transform,
            leader_change,
            faith,
            faith_mode_count_plus,
            lose_abilities,
            enemy_leader_damage_up,
            necromancy,
            reanimate,
            cemetery_gain,
            recover_ep,
            steal_copy,
            add_to_deck,
            spellboost_total,
            raise_x,
            sigil_gain,
            sigil_spend,
            opponent_draw,
            enemy_max_life_down,
            double_stats,
            random_options,
            pp_cost,
            deck_buff,
            deck_dedupe,
            copy_to_board,
            this_atk_less_than_life,
            this_atk_greater_than_life,
            acted_amulet_this_turn,
            acted_clue_this_turn,
            swap_stats,
            banish_cheapest_hand_card,
            copy_banished_to_board,
            target_amulets_of_tribe,
            target_amulets,
            random_ally_of_tribe,
            own_cards_of_original_cost,
            discard_hand_matching,
            discard_random_hand_matching,
            halve_enemy_leader_max_life,
            filter_fusion,
            filter_original_cost,
            banish_deck_original_cost,
            x_discarded_count,
            x_enemy_leader_missing_life,
            target_leftmost_followers,
            add_to_opponent_hand,
            grant_tribes,
            leader_damaged_this_turn,
        );
    }
}

/// 手札・デッキのカードを絞るフィルターの欄（【融合】を持つ、元のコスト、コストの式）を数える。
fn walk_filter_fields(filter: &cardsim_core::CardFilter, s: &mut EffectSummary) {
    if filter.fusion {
        s.filter_fusion += 1.0;
    }
    if filter.min_original_cost.is_some() {
        s.filter_original_cost += 1.0;
    }
    if let Some(v) = &filter.cost {
        eval_value_max(v, s);
    }
}

fn walk_cond(cond: &Cond, s: &mut EffectSummary) {
    match cond {
        Cond::ComboAtLeast(_) => s.combo = 1.0,
        Cond::Enhanced(_)
        | Cond::Overflow
        | Cond::SuperEvolving
        | Cond::MaxPpAtLeast(_)
        | Cond::OwnLeaderLifeAtMost(_)
        | Cond::SuperEvolveTurn
        | Cond::HandSpellsAtLeast(_)
        | Cond::OwnBoardAtLeast(_)
        | Cond::OwnSuperEvolvedFollower
        | Cond::OwnEvolvedFollower
        | Cond::ArtifactKindsAtLeast(_)
        | Cond::OwnFollowerOriginalCostAtLeast(_)
        | Cond::FusedCostAtLeast(_)
        | Cond::FusedKindsAtLeast(_)
        | Cond::DeckHighlander
        | Cond::ThisEvolved
        | Cond::DiscardedKind(_)
        | Cond::AttackingFollower
        | Cond::ThisCostIs(_)
        | Cond::ThisCostAtMost(_)
        | Cond::OwnLifeBelowEnemy
        | Cond::HandAndDeckAtLeast(..)
        | Cond::EngagedDamaged
        | Cond::HandTopOriginalCostsExceed(_)
        | Cond::AttackedLeaderLastTurn
        | Cond::RallyAtLeast(_)
        | Cond::OwnTurn
        | Cond::GaugeAtLeast(_)
        | Cond::OwnAmuletsAtLeast(_)
        | Cond::OwnCardOriginalCostAtLeast(_)
        | Cond::Chose(_)
        | Cond::ChoseAlly(..)
        | Cond::DeckHighlanderAtPlay
        | Cond::HandSameCostAtLeast(_)
        | Cond::OwnLifeAboveEnemy
        | Cond::OwnLastWordsCard
        | Cond::XRaisedAtLeast(_)
        | Cond::EnteredThisBattleNamedAtLeast(_, _)
        // 手札・クレストの数と場の名前を見る条件は、値の特徴に含める。
        | Cond::OwnNamedOnBoard(_)
        | Cond::BothMaxPpAtLeast(_)
        | Cond::NoAllyFollowerAttackedThisTurn
        | Cond::ThisLifeAtMost(_)
        | Cond::HandCountAtLeast(_)
        // これ自身の進化の状態を見る条件（値の特徴に含める）。
        | Cond::ThisSuperEvolved
        // バトル全体の記録と場の元のコストを見る条件。
        | Cond::BattleEvolvesAtLeast(_)
        | Cond::PlayedOriginalCostsInclude(_)
        | Cond::OtherCardOfOriginalCostOnBoard(_) => {}
        Cond::OwnLeaderDamagedThisTurn => s.leader_damaged_this_turn = 1.0,
        // これ自身の攻撃力と体力の比較、このターンのアクトの記録を見る条件は、それぞれ別の特徴にする。
        Cond::ThisAtkLessThanLife => s.this_atk_less_than_life = 1.0,
        Cond::ThisAtkGreaterThanLife => s.this_atk_greater_than_life = 1.0,
        // 場の元のコストnのカードの枚数を数える条件。
        Cond::OwnCardsOfOriginalCostAtLeast { .. } => s.own_cards_of_original_cost = 1.0,
        Cond::ActedAmuletThisTurn(tribe) => {
            s.acted_amulet_this_turn = 1.0;
            if tribe.matches(Tribes::CLUE) {
                s.acted_clue_this_turn = 1.0;
            }
        }
        Cond::Not(inner) => walk_cond(inner, s),
    }
}

fn eval_value_max(v: &Value, s: &mut EffectSummary) -> i32 {
    match v {
        Value::Const(n) => *n,
        // 解決するまで分からない。捨てられるカードのコストは数PP程度が典型。
        Value::DiscardedCost
        | Value::ThisCost
        | Value::AllyFollowerCount
        | Value::AllFollowerCount
        | Value::AddedCost
        | Value::LastHealed
        | Value::ThisAtk
        | Value::ThisLife
        | Value::OtherAllyFollowerCount
        | Value::ArtifactKinds
        | Value::FusedCost
        | Value::FusedKinds
        | Value::AllyWardFollowerCount
        | Value::HandAmuletCount
        | Value::ReturnedCount
        | Value::EnteredThisBattleNamed(_)
        | Value::FaithSplit(_)
        | Value::EnemyMinusAllyFollowerCount
        | Value::ChosenAttack(_)
        | Value::AllyFollowersOfOriginalCostAtLeast(_)
        // 手札・クレスト・破壊の記録から読む値（典型値を置く）。
        | Value::HandCount(_)
        | Value::AllyFollowerCountOfTribe(_)
        | Value::OtherAllyCardCount
        | Value::CrestCount
        | Value::DestroyedCount
        | Value::ChosenLife(_)
        | Value::DestroyedTribeAtkThisTurn(_)
        | Value::DestroyedTribeLifeThisTurn(_)
        | Value::DeckBanishedCount
        | Value::ThisCountdown => 3,
        // 「Xはこれで捨てた枚数」と「Xは相手リーダーの失った体力」は、ほかの値と区別する（どちらも典型値は3だが、Xの出どころがカードの特徴に残る）。
        Value::DiscardedCount => {
            s.x_discarded_count = 1.0;
            3
        }
        Value::EnemyLeaderMissingLife => {
            s.x_enemy_leader_missing_life = 1.0;
            3
        }
        // 対局中のスペルブーストを3回と見積もり、初期値に足す。
        Value::XFrom(start) => start + 3,
        // 印の数も試合で変わる（Xに読むカードの典型値）。
        Value::AllySigils(_) => 3,
        Value::Combo => {
            s.combo = 1.0;
            3
        }
        Value::If(cond, then_val, else_val) => {
            s.conditional = 1.0;
            walk_cond(cond, s);
            let a = eval_value_max(then_val, s);
            let b = eval_value_max(else_val, s);
            a.max(b)
        }
        // Xを負にする。デバフとして数える。
        Value::Neg(inner) => -eval_value_max(inner, s),
    }
}

/// 対象の型から決まる特徴。`Target` を足したらこの `match` も直す（網羅的）。
fn walk_target(target: &EffectTarget, s: &mut EffectSummary) {
    match target {
        // 「自分の場の（タイプ）・アミュレットすべて」：タイプで絞ったアミュレット。
        EffectTarget::AllyAmuletsOfTribe(_) => s.target_amulets_of_tribe += 1.0,
        // 絞らないアミュレット全部（両方の場／自分の場）。
        EffectTarget::AllAmulets | EffectTarget::AllyAmulets => s.target_amulets += 1.0,
        // タイプで絞った味方フォロワーからのランダムな選択。
        EffectTarget::RandomAllyWhere(filter, _) if filter.tribe != Tribes::NONE => {
            s.random_ally_of_tribe += 1.0;
        }
        // 場の古い順の先頭n枚を対象にする。
        EffectTarget::LeftmostAllyFollowers(_) => s.target_leftmost_followers += 1.0,
        // ほかの対象は、上の違いを表さない。
        EffectTarget::Chosen(..)
        | EffectTarget::AllChosen
        | EffectTarget::This
        | EffectTarget::Summoned
        | EffectTarget::EnemyFollowers
        | EffectTarget::RandomEnemyFollowers(..)
        | EffectTarget::RandomEnemyFollowersNotChosen(..)
        | EffectTarget::RandomAllyFollowers(..)
        | EffectTarget::RandomAllySuperEvolved(..)
        | EffectTarget::AllyFollowers
        | EffectTarget::OtherAllyFollowers
        | EffectTarget::AllyUnevolvedFollowers
        | EffectTarget::OtherAllyFollowersOfClass(..)
        | EffectTarget::AllyFollowersOfTribe(..)
        | EffectTarget::AllyNamed(..)
        | EffectTarget::AllFollowers
        | EffectTarget::AllFollowersNotOfTribe(..)
        | EffectTarget::OtherFollowers
        | EffectTarget::Entering
        | EffectTarget::Added
        | EffectTarget::AddedThisActivation
        | EffectTarget::LinkedFaith
        | EffectTarget::Engaged
        | EffectTarget::MaxLifeFollowers
        | EffectTarget::MaxLifeLeaders
        | EffectTarget::RandomEnemyMaxAtk(..)
        | EffectTarget::RandomMaxAtkFollowers(..)
        | EffectTarget::RandomEnemyFollowersWith(..)
        | EffectTarget::EnemyHandFollowers
        | EffectTarget::AllyHandFollowers
        | EffectTarget::EnemyFollowersWithLife(..)
        | EffectTarget::EnemyDamagedFollowers
        | EffectTarget::EnemyFollowersLifeAtMost(..)
        | EffectTarget::RandomAllyNamed(..)
        | EffectTarget::RandomOtherFollowers(..)
        | EffectTarget::RandomAllyWithLastWords(..)
        | EffectTarget::AllyHandCardsOfClass(..)
        | EffectTarget::AllyHandSpellsOfTribe(..)
        | EffectTarget::AllyHandCards
        | EffectTarget::Remembered
        | EffectTarget::EnemyLeader
        | EffectTarget::OwnLeader
        | EffectTarget::AllLeaders
        | EffectTarget::MinLifeLeaders
        | EffectTarget::OtherAllyCards
        | EffectTarget::EnemyHandCards
        | EffectTarget::RandomEnemyFollowersExceptEngaged(..)
        | EffectTarget::RandomEnemyFollowersAtkAtMost(..)
        | EffectTarget::AllyHandFollowersOfTribe(..)
        | EffectTarget::EnemySameNameAsChosen
        | EffectTarget::EnemyFollowersAndLeader
        | EffectTarget::EnemyFollowersAndAllLeaders
        | EffectTarget::AllyFollowersAndLeader
        | EffectTarget::AllyHandCardsMatching(..)
        | EffectTarget::RandomAllyHandCardsMatching(..)
        | EffectTarget::LeftmostAllyFollowerOfClass(..)
        | EffectTarget::RandomAllyWhere(..) => {}
    }
}

fn walk_effect(db: &CardDb, effect: &Effect, s: &mut EffectSummary) {
    match effect {
        Effect::Seq(steps) => {
            for step in steps {
                walk_effect(db, step, s);
            }
        }
        Effect::If(cond, inner) => {
            s.conditional = 1.0;
            walk_cond(cond, s);
            walk_effect(db, inner, s);
        }
        // 排他的なケースを同時に実行する特徴にしないため、要素ごとの `max` でまとめる。
        // `Value::If` の数値の集計も `max` を使う。
        Effect::IfElse(cond, then, otherwise) => {
            s.conditional = 1.0;
            walk_cond(cond, s);
            let base = *s;
            let mut taken = base;
            walk_effect(db, then, &mut taken);
            let mut other = base;
            walk_effect(db, otherwise, &mut other);
            taken.merge_max(&other);
            *s = taken;
        }
        // `Afterwards` の特徴は内側の効果から集計する。実行順序自体の特徴は追加しない。
        Effect::Afterwards(inner) => walk_effect(db, inner, s),
        Effect::Damage(target, value) => {
            walk_target(target, s);
            let amount = eval_value_max(value, s) as f32 / 10.0;
            s.damage_total += amount;
            match target {
                EffectTarget::EnemyLeader
                | EffectTarget::MaxLifeLeaders
                | EffectTarget::MinLifeLeaders
                | EffectTarget::AllLeaders => s.damage_to_enemy_leader += amount,
                // 盤面全体へのダメージは自分のフォロワーにも当たる。同じく範囲ダメージとして数える。
                EffectTarget::EnemyFollowers
                | EffectTarget::AllFollowers
                | EffectTarget::AllFollowersNotOfTribe(_)
                | EffectTarget::OtherFollowers
                | EffectTarget::MaxLifeFollowers
                | EffectTarget::EnemyFollowersWithLife(_)
                | EffectTarget::EnemyDamagedFollowers
                | EffectTarget::EnemyFollowersLifeAtMost(_) => s.aoe_damage += amount,
                EffectTarget::RandomEnemyFollowers(n)
                | EffectTarget::RandomEnemyFollowersNotChosen(_, n)
                | EffectTarget::RandomEnemyMaxAtk(n)
                | EffectTarget::RandomMaxAtkFollowers(n)
                | EffectTarget::RandomEnemyFollowersWith(_, n)
                | EffectTarget::RandomEnemyFollowersExceptEngaged(n)
                | EffectTarget::RandomOtherFollowers(n) => {
                    s.random_damage += amount * f32::from(*n);
                }
                // 攻撃力が上限以下の相手のフォロワーをランダムに選ぶ。選ぶ枚数は `count` から見積もる。
                EffectTarget::RandomEnemyFollowersAtkAtMost(_, count) => {
                    let n = eval_value_max(count, s).max(0);
                    s.random_damage += amount * n as f32;
                }
                // 相手のフォロワー全体とリーダーをまとめて狙うダメージ。
                // 範囲ダメージとリーダーへのダメージの両方に数える [rule:damage.followers-and-leader]。
                EffectTarget::EnemyFollowersAndLeader
                | EffectTarget::EnemyFollowersAndAllLeaders => {
                    s.aoe_damage += amount;
                    s.damage_to_enemy_leader += amount;
                }
                EffectTarget::Chosen(_)
                | EffectTarget::AllChosen
                | EffectTarget::RandomAllyFollowers(_)
                | EffectTarget::RandomAllySuperEvolved(_)
                | EffectTarget::This
                | EffectTarget::Summoned
                | EffectTarget::AllyFollowers
                | EffectTarget::OtherAllyFollowers
                | EffectTarget::OtherAllyCards
                | EffectTarget::AllyUnevolvedFollowers
                | EffectTarget::AllyFollowersOfTribe(_)
                | EffectTarget::AllyNamed(_)
                | EffectTarget::LeftmostAllyFollowerOfClass(_)
                | EffectTarget::LeftmostAllyFollowers(_)
                | EffectTarget::Entering
                | EffectTarget::Engaged
                | EffectTarget::Added
                | EffectTarget::AddedThisActivation
                | EffectTarget::LinkedFaith
                | EffectTarget::AllAmulets
                | EffectTarget::EnemyHandFollowers
                | EffectTarget::EnemyHandCards
                | EffectTarget::AllyHandFollowers
                | EffectTarget::AllyHandFollowersOfTribe(_)
                | EffectTarget::AllyHandCardsMatching(_)
                | EffectTarget::RandomAllyHandCardsMatching(_, _)
                | EffectTarget::OtherAllyFollowersOfClass(_)
                | EffectTarget::AllyAmulets
                | EffectTarget::AllyAmuletsOfTribe(_)
                | EffectTarget::RandomAllyNamed(_, _)
                | EffectTarget::RandomAllyWhere(_, _)
                | EffectTarget::RandomAllyWithLastWords(_)
                | EffectTarget::AllyHandCardsOfClass(_)
                | EffectTarget::AllyHandSpellsOfTribe(_)
                | EffectTarget::AllyHandCards
                | EffectTarget::Remembered
                | EffectTarget::EnemySameNameAsChosen
                | EffectTarget::AllyFollowersAndLeader
                | EffectTarget::OwnLeader => {}
            }
        }
        Effect::SplitDamage(target, value) => {
            walk_target(target, s);
            let amount = eval_value_max(value, s) as f32 / 10.0;
            s.damage_total += amount;
            s.split_damage += amount;
        }
        Effect::ReturnToHand(target) => {
            walk_target(target, s);
            s.bounce += 1.0;
        }
        Effect::TransformThis(_) | Effect::TransformChosenToEnemyDeckCopy(_) => {
            s.transform += 1.0;
        }
        Effect::Transform(target, _) => {
            walk_target(target, s);
            s.transform += 1.0;
        }
        Effect::LoseAbilities(target) => {
            walk_target(target, s);
            s.lose_abilities += 1.0;
        }
        Effect::PayFaith { then, .. } => {
            s.faith += 1.0;
            walk_effect(db, then, s);
        }
        Effect::GrantFaith(_) => s.faith += 1.0,
        Effect::SetOwnLeaderMaxLife(_) => {
            s.leader_change += 1.0;
        }
        Effect::PutFromHand(_) => s.put_from_hand += 1.0,
        Effect::PutOnBoard(target, _) => {
            walk_target(target, s);
            s.put_on_board += 1.0;
        }
        Effect::HandToDeck(_) => s.hand_to_deck += 1.0,
        Effect::Buff(target, atk, life) => {
            walk_target(target, s);
            s.buff_atk_total += *atk as f32 / 10.0;
            s.buff_life_total += *life as f32 / 10.0;
        }
        // 手札のカードの攻撃力と体力の交換。交換を持つことを段の数で出す。
        Effect::SwapStats(target) => {
            walk_target(target, s);
            s.swap_stats += 1.0;
        }
        Effect::BuffX(target, atk, life) => {
            walk_target(target, s);
            s.buff_atk_total += eval_value_max(atk, s) as f32 / 10.0;
            s.buff_life_total += eval_value_max(life, s) as f32 / 10.0;
        }
        // 相手のカードのコピーも、手札に加えるカードとして数える。
        Effect::CopyEnemyHand(count) | Effect::CopyEnemyDeck(count) => {
            s.add_to_hand_count += f32::from(*count) / 10.0;
        }
        // デッキから場に出すカードは召喚として数える（ステータスは分からない）。
        Effect::SummonFromDeck { count, .. } => {
            s.summon_count += f32::from(*count) / 10.0;
        }
        Effect::BuffUntilEndOfTurn(target, atk) => {
            walk_target(target, s);
            s.buff_atk_total += *atk as f32 / 10.0;
        }
        Effect::SetCost(target, _)
        | Effect::ModifyCost(target, _)
        | Effect::ModifyCostUntilEndOfTurn(target, _)
        | Effect::SetCostUntilEndOfTurn(target, _) => {
            walk_target(target, s);
            s.cost_change += 0.1;
        }
        Effect::HalveDeckCosts => {
            // デッキ全体に働く。1枚だけではない。
            s.cost_change += 0.5;
        }
        Effect::AddCountdown(n) | Effect::AddAllCrestCountdown(n) => {
            s.countdown_change += eval_value_max(n, s) as f32 / 10.0;
        }
        Effect::AddCountdownTo(target, n) => {
            walk_target(target, s);
            s.countdown_change += f32::from(*n) / 10.0;
        }
        Effect::AddCrestCountdown(_, n) => {
            s.countdown_change += f32::from(*n) / 10.0;
        }
        Effect::Grant(to, gift) => {
            let Gift {
                keywords,
                rewrites,
                until,
            } = gift;
            walk_target(to, s);
            let receiver = to.grant_receiver();
            // 信仰への付与は信仰を使う効果に数える。場・リーダー・手札への付与には数えない。
            if receiver == GrantReceiver::Faith {
                s.faith += 1.0;
                if rewrites
                    .iter()
                    .any(|rewrite| matches!(rewrite, Rewrite::ModeCountPlus(_)))
                {
                    s.faith_mode_count_plus = 1.0;
                }
                return;
            }
            match until {
                Until::Permanent => s.grant_permanent += 1.0,
                Until::EndOfTurn => s.grant_until_end_of_turn += 1.0,
                Until::OpponentTurnEnd => s.grant_until_opponent_turn_end += 1.0,
            }
            match receiver {
                GrantReceiver::Field | GrantReceiver::FieldAmulets => s.grant_to_field += 1.0,
                GrantReceiver::Leader => s.grant_to_leader += 1.0,
                GrantReceiver::Reserve => s.grant_to_reserve += 1.0,
                GrantReceiver::Mixed => {
                    s.grant_to_field += 1.0;
                    s.grant_to_leader += 1.0;
                }
                GrantReceiver::Faith => unreachable!("faith grants are counted above"),
            }
            let count = KEYWORD_TABLE
                .iter()
                .filter(|&&(flag, _, _)| keywords.contains(flag))
                .count();
            s.grant_keyword_count += count as f32 / 10.0;
            s.grant_rewrite_count += rewrites.len() as f32 / 10.0;
            match effect.grant_shape(receiver) {
                Some(GrantShape::LeaderBarrier | GrantShape::LeaderShield) => {
                    s.leader_change += 1.0;
                }
                Some(GrantShape::LeaderDamageTakenPlus(n)) if *to == EffectTarget::EnemyLeader => {
                    s.enemy_leader_damage_up += f32::from(n);
                }
                Some(
                    GrantShape::LeaderDamageTakenPlus(_)
                    | GrantShape::FieldKeywords(_)
                    | GrantShape::ReserveKeywords(_)
                    | GrantShape::FaithRewrites,
                )
                | None => {}
            }
        }
        Effect::Lose(target, kw) => {
            walk_target(target, s);
            let count = KEYWORD_TABLE
                .iter()
                .filter(|&&(flag, _, _)| kw.contains(flag))
                .count();
            s.grant_keyword_count += count as f32 / 10.0;
        }
        Effect::GrantText(target, _) | Effect::LoseLastWords(target) => {
            walk_target(target, s);
            s.grant_keyword_count += 0.1;
        }
        Effect::Heal(target, value) => {
            walk_target(target, s);
            let amount = eval_value_max(value, s) as f32 / 10.0;
            s.heal_total += amount;
        }
        Effect::HealToFull(target) => {
            walk_target(target, s);
            s.heal_total += 0.3;
        }
        Effect::Summon(card_id, count) => {
            let c = eval_value_max(count, s).max(0) as f32;
            s.summon_count += c / 10.0;
            if db.contains(*card_id) {
                let summoned = db.get(*card_id);
                let stats = (summoned.atk + summoned.life) as f32 * c;
                s.summon_stats += stats / 10.0;
            }
        }
        Effect::SummonForOpponent(_, count) => {
            s.summon_for_opponent += eval_value_max(count, s).max(0) as f32;
        }
        Effect::AddToHand(_, count) => {
            s.add_to_hand_count += eval_value_max(count, s).max(0) as f32 / 10.0;
        }
        Effect::CopyHandLeft(count) => {
            s.add_to_hand_count += f32::from(*count) / 10.0;
        }
        Effect::Draw(count) => {
            s.draw_total += eval_value_max(count, s).max(0) as f32 / 10.0;
        }
        Effect::DrawHighestCost(filter) => {
            s.draw_total += 0.1;
            walk_filter_fields(filter, s);
        }
        Effect::AddToOpponentHand(_, count) => {
            s.add_to_opponent_hand += eval_value_max(count, s).max(0) as f32 / 10.0;
        }
        Effect::GrantTribes(target, _) => {
            walk_target(target, s);
            s.grant_tribes += 1.0;
        }
        Effect::DrawFiltered(filter, count) => {
            s.draw_total += f32::from(*count) / 10.0;
            walk_filter_fields(filter, s);
        }
        Effect::RaiseMaxPp(count) => {
            s.raise_max_pp_total += f32::from(*count) / 10.0;
        }
        Effect::RecoverPp(count) => {
            s.recover_pp_total += eval_value_max(count, s).max(0) as f32 / 10.0;
        }
        Effect::EvolveTargets(target, _) => {
            walk_target(target, s);
            s.evolve_this = 1.0;
        }
        Effect::Destroy(target) => {
            walk_target(target, s);
            s.destroy_count += 0.1;
        }
        // クレストをすべて消すのも消滅として数える（配置は変えない）。
        Effect::Banish(target) => {
            walk_target(target, s);
            s.banish_count += 0.1;
        }
        Effect::BanishAllCrests => {
            s.banish_count += 0.1;
        }
        // 手札のコストが最小のカードを1枚消滅させる：手札を減らす消滅として数える。
        Effect::BanishCheapestHandCard => {
            s.banish_count += 0.1;
            s.banish_cheapest_hand_card += 1.0;
        }
        Effect::Repeat(n, inner) => {
            for _ in 0..*n {
                walk_effect(db, inner, s);
            }
        }
        Effect::RepeatX(x, inner) => {
            for _ in 0..eval_value_max(x, s).max(0) {
                walk_effect(db, inner, s);
            }
        }
        Effect::Discard(_) => {
            s.discard_count += 0.1;
        }
        Effect::DiscardHandMatching(filter) => {
            s.discard_count += 0.5;
            s.discard_hand_matching += 1.0;
            walk_filter_fields(filter, s);
        }
        Effect::DiscardRandomHandMatching { filter, then } => {
            s.discard_count += 0.1;
            s.discard_random_hand_matching += 1.0;
            walk_filter_fields(filter, s);
            walk_effect(db, then, s);
        }
        Effect::GainCrest { enemy, .. } => {
            s.gain_crest += if *enemy { -1.0 } else { 1.0 };
        }
        Effect::OncePerTurn(inner) => {
            s.conditional = 1.0;
            walk_effect(db, inner, s);
        }
        Effect::DiscardHand => {
            s.discard_count += 0.5;
        }
        Effect::AddCombo(n) => {
            s.combo_gain += f32::from(*n);
        }
        Effect::AddGaugeToHand(n) => {
            s.gauge_gain += f32::from(*n);
        }
        Effect::AddDestroyedCopies { count, .. } => {
            s.add_to_hand_count += f32::from(*count) / 10.0;
        }
        Effect::Remember(target) => walk_target(target, s),
        Effect::RandomHandToDeck(_) | Effect::HandAllToDeck => s.hand_to_deck += 1.0,
        Effect::AddToDeck(_, count) => s.add_to_deck += f32::from(*count) / 10.0,
        Effect::SummonOneOf { enemy, .. } => {
            if *enemy {
                s.summon_for_opponent += 1.0;
            } else {
                s.summon_count += 0.1;
            }
        }
        Effect::SummonDestroyedAmulets { count, .. }
        | Effect::SummonDestroyedFollowers { count, .. } => {
            s.summon_count += f32::from(*count) / 10.0;
        }
        Effect::AddDestroyedHighestCostToDeck => {}
        Effect::SummonDeadCard => s.summon_count += 0.1,
        Effect::Necromancy { cost, then } => {
            s.necromancy += f32::from(*cost) / 10.0;
            s.conditional = 1.0;
            walk_effect(db, then, s);
        }
        Effect::Reanimate(n) => {
            s.reanimate += 1.0;
            s.summon_count += 0.1;
            s.summon_stats += f32::from(*n) / 10.0;
        }
        Effect::AddCemetery(n) => s.cemetery_gain += f32::from(*n) / 10.0,
        Effect::RecoverEp(n) | Effect::RecoverSep(n) => s.recover_ep += f32::from(*n),
        Effect::DamageRandom { amount, .. } => {
            let amount = *amount as f32 / 10.0;
            s.damage_total += amount;
            s.random_damage += amount;
        }
        // デッキから場に出す。
        Effect::DirectSummon => s.summon_count += 0.1,
        // デッキの中身を減らす、置き換える。
        Effect::BanishDeck(banish) => {
            s.deck_dedupe += 1.0;
            if matches!(
                banish,
                cardsim_core::effect::DeckBanish::OriginalCostAtMost(_)
            ) {
                s.banish_deck_original_cost += 1.0;
            }
        }
        Effect::ReplaceDeck(_) | Effect::TransformDeckBottomToVictory => s.deck_dedupe += 1.0,
        Effect::TransformHandAndDeck { .. } => s.transform += 1.0,
        Effect::DiscardHandExcept(_) => walk_effect(db, &Effect::DiscardHand, s),
        // もう一度働く中身は、同じカードの【ファンファーレ】の特徴に含まれる。
        Effect::ActivateOwnFanfare => {}
        Effect::StealCopy(target) => {
            walk_target(target, s);
            s.banish_count += 0.1;
            s.steal_copy += 1.0;
        }
        Effect::DestroyOwnCrest(_) => s.gain_crest -= 1.0,
        // スペルブーストの回数を増やす。値は与える回数。
        Effect::Spellboost(target, value) => {
            walk_target(target, s);
            s.spellboost_total += eval_value_max(value, s) as f32 / 10.0;
        }
        // このカード自身のXを増やす。
        Effect::RaiseX(n) => s.raise_x += f32::from(*n) / 10.0,
        // 自分の場の土の印を増やす。印が無いときに出す欠片は、場に出るカードとして数える。
        Effect::AddEarthSigils { count, .. } => {
            s.sigil_gain += f32::from(*count) / 10.0;
            s.summon_count += 0.1;
        }
        // 自分の場の証拠を減らす。減らす量は値ではなく枚数で書かれている。続きは条件つきで働く。
        Effect::ConsumeSigil { count, then, .. } => {
            s.sigil_spend += f32::from(*count) / 10.0;
            if let Some(then) = then {
                s.conditional = 1.0;
                walk_effect(db, then, s);
            }
        }
        Effect::EarthRite { then, .. } => {
            s.conditional = 1.0;
            walk_effect(db, then, s);
        }
        // 相手プレイヤーに自身のデッキから引かせる。デメリットなので専用の欄に数える。
        Effect::DrawForOpponent(count) => {
            s.opponent_draw += f32::from(*count) / 10.0;
        }
        // 相手プレイヤーのリーダーの最大体力を下げる。
        Effect::LowerEnemyLeaderMaxLife(n) => {
            s.enemy_max_life_down += f32::from(*n) / 10.0;
        }
        // 相手プレイヤーのリーダーの最大体力を半分にする。下げる量は盤面で決まる。
        Effect::HalveEnemyLeaderMaxLife => {
            s.enemy_max_life_down += 1.0;
            s.halve_enemy_leader_max_life += 1.0;
        }
        // 攻撃力と体力が2倍になる。増える量は盤面で決まる。
        Effect::DoubleStats(target) => {
            walk_target(target, s);
            s.double_stats += 1.0;
        }
        Effect::RandomOptions(_, n, options) => {
            s.random_options += f32::from(*n) / 3.0;
            s.conditional = 1.0;
            // 選択肢に含まれる効果をすべて集計する。実行される効果とは区別する。
            for option in options {
                walk_effect(db, option, s);
            }
        }
        // デッキのフォロワーのコピーへの変身。変身として数える（新しい欄は作らない）。
        Effect::TransformAllToDeckFollower => s.transform += 1.0,
        // PP消費を資源コストとして集計して後続の効果も走査する。
        Effect::PayPp { cost, then } => {
            s.pp_cost += f32::from(*cost) / 10.0;
            walk_effect(db, then, s);
        }
        // 信仰値を分配する効果を【信仰】の特徴に数える。
        Effect::SplitFaith => s.faith += 1.0,
        // 相手のフォロワーをランダムに破壊する。その枚数は値から読む。
        Effect::DestroyRandomEnemyFollowers(value) => {
            eval_value_max(value, s);
            s.destroy_count += 0.1;
        }
        // デッキのフォロワー全体を強化する。
        Effect::BuffDeckFollowers(atk, life) => {
            s.buff_atk_total += *atk as f32 / 10.0;
            s.buff_life_total += *life as f32 / 10.0;
            s.deck_buff += 1.0;
        }
        // 自分のデッキの条件に合うカードのコストを変える。デッキ全体に働き、1枚だけではない。
        Effect::ModifyDeckCosts { filter, .. } => {
            s.cost_change += 0.5;
            if let Some(v) = &filter.cost {
                eval_value_max(v, s);
            }
        }
        // デッキで重複するカードを1枚ずつに減らす。デッキを薄くする。
        Effect::DedupeDeck => s.deck_dedupe += 1.0,
        // 相手プレイヤーのリーダーの最大体力を指定値にする効果は、最大体力を下げる効果と同じ欄に数える。
        Effect::SetEnemyLeaderMaxLife(_) => s.enemy_max_life_down += 1.0,
        Effect::DrawFilteredDistinct(_filter, count) => {
            s.draw_total += f32::from(*count) / 10.0;
        }
        // 選んだカードのコピーを自分の場に出す。プレイではないが場にカードが増える。
        Effect::CopyChosenToBoard(_) => {
            s.copy_to_board += 1.0;
            s.summon_count += 0.1;
        }
        // 選んだカードと同名のカード1枚を手札に加える。
        Effect::AddChosenCardToHand(_) => s.add_to_hand_count += 0.1,
        // まだ働いていない能力からランダムに1つ働かせる。
        Effect::RandomUnusedOption(options) => {
            s.random_options += 1.0 / 3.0;
            s.conditional = 1.0;
            for option in options {
                walk_effect(db, option, s);
            }
        }
        // 相手のターン終了まで、対象のコストを変える。
        Effect::ModifyCostUntilOpponentTurnEnd(target, _) => {
            walk_target(target, s);
            s.cost_change += 0.1;
        }
        // 攻撃力や体力を指定値にする効果では、指定値を強化量として数える。
        Effect::SetStats {
            target, atk, life, ..
        } => {
            walk_target(target, s);
            if let Some(atk) = atk {
                s.buff_atk_total += eval_value_max(atk, s) as f32 / 10.0;
            }
            if let Some(life) = life {
                s.buff_life_total += eval_value_max(life, s) as f32 / 10.0;
            }
        }
        // コピーが自分の場に出る枚数を数える。コピーはプレイした扱いにならない。
        Effect::CopyToBoard(target, count) => {
            walk_target(target, s);
            let n = eval_value_max(count, s).max(0) as f32;
            s.copy_to_board += n;
            s.summon_count += n / 10.0;
        }
        // 場で消滅したフォロワーのコピーを1枚、自分の場に出す。枚数は1で、コピー元は場にいない。
        Effect::CopyBanishedToBoard => {
            s.copy_to_board += 1.0;
            s.copy_banished_to_board += 1.0;
            s.summon_count += 0.1;
        }
        Effect::Modes(options) | Effect::InTurn(options) | Effect::NextUnusedOption(options) => {
            // 選択肢に含まれる効果をすべて集計する。実行される効果とは区別する。
            for option in options {
                walk_effect(db, option, s);
            }
        }
    }
}

/// カードの静的特徴を定められた順序の `(name, value)` として出力する。
fn emit_card_features(db: Option<&CardDb>, def: Option<&CardDef>, mut f: impl FnMut(&str, f32)) {
    let default_def = CardDef::default();
    let d = def.unwrap_or(&default_def);

    // 基本のコスト・攻撃力・体力。
    f("card_cost", f32::from(d.cost) / 10.0);
    f("card_atk", d.atk as f32 / 10.0);
    f("card_life", d.life as f32 / 10.0);

    // カードの種類のワンホット。
    let (is_follower, is_spell, is_amulet, is_crest) = match d.kind {
        CardKind::Follower => (1.0, 0.0, 0.0, 0.0),
        CardKind::Spell => (0.0, 1.0, 0.0, 0.0),
        CardKind::Amulet => (0.0, 0.0, 1.0, 0.0),
        CardKind::Crest => (0.0, 0.0, 0.0, 1.0),
    };
    f("card_kind_follower", is_follower);
    f("card_kind_spell", is_spell);
    f("card_kind_amulet", is_amulet);
    f("card_kind_crest", is_crest);

    // クラスのワンホット。名前は英語版のクラス名に合わせる。
    let mut class_oh = [0.0f32; 8];
    class_oh[class_index(d.class)] = 1.0;
    f("card_class_neutral", class_oh[0]);
    f("card_class_forest", class_oh[1]);
    f("card_class_sword", class_oh[2]);
    f("card_class_rune", class_oh[3]);
    f("card_class_dragon", class_oh[4]);
    f("card_class_abyss", class_oh[5]);
    f("card_class_haven", class_oh[6]);
    f("card_class_portal", class_oh[7]);

    // キーワードの特徴は、場に出るときの印から作る。
    let marks = d.marks();
    for &(kw, _, card_field_name) in &KEYWORD_TABLE {
        f(card_field_name, bool_f32(marks.contains(kw)));
    }

    // 誘発の有無と効果・選択条件の走査。
    let mut trig = TriggerFeatures::default();
    let mut eff = EffectSummary::default();
    let mut choice_count = 0usize;
    let mut choice_oh = [0.0f32; CHOICE_FILTERS];

    for ability in &d.abilities {
        trig.add(ability.trigger);
        for spec in &ability.choices {
            choice_count += 1;
            choice_oh[choice_filter_index(spec.filter)] = 1.0;
            eval_value_max(&spec.count, &mut eff);
        }
        if let Some(card_db) = db {
            walk_effect(card_db, &ability.effect, &mut eff);
        }
    }

    if d.rewrites.contains(&Rewrite::SuppressFollowerFanfare) {
        trig.static_[0] = 1.0;
    }
    trig.static_[1] = bool_f32(eff.faith_mode_count_plus > 0.0);
    emit_trigger_features(&mut f, &trig);
    f(
        "card_unplayable",
        bool_f32(d.rewrites.contains(&Rewrite::Unplayable)),
    );
    f(
        "card_engage_cost",
        d.engage_cost().map_or(0.0, |c| f32::from(c) / 10.0),
    );
    f("card_countdown", f32::from(d.countdown.unwrap_or(0)) / 10.0);

    // 効果の要約。
    f("card_damage_total", eff.damage_total);
    f("card_damage_to_enemy_leader", eff.damage_to_enemy_leader);
    f("card_aoe_damage", eff.aoe_damage);
    f("card_buff_atk_total", eff.buff_atk_total);
    f("card_buff_life_total", eff.buff_life_total);
    f("card_grant_keyword_count", eff.grant_keyword_count);
    f("card_grant_rewrite_count", eff.grant_rewrite_count);
    f("card_grant_to_field", eff.grant_to_field);
    f("card_grant_to_leader", eff.grant_to_leader);
    f("card_grant_to_reserve", eff.grant_to_reserve);
    f("card_grant_permanent", eff.grant_permanent);
    f("card_grant_until_end_of_turn", eff.grant_until_end_of_turn);
    f(
        "card_grant_until_opponent_turn_end",
        eff.grant_until_opponent_turn_end,
    );
    f("card_heal_total", eff.heal_total);
    f("card_summon_count", eff.summon_count);
    f("card_summon_stats", eff.summon_stats);
    f("card_summon_for_opponent", eff.summon_for_opponent);
    f("card_add_to_hand_count", eff.add_to_hand_count);
    f("card_draw_total", eff.draw_total);
    f("card_raise_max_pp_total", eff.raise_max_pp_total);
    f("card_evolve_this", eff.evolve_this);
    f("card_conditional", eff.conditional);
    f("card_random_damage", eff.random_damage);
    f("card_destroy_count", eff.destroy_count);
    f("card_banish_count", eff.banish_count);
    f("card_recover_pp_total", eff.recover_pp_total);
    f("card_discard_count", eff.discard_count);
    f("card_countdown_change", eff.countdown_change);
    f("card_cost_change", eff.cost_change);
    f("card_gain_crest", eff.gain_crest);
    f("card_combo", eff.combo);
    f("card_combo_gain", eff.combo_gain);
    f("card_split_damage", eff.split_damage);
    f("card_bounce", eff.bounce);
    f("card_put_from_hand", eff.put_from_hand);
    f("card_put_on_board", eff.put_on_board);
    f("card_hand_to_deck", eff.hand_to_deck);
    f("card_gauge_gain", eff.gauge_gain);
    f("card_transform", eff.transform);
    f("card_leader_change", eff.leader_change);
    f("card_faith", eff.faith);
    f("card_has_faith", bool_f32(d.faith.is_some()));
    // 【スペルブースト時】の有無は各カードのスクリプトが書き込む（`CardDef::has_spellboost`）。
    f("card_has_spellboost", bool_f32(d.has_spellboost));
    // 【土の印】を持つアミュレットかはデータのタイプ8から読む。
    f(
        "card_is_earth_sigil",
        bool_f32(d.sigil_kind() == Some(SigilKind::EarthSigil)),
    );
    // 【証拠】を持つアミュレットかはデータのタイプ21から読む。
    f(
        "card_is_clue",
        bool_f32(d.sigil_kind() == Some(SigilKind::Clue)),
    );
    f("card_lose_abilities", eff.lose_abilities);
    f("card_enemy_leader_damage_up", eff.enemy_leader_damage_up);
    f("card_necromancy", eff.necromancy);
    f("card_reanimate", eff.reanimate);
    f("card_cemetery_gain", eff.cemetery_gain);
    f("card_recover_ep", eff.recover_ep);
    f("card_steal_copy", eff.steal_copy);
    f("card_add_to_deck", eff.add_to_deck);
    f("card_spellboost_total", eff.spellboost_total);
    f("card_raise_x", eff.raise_x);
    f("card_sigil_gain", eff.sigil_gain);
    f("card_sigil_spend", eff.sigil_spend);
    f("card_opponent_draw", eff.opponent_draw);
    f("card_enemy_max_life_down", eff.enemy_max_life_down);
    f("card_double_stats", eff.double_stats);
    f("card_random_options", eff.random_options);
    f("card_pp_cost", eff.pp_cost);
    f("card_buff_deck", eff.deck_buff);
    f("card_deck_dedupe", eff.deck_dedupe);
    f("card_copy_to_board", eff.copy_to_board);
    f(
        "card_banish_cheapest_hand_card",
        eff.banish_cheapest_hand_card,
    );
    f("card_copy_banished_to_board", eff.copy_banished_to_board);
    f("card_target_amulets", eff.target_amulets);
    f("card_target_amulets_of_tribe", eff.target_amulets_of_tribe);
    f("card_random_ally_of_tribe", eff.random_ally_of_tribe);
    f(
        "card_cond_this_atk_less_than_life",
        eff.this_atk_less_than_life,
    );
    f(
        "card_cond_this_atk_greater_than_life",
        eff.this_atk_greater_than_life,
    );
    f(
        "card_cond_acted_amulet_this_turn",
        eff.acted_amulet_this_turn,
    );
    f("card_cond_acted_clue_this_turn", eff.acted_clue_this_turn);
    f(
        "card_cond_own_cards_of_original_cost",
        eff.own_cards_of_original_cost,
    );
    f("card_discard_hand_matching", eff.discard_hand_matching);
    f(
        "card_discard_random_hand_matching",
        eff.discard_random_hand_matching,
    );
    f(
        "card_halve_enemy_leader_max_life",
        eff.halve_enemy_leader_max_life,
    );
    f("card_filter_fusion", eff.filter_fusion);
    f("card_filter_original_cost", eff.filter_original_cost);
    f(
        "card_banish_deck_original_cost",
        eff.banish_deck_original_cost,
    );
    f("card_x_discarded_count", eff.x_discarded_count);
    f(
        "card_x_enemy_leader_missing_life",
        eff.x_enemy_leader_missing_life,
    );
    f(
        "card_target_leftmost_followers",
        eff.target_leftmost_followers,
    );
    f("card_swap_stats", eff.swap_stats);
    f("card_add_to_opponent_hand", eff.add_to_opponent_hand);
    f("card_grant_tribes", eff.grant_tribes);
    f(
        "card_cond_leader_damaged_this_turn",
        eff.leader_damaged_this_turn,
    );
    // 【アクセラレート】・【結晶】の有無と最小コスト。
    // スペル・アミュレットの別形態ごとにコストの最小値を取る。
    let form_cost = |kind: CardKind| {
        db.and_then(|db| {
            d.alt_forms
                .iter()
                .filter(|&&f| db.contains(f) && db.get(f).kind == kind)
                .map(|&f| db.get(f).cost)
                .min()
        })
    };
    let accel_cost = form_cost(CardKind::Spell);
    let crystal_cost = form_cost(CardKind::Amulet);
    f("card_has_accelerate", bool_f32(accel_cost.is_some()));
    f(
        "card_accelerate_cost",
        accel_cost.map_or(0.0, |c| f32::from(c) / 10.0),
    );
    f("card_has_crystal", bool_f32(crystal_cost.is_some()));
    f(
        "card_crystal_cost",
        crystal_cost.map_or(0.0, |c| f32::from(c) / 10.0),
    );

    // 選択条件の特徴。
    f("card_choice_count", choice_count as f32 / 3.0);
    f("card_choice_enemy_follower", choice_oh[0].max(choice_oh[5]));
    f("card_choice_other_ally_follower", choice_oh[1]);
    f("card_choice_ally_hand", choice_oh[2]);
    f("card_choice_ally_follower", choice_oh[3]);
    f("card_choice_mode", choice_oh[4]);
    f("card_choose_leader", choice_oh[5]);
    f("card_choice_board_card", choice_oh[6]);

    // 【エンハンス】の有無とコスト。
    let has_enhance = !d.enhance.is_empty();
    let max_enhance = f32::from(d.enhance.iter().copied().max().unwrap_or(0)) / 10.0;
    f("card_has_enhance", bool_f32(has_enhance));
    f("card_max_enhance", max_enhance);
}

fn compute_card_features(db: &CardDb, def: &CardDef) -> [f32; CARD_FEATS] {
    let mut out = [0.0f32; CARD_FEATS];
    let mut idx = 0;
    emit_card_features(Some(db), Some(def), |_, val| {
        out[idx] = val;
        idx += 1;
    });
    assert_eq!(idx, CARD_FEATS);
    out
}

// ----- Sink の抽象（SpecBuilder と SliceSink が共有） -----------------------

trait Sink {
    fn begin_segment(&mut self, name: &'static str);
    fn begin_elem(&mut self, idx: usize);
    fn push(&mut self, name: &str, val: f32);
    fn push_card_feats(&mut self, feats: &[f32; CARD_FEATS]);
    fn end_segment(&mut self);
    fn push_card(&mut self, slot_name: &'static str, vocab_idx: i32);
}

#[derive(Default)]
struct SpecBuilder {
    float_len: usize,
    segments: Vec<Segment>,
    card_slot_names: Vec<String>,
    recording_fields: bool,
}

impl SpecBuilder {
    fn finish(self) -> Spec {
        Spec {
            float_len: self.float_len,
            card_slots: self.card_slot_names.len(),
            segments: self.segments,
            card_slot_names: self.card_slot_names,
        }
    }
}

impl Sink for SpecBuilder {
    fn begin_segment(&mut self, name: &'static str) {
        self.segments.push(Segment {
            name: name.to_string(),
            offset: self.float_len,
            len: 0,
            fields: Vec::new(),
        });
    }

    fn begin_elem(&mut self, idx: usize) {
        self.recording_fields = idx == 0;
    }

    fn push(&mut self, name: &str, _val: f32) {
        self.float_len += 1;
        if self.recording_fields {
            self.segments
                .last_mut()
                .expect("active segment")
                .fields
                .push(name.to_string());
        }
    }

    fn push_card_feats(&mut self, _feats: &[f32; CARD_FEATS]) {
        emit_card_features(None, None, |name, _| {
            self.push(name, 0.0);
        });
    }

    fn end_segment(&mut self) {
        let seg = self.segments.last_mut().expect("active segment");
        seg.len = self.float_len - seg.offset;
        self.recording_fields = false;
    }

    fn push_card(&mut self, slot_name: &'static str, _vocab_idx: i32) {
        self.card_slot_names.push(slot_name.to_string());
    }
}

struct SliceSink<'a> {
    floats: &'a mut [f32],
    cards: &'a mut [i32],
    float_pos: usize,
    card_pos: usize,
}

impl Sink for SliceSink<'_> {
    #[inline(always)]
    fn begin_segment(&mut self, _name: &'static str) {}

    #[inline(always)]
    fn begin_elem(&mut self, _idx: usize) {}

    #[inline(always)]
    fn push(&mut self, _name: &str, val: f32) {
        self.floats[self.float_pos] = val;
        self.float_pos += 1;
    }

    #[inline(always)]
    fn push_card_feats(&mut self, feats: &[f32; CARD_FEATS]) {
        self.floats[self.float_pos..self.float_pos + CARD_FEATS].copy_from_slice(feats);
        self.float_pos += CARD_FEATS;
    }

    #[inline(always)]
    fn end_segment(&mut self) {}

    #[inline(always)]
    fn push_card(&mut self, _slot_name: &'static str, vocab_idx: i32) {
        self.cards[self.card_pos] = vocab_idx;
        self.card_pos += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::{KEYWORD_TABLE, OPPONENT_TURN_END_KEYWORD_NAMES, OWN_TURN_END_KEYWORD_NAMES};
    use cardsim_core::Keywords;

    /// 欄の表が `Keywords::ALL` の各キーワードを1回ずつ、ビットの順に持つ。
    /// 期限つきの欄とカードの特徴の欄は、場のキーワードの欄と同じ接尾辞を使う。
    #[test]
    fn every_keyword_has_its_fields_in_bit_order() {
        for (index, (keyword, field_name, card_field_name)) in KEYWORD_TABLE.iter().enumerate() {
            assert_eq!(
                *keyword,
                Keywords::ALL[index],
                "{field_name} is not the keyword at {index}"
            );
            assert_eq!(*card_field_name, alloc::format!("card_{field_name}"));
            let suffix = field_name
                .strip_prefix("kw_")
                .expect("a keyword field name starts with kw_");
            assert_eq!(
                OWN_TURN_END_KEYWORD_NAMES[index],
                alloc::format!("kw_until_own_turn_end_{suffix}")
            );
            assert_eq!(
                OPPONENT_TURN_END_KEYWORD_NAMES[index],
                alloc::format!("kw_until_opponent_turn_end_{suffix}")
            );
        }
    }
}
