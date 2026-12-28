//! 画面をクリックしたときに何をするか。場所・ボタン・その背後の合法手。
//!
//! 画面がこの層に聞くのは2つだけ。
//! ここで何をクリックできるか（`clicks`・`buttons`）と、何を強調するか（`highlight`）。
//! 画面は行動を自分で列挙せず、画面の席が行動してよいかも決めない。
//! [`Interaction::operable`] が決める。

use cardsim_core::state::OPENING_HAND;
use cardsim_core::{Action, CardDb, Game, Phase, Pick, Seat, Target};
use cardsim_data::CardCatalog;
use cardsim_describe::{describe_action, mode_text};

use crate::labels::Labels;

/// 盤面のどこか。席のリーダー・場の枠・手札の枠。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Zone {
    pub seat: Seat,
    pub place: Place,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Leader,
    Board(usize),
    Hand(usize),
    /// 場全体。手札のカードをプレイするときの落とし先。
    Field,
}

impl Zone {
    pub fn leader(seat: Seat) -> Self {
        Self {
            seat,
            place: Place::Leader,
        }
    }

    pub fn board(seat: Seat, slot: usize) -> Self {
        Self {
            seat,
            place: Place::Board(slot),
        }
    }

    pub fn hand(seat: Seat, slot: usize) -> Self {
        Self {
            seat,
            place: Place::Hand(slot),
        }
    }

    pub fn field(seat: Seat) -> Self {
        Self {
            seat,
            place: Place::Field,
        }
    }
}

/// 行動一覧とは別に表示する操作ボタン。
///
/// [`Button::DisarmExtraPp`] だけがゲームの行動ではない。
/// 有効化しただけでまだ確定していないエクストラPPのスイッチを戻す [rule:extra-pp.disarm]。
/// 対応する行動は `None`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Button {
    /// ターン終了。
    EndTurn,
    /// エクストラPPを有効化。
    ArmExtraPp,
    /// エクストラPPの有効化を解除（行動ではない） [rule:extra-pp.disarm]。
    DisarmExtraPp,
    /// 【モード】のi番目。
    Mode(usize),
    /// 【融合】の素材を決める（`Choose(Pick::Done)`）。
    FuseDone,
    /// マリガンの決定。画面で選んだ交換から作る。
    Mulligan,
}

/// 行動一覧に表示する合法手と説明文。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionEntry {
    pub action: Action,
    pub description: String,
}

/// 選択できる【モード】の項目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModeOption {
    /// 選択肢の添え字（`0 = （1）`）。
    pub index: usize,
    pub text: String,
    /// 選択済みか。同じ選択肢を重複して選ぶことはできない。
    pub picked: bool,
}

/// 【モード】の選択画面に表示するカード名と選択肢。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModePrompt {
    pub card_name: String,
    /// 選ぶ数。選び終えた分も含む。
    pub count: usize,
    /// すべての選択肢。文面の順。
    pub modes: Vec<ModeOption>,
}

/// 【融合】の素材の候補。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FusionMaterial {
    /// 手札での位置。
    pub slot: usize,
    pub picked: bool,
}

/// 【融合】の素材を選ぶ画面。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FusionPrompt {
    /// 融合するカードの場所。
    pub card: Zone,
    /// 素材にできるカードを手札の順に並べたもの。
    pub materials: Vec<FusionMaterial>,
}

impl FusionPrompt {
    /// `zone` の手札を素材にできるか。
    pub fn offers(&self, zone: Zone) -> bool {
        self.materials
            .iter()
            .any(|material| Zone::hand(self.card.seat, material.slot) == zone)
    }

    /// 行動一覧の `action` が選ぶ素材の場所。素材を選ぶ行動でなければ `None`。
    pub fn material_of(&self, action: Action) -> Option<Zone> {
        match action {
            Action::Choose(Pick::Hand(slot)) => Some(Zone::hand(self.card.seat, slot)),
            _ => None,
        }
    }

    /// 選んだ素材の手札での位置。
    pub fn picked(&self) -> Vec<usize> {
        let picked = self.materials.iter().filter(|material| material.picked);
        picked.map(|material| material.slot).collect()
    }
}

/// カードから始める【アクト】か【融合】。盤面の専用のボタンで行う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CardAction {
    pub action: Action,
    /// 使うカードの持ち主。
    pub seat: Seat,
    /// 【アクト】で払うPP。【融合】はPPを払わないので `None`。
    pub cost: Option<u8>,
}

