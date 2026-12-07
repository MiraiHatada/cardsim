//! 観測者に見える盤面 [arch:belief.public-board]。
//!
//! `Game` を複製してから消すのではなく、許可した欄を1つずつ写して作る。
//! `Player`・`Unit` を欄の名前で分解するので、`Game` に欄が増えると、ここがコンパイルエラーになって写すかどうかを決めさせる。
//! 写さない欄は、分解の中で `_` に束縛し、理由を1行で書く。

use alloc::vec::Vec;

use cardsim_core::{
    Activation, BoardLoss, CardId, CardKind, Deck, Evolution, Game, GameParts, Held, InstanceId,
    Keywords, LeaderArea, Pending, Phase, Player, ReserveCard, Seat, Tribes, Unit,
};

/// 場のユニットの、観測者に見える値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicUnit {
    pub id: InstanceId,
    pub card: CardId,
    pub kind: CardKind,
    pub atk: i32,
    pub life: i32,
    pub max_life: i32,
    pub keywords: Keywords,
    pub evolution: Evolution,
    pub entered_turn: u32,
    pub attacks: u8,
    pub destroyed: bool,
    pub temp_atk: i32,
    pub temp_keywords: Keywords,
    pub opp_turn_keywords: Keywords,
    pub opp_turn_until: u32,
    pub countdown: Option<u8>,
    pub sigils: u8,
    pub engage_used: bool,
    pub once_used: bool,
    pub seq_step: u8,
    pub options_used: u8,
    /// 場で与えられたテキスト。
    pub board_granted: Vec<(CardId, u8)>,
    pub board_loss: BoardLoss,
    pub copy_source: InstanceId,
    /// 両プレイヤーに見える `fused_kinds`。
    pub public_fused_kinds: Option<u8>,
    pub extra_tribes: Tribes,
}

/// ユニットの欄のうち、手札で受けた変化から決まり、相手には分からないもの。観測者のユニットでは観測者が知る。
/// 相手のユニットでは候補が選んだ手札のカードから求める。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitPrivate {
    pub fused_kinds: u8,
    /// 手札で与えられ、今も持っているテキスト。
    pub granted: Vec<(CardId, u8)>,
    /// 今も持っている印刷の能力。
    pub held: Held,
}

impl UnitPrivate {
    /// `unit` の隠れた欄。
    pub fn of(unit: &Unit) -> Self {
        Self {
            fused_kinds: unit.fused_kinds,
            granted: unit.granted[..usize::from(unit.hand_granted)].to_vec(),
            held: unit.held,
        }
    }
}

impl PublicUnit {
    /// 場のユニットから、写す欄だけを書き込む。
    fn observe(unit: &Unit) -> Self {
        let Unit {
            id,
            card,
            kind,
            atk,
            life,
            max_life,
            keywords,
            evolution,
            entered_turn,
            attacks,
            destroyed,
            temp_atk,
            temp_keywords,
            opp_turn_keywords,
            opp_turn_until,
            countdown,
            sigils,
            // 手札で融合した種類の数は画面に出ない。`fused_public` のときだけ写す。
            fused_kinds,
            fused_public,
            engage_used,
            once_used,
            seq_step,
            options_used,
            // 手札で与えられたテキストは画面に出ない。場で与えられた分は `board_granted` で写す。
            granted: _,
            // 手札で失った能力は画面に出ない。場で失った分は `board_loss` で写す。
            held: _,
            hand_granted: _,
            board_loss,
            copy_source,
            extra_tribes,
        } = unit;
        Self {
            id: *id,
            card: *card,
            kind: *kind,
            atk: *atk,
            life: *life,
            max_life: *max_life,
            keywords: *keywords,
            evolution: *evolution,
            entered_turn: *entered_turn,
            attacks: *attacks,
            destroyed: *destroyed,
            temp_atk: *temp_atk,
            temp_keywords: *temp_keywords,
            opp_turn_keywords: *opp_turn_keywords,
            opp_turn_until: *opp_turn_until,
            countdown: *countdown,
            sigils: *sigils,
            engage_used: *engage_used,
            once_used: *once_used,
            seq_step: *seq_step,
            options_used: *options_used,
            board_granted: unit.board_granted().to_vec(),
            board_loss: *board_loss,
            copy_source: *copy_source,
            public_fused_kinds: fused_public.then_some(*fused_kinds),
            extra_tribes: *extra_tribes,
        }
    }

