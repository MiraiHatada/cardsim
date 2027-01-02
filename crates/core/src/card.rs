//! すべてのゲームが共有する変わらないカードの定義。

use alloc::string::String;
use alloc::vec::Vec;

use core::ops::BitOr;

use crate::effect::{Ability, AbilityHome, ChoiceFilter, FaithDef, Rewrite, Trigger};
use crate::unordered::UnordMap;

/// 公式のカードID（公式データの `card_id`）。
///
/// 8桁のIDは、弾・クラス・レアリティ・印刷された種類・通し番号・本体かどうかを持つ [fact:card-id.digits]。
/// IDから読めないこと（親から作るカードの形・【信仰】との紐づけ・カウントダウンの有無・印刷が指す定義）は、カードIDテーブルとスクリプトが持つ [fact:card-id.unread]。
/// 桁の読みは補助で、カードの数値はビルドのカードIDテーブルから読む。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CardId(u32);

impl CardId {
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    /// カードIDの数値。
    pub const fn raw(self) -> u32 {
        self.0
    }

    /// 桁の読み [fact:card-id.digits]。公式の形でないID（自作のカードなど）は `None`。
    ///
    /// 桁が1つでも表の値の外なら `None`。推測で埋めない。
    /// ゲームの数値はカードIDテーブルから読む。この読みの用途は、取得の側の親のID、トークンの弾の判別、データの形の確認、公式の形でないIDの判別だけ。
    pub const fn code(self) -> Option<CardCode> {
        let raw = self.0;
        // 公式の形は8桁。桁数が違えば弾の位置がずれるので読まない。
        if raw < 10_000_000 || raw > 99_999_999 {
            return None;
        }
        let set = match raw / 100_000 {
            100..=199 => CardSetSlot::CardSet(CardSet::new((raw / 100_000 - 100) as u8)),
            900 => CardSetSlot::Token,
            _ => return None,
        };
        let class = match (raw / 10_000) % 10 {
            0 => Class::Neutral,
            1 => Class::Forest,
            2 => Class::Sword,
            3 => Class::Rune,
            4 => Class::Dragon,
            5 => Class::Abyss,
            6 => Class::Haven,
            7 => Class::Portal,
            _ => return None,
        };
        let rarity = match (raw / 1_000) % 10 {
            1 => Rarity::Bronze,
            2 => Rarity::Silver,
            3 => Rarity::Gold,
            4 => Rarity::Legend,
            _ => return None,
        };
        let kind = match (raw / 100) % 10 {
            1 => PrintedKind::Follower,
            2 => PrintedKind::Amulet,
            3 => PrintedKind::Spell,
            _ => return None,
        };
        let serial = ((raw / 10) % 10) as u8;
        if serial < 1 || serial > 9 {
            return None;
        }
        let form = match raw % 10 {
            0 => CardForm::Base,
            2 => CardForm::Derived,
            _ => return None,
        };
        Some(CardCode {
            set,
            class,
            rarity,
            kind,
            serial,
            form,
        })
    }

    /// 親から作るカードの親 [fact:card-id.parent]。本体や公式の形でないIDは `None`。
    pub const fn parent(self) -> Option<CardId> {
        match self.code() {
            Some(code) => {
                if matches!(code.form, CardForm::Derived) {
                    Some(Self::new(self.0 - 2))
                } else {
                    None
                }
            }
            None => None,
        }
    }

    /// トークンの弾（先頭が900）のカードか。公式の形でないID（自作のカードなど）は偽。
    pub const fn is_token_set(self) -> bool {
        match self.code() {
            Some(code) => code.set.is_token(),
            None => false,
        }
    }
}

impl core::fmt::Display for CardId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.0.fmt(f)
    }
}

