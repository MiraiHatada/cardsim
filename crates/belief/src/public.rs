//! 観測者に見える盤面。
//!
//! `Game` を複製してから消すのではなく、許可した欄を1つずつ写して作る。
//! `Player`・`Unit` を欄の名前で分解するので、`Game` に欄が増えると、ここがコンパイルエラーになって写すかどうかを決めさせる。
//! 写さない欄は、分解の中で `_` に束縛し、理由を1行で書く。

use alloc::vec::Vec;

use cardsim_core::{
    Activation, BoardLoss, CardId, CardKind, Deck, DeckBottom, Evolution, Game, GameParts, Held,
    InstanceId, Keywords, LeaderArea, LeaderMarks, Pending, Phase, Player, ReserveCard, Seat,
    Tally, Timed, Tribes, Unit,
};

/// 場のユニットの、観測者に見える値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicUnit {
    pub id: InstanceId,
    pub card: CardId,
    pub kind: CardKind,
    pub life: i32,
    pub max_life: i32,
    /// 攻撃力の正（永続の分と席ごとの箱）。
    pub atk_parts: Timed<i32>,
    /// キーワードの正（永続の分と席ごとの箱）。
    pub keyword_parts: Timed<Keywords>,
    pub evolution: Evolution,
    pub entered_turn: u32,
    pub attacks: u8,
    pub destroyed: bool,
    pub countdown: Option<u8>,
    pub sigils: u8,
    pub engage_used: bool,
    pub once_used: bool,
    pub seq_step: u8,
    pub options_used: u8,
    /// 手札と場で付与されたテキストを付与順に並べる [rule:copy.steal-reveals] [rule:text.granted-after-printed]。
    pub granted: Vec<(CardId, u8)>,
    /// `granted` の先頭に並ぶ、手札で付与されたテキストの数。ユニットの復元に使う。
    pub hand_granted: u8,
    pub board_loss: BoardLoss,
    pub copy_source: InstanceId,
    /// 両プレイヤーに見える `fused_kinds`。
    pub public_fused_kinds: Option<u8>,
    pub tribes: Tribes,
}

/// ユニットの欄のうち、手札で受けた変化から決まり、相手には分からないもの。観測者のユニットでは観測者が知る。
/// 相手のユニットでは候補が選んだ手札のカードから求める。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitPrivate {
    pub fused_kinds: u8,
    /// 今も持っている印刷の能力。
    pub held: Held,
}

impl UnitPrivate {
    /// `unit` の隠れた欄。
    pub fn of(unit: &Unit) -> Self {
        Self {
            fused_kinds: unit.fused_kinds,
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
            // 攻撃力とキーワードの写しは `assemble` で正から作り直す。
            atk: _,
            life,
            max_life,
            keywords: _,
            atk_parts,
            keyword_parts,
            evolution,
            entered_turn,
            attacks,
            destroyed,
            countdown,
            sigils,
            // 手札で融合した種類の数は画面に出ない。`fused_public` のときだけ写す。
            fused_kinds,
            fused_public,
            engage_used,
            once_used,
            seq_step,
            options_used,
            granted,
            // 手札で失った能力は画面に出ない。場で失った分は `board_loss` で写す。
            held: _,
            hand_granted,
            board_loss,
            copy_source,
            tribes,
        } = unit;
        Self {
            id: *id,
            card: *card,
            kind: *kind,
            life: *life,
            max_life: *max_life,
            atk_parts: *atk_parts,
            keyword_parts: *keyword_parts,
            evolution: *evolution,
            entered_turn: *entered_turn,
            attacks: *attacks,
            destroyed: *destroyed,
            countdown: *countdown,
            sigils: *sigils,
            engage_used: *engage_used,
            once_used: *once_used,
            seq_step: *seq_step,
            options_used: *options_used,
            granted: granted.clone(),
            hand_granted: *hand_granted,
            board_loss: *board_loss,
            copy_source: *copy_source,
            public_fused_kinds: fused_public.then_some(*fused_kinds),
            tribes: *tribes,
        }
    }

