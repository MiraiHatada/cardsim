//! [`Game`] の状態を固定長のニューラルネットワークの入力に写す観測の数値化。
//!
//! カードの特徴は [`CardDef`] と [`Effect`] の木構造から自動で作る。
//! 列挙の `match` は網羅的（ワイルドカードのケースなし）なので、`cardsim-core` に新しい型を足すと特徴を更新するまでこのクレートはコンパイルエラーになる。

#![no_std]

extern crate alloc;

use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

use cardsim_core::effect::Target as EffectTarget;
use cardsim_core::{
    Action, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Class, Cond, Effect, Evolution, Game,
    Keywords, Phase, Pick, Seat, SigilKind, Target as ActionTarget, Tribes, Trigger, Unit,
    UnordMap, Value,
    effect::MAX_MODES,
    state::{Activation, MAX_BOARD, MAX_HAND, Pending},
};

/// 観測の配置の版。欄の意味か、カードIDの添え字の対応が変わったら上げる。
///
/// `lost_last_words` は印刷された【ラストワード】の喪失、`lost_abilities` は印刷された能力すべての喪失を表す。
/// 相手のユニットの付与と喪失は、場で受けた分だけを出す。手札で受けた分は見えない。
/// `option_0_used`…`option_7_used` は働いた選択肢（`Unit::options_used`・`Crest::options_used`）で、働いた能力の表示として両者に見える [rule:visible.random-option]。
/// 場とリーダーエリアの公開の欄で、`InTurn` のクレストの働いた段も含む。
/// その段はターンの中で働いた回数で決まり、働いた効果は場に見えるので、公開の盤面から数えられる。
pub const ENCODING_VERSION: u32 = 49;

/// 場の枠を誰が見ているか。自分のユニットだけ、行動の可否と手札で受けた変化を出す。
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
pub const CARD_FEATS: usize = 192;

const ZERO_CARD_FEATS: [f32; CARD_FEATS] = [0.0; CARD_FEATS];