/// 盤面上の操作と合法手の対応。
pub struct Interaction<'a> {
    game: &'a Game,
    catalog: &'a CardCatalog,
    /// 人間がプレイする席（画面の設定）。
    human: [bool; 2],
    /// 対局を進められるか（[`Session::can_advance`](crate::Session::can_advance)）。
    can_advance: bool,
    /// 画面のマリガンのトグル。決定のボタンが1つの行動にする。
    mulligan_swaps: [bool; OPENING_HAND],
    /// 作った時点で操作できる場合に数えた合法手。操作できない画面では空。
    legal: Vec<Action>,
}

impl<'a> Interaction<'a> {
    pub fn new(
        game: &'a Game,
        db: &CardDb,
        catalog: &'a CardCatalog,
        human: [bool; 2],
        can_advance: bool,
        mulligan_swaps: [bool; OPENING_HAND],
    ) -> Self {
        let mut interaction = Self {
            game,
            catalog,
            human,
            can_advance,
            mulligan_swaps,
            legal: Vec::new(),
        };
        // 読み手はすべて先に `operable` を見るので、操作できない画面では合法手を数えない。
        if interaction.operable() {
            interaction.legal = game.legal_actions(db);
        }
        interaction
    }

    /// 行動を選ぶプレイヤーの席。終局なら `None`。
    pub fn acting(&self) -> Option<Seat> {
        self.game.deciding_seat()
    }

    /// 画面の盤面を人間が操作できるか。対局を進められて、行動するプレイヤーを人間が担当する場合だけ `true`。
    pub fn operable(&self) -> bool {
        self.can_advance && self.acting().is_some_and(|seat| self.human[seat.index()])
    }

    /// 対局を進められて、CPUが行動を選ぶ段階か。「1手進める」ボタンに使う。
    pub fn can_step_agent(&self) -> bool {
        self.can_advance && self.acting().is_some_and(|seat| !self.human[seat.index()])
    }

    /// このやり取りを作ったときのマリガンのトグル。
    pub fn mulligan_swaps(&self) -> [bool; OPENING_HAND] {
        self.mulligan_swaps
    }

    /// マリガンの交換を選ぶプレイヤーの席。人間が操作できる盤面でのみ返す。
    pub fn mulligan_seat(&self) -> Option<Seat> {
        if !self.operable() {
            return None;
        }
        match self.game.phase {
            Phase::Mulligan(seat) => Some(seat),
            _ => None,
        }
    }

    /// 画面のトグルが作るマリガン（`Action::Mulligan`）。
    pub fn mulligan_action(&self) -> Action {
        let mut swap = 0u8;
        for (index, &swapped) in self.mulligan_swaps.iter().enumerate() {
            if swapped {
                swap |= 1 << index;
            }
        }
        Action::Mulligan { swap }
    }

    /// 右の行動の一覧の行。`legal_actions` の順。
    ///
    /// マリガンを見せている間は空。
    /// マリガンの箱がその段階の画面なので、一覧は16通りの交換を行として出さない（見た目はビューアと同じ）。
    pub fn actions(&self, labels: Labels) -> Vec<ActionEntry> {
        if !self.operable() || matches!(self.game.phase, Phase::Mulligan(_)) {
            return Vec::new();
        }
        self.legal
            .iter()
            .map(|&action| ActionEntry {
                action,
                description: describe_action(self.game, self.catalog, action, labels.lang()),
            })
            .collect()
    }

    /// 画面に表示するボタンと対応する行動。解除ボタンの行動は `None`。
    pub fn buttons(&self) -> Vec<(Button, Option<Action>)> {
        if !self.operable() {
            return Vec::new();
        }
        let mut buttons = Vec::new();
        if let Phase::Main(seat) = self.game.phase
            && self.game.player(seat).extra_pp_armed
        {
            buttons.push((Button::DisarmExtraPp, None));
        }
        if matches!(self.game.phase, Phase::Mulligan(_)) {
            buttons.push((Button::Mulligan, Some(self.mulligan_action())));
        }
        if self.legal.contains(&Action::ArmExtraPp) {
            buttons.push((Button::ArmExtraPp, Some(Action::ArmExtraPp)));
        }
        for &action in &self.legal {
            if let Action::Choose(Pick::Mode(index)) = action {
                buttons.push((Button::Mode(index), Some(action)));
            }
        }
        if self.legal.contains(&Action::Choose(Pick::Done)) {
            buttons.push((Button::FuseDone, Some(Action::Choose(Pick::Done))));
        }
        if self.legal.contains(&Action::EndTurn) {
            buttons.push((Button::EndTurn, Some(Action::EndTurn)));
        }
        buttons
    }