    /// 非公開の欄を補ってユニットに戻す。攻撃力とキーワードの写しは正から作り直す。
    fn assemble(&self, private: &UnitPrivate) -> Unit {
        Unit {
            id: self.id,
            card: self.card,
            kind: self.kind,
            atk: self.atk_parts.current(0),
            life: self.life,
            max_life: self.max_life,
            keywords: self.keyword_parts.current(Keywords::NONE),
            atk_parts: self.atk_parts,
            keyword_parts: self.keyword_parts,
            evolution: self.evolution,
            entered_turn: self.entered_turn,
            attacks: self.attacks,
            destroyed: self.destroyed,
            countdown: self.countdown,
            sigils: self.sigils,
            fused_kinds: self.public_fused_kinds.unwrap_or(private.fused_kinds),
            engage_used: self.engage_used,
            once_used: self.once_used,
            seq_step: self.seq_step,
            options_used: self.options_used,
            hand_granted: self.hand_granted,
            granted: self.granted.clone(),
            held: private.held,
            board_loss: self.board_loss,
            copy_source: self.copy_source,
            fused_public: self.public_fused_kinds.is_some(),
            tribes: self.tribes,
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
    /// 墓場：ゲームで見せる数 [rule:graveyard.count]。候補の生成は中身を読まない。
    pub cemetery: u32,
    /// 墓場へ送ったカードの枚数。カードの数の検査が読む [rule:graveyard.count]。
    pub cards_sent_to_cemetery: u32,
    pub turns_taken: u32,
    pub extra_pp: bool,
    pub extra_pp_armed: bool,
    pub evolved_this_turn: bool,
    /// リーダーの印は永続の分も期限つきの分も公開情報。
    pub leader_marks: Timed<LeaderMarks>,
    pub leader_damage_taken_bonus: u8,
    /// デッキの下のカードは公開情報 [rule:zones.deck-out]。
    pub deck_bottom: DeckBottom,
    pub combo: u8,
    /// 履歴を読んだ値。すべて公開の事実。
    pub tally: Tally,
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
            // 出来事：進化の宣言は公開の行動。
            evolved_this_turn,
            // 画面：リーダーへの効果とデッキの下のカード。
            leader_marks,
            leader_damage_taken_bonus,
            deck_bottom,
            // 出来事：場に出たこと・破壊されたこと・攻撃・アクトの数え上げ。すべて公開の事実。
            tally,
            // 出来事：手札からのプレイの数。
            combo,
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
            leader_marks: *leader_marks,
            leader_damage_taken_bonus: *leader_damage_taken_bonus,
            deck_bottom: *deck_bottom,
            tally: tally.clone(),
            combo: *combo,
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
                    u.assemble(&p)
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
            leader_marks: self.leader_marks,
            leader_damage_taken_bonus: self.leader_damage_taken_bonus,
            deck_bottom: self.deck_bottom,
            tally: self.tally.clone(),
            combo: self.combo,
            cards_created: self.cards_created,
        }
    }
}

/// 一方のプレイヤーの手札・デッキ・消滅。山札は順の無い集まり。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Zones {
    pub hand: Vec<ReserveCard>,
    pub deck: Vec<ReserveCard>,
    pub banished: Vec<CardId>,
}

/// 観測者の席の手札・デッキ・消滅と、ユニットの隠れた欄。観測者が知る。山札は順の無い集まりなので、カードの中身で並べる。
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
    /// 相手が選んでいる間は、宣言直前の公開の値を使う。
    pub fn from_game(game: &Game, observer: Seat) -> (Self, OwnZones) {
        let view;
        let game = if matches!(game.phase, Phase::Choosing(seat) if seat != observer) {
            view = game.as_seen_by_opponent_during_choosing();
            &view
        } else {
            game
        };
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
        (board, zones)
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