/// カードIDの読み [fact:card-id.digits]。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CardCode {
    /// 1〜3桁目の弾。900は弾の番号ではないので [`CardSetSlot::Token`]。
    pub set: CardSetSlot,
    /// 4桁目のクラス。
    pub class: Class,
    /// 5桁目のレアリティ。
    pub rarity: Rarity,
    /// 6桁目の印刷された種類。親から作るカードでは親の種類 [fact:card-id.parent]。
    pub kind: PrintedKind,
    /// 同じ区分の中の通し番号（7桁目、1〜9）。
    pub serial: u8,
    /// 8桁目の本体か、親から作るカードか。
    pub form: CardForm,
}

impl CardCode {
    /// トークンか。トークンの弾のカードと、親から作るカード。
    pub const fn is_token(self) -> bool {
        self.set.is_token() || matches!(self.form, CardForm::Derived)
    }
}

/// カードIDの1〜3桁目。弾か、トークンの弾（900）か。
///
/// 900は弾の番号ではないので、[`CardSet`] に入れずに分ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CardSetSlot {
    /// 弾。
    CardSet(CardSet),
    /// トークンの弾（先頭3桁が900）。弾の番号を持たない。
    Token,
}

impl CardSetSlot {
    /// 公式データの `card_set_id`。トークンの弾は90000。
    pub const fn card_set_id(self) -> u32 {
        match self {
            Self::CardSet(card_set) => card_set.card_set_id(),
            Self::Token => 90_000,
        }
    }

    /// トークンの弾か。
    pub const fn is_token(self) -> bool {
        matches!(self, Self::Token)
    }

    /// 弾ならその番号。トークンの弾は `None`。
    pub const fn card_set(self) -> Option<CardSet> {
        match self {
            Self::CardSet(card_set) => Some(card_set),
            Self::Token => None,
        }
    }
}

/// 弾の番号。ベーシックが0、第1弾が1…。カードIDの1〜3桁目は100＋この番号 [fact:card-id.digits]。
///
/// 作れるのは0〜[`CardSet::MAX`]まで。900は弾の番号ではないので [`CardSetSlot::Token`] で表す。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CardSet(u8);

impl CardSet {
    /// 作れる最大の弾の番号。カードIDの1〜3桁目が100..=199なので99 [fact:card-id.digits]。
    pub const MAX: u8 = 99;

    /// 弾の番号から作る。0〜[`CardSet::MAX`]の外は panic する。
    pub const fn new(number: u8) -> Self {
        assert!(number <= Self::MAX, "a card set number must be 0..=99");
        Self(number)
    }

    /// 弾の番号から作る。範囲の外なら `None`。
    pub const fn try_new(number: u8) -> Option<Self> {
        if number <= Self::MAX {
            Some(Self(number))
        } else {
            None
        }
    }

    /// 弾の番号。
    pub const fn number(self) -> u8 {
        self.0
    }

    /// 公式データの `card_set_id`（10000＋弾の番号）。
    pub const fn card_set_id(self) -> u32 {
        10_000 + self.0 as u32
    }

    /// ベーシックとこの弾までの直近6弾の弾番号 [rule:deck.rotation]。
    /// 第6弾までの環境では第1弾から対象の弾まで。
    /// 0はベーシック。
    /// 第1弾＝0・1、第6弾＝0・1〜6、第9弾＝0・4〜9。
    pub fn card_sets(self) -> Vec<u8> {
        let first = self.0.saturating_sub(5).max(1);
        let mut card_sets = alloc::vec![0];
        card_sets.extend(first..=self.0);
        card_sets
    }

    /// ベーシックと第1弾からこの弾までのすべての弾番号。アンリミテッドとインフィニティの範囲。
    pub fn all_card_sets(self) -> Vec<u8> {
        (0..=self.0).collect()
    }
}

/// 公式の `common.rarity` の番号で表すレアリティ。
/// カード枠に対応するブロンズ・シルバー・ゴールド・レジェンド。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Rarity {
    Bronze,
    Silver,
    Gold,
    Legend,
}

impl Rarity {
    /// 公式のレアリティ番号から変換する。未知の番号なら `None`。
    pub fn from_number(n: u32) -> Option<Rarity> {
        match n {
            1 => Some(Rarity::Bronze),
            2 => Some(Rarity::Silver),
            3 => Some(Rarity::Gold),
            4 => Some(Rarity::Legend),
            _ => None,
        }
    }