    /// `zone` を選ぶ行動が合法なら返す。
    ///
    /// 操作できない盤面や選択待ちでない盤面では空。
    /// 自分のリーダーと相手の手札は選べない。
    /// 合法手にない選択も空。
    pub fn clicks(&self, zone: Zone) -> Vec<Action> {
        if !self.operable() {
            return Vec::new();
        }
        let Phase::Choosing(acting) = self.game.phase else {
            return Vec::new();
        };
        let own = zone.seat == acting;
        let pick = match zone.place {
            Place::Leader if !own => Pick::EnemyLeader,
            Place::Board(slot) if own => Pick::Ally(slot),
            Place::Board(slot) => Pick::Enemy(slot),
            Place::Hand(slot) if own => Pick::Hand(slot),
            Place::Leader | Place::Hand(_) | Place::Field => return Vec::new(),
        };
        let action = Action::Choose(pick);
        if self.legal.contains(&action) {
            vec![action]
        } else {
            Vec::new()
        }
    }

    /// `zone` をクリックしたときの1つの行動（画面は最初のものを使う）。
    pub fn click(&self, zone: Zone) -> Option<Action> {
        self.clicks(zone).into_iter().next()
    }

    /// 行動の起点となるカードの位置。
    /// プレイ・【融合】は手札、攻撃・進化・超進化・【アクト】は場の枠。
    /// 起点を持たない行動（選択・ターン終了など）は `None`。
    pub fn source(&self, action: Action) -> Option<Zone> {
        let active = self.acting()?;
        match action {
            Action::Play { hand } | Action::Fuse { hand } => Some(Zone::hand(active, hand)),
            Action::Attack { attacker, .. } => Some(Zone::board(active, attacker)),
            Action::Evolve { unit } | Action::SuperEvolve { unit } | Action::Engage { unit } => {
                Some(Zone::board(active, unit))
            }
            Action::Mulligan { .. } | Action::ArmExtraPp | Action::EndTurn | Action::Choose(_) => {
                None
            }
        }
    }

    /// 行動に対応するドラッグの落とし先。
    /// プレイは自分の場全体、攻撃は相手のリーダーかフォロワー。
    /// 落とし先を持たない行動（進化・【融合】など）は `None`。
    pub fn destination(&self, action: Action) -> Option<Zone> {
        let active = self.acting()?;
        let other = active.other();
        match action {
            Action::Play { .. } => Some(Zone::field(active)),
            Action::Attack { target, .. } => Some(match target {
                Target::Leader => Zone::leader(other),
                Target::Follower(slot) => Zone::board(other, slot),
            }),
            _ => None,
        }
    }

    /// `zone` のカードを起点とする合法手と説明文。
    /// `legal_actions` の順。
    /// 操作できない場合や対象を選ぶ段階では空。
    /// 対象の選択には [`Interaction::clicks`] を使う。
    pub fn actions_from(&self, zone: Zone, labels: Labels) -> Vec<ActionEntry> {
        self.actions_at(zone)
            .into_iter()
            .map(|action| ActionEntry {
                action,
                description: describe_action(self.game, self.catalog, action, labels.lang()),
            })
            .collect()
    }

    /// `zone` のカードを起点とする合法手。`legal_actions` の順。
    fn actions_at(&self, zone: Zone) -> Vec<Action> {
        if !self.operable() || !matches!(self.game.phase, Phase::Main(_)) {
            return Vec::new();
        }
        self.legal
            .iter()
            .copied()
            .filter(|&action| self.source(action) == Some(zone))
            .collect()
    }

    /// `zone` のカードで実行できる【アクト】か【融合】。前者は場のカード、後者は手札に限る。
    pub(crate) fn engage_or_fuse(&self, zone: Zone) -> Option<Action> {
        self.actions_at(zone)
            .into_iter()
            .find(|action| matches!(action, Action::Engage { .. } | Action::Fuse { .. }))
    }

    /// 行動の起点にできるカードの位置。重複を除き、`legal_actions` に最初に現れる順で返す。
    pub fn sources(&self) -> Vec<Zone> {
        let mut zones = Vec::new();
        if !self.operable() || !matches!(self.game.phase, Phase::Main(_)) {
            return zones;
        }
        for &action in &self.legal {
            if let Some(zone) = self.source(action)
                && !zones.contains(&zone)
            {
                zones.push(zone);
            }
        }
        zones
    }