    /// 隠れた欄を足して、ユニットに戻す。
    fn assemble(&self, private: UnitPrivate) -> Unit {
        Unit {
            id: self.id,
            card: self.card,
            kind: self.kind,
            atk: self.atk,
            life: self.life,
            max_life: self.max_life,
            keywords: self.keywords,
            evolution: self.evolution,
            entered_turn: self.entered_turn,
            attacks: self.attacks,
            destroyed: self.destroyed,
            temp_atk: self.temp_atk,
            temp_keywords: self.temp_keywords,
            opp_turn_keywords: self.opp_turn_keywords,
            opp_turn_until: self.opp_turn_until,
            countdown: self.countdown,
            sigils: self.sigils,
            fused_kinds: self.public_fused_kinds.unwrap_or(private.fused_kinds),
            engage_used: self.engage_used,
            once_used: self.once_used,
            seq_step: self.seq_step,
            options_used: self.options_used,
            hand_granted: private.granted.len() as u8,
            granted: [private.granted, self.board_granted.clone()].concat(),
            held: private.held,
            board_loss: self.board_loss,
            copy_source: self.copy_source,
            fused_public: self.public_fused_kinds.is_some(),
            extra_tribes: self.extra_tribes,
        }
    }
}

/// プレイヤーの、観測者に見える値。手札・デッキ・消滅は枚数だけ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicPlayer {
    pub life: i32,
    pub max_life: i32,
    pub max_pp: u8,
    pub pp: u8,
    pub ep: u8,
    pub sep: u8,
    pub deck_cost_halvings: u8,
    pub hand_len: usize,
    pub deck_len: usize,
    pub banished_len: usize,
    pub board: Vec<PublicUnit>,
    pub leader_area: LeaderArea,
    /// 墓場：ゲームで見せる数 [rule:graveyard.definition]。候補の生成は中身を読まない。
    pub cemetery: u32,
    /// 墓場へ送ったカードの枚数。カードの数の検査が読む [rule:graveyard.definition]。
    pub cards_sent_to_cemetery: u32,
    pub turns_taken: u32,
    pub extra_pp: bool,
    pub extra_pp_armed: bool,
    pub evolved_this_turn: bool,
    pub attacked_leader_this_turn: bool,
    pub attacked_leader_last_turn: bool,
    pub leader_shielded_until: u32,
    pub leader_barrier: bool,
    pub leader_damage_taken_bonus: u8,
    pub followers_entered: u16,
    pub entered_by_card: Vec<(CardId, u16)>,
    pub battle_evolves: u16,
    pub played_original_costs: u16,
    pub deck_out_wins: bool,
    pub combo: u8,
    pub artifacts_entered: Vec<CardId>,
    pub destroyed_followers: Vec<CardId>,
    pub destroyed_followers_this_turn: Vec<CardId>,
    pub follower_attacked_this_turn: bool,
    /// このターンに【アクト】したアミュレットのタイプの和（公開の行動）。
    pub engaged_amulets_this_turn: Tribes,
    /// このターンにアミュレットを1枚以上【アクト】したか（公開の行動）。
    pub engaged_amulet_this_turn: bool,
    pub destroyed_amulets: Vec<CardId>,
    pub cards_created: u32,
}