    /// 公式のデータの番号（1〜4）。
    pub fn number(self) -> u32 {
        match self {
            Rarity::Bronze => 1,
            Rarity::Silver => 2,
            Rarity::Gold => 3,
            Rarity::Legend => 4,
        }
    }

    /// JSONとコマンドラインで使う名前（`bronze`・`silver`・`gold`・`legend`）。
    pub fn name(self) -> &'static str {
        match self {
            Rarity::Bronze => "bronze",
            Rarity::Silver => "silver",
            Rarity::Gold => "gold",
            Rarity::Legend => "legend",
        }
    }

    /// ゲームのプレイヤーが使う名前（報告用）。
    pub fn japanese(self) -> &'static str {
        match self {
            Rarity::Bronze => "ブロンズ",
            Rarity::Silver => "シルバー",
            Rarity::Gold => "ゴールド",
            Rarity::Legend => "レジェンド",
        }
    }

    /// `Rarity::name` の英語名からレアリティを求める。
    pub fn parse(s: &str) -> Option<Rarity> {
        match s.trim() {
            "bronze" => Some(Rarity::Bronze),
            "silver" => Some(Rarity::Silver),
            "gold" => Some(Rarity::Gold),
            "legend" => Some(Rarity::Legend),
            _ => None,
        }
    }
}

/// カードIDの6桁目の印刷された種類。親から作るカードでは親の種類 [fact:card-id.parent]。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrintedKind {
    Follower,
    Amulet,
    Spell,
}

