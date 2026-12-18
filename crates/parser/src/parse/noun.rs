//! 対象を表す名詞句（誰の・どこ・何・修飾）を読む。

use super::{
    CardFilter, CardId, CardKind, ChoiceFilter, Class, Ctx, Cur, HAS, Keywords, SPELLBOOST_HAS,
    Target, Tribes, keyword_of, np_card_filter,
};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Side {
    #[default]
    Any,
    Enemy,
    Own,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Zone {
    #[default]
    Any,
    Board,
    Hand,
    Deck,
    Leader,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum NKind {
    #[default]
    Any,
    Follower,
    Spell,
    Amulet,
    Crest,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Np {
    pub(super) side: Side,
    pub(super) zone: Zone,
    pub(super) kind: NKind,
    pub(super) class: Option<Class>,
    pub(super) tribe: Option<Tribes>,
    pub(super) named: Option<CardId>,
    /// 名指しのカードがフォロワーでない。
    named_not_follower: bool,
    pub(super) keyword: Keywords,
    /// 「「…、…フォロワー」」：ランダムな味方の選択の候補。
    /// 「」のフィルターから読む（`Target::RandomAllyWhere`）。
    pub(super) ally_filter: Option<cardsim_core::AllyFilter>,
    /// 「（タイプ）でない」：そのタイプでないフォロワーすべて（`Target::AllFollowersNotOfTribe`）。
    pub(super) not_tribe: Option<Tribes>,
    /// 「選んでいない」：ランダムな選択がその選択を外す（`Target::RandomEnemyFollowersNotChosen`）。
    pub(super) not_chosen: bool,
    /// 「交戦相手でない」：`Target::RandomEnemyFollowersExceptEngaged`。
    pub(super) except_engaged: bool,
    /// 「体力最大の」：`Target::MaxLifeFollowers`（場の体力最大のフォロワーすべて）。
    pub(super) max_life: bool,
    /// 「超進化後の」：`ChoiceFilter::EnemySuperEvolvedFollower`。
    pub(super) super_evolved: bool,
    /// 「【ラストワード】を持つ」：`Target::RandomAllyWithLastWords`。
    pub(super) last_words: bool,
    pub(super) other: bool,
    pub(super) unevolved: bool,
    pub(super) damaged: bool,
    /// 「相手の場のそれと同名の」：同じ起動の前の能力が選んだカードと同名の相手のフォロワー（`Target::EnemySameNameAsChosen`）。
    pub(super) same_name_as_chosen: bool,
    pub(super) max_atk: bool,
    pub(super) life_at_most: Option<u8>,
    /// 「体力nの」：ちょうどnの体力。
    pub(super) life_exact: Option<u8>,
    pub(super) original_cost_at_least: Option<u8>,
    /// 「コストn以下」：手札のカードは今のコスト、デッキのカードは元のコスト（`CardFilter::max_cost` の意味）。
    pub(super) max_cost: Option<u8>,
    /// 「コストnの」：ちょうどnのコスト。
    pub(super) cost_exact: Option<u8>,
    /// 「【スペルブースト時】を持つ」：`ChoiceFilter::AllyHandSpellboost`。
    pub(super) spellboost: bool,
    /// 「攻撃力n以下」：今の攻撃力。
    pub(super) atk_at_most: Option<u8>,
    /// 「ランダムX枚」：ランダムな枚数は能力のX。
    pub(super) random_x: bool,
    pub(super) random: Option<u8>,
    /// 「ランダムn種類」：n種類の違うカード（`SummonFromDeck` の `distinct`）。
    pub(super) distinct: bool,
    pub(super) all: bool,
    pub(super) count: Option<u8>,
}

impl Np {
    pub(super) fn label(&self) -> String {
        let side = match self.side {
            Side::Any => "board",
            Side::Enemy => "enemy",
            Side::Own => "own",
        };
        let zone = match self.zone {
            Zone::Any | Zone::Board => "board",
            Zone::Hand => "hand",
            Zone::Deck => "deck",
            Zone::Leader => "leader",
        };
        let kind = match self.kind {
            NKind::Any => "card",
            NKind::Follower => "follower",
            NKind::Spell => "spell",
            NKind::Amulet => "amulet",
            NKind::Crest => "crest",
        };
        let mut parts = vec![format!("{side}/{zone}/{kind}")];
        if self.all {
            parts.push("all".into());
        }
        if let Some(n) = self.random {
            parts.push(format!("random{n}"));
        }
        if self.other {
            parts.push("other".into());
        }
        if self.max_life {
            parts.push("max-life".into());
        }
        if self.super_evolved {
            parts.push("super-evolved".into());
        }
        if self.except_engaged {
            parts.push("not-engaged".into());
        }
        if self.same_name_as_chosen {
            parts.push("same-name".into());
        }
        if let Some(n) = self.life_at_most {
            parts.push(format!("life<={n}"));
        }
        if let Some(n) = self.life_exact {
            parts.push(format!("life={n}"));
        }
        if let Some(n) = self.max_cost {
            parts.push(format!("cost<={n}"));
        }
        if let Some(n) = self.cost_exact {
            parts.push(format!("cost={n}"));
        }
        if self.spellboost {
            parts.push("spellboost".into());
        }
        if self.distinct {
            parts.push("distinct".into());
        }
        if self.named.is_some() {
            parts.push("named".into());
        }
        if self.tribe.is_some() {
            parts.push("tribe".into());
        }
        if self.not_tribe.is_some() {
            parts.push("not-tribe".into());
        }
        if self.class.is_some() {
            parts.push("class".into());
        }
        parts.join("+")
    }

    /// 名詞句が持つ修飾の集合。
    pub(super) fn modifiers(&self) -> u32 {
        let flags = [
            (self.class.is_some(), mods::CLASS),
            (self.tribe.is_some(), mods::TRIBE),
            (self.not_tribe.is_some(), mods::NOT_TRIBE),
            (self.named.is_some(), mods::NAMED),
            (self.keyword != Keywords::NONE, mods::KEYWORD),
            (self.ally_filter.is_some(), mods::ALLY_FILTER),
            (self.other, mods::OTHER),
            (self.unevolved, mods::UNEVOLVED),
            (self.damaged, mods::DAMAGED),
            (self.super_evolved, mods::SUPER_EVOLVED),
            (self.last_words, mods::LAST_WORDS),
            (self.same_name_as_chosen, mods::SAME_NAME),
            (self.not_chosen, mods::NOT_CHOSEN),
            (self.except_engaged, mods::EXCEPT_ENGAGED),
            (self.max_life, mods::MAX_LIFE),
            (self.max_atk, mods::MAX_ATK),
            (self.atk_at_most.is_some(), mods::ATK_AT_MOST),
            (self.life_at_most.is_some(), mods::LIFE_AT_MOST),
            (self.life_exact.is_some(), mods::LIFE_EXACT),
            (self.original_cost_at_least.is_some(), mods::ORIGINAL_COST),
            (self.max_cost.is_some(), mods::MAX_COST),
            (self.cost_exact.is_some(), mods::COST_EXACT),
            (self.spellboost, mods::SPELLBOOST),
        ];
        flags
            .iter()
            .filter(|(present, _)| *present)
            .fold(0, |set, (_, flag)| set | flag)
    }

    /// `value` が `expressed` の修飾しか表さないとき、それ以外の修飾を捨てずに読まない。
    fn exactly<T>(&self, value: T, expressed: u32) -> Option<T> {
        (self.modifiers() & !expressed == 0).then_some(value)
    }

    pub(super) fn to_choice(self, source: CardKind) -> Option<ChoiceFilter> {
        use ChoiceFilter::*;
        // 「相手の場のそれと同名のフォロワー」は選択のフィルターを持たない（かたまり全体に働く。`Target::EnemySameNameAsChosen`）。
        if self.same_name_as_chosen {
            return None;
        }
        let follower = self.kind == NKind::Follower;
        let card = self.kind == NKind::Any;
        let (filter, expressed) = match (self.side, self.zone, follower, card) {
            (Side::Enemy, Zone::Board, true, _) if self.super_evolved => {
                (EnemySuperEvolvedFollower, mods::SUPER_EVOLVED)
            }
            (Side::Enemy, Zone::Board, true, _) if self.damaged => {
                (EnemyDamagedFollower, mods::DAMAGED)
            }
            (Side::Enemy, Zone::Board, true, _) if self.life_at_most.is_some() => (
                EnemyFollowerLifeAtMost(self.life_at_most?),
                mods::LIFE_AT_MOST,
            ),
            // 「相手の場の攻撃力4以下のフォロワー1枚」：今の攻撃力。
            (Side::Enemy, Zone::Board, true, _) if self.atk_at_most.is_some() => {
                (EnemyFollowerAtkAtMost(self.atk_at_most?), mods::ATK_AT_MOST)
            }
            (Side::Enemy, Zone::Board, true, _) => (EnemyFollower, 0),
            // 相手の場のカードを1枚選び、それを消滅させる：フォロワーとアミュレットのどちらも選べる（(card:10204110)）。
            (Side::Enemy, Zone::Board, _, true) => (EnemyBoardCard, 0),
            // 名指しのカードがフォロワーでなければ、フォロワーの選択では表せない。
            (Side::Own, Zone::Board, _, _) if self.named.is_some() => {
                if self.named_not_follower {
                    return None;
                }
                (AllyFollowerNamed(self.named?), mods::NAMED)
            }
            (Side::Own, Zone::Board, true, _) if self.tribe.is_some() => {
                (AllyFollowerOfTribe(self.tribe?), mods::TRIBE)
            }
            // 自分の場の元のコストn以上のフォロワー1枚を選ぶ形。
            (Side::Own, Zone::Board, true, _) if self.original_cost_at_least.is_some() => (
                AllyFollowerOfOriginalCostAtLeast(self.original_cost_at_least?),
                mods::ORIGINAL_COST,
            ),
            // 自分の場の【守護】持ちのフォロワーを1枚選ぶ形：キーワードを持つフォロワーだけが選べる（(card:10262310)）。
            (Side::Own, Zone::Board, true, _) if self.keyword != Keywords::NONE => {
                (AllyFollowerWithKeyword(self.keyword), mods::KEYWORD)
            }
            (Side::Own, Zone::Board, true, _) if self.other && self.unevolved => {
                (OtherAllyUnevolvedFollower, mods::OTHER | mods::UNEVOLVED)
            }
            // 「自分の場の進化前のフォロワー1枚」：core にある進化前のフォロワーの選択は `OtherAllyUnevolvedFollower` だけで、発生源を除く。
            // 発生源がフォロワーでなければこの除外は空なので意味は同じ。フォロワーなら発生源自身を選べるので推測しない（未対応）。
            (Side::Own, Zone::Board, true, _) if self.unevolved => {
                if source == CardKind::Follower {
                    return None;
                }
                (OtherAllyUnevolvedFollower, mods::UNEVOLVED)
            }
            (Side::Own, Zone::Board, true, _) if self.other => (OtherAllyFollower, mods::OTHER),
            (Side::Own, Zone::Board, true, _) => (AllyFollower, 0),
            (Side::Own, Zone::Board, _, true) => (AllyCard, mods::OTHER),
            (Side::Any, Zone::Board, true, _) if self.other => (OtherFollower, mods::OTHER),
            // 「場のフォロワー1枚」：両方の盤面のフォロワーで、起動したカードを除く（`ChoiceFilter::BoardFollower`）。
            (Side::Any, Zone::Board, true, _) => (BoardFollower, 0),
            (Side::Any, Zone::Board, _, true) => (BoardCard, mods::OTHER),
            // 自分の手札の【スペルブースト時】持ちのカード1枚。
            (Side::Own, Zone::Hand, _, true) if self.spellboost => {
                (AllyHandSpellboost, mods::SPELLBOOST)
            }
            // 自分の手札のコストn以下のアーティファクトフォロワー1枚。
            // core にある手札のフォロワーのフィルターは `AllyHandFollowerOfTribe` だけなので、タイプの無いコストは読まない（スクリプトはそう書かない）。
            (Side::Own, Zone::Hand, true, _) if self.tribe.is_some() => (
                AllyHandFollowerOfTribe {
                    tribe: self.tribe?,
                    max_cost: self.max_cost,
                },
                mods::TRIBE | mods::MAX_COST,
            ),
            (Side::Own, Zone::Hand, true, _) => (AllyHandFollower, 0),
            (Side::Own, Zone::Hand, _, true) => (AllyHandCard, 0),
            (Side::Own, Zone::Hand, _, _) if self.kind == NKind::Spell => (AllyHandSpell, 0),
            // 手札のアミュレットの選択は `AllyHandAmulet`。
            // (card:10161110)。
            (Side::Own, Zone::Hand, _, _) if self.kind == NKind::Amulet => (AllyHandAmulet, 0),
            _ => return None,
        };
        self.exactly(filter, expressed)
    }

    /// 「自分の場の…フォロワー」の修飾を `AllyFilter` にまとめる。
    fn ally_where(&self) -> cardsim_core::AllyFilter {
        let mut filter = self.ally_filter.unwrap_or_default();
        filter.other |= self.other;
        filter.unevolved |= self.unevolved;
        filter.keywords = filter.keywords | self.keyword;
        filter.min_original_cost = filter.min_original_cost.or(self.original_cost_at_least);
        filter.tribe = self.tribe.unwrap_or_default();
        filter
    }

    pub(super) fn to_target(self) -> Option<Target> {
        use Target::*;
        let follower = self.kind == NKind::Follower;
        let card = self.kind == NKind::Any;
        // 「相手の場のそれと同名の…」は独自のかたまり。そのうちのn枚や1枚は同じものではない（`EnemySameNameAsChosen` はかたまり全体）。
        if self.same_name_as_chosen && self.random.is_some() {
            return None;
        }
        const ALLY_WHERE: u32 =
            mods::OTHER | mods::UNEVOLVED | mods::KEYWORD | mods::ORIGINAL_COST | mods::ALLY_FILTER;
        if let Some(n) = self.random {
            let (target, expressed) = match (self.side, self.zone, follower) {
                // 「自分の場の『X』からランダムn枚」：名前で選ぶ（1枚でもいう）。
                (Side::Own, Zone::Board, _) if self.named.is_some() => {
                    (RandomAllyNamed(self.named?, n), mods::NAMED)
                }
                (Side::Enemy, Zone::Board, true) if self.max_atk => {
                    (RandomEnemyMaxAtk(n), mods::MAX_ATK)
                }
                (Side::Enemy, Zone::Board, true) if self.keyword != Keywords::NONE => {
                    (RandomEnemyFollowersWith(self.keyword, n), mods::KEYWORD)
                }
                (Side::Enemy, Zone::Board, true) if self.except_engaged => {
                    (RandomEnemyFollowersExceptEngaged(n), mods::EXCEPT_ENGAGED)
                }
                (Side::Enemy, Zone::Board, true) => (RandomEnemyFollowers(n), 0),
                // 「自分の場の他の（タイプ）・フォロワーからランダムn枚」など：修飾を `AllyFilter` で表す（(card:10452130)）。
                (Side::Own, Zone::Board, true) if self.modifiers() & ALLY_WHERE != 0 => {
                    (RandomAllyWhere(self.ally_where(), n), ALLY_WHERE)
                }
                // 「自分の場の（タイプ）・フォロワーからランダムn枚」：タイプも `AllyFilter` で表す（(card:11052110) の死者）。
                (Side::Own, Zone::Board, true) if self.tribe.is_some() => {
                    (RandomAllyWhere(self.ally_where(), n), mods::TRIBE)
                }
                // 自分の場の【ラストワード】持ちのカードからランダムにn枚。
                (Side::Own, Zone::Board, _) if self.last_words && card => {
                    (RandomAllyWithLastWords(n), mods::LAST_WORDS)
                }
                // 超進化後の自分のフォロワーからランダムにn枚。
                (Side::Own, Zone::Board, true) if self.super_evolved => {
                    (RandomAllySuperEvolved(n), mods::SUPER_EVOLVED)
                }
                (Side::Own, Zone::Board, true) => (RandomAllyFollowers(n), 0),
                // 「自分の手札のスペルからランダム1枚」：手札のカードのランダムな選択（(card:10334120)）。
                // 修飾は `np_card_filter` が確かめる。
                (Side::Own, Zone::Hand, _) => {
                    return Some(RandomAllyHandCardsMatching(
                        np_card_filter(&self, false)?,
                        n,
                    ));
                }
                (Side::Any, Zone::Board, true) if self.other => {
                    (RandomOtherFollowers(n), mods::OTHER)
                }
                _ => return None,
            };
            return self.exactly(target, expressed);
        }
        if self.all {
            let (target, expressed) = match (self.side, self.zone, follower, card) {
                (Side::Enemy, Zone::Board, true, _) if self.same_name_as_chosen => {
                    (EnemySameNameAsChosen, mods::SAME_NAME)
                }
                (Side::Enemy, Zone::Board, true, _) if self.damaged => {
                    (EnemyDamagedFollowers, mods::DAMAGED)
                }
                (Side::Enemy, Zone::Board, true, _) if self.life_at_most.is_some() => (
                    EnemyFollowersLifeAtMost(self.life_at_most?),
                    mods::LIFE_AT_MOST,
                ),
                (Side::Enemy, Zone::Board, true, _) if self.life_exact.is_some() => (
                    EnemyFollowersWithLife(i32::from(self.life_exact?)),
                    mods::LIFE_EXACT,
                ),
                (Side::Enemy, Zone::Board, true, _) => (EnemyFollowers, 0),
                (Side::Enemy, Zone::Hand, true, _) => (EnemyHandFollowers, 0),
                (Side::Own, Zone::Board, _, _) if self.named.is_some() => {
                    (AllyNamed(self.named?), mods::NAMED)
                }
                (Side::Own, Zone::Board, true, _) if self.other && self.class.is_some() => (
                    OtherAllyFollowersOfClass(self.class?),
                    mods::OTHER | mods::CLASS,
                ),
                (Side::Own, Zone::Board, true, _) if self.tribe.is_some() => {
                    (AllyFollowersOfTribe(self.tribe?), mods::TRIBE)
                }
                (Side::Own, Zone::Board, true, _) if self.other => {
                    (OtherAllyFollowers, mods::OTHER)
                }
                (Side::Own, Zone::Board, true, _) if self.unevolved => {
                    (AllyUnevolvedFollowers, mods::UNEVOLVED)
                }
                (Side::Own, Zone::Board, true, _) => (AllyFollowers, 0),
                // 「自分の場の他のカードすべて」（(card:10371110)）。
                (Side::Own, Zone::Board, _, true) if self.other => (OtherAllyCards, mods::OTHER),
                // 「自分の場の（タイプ）・アミュレットすべて」（(card:11053310)）。
                (Side::Own, Zone::Board, _, _)
                    if self.kind == NKind::Amulet && self.tribe.is_some() =>
                {
                    (AllyAmuletsOfTribe(self.tribe?), mods::TRIBE)
                }
                (Side::Own, Zone::Board, _, _) if self.kind == NKind::Amulet => (AllyAmulets, 0),
                (Side::Any, Zone::Board, true, _) if self.not_tribe.is_some() => {
                    (AllFollowersNotOfTribe(self.not_tribe?), mods::NOT_TRIBE)
                }
                (Side::Any, Zone::Board, true, _) if self.other => (OtherFollowers, mods::OTHER),
                // 「場の体力最大のフォロワーすべて」：両方の盤面で今のライフが最大の生きているフォロワー。
                (Side::Any, Zone::Board, true, _) if self.max_life => {
                    (MaxLifeFollowers, mods::MAX_LIFE)
                }
                (Side::Any, Zone::Board, true, _) => (AllFollowers, 0),
                (Side::Any, Zone::Board, _, _) if self.kind == NKind::Amulet => (AllAmulets, 0),
                // 「自分の手札のコスト2以下の（クラス）・カードすべて」：コストはフィルターで表す（(card:10114120)）。
                // 修飾は `np_card_filter` が確かめる。
                (Side::Own, Zone::Hand, _, _)
                    if self.max_cost.is_some() || self.cost_exact.is_some() =>
                {
                    return Some(AllyHandCardsMatching(np_card_filter(&self, true)?));
                }
                (Side::Own, Zone::Hand, true, _) if self.tribe.is_some() => {
                    (AllyHandFollowersOfTribe(self.tribe?), mods::TRIBE)
                }
                // 「自分の手札の（クラス）・フォロワーすべて」：手札にクラスだけのフォロワーの対象は無く、スクリプトは一般的なフィルターを書く（`AllyHandCardsMatching`）。
                (Side::Own, Zone::Hand, true, _) if self.class.is_some() => (
                    AllyHandCardsMatching(CardFilter {
                        kind: Some(CardKind::Follower),
                        class: self.class,
                        ..CardFilter::ANY
                    }),
                    mods::CLASS,
                ),
                (Side::Own, Zone::Hand, true, _) => (AllyHandFollowers, 0),
                (Side::Own, Zone::Hand, _, true) if self.class.is_some() => {
                    (AllyHandCardsOfClass(self.class?), mods::CLASS)
                }
                (Side::Own, Zone::Hand, _, true) => (AllyHandCards, 0),
                (Side::Own, Zone::Hand, _, _) if self.kind == NKind::Spell => (
                    AllyHandSpellsOfTribe(self.tribe.unwrap_or(Tribes::NONE)),
                    mods::TRIBE,
                ),
                (Side::Any, Zone::Leader, _, _) => (AllLeaders, 0),
                (Side::Enemy, Zone::Leader, _, _) => (EnemyLeader, 0),
                (Side::Own, Zone::Leader, _, _) => (OwnLeader, 0),
                _ => return None,
            };
            return self.exactly(target, expressed);
        }
        // 単体の対象には選択枠か代名詞が要る。そのための `Target` は無い。
        // 「相手の場のそれと同名のフォロワー1枚」は名前の選択になるが、そんな対象は無いので推測しない。
        if self.same_name_as_chosen {
            return None;
        }
        let target = match (self.side, self.zone, follower) {
            (Side::Enemy, Zone::Leader, _) => EnemyLeader,
            (Side::Own, Zone::Leader, _) => OwnLeader,
            _ => return None,
        };
        self.exactly(target, 0)
    }
}

/// `Np` の修飾のビット。
pub(super) mod mods {
    pub(crate) const CLASS: u32 = 1 << 0;
    pub(crate) const TRIBE: u32 = 1 << 1;
    pub(crate) const NOT_TRIBE: u32 = 1 << 2;
    pub(crate) const NAMED: u32 = 1 << 3;
    pub(crate) const KEYWORD: u32 = 1 << 4;
    pub(crate) const ALLY_FILTER: u32 = 1 << 5;
    pub(crate) const OTHER: u32 = 1 << 6;
    pub(crate) const UNEVOLVED: u32 = 1 << 7;
    pub(crate) const DAMAGED: u32 = 1 << 8;
    pub(crate) const SUPER_EVOLVED: u32 = 1 << 9;
    pub(crate) const LAST_WORDS: u32 = 1 << 10;
    pub(crate) const SAME_NAME: u32 = 1 << 11;
    pub(crate) const NOT_CHOSEN: u32 = 1 << 12;
    pub(crate) const EXCEPT_ENGAGED: u32 = 1 << 13;
    pub(crate) const MAX_LIFE: u32 = 1 << 14;
    pub(crate) const MAX_ATK: u32 = 1 << 15;
    pub(crate) const ATK_AT_MOST: u32 = 1 << 16;
    pub(crate) const LIFE_AT_MOST: u32 = 1 << 17;
    pub(crate) const LIFE_EXACT: u32 = 1 << 18;
    pub(crate) const ORIGINAL_COST: u32 = 1 << 19;
    pub(crate) const MAX_COST: u32 = 1 << 20;
    pub(crate) const COST_EXACT: u32 = 1 << 21;
    pub(crate) const SPELLBOOST: u32 = 1 << 22;
}

pub(super) fn take_np(cur: &mut Cur<'_>, ctx: &Ctx) -> Option<Np> {
    let mut np = Np::default();
    if cur.eat("相手の") {
        np.side = Side::Enemy;
    } else if cur.eat("自分の") {
        np.side = Side::Own;
    } else if !cur.peek("場") && !cur.peek("リーダー") {
        return None;
    }
    // ゾーン。
    let mut probe = *cur;
    if probe.eat("場の") {
        np.zone = Zone::Board;
        *cur = probe;
    } else if probe.eat("手札の") || probe.eat("手札") {
        np.zone = Zone::Hand;
        *cur = probe;
    } else if probe.eat("デッキの") || probe.eat("デッキ") {
        np.zone = Zone::Deck;
        *cur = probe;
    } else if probe.eat("場") {
        np.zone = Zone::Board;
        *cur = probe;
    } else if probe.eat("リーダー") {
        np.zone = Zone::Leader;
        *cur = probe;
    } else if np.side == Side::Any {
        return None;
    }
    // 修飾の後、種類。
    loop {
        if cur.eat("他の") {
            np.other = true;
        } else if cur.eat("進化前の") {
            np.unevolved = true;
        } else if cur.eat("ダメージを受けている") {
            np.damaged = true;
        } else if cur.eat("それと同名の") {
            np.same_name_as_chosen = true;
        } else if let Some(tribe) = ctx.names.take_tribe_before(cur, "でない") {
            // 「場のアサイラントでないフォロワーすべて」（(card:10603210)）。
            np.not_tribe = Some(tribe);
        } else if cur.eat("選んでいない") {
            // まだ選んでいない相手フォロワーからランダムに1枚。
            np.not_chosen = true;
        } else if cur.eat("交戦相手でない") {
            // 交戦相手でない相手フォロワーからランダムに1枚。
            np.except_engaged = true;
        } else if cur.eat("体力最大の") {
            // 「場の体力最大のフォロワーすべて」（(card:10341310)）。
            np.max_life = true;
        } else if cur.eat("超進化後の") {
            // 「相手の場の超進化後のフォロワー1枚」（(card:10261110)）。
            np.super_evolved = true;
        } else if cur.eat("【ラストワード】を持つ") {
            // 自分の場の【ラストワード】持ちのカードからランダムに1枚。
            np.last_words = true;
        } else if let Some(filter) = take_quoted_ally_filter(cur) {
            // 自分の場の他の、【守護】持ちで進化前のフォロワーからランダムに1枚。
            np.ally_filter = Some(filter);
            np.kind = NKind::Follower;
        } else if cur.eat("攻撃力最大の") {
            np.max_atk = true;
        } else if let Some(n) = take_num_before(cur, "攻撃力", "以下") {
            // 「相手の場の攻撃力4以下のフォロワー」：今の攻撃力で絞る。
            np.atk_at_most = Some(n);
        } else if let Some(n) = take_num_before(cur, "体力", "以下") {
            np.life_at_most = Some(n);
        } else if let Some(n) = take_num_before(cur, "体力", "の") {
            np.life_exact = Some(n);
        } else if let Some(n) = take_num_before(cur, "元のコスト", "以上") {
            np.original_cost_at_least = Some(n);
        } else if let Some(n) = take_num_before(cur, "コスト", "以下") {
            // 「コスト5以下の（タイプ）・フォロワー」：コストの上限を読む。
            np.max_cost = Some(n);
        } else if let Some(n) = take_num_before(cur, "コスト", "の") {
            np.cost_exact = Some(n);
        } else if cur.eat(SPELLBOOST_HAS) {
            // 自分の手札の【スペルブースト時】持ちのカード。
            np.spellboost = true;
            np.kind = NKind::Any;
        } else if cur.peek("【") {
            let mut probe = *cur;
            if let Some(token) = probe.take_tag()
                && let Some(kw) = keyword_of(token)
                && probe.eat(HAS)
            {
                np.keyword = np.keyword | kw;
                *cur = probe;
                continue;
            }
            break;
        } else {
            break;
        }
    }
    // 種類。
    let mut probe = *cur;
    if let Some(class) = ctx.names.take_class(&mut probe)
        && probe.eat("・")
    {
        np.class = Some(class);
        *cur = probe;
    }
    let mut probe = *cur;
    if let Some(kind) = take_kind(&mut probe, ctx) {
        np.kind = kind;
        *cur = probe;
    } else if let Some(id) = ctx.names.take_card(&mut probe) {
        np.named = Some(id);
        np.named_not_follower = ctx.names.not_followers.contains(&id);
        *cur = probe;
    } else if let Some(tribe) = ctx.names.take_tribe(&mut probe) {
        np.tribe = Some(tribe);
        if probe.eat("フォロワー") {
            np.kind = NKind::Follower;
            *cur = probe;
        } else if probe.eat("アミュレット") {
            // 「自分の場の証拠・アミュレットすべて」：タイプのアミュレット（(card:11053310)）。
            np.kind = NKind::Amulet;
            *cur = probe;
        } else if probe.eat("スペル") {
            // 「自分の手札のマナリア・スペルすべて」：タイプのスペル（(card:10833110)）。
            np.kind = NKind::Spell;
            *cur = probe;
        }
    } else if np.zone == Zone::Leader {
        // 「リーダーすべて」は呼び出し側が扱う。
    } else if np.zone == Zone::Hand || np.zone == Zone::Deck {
        // 「自分の手札すべて」は種類が無い。
    } else if np.named.is_some() || np.ally_filter.is_some() {
        // 「自分の『X』」 / 「自分の場の「…フォロワー」」 handled above.
    } else {
        // 種類の無い「場のフォロワー」と、種類の無い盤面の名詞句は、規則が理解する名詞句の始まりではない。
        return None;
    }
    // 回数。
    if cur.eat("からランダム") {
        // 「からランダムX枚」：枚数は能力のX。
        if cur.eat("X") {
            cur.eat("枚").then_some(())?;
            np.random_x = true;
        } else {
            let n = cur.take_u8()?;
            // 「ランダム3種類」：違うカード。「ランダム3枚」：3枚。
            np.distinct = cur.eat("種類");
            if !np.distinct {
                cur.eat("枚").then_some(())?;
            }
            np.random = Some(n);
        }
    } else if cur.eat("すべて") {
        np.all = true;
    } else if let Some(n) = cur.take_u8() {
        np.distinct = cur.eat("種類");
        if !np.distinct {
            cur.eat("枚").then_some(())?;
        }
        np.count = Some(n);
    }
    if np.zone == Zone::Any && np.kind == NKind::Any && np.named.is_none() {
        return None;
    }
    Some(np)
}

/// 「」の中で条件を並べた味方フォロワーの句：ランダムな味方の選択の候補（このターン中に攻撃していない進化前のフォロワー、元のコストn以上の進化前のフォロワー、キーワード持ちの進化前のフォロワー）。
fn take_quoted_ally_filter(cur: &mut Cur<'_>) -> Option<cardsim_core::AllyFilter> {
    let mut probe = *cur;
    let quoted = probe.take_quoted()?;
    let mut inner = Cur::new(quoted);
    let mut filter = cardsim_core::AllyFilter::default();
    let mut any = false;
    loop {
        inner.skip_ws();
        if inner.done() {
            break;
        }
        if inner.eat("、") {
            continue;
        }
        if inner.eat("このターン中に攻撃していない") {
            filter.not_attacked = true;
            any = true;
            continue;
        }
        if inner.eat("進化前の") {
            filter.unevolved = true;
            any = true;
            continue;
        }
        if let Some(n) = take_num_before(&mut inner, "元のコスト", "以上") {
            filter.min_original_cost = Some(n);
            any = true;
            continue;
        }
        if inner.peek("【") {
            let mut tag = inner;
            if let Some(token) = tag.take_tag()
                && let Some(kw) = keyword_of(token)
                && tag.eat("を持つ")
            {
                filter.keywords = filter.keywords | kw;
                any = true;
                inner = tag;
                continue;
            }
        }
        break;
    }
    inner.eat("フォロワー").then_some(())?;
    if !inner.done() || !any {
        return None;
    }
    *cur = probe;
    Some(filter)
}

pub(super) fn take_kind(cur: &mut Cur<'_>, ctx: &Ctx) -> Option<NKind> {
    let _ = ctx;
    if cur.eat("フォロワー") {
        Some(NKind::Follower)
    } else if cur.eat("カード") {
        Some(NKind::Any)
    } else if cur.eat("アミュレット") {
        Some(NKind::Amulet)
    } else if cur.eat("スペル") {
        Some(NKind::Spell)
    } else if cur.eat("クレスト") {
        Some(NKind::Crest)
    } else {
        None
    }
}

pub(super) fn take_num_before(cur: &mut Cur<'_>, before: &str, after: &str) -> Option<u8> {
    let mut probe = *cur;
    if !probe.eat(before) {
        return None;
    }
    let n = probe.take_u8()?;
    if !probe.eat(after) {
        return None;
    }
    // 体力の修飾句の末尾の助詞を消費する。
    let _ = probe.eat("の");
    *cur = probe;
    Some(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parts::*;
    use crate::parse::test_support::*;
    use crate::parse::*;
    use cardsim_core::{EvolveKind, SigilKind};
    use std::collections::HashMap;

    #[test]
    fn the_hand_followers_of_a_tribe_are_a_target_of_their_own() {
        // 「自分の手札の（タイプ）・フォロワーすべて」：素の手札のフォロワーではタイプが落ちる。
        let names = Names {
            tribes: vec![("試験用のタイプ".to_string(), Tribes::PUPPETRY)],
            ..Default::default()
        };
        let effect = sentence(
            "自分の手札の試験用のタイプ・フォロワーすべては+3/+2する。",
            &names,
            CardKind::Follower,
        );
        assert_eq!(
            effect,
            Effect::Buff(Target::AllyHandFollowersOfTribe(Tribes::PUPPETRY), 3, 2)
        );
        // 種類が無ければ素のかたまり。
        let effect = sentence(
            "自分の手札のフォロワーすべては+3/+2する。",
            &names,
            CardKind::Follower,
        );
        assert_eq!(effect, Effect::Buff(Target::AllyHandFollowers, 3, 2));
    }

    #[test]
    fn the_enemy_followers_with_the_chosen_name() {
        // 同じ発動の前の能力が選んだカードと同名の相手のフォロワー（(card:10334110)）。
        let text = [
            ENEMY,
            FIELD_OF,
            THAT_ONE,
            "と",
            "同名の",
            FOLLOWER,
            ALL,
            WO,
            "消滅。",
        ]
        .concat();
        let effect = sentence(&text, &Names::default(), CardKind::Follower);
        assert_eq!(effect, Effect::Banish(Target::EnemySameNameAsChosen));
    }

    #[test]
    fn a_deck_search_reads_the_filter_and_the_count() {
        let names = Names {
            classes: vec![("ネメシス".to_string(), Class::Portal)],
            ..Default::default()
        };
        let one = sentence(
            "自分のデッキのコスト6以下のネメシス・フォロワーからランダム2枚を自分の場に出す。",
            &names,
            CardKind::Follower,
        );
        assert_eq!(
            one,
            Effect::SummonFromDeck {
                filter: CardFilter {
                    kind: Some(CardKind::Follower),
                    class: Some(Class::Portal),
                    max_cost: Some(6),
                    ..CardFilter::ANY
                },
                count: 2,
                distinct: false,
            }
        );
        // 「5種類」：5種類の違うカード。
        let distinct = sentence(
            "自分のデッキのコスト6以下のフォロワーからランダム5種類を自分の場に出す。",
            &Names::default(),
            CardKind::Follower,
        );
        assert_eq!(
            distinct,
            Effect::SummonFromDeck {
                filter: CardFilter {
                    kind: Some(CardKind::Follower),
                    max_cost: Some(6),
                    ..CardFilter::ANY
                },
                count: 5,
                distinct: true,
            }
        );
        // 「コスト2のスペル3種類を引く」：違うカードを引くフィルター付きのドロー。
        let drawn = sentence(
            "自分のデッキからコスト2のスペル3種類を引く。",
            &Names::default(),
            CardKind::Spell,
        );
        assert_eq!(
            drawn,
            Effect::DrawFilteredDistinct(
                CardFilter {
                    kind: Some(CardKind::Spell),
                    min_cost: Some(2),
                    max_cost: Some(2),
                    ..CardFilter::ANY
                },
                3,
            )
        );
    }

    #[test]
    fn a_hand_card_choice_reads_its_cost_tribe_and_spellboost() {
        // 手札のタイプ付きフォロワーの選択は、コストとタイプをフィルターにする。
        let names = Names {
            tribes: vec![("試験用のアーティファクト".to_string(), Tribes::ARTIFACT)],
            ..Default::default()
        };
        let text = [
            "【ファンファーレ】",
            OWN,
            HAND_OF,
            "コスト4以下の試験用のアーティファクト・フォロワー4枚",
            WO,
            "選ぶ。",
            COPY_OF_IT,
            "1",
            TO_OWN_FIELD,
            "。",
        ]
        .concat();
        let copy = abilities(&text, &names, CardKind::Follower);
        assert_eq!(
            copy[0].choices,
            vec![ChoiceSpec {
                filter: ChoiceFilter::AllyHandFollowerOfTribe {
                    tribe: Tribes::ARTIFACT,
                    max_cost: Some(4),
                },
                count: Value::Const(4),
            }]
        );
        assert_eq!(copy[0].effect, Effect::CopyChosenToBoard(0));
        // 手札にある【スペルブースト時】持ちのカードの選択。
        let text = [
            OWN,
            HAND_OF,
            SPELLBOOST_HAS,
            CARD,
            "2枚",
            WO,
            "選ぶ。",
            "それは2",
            SPELLBOOSTS,
            "。",
        ]
        .concat();
        let boosted = abilities(&text, &Names::default(), CardKind::Spell);
        assert_eq!(
            boosted[0].choices,
            vec![ChoiceSpec {
                filter: ChoiceFilter::AllyHandSpellboost,
                count: Value::Const(2),
            }]
        );
        assert_eq!(
            boosted[0].effect,
            Effect::Spellboost(Target::Chosen(0), 2.into())
        );
    }

    #[test]
    fn a_quoted_filter_names_the_pool_of_an_ally_pick() {
        // 自分の場の「」のフィルター（元のコストと進化前）を読む。
        let text = [
            OWN,
            FIELD_OF,
            "「",
            ORIGINAL_COST,
            "7",
            "以上の",
            "、",
            "進化前の",
            FOLLOWER,
            "」",
            FROM,
            RANDOM,
            "2枚",
            "は進化する。",
        ]
        .concat();
        let effect = sentence(&text, &Names::default(), CardKind::Spell);
        assert_eq!(
            effect,
            Effect::EvolveTargets(
                Target::RandomAllyWhere(
                    cardsim_core::AllyFilter {
                        unevolved: true,
                        min_original_cost: Some(7),
                        ..Default::default()
                    },
                    2,
                ),
                EvolveKind::Evolve,
            )
        );
    }

    #[test]
    fn an_x_random_enemy_pick_is_the_attack_life_bound_target() {
        // 相手の場の、攻撃力に上限のあるフォロワーからランダムX枚へ「」を付与する文は、
        // Xを区切りの定義から読み、選択を覚える。
        let quoted = ["フォロワー", "や", "リーダー", WO, "攻撃できない。"].concat();
        let granted = ["自分のターン終了時、", "これを消滅。"].concat();
        let text = [
            "自分のターン終了時、",
            ENEMY,
            FIELD_OF,
            "攻撃力4以下の",
            FOLLOWER,
            FROM,
            RANDOM,
            "X枚は「",
            &quoted,
            "」と「",
            &granted,
            "」を持つ。Xは",
            OWN,
            "クレストの数である。",
        ]
        .concat();
        let abilities = abilities(&text, &Names::default(), CardKind::Crest);
        let Some(Effect::Seq(steps)) = abilities.first().map(|a| a.effect.clone()) else {
            panic!("one ability with steps: {abilities:?}");
        };
        assert_eq!(
            steps[0],
            Effect::Remember(Target::RandomEnemyFollowersAtkAtMost(4, Value::CrestCount))
        );
        assert_eq!(
            steps[1],
            Effect::Grant(Target::Remembered, Rewrite::CannotAttack.into())
        );
        assert!(
            matches!(steps[2], Effect::GrantText(Target::Remembered, _)),
            "second 「」 is granted: {steps:?}"
        );
    }

    #[test]
    fn a_named_card_on_the_board_is_a_random_pick_of_that_name() {
        // 「自分の場の『X』からランダム1枚…」：名前で選ぶ（`RandomAllyNamed`）。
        // カウントを増やす文と、能力値を上げる文の両方が同じ名詞句を使う。
        let names = Names {
            cards: HashMap::from([("試験用の指輪".to_string(), CardId::new(5550001))]),
            classes: vec![("ナイトメア".to_string(), Class::Abyss)],
            ..Default::default()
        };
        let effect = sentence(
            "自分の場の『試験用の指輪』からランダム2枚のカウントを+2する。",
            &names,
            CardKind::Follower,
        );
        assert_eq!(
            effect,
            Effect::AddCountdownTo(Target::RandomAllyNamed(CardId::new(5550001), 2), 2)
        );
        let effect = sentence(
            "自分の場の『試験用の指輪』からランダム2枚は+2/+1する。",
            &names,
            CardKind::Follower,
        );
        assert_eq!(
            effect,
            Effect::Buff(Target::RandomAllyNamed(CardId::new(5550001), 2), 2, 1)
        );
        // 知らない名前は読まない（推測して別の対象にしない）。
        let no_names = Names::default();
        let ctx = Ctx::new(&no_names, CardKind::Follower);
        let mut cur = Cur::new("自分の場の『知らないカード』からランダム2枚のカウントを+2する。");
        assert!(take_np(&mut cur, &ctx).is_none());
    }

    #[test]
    fn the_choice_filters_of_the_hand_the_enemy_board_and_a_keyword() {
        let names = Names::default();
        // 手札のアミュレットの選択は `AllyHandAmulet`。
        let card = card_abilities(
            "自分の手札のアミュレット2枚を選ぶ。それのコストを-2する。",
            &names,
            CardKind::Spell,
        );
        assert_eq!(card.len(), 1, "{card:?}");
        assert_eq!(card[0].choices[0].filter, ChoiceFilter::AllyHandAmulet);
        assert_eq!(card[0].effect, Effect::ModifyCost(Target::Chosen(0), -2));
        // 相手の場のカードの選択は、フォロワーもアミュレットも選べる。
        let card = card_abilities(
            "相手の場のカード2枚を選ぶ。それを消滅。",
            &names,
            CardKind::Spell,
        );
        assert_eq!(card[0].choices[0].filter, ChoiceFilter::EnemyBoardCard);
        assert_eq!(card[0].effect, Effect::Banish(Target::Chosen(0)));
        // キーワードを持つ自分のフォロワーの選択だけがキーワードのフィルターになる。
        let text = [
            OWN,
            FIELD_OF,
            "【守護】",
            HAS,
            FOLLOWER,
            "2枚",
            WO,
            "選ぶ。",
            "それは+1/+2する。",
        ]
        .concat();
        let card = card_abilities(&text, &names, CardKind::Spell);
        assert_eq!(
            card[0].choices[0].filter,
            ChoiceFilter::AllyFollowerWithKeyword(Keywords::WARD)
        );
        assert_eq!(card[0].effect, Effect::Buff(Target::Chosen(0), 1, 2));
        // 似ているが、キーワードの無いフォロワーの選択と、相手の場のフォロワーの選択はそのままのフィルター（種類の無い「カード」に広げない）。
        let text = [
            OWN,
            FIELD_OF,
            FOLLOWER,
            "2枚",
            WO,
            "選ぶ。",
            "それは+1/+2する。",
        ]
        .concat();
        let card = card_abilities(&text, &names, CardKind::Spell);
        assert_eq!(card[0].choices[0].filter, ChoiceFilter::AllyFollower);
        let text = [
            ENEMY,
            FIELD_OF,
            FOLLOWER,
            "2枚",
            WO,
            "選ぶ。",
            "それを破壊。",
        ]
        .concat();
        let card = card_abilities(&text, &names, CardKind::Spell);
        assert_eq!(card[0].choices[0].filter, ChoiceFilter::EnemyFollower);
        // 似ているが、キーワードのフィルターで表せない修飾（「他の」）が付いた選択は読まない（修飾を捨てて選択の範囲を広げない）。
        assert!(
            card_abilities(
                &[
                    OWN,
                    FIELD_OF,
                    OTHER,
                    "【守護】",
                    HAS,
                    FOLLOWER,
                    "2枚",
                    WO,
                    "選ぶ。",
                    "それは+0/+2する。",
                ]
                .concat(),
                &names,
                CardKind::Spell,
            )
            .is_empty()
        );
        // 似ているが、手札のアミュレットにコストの範囲が付いた選択は読まない。
        assert!(
            card_abilities(
                "自分の手札のコスト3以下のアミュレット2枚を選ぶ。それのコストを-2する。",
                &names,
                CardKind::Spell,
            )
            .is_empty()
        );
        // 似ているが、相手の場のカードにキーワードが付いた選択は読まない。
        assert!(
            card_abilities(
                &[
                    ENEMY,
                    FIELD_OF,
                    "【守護】",
                    HAS,
                    CARD,
                    "2枚",
                    WO,
                    "選ぶ。",
                    "それを消滅。",
                ]
                .concat(),
                &names,
                CardKind::Spell,
            )
            .is_empty()
        );
    }

    #[test]
    fn the_hand_spells_of_a_tribe_are_a_target_of_their_own() {
        // 「自分の手札の（タイプ）・スペルすべて」：タイプのスペルだけのコスト。
        let names = Names {
            tribes: vec![("試験用のタイプ".to_string(), Tribes::PUPPETRY)],
            ..Default::default()
        };
        assert_eq!(
            sentence(
                "自分の手札の試験用のタイプ・スペルすべてのコストを-1する。",
                &names,
                CardKind::Follower,
            ),
            Effect::ModifyCost(Target::AllyHandSpellsOfTribe(Tribes::PUPPETRY), -1)
        );
        // 似ているが、タイプのアミュレットのコストはこの形では読まない。
        unread(
            "自分の手札の試験用のタイプ・アミュレットすべてのコストを-1する。",
            &names,
            CardKind::Follower,
        );
    }

    #[test]
    fn a_choice_or_a_target_never_drops_a_modifier_it_cannot_express() {
        let names = Names {
            cards: HashMap::from([
                ("試験用のα".to_string(), CardId::new(5550021)),
                ("試験用のアミュレット".to_string(), CardId::new(5550024)),
            ]),
            not_followers: std::collections::HashSet::from([CardId::new(5550024)]),
            tribes: vec![("試験用の人形".to_string(), Tribes::PUPPETRY)],
            classes: vec![("ビショップ".to_string(), Class::Haven)],
            ..Default::default()
        };
        for text in [
            &[
                ENEMY,
                FIELD_OF,
                "【守護】",
                HAS,
                FOLLOWER,
                "2枚",
                WO,
                "選ぶ。",
            ]
            .concat(),
            "相手の場の進化前のフォロワー2枚を選ぶ。",
            "相手の場のコスト3以下のフォロワー2枚を選ぶ。",
            "相手の場のビショップ・フォロワー2枚を選ぶ。",
            "相手の場の試験用の人形・フォロワー2枚を選ぶ。",
            &[
                OWN,
                FIELD_OF,
                "【守護】",
                HAS,
                "『試験用のα』",
                "2枚",
                WO,
                "選ぶ。",
            ]
            .concat(),
            &[
                OWN,
                FIELD_OF,
                "【守護】",
                HAS,
                "試験用の人形",
                "・",
                FOLLOWER,
                "2枚",
                WO,
                "選ぶ。",
            ]
            .concat(),
            "自分の場のコスト3以下の試験用の人形・フォロワー2枚を選ぶ。",
            "自分の場のコスト3以下のフォロワー2枚を選ぶ。",
            "自分の場のビショップ・フォロワー2枚を選ぶ。",
            &[OWN, FIELD_OF, "【守護】", HAS, CARD, "2枚", WO, "選ぶ。"].concat(),
            "自分の場のコスト3以下のカード2枚を選ぶ。",
            &[FIELD_OF, "【守護】", HAS, FOLLOWER, "2枚", WO, "選ぶ。"].concat(),
            &[FIELD_OF, "【守護】", HAS, CARD, "2枚", WO, "選ぶ。"].concat(),
            "自分の手札のコスト3以下の【スペルブースト時】を持つカード2枚を選ぶ。",
            &[
                OWN,
                HAND_OF,
                "【守護】",
                HAS,
                "試験用の人形",
                "・",
                FOLLOWER,
                "2枚",
                WO,
                "選ぶ。",
            ]
            .concat(),
            &[OWN, HAND_OF, "【守護】", HAS, FOLLOWER, "2枚", WO, "選ぶ。"].concat(),
            "自分の手札のビショップ・カード2枚を選ぶ。",
            "自分の手札のコスト3以下のスペル2枚を選ぶ。",
            // ランダムな対象。
            "相手の場の進化前のフォロワーからランダム2枚に2ダメージ。",
            "相手の場のビショップ・フォロワーからランダム2枚に2ダメージ。",
            "自分の場のビショップ・フォロワーからランダム2枚は+2/+1する。",
            "自分の場のコスト3以下のフォロワーからランダム2枚は+2/+1する。",
            // 能力のXや選択を見るランダムな対象。
            "相手の場の進化前の攻撃力5以下のフォロワーからランダムX枚に2ダメージ。",
            "相手の場の選んでいない進化前のフォロワーからランダム2枚に2ダメージ。",
            &[
                OWN,
                FIELD_OF,
                "選んでいない",
                FOLLOWER,
                FROM,
                RANDOM,
                "2枚",
                TO,
                "2ダメージ。",
            ]
            .concat(),
            // カードの種類：名指しと【ラストワード】。
            "自分の場の【ラストワード】を持つフォロワーからランダム2枚に2ダメージ。",
            "自分の場の『試験用のアミュレット』2枚を選ぶ。",
            // すべての対象。
            &[
                ENEMY,
                FIELD_OF,
                "【守護】",
                HAS,
                FOLLOWER,
                ALL,
                TO,
                "2ダメージ。",
            ]
            .concat(),
            "自分の場のコスト3以下のフォロワーすべては+2/+1する。",
            &[
                OWN,
                HAND_OF,
                "【守護】",
                HAS,
                CARD,
                ALL,
                "は『試験用のα』に変身する。",
            ]
            .concat(),
        ] {
            unread(text, &names, CardKind::Spell);
        }
        // 型で表せる修飾は読む。「他の」は発生源を候補にしない選択のフィルターが表す。
        let card = card_abilities(
            "【ファンファーレ】自分の場の他のカード2枚を選ぶ。それを破壊。",
            &names,
            CardKind::Follower,
        );
        assert_eq!(card[0].choices[0].filter, ChoiceFilter::AllyCard);
        assert_eq!(
            sentence(
                "自分の場の進化前のフォロワーからランダム2枚は+2/+1する。",
                &names,
                CardKind::Follower,
            ),
            Effect::Buff(
                Target::RandomAllyWhere(
                    cardsim_core::AllyFilter {
                        unevolved: true,
                        ..Default::default()
                    },
                    2,
                ),
                2,
                1,
            )
        );
    }

    #[test]
    fn a_hand_transform_reads_its_cost_filter() {
        let names = Names {
            cards: HashMap::from([("試験用のα".to_string(), CardId::new(5550021))]),
            classes: vec![("ビショップ".to_string(), Class::Haven)],
            ..Default::default()
        };
        assert_eq!(
            sentence(
                &[
                    OWN,
                    HAND_OF,
                    "コスト4以下の",
                    "ビショップ",
                    "・",
                    CARD,
                    ALL,
                    "は",
                    "『試験用のα』",
                    TO,
                    TRANSFORMS,
                    "。",
                ]
                .concat(),
                &names,
                CardKind::Follower,
            ),
            Effect::Transform(
                Target::AllyHandCardsMatching(CardFilter {
                    class: Some(Class::Haven),
                    max_cost: Some(4),
                    ..CardFilter::ANY
                }),
                CardId::new(5550021),
            )
        );
        // 次の文の「それ」が変身したカードを指さないなら、覚える形にしない。
        assert_eq!(
            sentence(
                &format!(
                    "{}{}それは【疾走】を持つ。",
                    [
                        OWN,
                        HAND_OF,
                        "スペル",
                        FROM,
                        RANDOM,
                        ONE_CARD,
                        "は",
                        "『試験用のα』",
                        TO,
                        TRANSFORMS,
                        "。",
                    ]
                    .concat(),
                    draw("1")
                ),
                &names,
                CardKind::Spell,
            ),
            Effect::Seq(vec![
                Effect::Transform(
                    Target::RandomAllyHandCardsMatching(
                        CardFilter {
                            kind: Some(CardKind::Spell),
                            ..CardFilter::ANY
                        },
                        1,
                    ),
                    CardId::new(5550021),
                ),
                Effect::Draw(Value::Const(1)),
                Effect::Grant(Target::Added, Keywords::STORM.into()),
            ])
        );
        // 変身の後の文を隔てた「それ」は、前の選択を指さない。
        assert!(
            card_abilities(
                &format!(
                    "{}{}{}それを破壊。",
                    [OWN, HAND, "1枚", WO, "選ぶ。"].concat(),
                    [
                        OWN,
                        HAND_OF,
                        "スペル",
                        FROM,
                        RANDOM,
                        ONE_CARD,
                        "は",
                        "『試験用のα』",
                        TO,
                        TRANSFORMS,
                        "。",
                    ]
                    .concat(),
                    [OWN, LEADER, WO, "1回復。"].concat()
                ),
                &names,
                CardKind::Spell,
            )
            .is_empty()
        );
        // 似ているが「それ」を伴う「すべて」は、覚える形にしない（「それ」を読まない）。
        unread(
            &[
                OWN,
                HAND_OF,
                "スペル",
                ALL,
                "は",
                "『試験用のα』",
                TO,
                TRANSFORMS,
                "。",
                "ターン終了まで、",
                "それのコストを",
                "0",
                "にする。",
            ]
            .concat(),
            &names,
            CardKind::Spell,
        );
    }

    #[test]
    fn the_sigil_consumption_reads_the_name_of_the_sigil() {
        let names = Names {
            tribes: vec![
                ("証拠".to_string(), Tribes::CLUE),
                ("土の印".to_string(), Tribes::EARTH_SIGIL),
            ],
            ..Default::default()
        };
        assert_eq!(
            sentence("自分の場の証拠を-1する。", &names, CardKind::Amulet),
            Effect::ConsumeSigil {
                kind: SigilKind::Clue,
                count: 1,
                then: None,
            }
        );
        assert_eq!(
            sentence("自分の場の土の印を-2する。", &names, CardKind::Amulet),
            Effect::ConsumeSigil {
                kind: SigilKind::EarthSigil,
                count: 2,
                then: None,
            }
        );
        // 「して、」の後ろは `then`。印の名前のほうを読む。
        assert_eq!(
            sentence(
                "自分の場の土の印を-2して、自分のデッキから1枚を引く。",
                &names,
                CardKind::Amulet,
            ),
            Effect::ConsumeSigil {
                kind: SigilKind::EarthSigil,
                count: 2,
                then: Some(Box::new(Effect::Draw(1.into()))),
            }
        );
        // 知らない印の名前は読まない。
        unread("自分の場の印を-1する。", &names, CardKind::Amulet);
    }

    #[test]
    fn the_hand_amulet_discard_reads_the_tribe() {
        let names = Names {
            tribes: vec![
                ("証拠".to_string(), Tribes::CLUE),
                ("土の印".to_string(), Tribes::EARTH_SIGIL),
            ],
            ..Default::default()
        };
        assert_eq!(
            sentence(
                &format!(
                    "{}{}{}",
                    [OWN, INTO_HAND, "土の印", "・", AMULET, GA, EXISTS, IF].concat(),
                    "その中のランダム1枚を捨てる。",
                    draw("1")
                ),
                &names,
                CardKind::Follower,
            ),
            Effect::DiscardRandomHandMatching {
                filter: CardFilter {
                    kind: Some(CardKind::Amulet),
                    tribe: Tribes::EARTH_SIGIL,
                    ..CardFilter::ANY
                },
                then: Box::new(Effect::Draw(1.into())),
            }
        );
        // タイプの無い文は読まない（タイプを落として別の意味にしない）。
        unread(
            &format!(
                "{}{}{}",
                [OWN, INTO_HAND, AMULET, GA, EXISTS, IF].concat(),
                "その中のランダム1枚を捨てる。",
                draw("1")
            ),
            &names,
            CardKind::Follower,
        );
    }
}