    /// `from` のカードを落とせる場所。
    pub fn drop_targets(&self, from: Zone) -> Vec<Zone> {
        let mut zones = Vec::new();
        for action in self.actions_at(from) {
            if let Some(zone) = self.destination(action)
                && !zones.contains(&zone)
            {
                zones.push(zone);
            }
        }
        zones
    }

    /// `from` のカードを `onto` に落としたときの行動。落とせない場所なら `None`。
    pub fn drop_action(&self, from: Zone, onto: Zone) -> Option<Action> {
        self.actions_at(from)
            .into_iter()
            .find(|&action| self.destination(action) == Some(onto))
    }

    /// ホバー中の行動が触れる場所（強調する場所の一覧）。
    pub fn highlight(&self, hovered: Action) -> Vec<Zone> {
        let mut zones = Vec::new();
        let Some(active) = self.acting() else {
            return zones;
        };
        let other = active.other();
        match hovered {
            Action::Play { hand } | Action::Fuse { hand } => zones.push(Zone::hand(active, hand)),
            Action::Attack { attacker, target } => {
                zones.push(Zone::board(active, attacker));
                match target {
                    Target::Leader => zones.push(Zone::leader(other)),
                    Target::Follower(slot) => zones.push(Zone::board(other, slot)),
                }
            }
            Action::Evolve { unit } | Action::SuperEvolve { unit } | Action::Engage { unit } => {
                zones.push(Zone::board(active, unit));
            }
            Action::Choose(pick) => match pick {
                Pick::Enemy(slot) => zones.push(Zone::board(other, slot)),
                Pick::EnemyLeader => zones.push(Zone::leader(other)),
                Pick::Ally(slot) => zones.push(Zone::board(active, slot)),
                Pick::Hand(slot) => zones.push(Zone::hand(active, slot)),
                Pick::Mode(_) | Pick::Done => {}
            },
            Action::Mulligan { .. } | Action::ArmExtraPp | Action::EndTurn => {}
        }
        zones
    }

    /// 人間が【モード】を選ぶ画面に表示するカード名と選択肢。
    pub fn mode_prompt(&self) -> Option<ModePrompt> {
        if !self.operable() || !matches!(self.game.phase, Phase::Choosing(_)) {
            return None;
        }
        let open = self.legal.iter().filter_map(|action| match action {
            Action::Choose(Pick::Mode(index)) => Some((*index, false)),
            _ => None,
        });
        let mut options: Vec<(usize, bool)> = open.collect();
        if options.is_empty() {
            return None;
        }
        let slots = &self.game.pending.as_ref()?.slots;
        let slot = slots.iter().find(|slot| !slot.is_full())?;
        options.extend(slot.modes.iter().map(|&mode| (usize::from(mode), true)));
        options.sort_unstable();
        Some(ModePrompt {
            card_name: self.pending_card_name(),
            count: slot.count,
            modes: options
                .into_iter()
                .map(|(index, picked)| ModeOption {
                    index,
                    text: mode_text(self.game, self.catalog, index),
                    picked,
                })
                .collect(),
        })
    }

    fn pending_card_name(&self) -> String {
        self.game
            .pending_card()
            .and_then(|card| self.catalog.get(card))
            .map_or("?", |meta| meta.def.name.as_str())
            .to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 合法手がある盤面で、操作できない画面の `legal` は空になる。
    #[test]
    fn an_inoperable_screen_counts_no_legal_actions() {
        let db = cardsim_testcards::db();
        let catalog = cardsim_testcards::catalog_of(&db);
        let decks = cardsim_testcards::decks().map(|deck| deck.ids());
        let game = Game::new(&db, decks, 1).expect("the test decks are valid");
        let legal = game.legal_actions(&db);
        assert!(!legal.is_empty(), "the mulligan has legal actions to count");
        let swaps = [false; OPENING_HAND];

        let operable = Interaction::new(&game, &db, &catalog, [true, true], true, swaps);
        assert!(operable.operable());
        assert_eq!(
            operable.legal, legal,
            "an operable screen counts the legal actions"
        );

        // 古い手を見ている画面。
        let frozen = Interaction::new(&game, &db, &catalog, [true, true], false, swaps);
        assert!(!frozen.operable());
        assert!(
            frozen.legal.is_empty(),
            "a frozen screen counts no legal actions"
        );

        // CPUの番。
        let agent = Interaction::new(&game, &db, &catalog, [false, false], true, swaps);
        assert!(agent.can_step_agent());
        assert!(
            agent.legal.is_empty(),
            "the agent's screen counts no legal actions"
        );
    }
}