/// カードIDの8桁目。本体か、親から作るカードか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CardForm {
    Base,
    Derived,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CardKind {
    #[default]
    Follower,
    Spell,
    Amulet,
    /// クレストは実際にプレイできるカードではないが、分類上はカードになる。リーダーエリアにだけあり、デッキ・手札・場には決して無い。
    Crest,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Class {
    #[default]
    Neutral,
    Forest,
    Sword,
    Rune,
    Dragon,
    Abyss,
    Haven,
    Portal,
}

/// キーワード能力のビットの集合。印刷されたもの（`CardDef::keywords`）にも、与えられたもの・一時的なものにも使う。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Keywords(u32);

impl Keywords {
    /// 定めているキーワードの数。キーワードを足したらこの数も `ALL` も足す。
    pub const COUNT: usize = 18;

    /// 定めているキーワードの一覧。並びはビットの順（`bit_index` の昇順）。
    pub const ALL: [Self; Self::COUNT] = [
        Self::WARD,
        Self::STORM,
        Self::RUSH,
        Self::BANE,
        Self::DRAIN,
        Self::AMBUSH,
        Self::INTIMIDATE,
        Self::AURA,
        Self::BARRIER,
        Self::DOUBLE_ATTACK,
        Self::CANNOT_ATTACK,
        Self::INDESTRUCTIBLE,
        Self::TRIPLE_ATTACK,
        Self::IGNORE_WARD,
        Self::BANISH_ON_LEAVE,
        Self::DAMAGE_CAP_3,
        Self::CHOICE_LOCK,
        Self::CANNOT_ATTACK_WITHOUT_OVERFLOW,
    ];

    /// なんもなし
    pub const NONE: Self = Self(0);
    /// 守護
    pub const WARD: Self = Self(1 << 0);
    /// 疾走
    pub const STORM: Self = Self(1 << 1);
    /// 突進
    pub const RUSH: Self = Self(1 << 2);
    /// 必殺
    pub const BANE: Self = Self(1 << 3);
    /// ドレイン
    pub const DRAIN: Self = Self(1 << 4);
    /// 潜伏
    pub const AMBUSH: Self = Self(1 << 5);
    /// 威圧
    pub const INTIMIDATE: Self = Self(1 << 6);
    /// オーラ
    pub const AURA: Self = Self(1 << 7);
    /// バリア
    pub const BARRIER: Self = Self(1 << 8);
    /// 攻撃できる回数が1ターンに2回。
    pub const DOUBLE_ATTACK: Self = Self(1 << 9);
    /// フォロワーもリーダーも攻撃できない。
    pub const CANNOT_ATTACK: Self = Self(1 << 10);
    /// 能力による破壊を受けない。破壊の効果と【必殺】では破壊されない [rule:keyword.indestructible-vs-bane]。
    pub const INDESTRUCTIBLE: Self = Self(1 << 11);
    /// 攻撃できる回数が1ターンに3回。
    pub const TRIPLE_ATTACK: Self = Self(1 << 12);
    /// 【守護】を無視した攻撃ができる。
    pub const IGNORE_WARD: Self = Self(1 << 13);
    /// 場を離れる代わりに消滅する（(card:90051130)） [rule:leave.ghost]。
    pub const BANISH_ON_LEAVE: Self = Self(1 << 14);
    /// 4以上のダメージを3まで減らして受ける。
    pub const DAMAGE_CAP_3: Self = Self(1 << 15);
    /// 対戦相手の最初の能力対象を、このキーワードを持つ候補に限定する（(card:90074120)）。
    /// 該当するフォロワーが候補にいなければ制限しない。
    /// 1枚選んだ後は制限しない [rule:choose.lock-second-free] [rule:choose.lock-not-random]。
    pub const CHOICE_LOCK: Self = Self(1 << 16);
    /// 持ち主が【覚醒】状態でない間は、フォロワーもリーダーも攻撃できない [rule:keyword.cannot-attack-without-overflow]。
    pub const CANNOT_ATTACK_WITHOUT_OVERFLOW: Self = Self(1 << 17);

    /// ビットが1つだけの値の、そのビットの番号。
    pub const fn bit_index(self) -> u32 {
        self.0.trailing_zeros()
    }

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
}

impl BitOr for Keywords {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

/// タイプのビットの集合。ビット(n) = 公式のタイプID(n) = 公式データの `tribe_names`。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tribes(u32);

impl Tribes {
    /// なんもなし
    pub const NONE: Self = Self(0);
    /// 兵士
    pub const OFFICER: Self = Self(1 << 2);
    /// ルミナス
    pub const LUMINOUS: Self = Self(1 << 3);
    /// レヴィオン
    pub const LEVIN: Self = Self(1 << 4);
    /// 妖精
    pub const PIXIE: Self = Self(1 << 5);
    /// 死者
    pub const DEPARTED: Self = Self(1 << 6);
    /// 土の印（公式データの `tribe_names` の8。アミュレットの見出しのキーワードがこのビットに入る）。
    pub const EARTH_SIGIL: Self = Self(1 << 8);
    /// アーティファクト
    pub const ARTIFACT: Self = Self(1 << 14);
    /// 人形
    pub const PUPPETRY: Self = Self(1 << 15);
    /// 海洋
    pub const MARINE: Self = Self(1 << 17);
    /// 財宝
    pub const LOOT: Self = Self(1 << 18);
    /// アサイラント
    pub const ENCROACHER: Self = Self(1 << 19);
    /// 証拠（公式データの `tribe_names` の21。アミュレットの見出しのキーワードがこのビットに入る） [rule:evidence.type]。
    pub const CLUE: Self = Self(1 << 21);
    /// スノーマン
    pub const SNOWMAN: Self = Self(1 << 22);

    /// 公式のタイプIDの数。`from_id` はこの範囲のIDだけを表せる。
    pub const ID_COUNT: usize = 32;

    /// 公式のタイプIDからの射（範囲外の id は無視する）。
    pub const fn from_id(id: u32) -> Self {
        if id < Self::ID_COUNT as u32 {
            Self(1 << id)
        } else {
            Self(0)
        }
    }

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// `self` が `filter` とタイプを共有すれば真。`filter` が `NONE` なら常に真。
    pub const fn matches(self, filter: Self) -> bool {
        filter.0 == 0 || self.0 & filter.0 != 0
    }
}

/// 場の印の種類。土の印と証拠は、場に出たときの数が1で、同じ種類どうしで合算し、0で破壊される。
/// 相手の能力では選べず、土の印だけが能力による破壊を防ぐ [rule:earth-sigil.untargetable] [rule:evidence.untargetable]。
/// 見分けはデータのタイプID（土の印が8、証拠が21）で行う。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SigilKind {
    EarthSigil,
    Clue,
}

impl SigilKind {
    /// 能力による破壊を防ぐか（土の印だけが持つ） [rule:earth-sigil.untargetable] [rule:evidence.untargetable]。
    pub const fn blocks_ability_destruction(self) -> bool {
        matches!(self, SigilKind::EarthSigil)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardDef {
    pub id: CardId,
    pub name: String,
    pub class: Class,
    pub kind: CardKind,
    pub cost: u8,
    /// フォロワーの攻撃力・体力。スペルとアミュレットでは0。
    pub atk: i32,
    pub life: i32,
    /// 印刷されたキーワード（【守護】【疾走】など）。カードのスクリプトが書き込む。
    /// 攻撃回数などの常時の書き換えは `rewrites` に書く。
    pub keywords: Keywords,
    /// 印刷された常時の書き換え。カードのスクリプトが書き込む。
    pub rewrites: Vec<Rewrite>,
    pub tribes: Tribes,
    pub abilities: Vec<Ability>,
    /// 【エンハンス_n】のしきい値（昇順）。
    pub enhance: Vec<u8>,
    /// 【カウントダウン_n】：場に出たときの数（カードのスクリプトが書き込む）。
    pub countdown: Option<u8>,
    /// カードの【信仰】（カードのスクリプトが書き込む）：カードがデッキにあれば、バトルの始めに信仰がリーダーエリアに置かれる [rule:faith.placed]。
    /// 信仰に紐づくだけのカードは持たない。
    pub faith: Option<FaithDef>,
    /// このカードに紐づく【信仰】を持つカード（データの `specific_effect_card_ids` の紐づけ）。
    /// 信仰を持つカードは自身を指し、信仰に紐づくだけのカード（(card:90034330)）はその信仰を持つカードを指す [rule:faith.linked]。
    pub faith_link: Option<CardId>,
    /// カードの文面に【スペルブースト時】があるか（常時のキーワードと同じくカードのスクリプトが書き込む）。
    /// (card:10931120)・(card:10131310) の選択対象をこの欄で判定する。
    pub has_spellboost: bool,
    /// 【アクセラレート】のスペルと【結晶】のアミュレット（データから）。
    /// 残りのPPがコストより少ないときにこのカードをプレイする、より安い形 [rule:accelerate.auto] [rule:crystal.auto]（`Game::played_form`）。
    pub alt_forms: Vec<CardId>,
}

impl CardDef {
    /// 印刷されたキーワードと、常時の書き換えから写した場の印の和集合。
    /// 場に写せる印だけを加える。場の印に対応するはずの書き換えを表せない場合は印刷の検査で落とす。
    pub fn marks(&self) -> Keywords {
        let mut marks = self.keywords;
        for &rewrite in &self.rewrites {
            if let Ok(Some(keyword)) = rewrite.field_keyword() {
                marks = marks.union(keyword);
            }
        }
        marks
    }

    /// これを手札から捨てると、捨てられたときの能力が働くか。`card` は捨てる札。
    /// コストの条件が合わず何も起きないものは数えない [rule:discard.idle-hidden]。
    pub fn works_when_discarded(&self, db: &CardDb, card: &crate::ReserveCard) -> bool {
        let Ok((_, state)) = card.seen() else {
            return false;
        };
        let cost = state.cost(self);
        // 自身が捨てられたことだけを見るので、席はどちらでもよい。
        let seat = crate::Seat::First;
        let event = crate::effect::WatchEvent::from_occurrence(
            crate::effect::Event::Discarded,
            &crate::occurrence::Occurrence::Discarded {
                seat,
                id: card.id,
                card: self.id,
                kind: self.kind,
                class: self.class,
                tribes: self.tribes,
                keywords: self.marks() | state.keywords,
                known_to: crate::trace::SeatSet::ALL,
            },
        );
        self.card_abilities().any(|(_, ability)| {
            ability
                .trigger
                .fires(db, card.id, seat, ability.home, crate::Zone::HAND, &event)
                .is_some()
                && !ability.effect.idle_at_cost(cost)
        })
    }

    /// カード自身から働く能力と、その番号（`abilities` の添え字）。カードの能力を読む所はすべてここを通す。
    pub fn card_abilities(&self) -> impl Iterator<Item = (usize, &Ability)> {
        self.abilities
            .iter()
            .enumerate()
            .filter(|(_, ability)| ability.home == AbilityHome::Card)
    }

    pub fn abilities(&self, trigger: Trigger) -> impl Iterator<Item = &Ability> {
        self.card_abilities()
            .map(|(_, ability)| ability)
            .filter(move |ability| ability.trigger == trigger)
    }

    /// このカードが読む【信仰】を持つカード。データの紐づけ（`faith_link`）が無ければ、信仰を持つカードは自身の信仰を読む。
    pub fn faith_source(&self) -> Option<CardId> {
        self.faith_link.or(self.faith.map(|_| self.id))
    }

    /// 【アクト】のPPのコスト（無ければ None）。
    pub fn engage_cost(&self) -> Option<u8> {
        self.card_abilities()
            .find_map(|(_, ability)| match ability.trigger {
                Trigger::Engage(cost) => Some(cost),
                _ => None,
            })
    }

    /// これに【融合】したときに変身するカード。変身しなければ `Some(None)`。
    /// `cost` は今の融合の素材のコストの合計、`kinds` はこれに融合した種類の数。
    /// 素材以外の条件や、変身を含みうるほかの効果があって決まらなければ `None`。
    pub fn transformed_when_fused(&self, cost: i32, kinds: usize) -> Option<Option<CardId>> {
        let mut result = None;
        for (_, ability) in self.card_abilities() {
            if ability.trigger == Trigger::Fused {
                let into = ability.effect.transformed_when_fused(cost, kinds)?;
                result = result.or(into);
            }
        }
        Some(result)
    }

    /// 場の印を持つアミュレットの印の種類 [rule:sigil.enter]。
    /// 土の印はデータのタイプ8、証拠はタイプ21（数値とタイプはビルドのカードIDテーブルから来る）。
    pub fn sigil_kind(&self) -> Option<SigilKind> {
        if self.kind != CardKind::Amulet {
            return None;
        }
        if self.tribes.matches(Tribes::EARTH_SIGIL) {
            Some(SigilKind::EarthSigil)
        } else if self.tribes.matches(Tribes::CLUE) {
            Some(SigilKind::Clue)
        } else {
            None
        }
    }

    /// 【融合】を持つか：能力の選択の枠のどれかが融合の素材を選ぶ。
    pub fn has_fusion(&self) -> bool {
        self.abilities.iter().any(|ability| {
            ability
                .choices
                .iter()
                .any(|spec| matches!(spec.filter, ChoiceFilter::FusionMaterial(_)))
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct CardDb {
    cards: UnordMap<CardId, CardDef>,
}

impl CardDb {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, def: CardDef) {
        self.cards.insert(def.id, def);
    }

    pub fn contains(&self, id: CardId) -> bool {
        self.cards.contains_key(&id)
    }

    /// すべてのカード。カードIDの昇順。
    pub fn iter(&self) -> impl Iterator<Item = &CardDef> {
        self.cards.to_sorted_vec().into_iter().map(|(_, def)| def)
    }

    pub fn len(&self) -> usize {
        self.cards.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    pub fn get_mut(&mut self, id: CardId) -> Option<&mut CardDef> {
        self.cards.get_mut(&id)
    }

    /// ゲームに来るカードはすべて `Game::new` が確かめるので、不変条件として即死させる。
    pub fn get(&self, id: CardId) -> &CardDef {
        self.cards
            .get(&id)
            .unwrap_or_else(|| panic!("card {id:?} is not in the database"))
    }
}