impl PublicPlayer {
    fn observe(player: &Player) -> Self {
        // 欄ごとの根拠："画面" は画面に出る、"出来事" は公開の出来事から計算できる。
        // どちらも言えない欄は写さない。
        let Player {
            // 画面。
            life,
            max_life,
            max_pp,
            pp,
            ep,
            sep,
            // デッキの中身と並びは相手に見えない。枚数だけ写す。
            deck,
            // 出来事：デッキ全体のコストを半分にする効果の回数。効果は公開される。
            deck_cost_halvings,
            // 手札の中身は持ち主以外に見えない。枚数だけ写す。
            hand,
            // 画面。
            board,
            leader_area,
            // 画面：ゲームで見せる数。カードIDは持たない。
            cemetery,
            // 出来事：墓場へ送ったカードの数は、公開の移動（破壊・捨てる・スペルのプレイ・あふれ）から計算できる。カードの数の検査が読む。
            cards_sent_to_cemetery,
            // 消滅したカードの種類は見えない。枚数だけ写す（枚数の勘定から計算できる）。
            banished,
            // 出来事：自分のターンの開始の数。
            turns_taken,
            // 画面：後攻のエクストラPPの権利とスイッチ。相手のスイッチは `PublicBoard::from_game` が隠す [rule:extra-pp.arm-hidden]。
            extra_pp,
            extra_pp_armed,
            // 出来事：進化・攻撃の宣言は公開の行動。
            evolved_this_turn,
            attacked_leader_this_turn,
            attacked_leader_last_turn,
            // 画面：リーダーへの効果。
            leader_shielded_until,
            leader_barrier,
            leader_damage_taken_bonus,
            // 出来事：場に出たこと・破壊されたことの数え上げ。
            followers_entered,
            entered_by_card,
            battle_evolves,
            played_original_costs,
            deck_out_wins,
            artifacts_entered,
            destroyed_followers,
            destroyed_followers_this_turn,
            destroyed_amulets,
            // 出来事：手札からのプレイの数。
            combo,
            // 出来事：攻撃の宣言。
            follower_attacked_this_turn,
            // 出来事：アクトの宣言も公開の行動。
            engaged_amulets_this_turn,
            engaged_amulet_this_turn,
            // 出来事：効果が生んだカードの数。領域の枚数の合計から計算できる。
            cards_created,
        } = player;
        Self {
            life: *life,
            max_life: *max_life,
            max_pp: *max_pp,
            pp: *pp,
            ep: *ep,
            sep: *sep,
            deck_cost_halvings: *deck_cost_halvings,
            hand_len: hand.len(),
            deck_len: deck.len(),
            banished_len: banished.len(),
            board: board.iter().map(PublicUnit::observe).collect(),
            leader_area: leader_area.clone(),
            cemetery: *cemetery,
            cards_sent_to_cemetery: *cards_sent_to_cemetery,
            turns_taken: *turns_taken,
            extra_pp: *extra_pp,
            extra_pp_armed: *extra_pp_armed,
            evolved_this_turn: *evolved_this_turn,
            attacked_leader_this_turn: *attacked_leader_this_turn,
            attacked_leader_last_turn: *attacked_leader_last_turn,
            leader_shielded_until: *leader_shielded_until,
            leader_barrier: *leader_barrier,
            leader_damage_taken_bonus: *leader_damage_taken_bonus,
            followers_entered: *followers_entered,
            entered_by_card: entered_by_card.clone(),
            battle_evolves: *battle_evolves,
            played_original_costs: *played_original_costs,
            deck_out_wins: *deck_out_wins,
            combo: *combo,
            artifacts_entered: artifacts_entered.clone(),
            destroyed_followers: destroyed_followers.clone(),
            destroyed_followers_this_turn: destroyed_followers_this_turn.clone(),
            follower_attacked_this_turn: *follower_attacked_this_turn,
            engaged_amulets_this_turn: *engaged_amulets_this_turn,
            engaged_amulet_this_turn: *engaged_amulet_this_turn,
            destroyed_amulets: destroyed_amulets.clone(),
            cards_created: *cards_created,
        }
    }