/// キーワードの欄の名前。並びは `Keywords::ALL` と同じビットの順。
///
/// 1つのキーワードにつき、ターン終了までのビットの欄・場のカードの欄・カードの特徴の欄。
const KEYWORD_TABLE: [(Keywords, &str, &str, &str); Keywords::COUNT] = [
    (Keywords::WARD, "temp_kw_ward", "kw_ward", "card_kw_ward"),
    (
        Keywords::STORM,
        "temp_kw_storm",
        "kw_storm",
        "card_kw_storm",
    ),
    (Keywords::RUSH, "temp_kw_rush", "kw_rush", "card_kw_rush"),
    (Keywords::BANE, "temp_kw_bane", "kw_bane", "card_kw_bane"),
    (
        Keywords::DRAIN,
        "temp_kw_drain",
        "kw_drain",
        "card_kw_drain",
    ),
    (
        Keywords::AMBUSH,
        "temp_kw_ambush",
        "kw_ambush",
        "card_kw_ambush",
    ),
    (
        Keywords::INTIMIDATE,
        "temp_kw_intimidate",
        "kw_intimidate",
        "card_kw_intimidate",
    ),
    (Keywords::AURA, "temp_kw_aura", "kw_aura", "card_kw_aura"),
    (
        Keywords::BARRIER,
        "temp_kw_barrier",
        "kw_barrier",
        "card_kw_barrier",
    ),
    (
        Keywords::DOUBLE_ATTACK,
        "temp_kw_double_attack",
        "kw_double_attack",
        "card_kw_double_attack",
    ),
    (
        Keywords::CANNOT_ATTACK,
        "temp_kw_cannot_attack",
        "kw_cannot_attack",
        "card_kw_cannot_attack",
    ),
    (
        Keywords::INDESTRUCTIBLE,
        "temp_kw_indestructible",
        "kw_indestructible",
        "card_kw_indestructible",
    ),
    (
        Keywords::TRIPLE_ATTACK,
        "temp_kw_triple_attack",
        "kw_triple_attack",
        "card_kw_triple_attack",
    ),
    (
        Keywords::IGNORE_WARD,
        "temp_kw_ignore_ward",
        "kw_ignore_ward",
        "card_kw_ignore_ward",
    ),
    (
        Keywords::BANISH_ON_LEAVE,
        "temp_kw_banish_on_leave",
        "kw_banish_on_leave",
        "card_kw_banish_on_leave",
    ),
    (
        Keywords::DAMAGE_CAP_3,
        "temp_kw_damage_cap_3",
        "kw_damage_cap_3",
        "card_kw_damage_cap_3",
    ),
    // 相手の選択を狭める（(card:90074120)）。行動のマスクに出るので、このビットは `Agent` の入力にも対象選択の制限を含める。
    (
        Keywords::CHOICE_LOCK,
        "temp_kw_choice_lock",
        "kw_choice_lock",
        "card_kw_choice_lock",
    ),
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
            .map(<[f32; 192]>::as_slice)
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
        let viewer_to_move = game.deciding_seat() == Some(viewer);
        // 選択中であることと選択の種類は、選ぶプレイヤーの相手には出さない [rule:fusion.target-while-choosing] [rule:choose.pending-hidden]。
        let hides_choosing = matches!(game.phase, Phase::Choosing(_)) && !viewer_to_move;
        let phase_oh = match game.phase {
            Phase::Mulligan(_) => [1.0, 0.0, 0.0, 0.0],
            Phase::Main(_) => [0.0, 1.0, 0.0, 0.0],
            // 相手にはメインの段階として出す。
            Phase::Choosing(_) if hides_choosing => [0.0, 1.0, 0.0, 0.0],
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
        if !hides_choosing
            && matches!(game.phase, Phase::Choosing(_))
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
        encode_player(me, game.turn, me.extra_pp_armed, sink);
        sink.end_segment();

        // 3. 相手
        let opp = game.player(viewer.other());
        sink.begin_segment("opp");
        sink.begin_elem(0);
        // 有効化は消費が確定するまで相手に見えない [rule:extra-pp.arm-hidden]。
        encode_player(opp, game.turn, false, sink);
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
            self.encode_board_slot(db, game.turn, unit, SlotView::OPPONENT, slot_name, sink);
        }
        sink.end_segment();

        // 7. 自分の手札（9枠）
        sink.begin_segment("my_hand");
        for (i, &slot_name) in MY_HAND_SLOT_NAMES.iter().enumerate() {
            sink.begin_elem(i);
            if let Some(hc) = me.hand.get(i) {
                let (cost, raw_cost) = if db.contains(hc.card) {
                    // 手札でのコスト変更を含む現在のコスト。生の値は負を残す（表示と支払いは0として扱う） [rule:cost.negative]。
                    let def = db.get(hc.card);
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
                sink.push("temp_cost_mod", hc.state.temp_cost_mod as f32 / 10.0);
                sink.push("atk_mod", hc.atk_mod_total() as f32 / 10.0);
                sink.push("life_mod", hc.life_mod_total() as f32 / 10.0);
                sink.push(
                    "gauge",
                    (me.turns_taken + u32::from(hc.state.evolutions_seen)) as f32 / 15.0,
                );
                // スペルブーストの回数は相手に見えないので、自分側の手札の欄にだけ出す [rule:spellboost.count-hidden]。
                sink.push("spellboosts", f32::from(hc.state.spellboosts) / 10.0);
                sink.push("playable", bool_f32(legal.playable_hand[i]));
                sink.push("choosable", bool_f32(legal.choosable_hand[i]));
                sink.push("can_fuse", bool_f32(legal.can_fuse[i]));
                sink.push("fused_kinds", hc.fused_kinds(db) as f32 / 3.0);
                sink.push_card_feats(self.card_features_array(hc.card));
                sink.push_card(slot_name, self.vocab.index(hc.card) as i32);
            } else {
                sink.push("present", 0.0);
                sink.push("cost", 0.0);
                sink.push("raw_cost", 0.0);
                sink.push("temp_cost_mod", 0.0);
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
                    played_as.unwrap_or(card.card),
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
                    .map(|h| (h.card, false, false, 0, mode_picked(p))),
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
            sink.push("life", u.life as f32 / 10.0);
            sink.push("max_life", u.max_life as f32 / 10.0);
            for &(kw, _, field_name, _) in &KEYWORD_TABLE {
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
            // 印の数はカードの右下に出る公開情報 [rule:earth-sigil.enter] [rule:evidence.enter]。
            sink.push("sigils", f32::from(u.sigils) / 10.0);
            // 印の種類も、場のカードを見れば分かる公開情報。土の印はタイプ8、証拠は21。
            let sigil_kind = db.get(u.card).sigil_kind();
            sink.push(
                "sigil_earth",
                bool_f32(sigil_kind == Some(SigilKind::EarthSigil)),
            );
            sink.push("sigil_clue", bool_f32(sigil_kind == Some(SigilKind::Clue)));
            sink.push("can_engage", bool_f32(can_engage));
            sink.push("seq_step", f32::from(u.seq_step) / 3.0);
            // 働いた選択肢は、働いた能力の表示として両者に見える [rule:visible.random-option]。
            for (i, name) in OPTION_USED_NAMES.iter().enumerate() {
                sink.push(name, bool_f32(u.options_used & (1u8 << i) != 0));
            }
            // ユニットに与えられたテキストと、それが働く時期。
            let granted = if own {
                &u.granted[..]
            } else {
                u.board_granted()
            };
            let (granted_count, granted_flags) = granted_texts(db, granted);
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
            // ターン終了までの `atk`・`keywords` の部分。このターンが終わると消える。
            sink.push("temp_atk", u.temp_atk as f32 / 10.0);
            for &(kw, temp_name, _, _) in &KEYWORD_TABLE {
                sink.push(temp_name, bool_f32(u.temp_keywords.contains(kw)));
            }
            sink.push(
                "opp_turn_kw_cannot_attack",
                bool_f32(u.opp_turn_keywords.contains(Keywords::CANNOT_ATTACK)),
            );
            sink.push_card_feats(self.card_features_array(u.card));
            sink.push_card(slot_name, self.vocab.index(u.card) as i32);
        } else {
            sink.push("present", 0.0);
            sink.push("atk", 0.0);
            sink.push("life", 0.0);
            sink.push("max_life", 0.0);
            for &(_, _, field_name, _) in &KEYWORD_TABLE {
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
            sink.push("temp_atk", 0.0);
            for &(_, temp_name, _, _) in &KEYWORD_TABLE {
                sink.push(temp_name, 0.0);
            }
            sink.push("opp_turn_kw_cannot_attack", 0.0);
            sink.push_card_feats(&ZERO_CARD_FEATS);
            sink.push_card(slot_name, 0);
        }
    }
}

/// 場のカードに与えられたテキストのフラグ名。`granted_texts` の出力順。
const GRANTED_TEXT_NAMES: [&str; 5] = [
    "granted_last_words",
    "granted_turn_end_own",
    "granted_turn_end_opponent",
    "granted_turn_end_any",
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
    game_turn: u32,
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
        bool_f32(p.attacked_leader_this_turn),
    );
    sink.push(
        "attacked_leader_last_turn",
        bool_f32(p.attacked_leader_last_turn),
    );
    sink.push("deck", p.deck.len() as f32 / 40.0);
    sink.push("hand", p.hand.len() as f32 / 9.0);
    sink.push("cemetery", p.cemetery as f32 / 40.0);
    sink.push("banished", p.banished.len() as f32 / 40.0);
    sink.push("board", p.board.len() as f32 / 5.0);
    sink.push("turns_taken", p.turns_taken as f32 / 10.0);
    // 公開情報：デッキ全体のコストを半分にする効果をプレイした回数。
    sink.push("deck_cost_halvings", f32::from(p.deck_cost_halvings));
    sink.push("followers_entered", f32::from(p.followers_entered) / 20.0);
    // 公開情報：ゲームが【コンボ】の数を表示する。
    sink.push("combo", f32::from(p.combo) / 5.0);
    // 公開情報：このターンに【アクト】したアミュレットがあるか、その中に証拠のアミュレットがあるか。
    sink.push(
        "engaged_amulet_this_turn",
        bool_f32(p.engaged_amulet_this_turn),
    );
    sink.push(
        "engaged_clue_this_turn",
        bool_f32(p.engaged_amulets_this_turn.matches(Tribes::CLUE)),
    );
    // 公開情報：アーティファクトが場に出たのを両プレイヤーが見た。
    sink.push("artifact_kinds", p.artifacts_entered.len() as f32 / 5.0);
    sink.push(
        "leader_shielded",
        bool_f32(game_turn <= p.leader_shielded_until),
    );
    sink.push(
        "leader_damage_taken_bonus",
        f32::from(p.leader_damage_taken_bonus) / 3.0,
    );
    // リーダーが【バリア】を持つ（(card:10362210)）。公開情報で、フォロワーの【バリア】と同じ。
    sink.push("leader_barrier", bool_f32(p.leader_barrier));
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

/// 付与された能力数を3で正規化した値と誘発種別ごとの有無（公開情報）。
/// フラグの順序はこの関数の `match` の割り当てに対応する。
fn granted_texts(db: &CardDb, granted: &[(CardId, u8)]) -> (f32, [bool; 5]) {
    let mut flags = [false; 5];
    for &(card, ai) in granted {
        let slot = match db.get(card).abilities[usize::from(ai)].trigger {
            Trigger::Granted => 0,
            Trigger::GrantedOwnTurnEnd => 1,
            Trigger::GrantedOpponentTurnEnd => 2,
            Trigger::GrantedTurnEnd => 3,
            _ => 4,
        };
        flags[slot] = true;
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

fn trigger_index(trigger: Trigger) -> usize {
    match trigger {
        Trigger::Fanfare => 0,
        Trigger::Spell => 1,
        Trigger::LastWords => 2,
        Trigger::Evolve => 3,
        Trigger::SuperEvolve => 4,
        Trigger::AnyEvolution => 5,
        Trigger::OwnTurnEnd => 6,
        Trigger::AllyFollowerEnters(_) => 7,
        Trigger::Discarded => 8,
        Trigger::Strike => 9,
        Trigger::Engage(_) => 10,
        Trigger::InHandAllySuperEvolved => 11,
        Trigger::Drawn => 12,
        Trigger::Granted => 13,
        Trigger::OwnTurnStart => 14,
        Trigger::OwnLeaderHealed => 15,
        Trigger::AllyFollowerAttacks(_) => 16,
        Trigger::EnhancedPlay => 17,
        Trigger::SpellPlayed => 18,
        Trigger::EnemyFollowerEnters => 19,
        Trigger::InHandAllyEvolved => 20,
        Trigger::InHandOwnTurnEnd => 21,
        Trigger::InHandCardPlayed => 22,
        Trigger::StatRaised => 23,
        Trigger::ThisEnters => 24,
        Trigger::OpponentTurnEnd => 25,
        Trigger::Clash => 26,
        Trigger::Fused => 27,
        Trigger::AllyFollowerPlayed => 28,
        Trigger::AllyAmuletEngaged => 29,
        Trigger::InHandAllyAmuletEngaged(_) => 30,
        Trigger::AllyDrew => 31,
        Trigger::AllyAmuletDestroyed => 32,
        Trigger::CardDestroyed(_) => 33,
        Trigger::AllyFollowerAttacksFollower(_) => 16,
        Trigger::NoFollowerFanfare => 34,
        Trigger::Spellboosted => 35,
        Trigger::InHandEarthRite => 36,
        Trigger::InHandAllyCardEnters(_) => 37,
        // スペルをプレイしたときと同じ出来事。タイプの絞り込みは能力の中にあり、特徴にはしない。
        Trigger::SpellPlayedOfTribe(_) => 18,
        Trigger::AllyFollowerEvolved => 38,
        Trigger::AllyFollowerEntersOriginalCostAtLeast(_) => 39,
        Trigger::InHandAllyFollowerEntersOriginalCostAtLeast(_) => 40,
        Trigger::EnemyFollowerAttacksLeaderWith(_) => 41,
        // 誘発の種類ごとに別の特徴に数える。
        Trigger::AllyFollowerLeft => 42,
        Trigger::InHandEnemySuperEvolved => 43,
        Trigger::EnemyFollowerLifeLowered => 44,
        Trigger::SurvivedDamage => 45,
        Trigger::AllyFollowerSurvivedDamage => 46,
        Trigger::AllyFollowerDestroyedWithKeyword(_) => 47,
        Trigger::LootPlayedOrFused => 48,
        Trigger::AllyFollowerPlayedCostChanged => 49,
        // 超進化したのが他の味方フォロワーなら働く。超進化した本人では働かない。
        Trigger::OtherAllyFollowerSuperEvolved => 50,
        // 自身の融合時の誘発と `Effect::GrantText` の特徴。
        Trigger::AllyFused => 51,
        Trigger::GrantedOwnTurnEnd => 52,
        Trigger::GrantedOpponentTurnEnd => 53,
        Trigger::GrantedTurnEnd => 54,
        // デッキで働く【直接召喚】と、それに続く能力。
        Trigger::DeckOwnTurnStart => 55,
        Trigger::DeckOwnTurnEnd => 56,
        Trigger::DirectSummoned => 57,
        // 【信仰】が持つ、選ぶ【モード】の数を増やす常時の能力。
        Trigger::ModeCountPlusOne => 58,
        Trigger::AllyCardPlayedSameCostOnBoard => 59,
        Trigger::CrestGained => 60,
        // 場で消滅したときに働く能力。
        Trigger::BanishedFromField => 61,
        // 場で消滅したことを見張る側（持ち主のカード／相手のフォロワー）。消滅する側の `BanishedFromField` とは別の特徴に数える。
        Trigger::AllyCardBanishedFromField => 62,
        Trigger::EnemyFollowerBanishedFromField => 63,
        // アミュレット素材の融合の見張り。素材の種類で絞らない形とは別の特徴に数える。
        Trigger::AllyFusedAmulet => 64,
    }
}

const TRIGGERS: usize = 65;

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
    /// 【コンボ】の数を読む（条件か X）。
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
            lose_abilities,
            enemy_leader_damage_up,
            necromancy,
            reanimate,
            cemetery_gain,
            recover_ep,
            steal_copy,
            add_to_deck,
            spellboost_total,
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
        | Cond::EngagedDamaged
        | Cond::SubjectOriginalCostIs(_)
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
        | Cond::SubjectCostIn(_)
        | Cond::SubjectSuperEvolved
        | Cond::SubjectNamed(_)
        | Cond::SubjectClass(_)
        | Cond::HandSameCostAtLeast(_)
        | Cond::OwnLifeAboveEnemy
        | Cond::OwnLastWordsCard
        | Cond::SpellboostsAtLeast(_)
        | Cond::EnteredThisBattleNamedAtLeast(_, _)
        // 手札・クレストの数と場の名前を見る条件は、値の特徴に含める。
        | Cond::OwnNamedOnBoard(_)
        | Cond::BothMaxPpAtLeast(_)
        | Cond::NoAllyFollowerAttackedThisTurn
        | Cond::ThisLifeAtMost(_)
        | Cond::SubjectHasKeyword(_)
        | Cond::HandCountAtLeast(_)
        // これ自身の進化の状態を見る条件（値の特徴に含める）。
        | Cond::ThisSuperEvolved
        // バトル全体の記録と場の元のコストを見る条件。
        | Cond::BattleEvolvesAtLeast(_)
        | Cond::PlayedOriginalCostsInclude(_)
        | Cond::OtherCardOfOriginalCostOnBoard(_) => {}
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
        | Value::DeckBanishedCount => 3,
        // 「Xはこれで捨てた枚数」と「Xは相手リーダーの失った体力」は、ほかの値と区別する（どちらも典型値は3だが、Xの出どころがカードの特徴に残る）。
        Value::DiscardedCount => {
            s.x_discarded_count = 1.0;
            3
        }
        Value::EnemyLeaderMissingLife => {
            s.x_enemy_leader_missing_life = 1.0;
            3
        }
        // 回数はゲームが進むと増える。スペルブーストされた Xはこの程度が典型。
        Value::SpellboostsFrom(start) => start + 3,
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
        | EffectTarget::Engaged
        | EffectTarget::MaxLifeFollowers
        | EffectTarget::MaxLifeLeaders
        | EffectTarget::RandomEnemyMaxAtk(..)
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
                | EffectTarget::RandomEnemyFollowersWith(_, n)
                | EffectTarget::RandomEnemyFollowersExceptEngaged(n)
                | EffectTarget::RandomOtherFollowers(n) => {
                    s.random_damage += amount * f32::from(*n);
                }
                // 相手の場の攻撃力が n以下のフォロワーをランダムに選ぶ。その枚数は値から読む。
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
        Effect::TransformInHand(_) | Effect::TransformChosenToEnemyDeckCopy(_) => {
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
        Effect::RaiseEnemyLeaderDamageTaken(n) => s.enemy_leader_damage_up += f32::from(*n),
        Effect::PayFaith { then, .. } => {
            s.faith += 1.0;
            walk_effect(db, then, s);
        }
        Effect::GrantFaith(_) => s.faith += 1.0,
        Effect::SetOwnLeaderMaxLife(_) | Effect::ShieldOwnLeaderUntilOpponentTurnEnd => {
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
        Effect::Grant(target, kw)
        | Effect::GrantUntilEndOfTurn(target, kw)
        | Effect::GrantUntilOpponentTurnEnd(target, kw)
        | Effect::Lose(target, kw) => {
            walk_target(target, s);
            let count = KEYWORD_TABLE
                .iter()
                .filter(|&&(flag, _, _, _)| kw.contains(flag))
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
        Effect::ReplaceDeck(_) | Effect::WinOnDeckOut => s.deck_dedupe += 1.0,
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
        // リーダーに【バリア】を与える。
        Effect::GrantLeaderBarrier => s.leader_change += 1.0,
        // 相手プレイヤーのリーダーの最大体力を nにする。下げる形と同じ欄に数える。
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
        // それは攻撃力か体力が nになる。変化の量は値から読む。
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
        // これのコピーを n枚自分の場に出す。プレイではないが場にカードが増える。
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
        Effect::Modes(options) | Effect::InTurn(options) => {
            // 選択肢に含まれる効果をすべて集計する。実行される効果とは区別する。
            for option in options {
                walk_effect(db, option, s);
            }
        }
    }
}

/// カードの静的特徴を定められた順序の `(name, value)` として出力する。
fn emit_card_features(
    db: Option<&CardDb>,
    def: Option<&CardDef>,
    mut f: impl FnMut(&'static str, f32),
) {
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

    // クラスのワンホット。名前は英語版のクラス名に合わせる [arch:naming.external-names]。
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

    // キーワードのビット。
    for &(kw, _, _, card_field_name) in &KEYWORD_TABLE {
        f(card_field_name, bool_f32(d.keywords.contains(kw)));
    }

    // 誘発の有無と効果・選択条件の走査。
    let mut trig_oh = [0.0f32; TRIGGERS];
    let mut in_hand_amulet_clue = 0.0f32;
    let mut eff = EffectSummary::default();
    let mut choice_count = 0usize;
    let mut choice_oh = [0.0f32; CHOICE_FILTERS];

    for ability in &d.abilities {
        trig_oh[trigger_index(ability.trigger)] = 1.0;
        // 手札で働く【アクト】の誘発を証拠のアミュレットに絞るか。trig_oh[30] は絞らない形と共有する。
        if let Trigger::InHandAllyAmuletEngaged(tribe) = ability.trigger
            && tribe.matches(Tribes::CLUE)
        {
            in_hand_amulet_clue = 1.0;
        }
        for spec in &ability.choices {
            choice_count += 1;
            choice_oh[choice_filter_index(spec.filter)] = 1.0;
            eval_value_max(&spec.count, &mut eff);
        }
        if let Some(card_db) = db {
            walk_effect(card_db, &ability.effect, &mut eff);
        }
    }

    f("card_trig_fanfare", trig_oh[0]);
    f("card_trig_spell", trig_oh[1]);
    f("card_trig_last_words", trig_oh[2]);
    f("card_trig_evolve", trig_oh[3]);
    f("card_trig_super_evolve", trig_oh[4]);
    f("card_trig_evolved", trig_oh[5]);
    f("card_trig_own_turn_end", trig_oh[6]);
    f("card_trig_ally_enters", trig_oh[7]);
    f("card_trig_discarded", trig_oh[8]);
    f("card_trig_strike", trig_oh[9]);
    f("card_trig_engage", trig_oh[10]);
    f("card_trig_in_hand_super_evolved", trig_oh[11]);
    f("card_trig_drawn", trig_oh[12]);
    f("card_trig_granted", trig_oh[13]);
    f("card_trig_own_turn_start", trig_oh[14]);
    f("card_trig_own_leader_healed", trig_oh[15]);
    f("card_trig_ally_attacks", trig_oh[16]);
    f("card_trig_enhanced_play", trig_oh[17]);
    f("card_trig_spell_played", trig_oh[18]);
    f("card_trig_enemy_follower_enters", trig_oh[19]);
    f("card_trig_in_hand_evolved", trig_oh[20]);
    f("card_trig_in_hand_turn_end", trig_oh[21]);
    f("card_trig_in_hand_card_played", trig_oh[22]);
    f("card_trig_stat_raised", trig_oh[23]);
    f("card_trig_this_enters", trig_oh[24]);
    f("card_trig_opponent_turn_end", trig_oh[25]);
    f("card_trig_clash", trig_oh[26]);
    f("card_trig_fused", trig_oh[27]);
    f("card_trig_ally_follower_played", trig_oh[28]);
    f("card_trig_amulet_engaged", trig_oh[29]);
    f("card_trig_in_hand_amulet_engaged", trig_oh[30]);
    f("card_trig_in_hand_amulet_engaged_clue", in_hand_amulet_clue);
    f("card_trig_ally_drew", trig_oh[31]);
    f("card_trig_amulet_destroyed", trig_oh[32]);
    f("card_trig_card_destroyed", trig_oh[33]);
    f("card_trig_no_follower_fanfare", trig_oh[34]);
    f("card_trig_spellboosted", trig_oh[35]);
    f("card_trig_in_hand_sigil_spent", trig_oh[36]);
    f("card_trig_in_hand_card_enters", trig_oh[37]);
    f("card_trig_ally_follower_evolved", trig_oh[38]);
    f("card_trig_ally_enters_original_cost", trig_oh[39]);
    f("card_trig_in_hand_ally_enters_original_cost", trig_oh[40]);
    f("card_trig_enemy_attacks_leader", trig_oh[41]);
    f("card_trig_ally_follower_left", trig_oh[42]);
    f("card_trig_in_hand_enemy_super_evolved", trig_oh[43]);
    f("card_trig_enemy_stat_lowered", trig_oh[44]);
    f("card_trig_survived_damage", trig_oh[45]);
    f("card_trig_ally_follower_survived_damage", trig_oh[46]);
    f(
        "card_trig_ally_follower_destroyed_with_keyword",
        trig_oh[47],
    );
    f("card_trig_loot_played_or_fused", trig_oh[48]);
    f("card_trig_ally_follower_played_cost_changed", trig_oh[49]);
    f("card_trig_other_ally_follower_super_evolved", trig_oh[50]);
    // 自身の融合時の誘発と付与するテキストの発動時期。
    f("card_trig_ally_fused", trig_oh[51]);
    f("card_trig_granted_own_turn_end", trig_oh[52]);
    f("card_trig_granted_opponent_turn_end", trig_oh[53]);
    f("card_trig_granted_turn_end", trig_oh[54]);
    f("card_trig_deck_own_turn_start", trig_oh[55]);
    f("card_trig_deck_own_turn_end", trig_oh[56]);
    f("card_trig_direct_summoned", trig_oh[57]);
    f("card_trig_mode_count_plus_one", trig_oh[58]);
    f("card_trig_ally_card_played_same_cost", trig_oh[59]);
    f("card_trig_crest_gained", trig_oh[60]);
    f("card_trig_banished_from_field", trig_oh[61]);
    f("card_trig_ally_card_banished", trig_oh[62]);
    f("card_trig_enemy_follower_banished", trig_oh[63]);
    f("card_trig_ally_fused_amulet", trig_oh[64]);
    f("card_unplayable", bool_f32(d.unplayable));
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
    // 【スペルブースト時】の能力は各カードのスクリプトが書く。Xを回数から読むカードは能力を書かないので、この欄が要る。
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
    fn push(&mut self, name: &'static str, val: f32);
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

    fn push(&mut self, name: &'static str, _val: f32) {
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
    fn push(&mut self, _name: &'static str, val: f32) {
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
    use super::KEYWORD_TABLE;
    use cardsim_core::Keywords;

    /// 欄の表が `Keywords::ALL` の各キーワードを1回ずつ、ビットの順に持つ。
    /// ターン終了までの欄とカードの特徴の欄の名前は、場のカードの欄の名前に `temp_`・`card_` を付けたもの。
    #[test]
    fn every_keyword_has_its_fields_in_bit_order() {
        for (index, (keyword, temp_name, field_name, card_field_name)) in
            KEYWORD_TABLE.iter().enumerate()
        {
            assert_eq!(
                *keyword,
                Keywords::ALL[index],
                "{field_name} is not the keyword at {index}"
            );
            assert_eq!(*temp_name, alloc::format!("temp_{field_name}"));
            assert_eq!(*card_field_name, alloc::format!("card_{field_name}"));
        }
    }
}