    /// 手札・デッキ・消滅と、ユニットの隠れた欄を足して、プレイヤーに戻す。
    fn assemble(
        &self,
        zones: Zones,
        extra_pp_armed: bool,
        mut private: impl FnMut(&PublicUnit) -> UnitPrivate,
    ) -> Player {
        Player {
            life: self.life,
            max_life: self.max_life,
            max_pp: self.max_pp,
            pp: self.pp,
            ep: self.ep,
            sep: self.sep,
            deck: Deck::new(zones.deck),
            deck_cost_halvings: self.deck_cost_halvings,
            hand: zones.hand,
            board: self
                .board
                .iter()
                .map(|u| {
                    let p = private(u);
                    u.assemble(p)
                })
                .collect(),
            leader_area: self.leader_area.clone(),
            cemetery: self.cemetery,
            cards_sent_to_cemetery: self.cards_sent_to_cemetery,
            banished: zones.banished,
            turns_taken: self.turns_taken,
            extra_pp: self.extra_pp,
            extra_pp_armed,
            evolved_this_turn: self.evolved_this_turn,
            attacked_leader_this_turn: self.attacked_leader_this_turn,
            attacked_leader_last_turn: self.attacked_leader_last_turn,
            leader_shielded_until: self.leader_shielded_until,
            leader_barrier: self.leader_barrier,
            leader_damage_taken_bonus: self.leader_damage_taken_bonus,
            followers_entered: self.followers_entered,
            entered_by_card: self.entered_by_card.clone(),
            battle_evolves: self.battle_evolves,
            played_original_costs: self.played_original_costs,
            deck_out_wins: self.deck_out_wins,
            combo: self.combo,
            artifacts_entered: self.artifacts_entered.clone(),
            destroyed_followers: self.destroyed_followers.clone(),
            destroyed_followers_this_turn: self.destroyed_followers_this_turn.clone(),
            follower_attacked_this_turn: self.follower_attacked_this_turn,
            engaged_amulets_this_turn: self.engaged_amulets_this_turn,
            engaged_amulet_this_turn: self.engaged_amulet_this_turn,
            destroyed_amulets: self.destroyed_amulets.clone(),
            cards_created: self.cards_created,
        }
    }
}

/// 一方のプレイヤーの手札・デッキ・消滅。山札は順の無い集まり [arch:random.deck]。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Zones {
    pub hand: Vec<ReserveCard>,
    pub deck: Vec<ReserveCard>,
    pub banished: Vec<CardId>,
}

/// 観測者の席の手札・デッキ・消滅と、ユニットの隠れた欄。観測者が知る。山札は順の無い集まりなので、カードの中身で並べる [arch:random.deck]。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnZones {
    pub hand: Vec<ReserveCard>,
    pub deck: Vec<ReserveCard>,
    pub banished: Vec<CardId>,
    pub units: Vec<(InstanceId, UnitPrivate)>,
    /// 持ち主だけが知る変身に次に振る個体のID。
    pub next_hidden_id: u32,
}

/// 相手の手札・デッキ・消滅、ユニットの隠れた欄、エクストラPPの有効化。真の盤面からも取得できる（組み立ての往復の検査用）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpponentHidden {
    pub zones: Zones,
    pub units: Vec<(InstanceId, UnitPrivate)>,
    /// エクストラPPの有効化。観測者には見えない [rule:extra-pp.arm-hidden]。
    pub extra_pp_armed: bool,
    /// 次に振る個体のID。
    pub next_id: u32,
    /// 持ち主だけが知る変身に次に振る個体のID。
    pub next_hidden_id: u32,
}

impl OpponentHidden {
    /// 真の盤面から `observer` の相手の隠れた値を取る。
    pub fn from_truth(game: &Game, observer: Seat) -> Self {
        let p = game.player(observer.other());
        let mut deck = p.deck.cards().to_vec();
        // 山札は順の無い集まりなので、カードの中身で並べる（同じ中身なら個体IDの順）。
        deck.sort_by(crate::deck_order);
        Self {
            zones: Zones {
                hand: p.hand.clone(),
                deck,
                banished: p.banished.clone(),
            },
            units: p.board.iter().map(|u| (u.id, UnitPrivate::of(u))).collect(),
            extra_pp_armed: p.extra_pp_armed,
            next_id: game.next_instance_id(),
            next_hidden_id: game.next_hidden_id(observer.other()),
        }
    }
}

/// 観測者に見える盤面。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicBoard {
    pub players: [PublicPlayer; 2],
    pub phase: Phase,
    pub turn: u32,
    /// 観測者が対象を選んでいるときの、働かせようとしているもの。
    pub pending: Option<Pending>,
}

impl PublicBoard {
    /// 場のユニットと、選んでいる途中のカードのどの個体のIDよりも大きいID。
    pub fn next_free_id(&self) -> u32 {
        let units = self
            .players
            .iter()
            .flat_map(|p| p.board.iter().map(|u| u.id.0 + 1));
        let crests = self
            .players
            .iter()
            .flat_map(|p| p.leader_area.crests.iter().map(|c| c.id.0 + 1));
        let pending = self.pending.iter().filter_map(|p| match &p.activation {
            Activation::Play { card, .. } if !card.id.is_hidden_alloc() => Some(card.id.0 + 1),
            _ => None,
        });
        units.chain(crests).chain(pending).max().unwrap_or(0)
    }

    /// `game` から `observer` に見える盤面と、観測者本人の隠れた値を取る。
    /// 観測者以外が選んでいる間は取れない（相手がプレイしているカードの手札での状態が `pending` に入る）。
    pub fn from_game(game: &Game, observer: Seat) -> Option<(Self, OwnZones)> {
        if matches!(game.phase, Phase::Choosing(s) if s != observer) {
            return None;
        }
        let Game {
            players,
            phase,
            turn,
            pending,
            ..
        } = game;
        let own = &players[observer.index()];
        let mut deck = own.deck.cards().to_vec();
        // 山札は順の無い集まりなので、カードの中身で並べる（同じ中身なら個体IDの順）。
        deck.sort_by(crate::deck_order);
        // 消滅した順は山札の並びで決まらない。本人が知るのは消滅した種類の多重集合なので、種類の順にそろえる。
        let mut banished = own.banished.clone();
        banished.sort_unstable();
        let zones = OwnZones {
            hand: own.hand.clone(),
            deck,
            banished,
            units: own
                .board
                .iter()
                .map(|u| (u.id, UnitPrivate::of(u)))
                .collect(),
            next_hidden_id: game.next_hidden_id(observer),
        };
        let mut players = [
            PublicPlayer::observe(&players[0]),
            PublicPlayer::observe(&players[1]),
        ];
        // 有効化は消費が確定するまで相手に見えない [rule:extra-pp.arm-hidden]。
        players[observer.other().index()].extra_pp_armed = false;
        let board = Self {
            players,
            phase: *phase,
            turn: *turn,
            // 観測者が選んでいるとき、プレイしているカードは観測者のもの。
            pending: pending.clone(),
        };
        Some((board, zones))
    }

    /// 公開の盤面と、両プレイヤーの隠れた値から `Game` を組み立てる。乱数の状態は `seed` から作る。
    pub fn assemble(
        &self,
        observer: Seat,
        own: &OwnZones,
        opponent: &OpponentHidden,
        seed: u64,
    ) -> Game {
        let find = |units: &[(InstanceId, UnitPrivate)], id: InstanceId| {
            units
                .iter()
                .find(|(i, _)| *i == id)
                .map(|(_, p)| p.clone())
                .expect("every unit has hidden fields")
        };
        let mut players: [Option<Player>; 2] = [None, None];
        let own_zones = Zones {
            hand: own.hand.clone(),
            deck: own.deck.clone(),
            banished: own.banished.clone(),
        };
        players[observer.index()] = Some(self.players[observer.index()].assemble(
            own_zones,
            self.players[observer.index()].extra_pp_armed,
            |u| find(&own.units, u.id),
        ));
        players[observer.other().index()] = Some(self.players[observer.other().index()].assemble(
            opponent.zones.clone(),
            opponent.extra_pp_armed,
            |u| find(&opponent.units, u.id),
        ));
        let [first, second] = players;
        let mut next_hidden_id = [0; 2];
        next_hidden_id[observer.index()] = own.next_hidden_id;
        next_hidden_id[observer.other().index()] = opponent.next_hidden_id;
        Game::from_parts(GameParts {
            players: [first.expect("set above"), second.expect("set above")],
            phase: self.phase,
            turn: self.turn,
            pending: self.pending.clone(),
            next_id: opponent.next_id,
            next_hidden_id,
            seed,
        })
    }
}
