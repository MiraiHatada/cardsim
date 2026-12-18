//! いくつかの規則が共有する小さな読み手。

use crate::parse::body::Body;
use crate::parse::cursor::Cur;
use crate::parse::noun::{NKind, Np};
use crate::parse::printed::rewrite_of_sentence;
use crate::parse::{CardKind, Ctx, keyword_of};
use cardsim_core::effect::Target;
use cardsim_core::{
    CardFilter, Effect, Gift, Keywords, OptionReveal, Rewrite, SigilKind, Tribes, Until, Value,
};

/// 効果文を読んで組み立てる効果の、選択肢の見え方の仮の値。
/// 見え方は効果文から読めず、カードごとに実機で決まる [rule:visible.random-option] [rule:visible.random-option-hidden]。
/// 照合は見え方を比べない（`compare::normalize_effect`）。
pub(super) const UNREAD_OPTION_REVEAL: OptionReveal = OptionReveal::Owner;

type Num = i32;

pub(super) fn take_signed(cur: &mut Cur<'_>) -> Option<Num> {
    let negative = if cur.eat("+") {
        false
    } else {
        cur.eat("-") || cur.eat("−")
    };
    let n = i32::from(cur.take_u8()?);
    Some(if negative { -n } else { n })
}

pub(super) fn take_value(cur: &mut Cur<'_>, body: &Body) -> Option<Value> {
    if cur.eat("X") {
        return body.value_of_x();
    }
    // 「Y」：「X/Yは…」の2つ目の値（(card:90034120) の+X/+Y）。
    if cur.eat("Y") {
        return body.value_of_y();
    }
    // 「Z」：「X/Y/Zは合計が信仰値になるように…」の3つ目の値（(card:90034330)）。
    if cur.eat("Z") {
        return body.value_of_z();
    }
    if cur.eat("これの攻撃力") {
        return Some(Value::ThisAtk);
    }
    if cur.eat("これの体力") {
        return Some(Value::ThisLife);
    }
    if cur.eat("これのコスト") {
        return Some(Value::ThisCost);
    }
    if cur.eat("自分の場のフォロワーの枚数") {
        return Some(Value::AllyFollowerCount);
    }
    if cur.eat("場のフォロワーの枚数") {
        return Some(Value::AllFollowerCount);
    }
    if cur.eat("自分の【コンボ】") {
        return Some(Value::Combo);
    }
    if cur.eat("これで引いたカードのコスト") {
        return Some(Value::AddedCost);
    }
    if cur.eat("自分の場の土の印の数") {
        return Some(Value::AllySigils(SigilKind::EarthSigil));
    }
    if cur.eat("自分の場の証拠の数") {
        return Some(Value::AllySigils(SigilKind::Clue));
    }
    cur.take_u8().map(|n| Value::Const(i32::from(n)))
}

/// 「」で囲んだ文を常時の書き換えとして読む。キーワードのタグは対象外。
fn take_grant_rewrite(cur: &mut Cur<'_>) -> Option<Rewrite> {
    let mut probe = *cur;
    let quoted = probe.take_quoted()?;
    let rewrite = rewrite_of_sentence(quoted)?;
    *cur = probe;
    Some(rewrite)
}

/// 【守護】などのキーワードのタグを読む。
fn take_keyword(cur: &mut Cur<'_>) -> Option<Keywords> {
    let mut probe = *cur;
    let token = probe.take_tag()?;
    let kw = keyword_of(token)?;
    *cur = probe;
    Some(kw)
}

/// 「【必殺】と【守護】」：1つの文に複数のキーワード。
pub(super) fn take_keywords(cur: &mut Cur<'_>) -> Option<Keywords> {
    let mut keywords = take_keyword(cur)?;
    loop {
        let mut probe = *cur;
        if !probe.eat("と") {
            break;
        }
        let Some(kw) = take_keyword(&mut probe) else {
            break;
        };
        keywords = keywords | kw;
        *cur = probe;
    }
    Some(keywords)
}

/// 「…は…を持つ」で付与するキーワード・書き換え・能力のテキスト。
#[derive(Default)]
pub(super) struct GrantItems {
    pub(super) keywords: Keywords,
    /// 常時の書き換え。
    pub(super) rewrites: Vec<Rewrite>,
    /// 付与する能力の番号を文面の順に並べる。
    pub(super) texts: Vec<u8>,
}

/// 「と」でつないだキーワードのタグと「」で囲んだ文を読む。
/// 常時の書き換えと付与する能力の文は分けて扱う。
/// 付与する能力は `Ctx::remember_granted` で記録する。
pub(super) fn take_grant_items(cur: &mut Cur<'_>, ctx: &Ctx) -> Option<GrantItems> {
    let mut items = GrantItems::default();
    let mut probe = *cur;
    loop {
        if let Some(kw) = take_keyword(&mut probe) {
            items.keywords = items.keywords | kw;
        } else if let Some(rewrite) = take_grant_rewrite(&mut probe) {
            items.rewrites.push(rewrite);
        } else {
            let text = take_granted_text(&mut probe, ctx)?;
            items.texts.push(text);
        }
        let mut after = probe;
        if !after.eat("と") {
            *cur = probe;
            return Some(items);
        }
        probe = after;
    }
}

/// 「…を持つ」の文の「「…」」 → 与える能力の番号。
fn take_granted_text(cur: &mut Cur<'_>, ctx: &Ctx) -> Option<u8> {
    let mut probe = *cur;
    let text = probe.take_quoted()?;
    let index = ctx.remember_granted(text)?;
    *cur = probe;
    Some(index)
}

/// 同じ対象への `Grant` と `GrantText` を組み立てる。キーワードと書き換えを先に、能力のテキストを後に付与する。
pub(super) fn grant_items_effect(target: &Target, items: &GrantItems, until: Until) -> Vec<Effect> {
    let mut steps = Vec::new();
    if items.keywords != Keywords::NONE || !items.rewrites.is_empty() {
        steps.push(Effect::Grant(
            target.clone(),
            Gift {
                keywords: items.keywords,
                rewrites: items.rewrites.clone(),
                until,
            },
        ));
    }
    for text in &items.texts {
        steps.push(Effect::GrantText(target.clone(), *text));
    }
    steps
}

/// 「コスト1、3、5」の数の並び → コストのビットの集合。ビットnがコストn。
pub(super) fn take_cost_list(cur: &mut Cur<'_>) -> Option<u16> {
    let mut probe = *cur;
    let mut bits = 0u16;
    loop {
        let n = probe.take_u8()?;
        bits |= 1u16.checked_shl(u32::from(n))?;
        if !probe.eat("、") {
            break;
        }
    }
    *cur = probe;
    Some(bits)
}

/// 解決のたびにカードをランダムに選ぶ対象（`Target::Random…`。手札のカードを選ぶものを含む）で真。
pub(super) fn is_random_pick(target: &Target) -> bool {
    matches!(
        target,
        Target::RandomAllyFollowers(_)
            | Target::RandomEnemyFollowers(_)
            | Target::RandomEnemyMaxAtk(_)
            | Target::RandomEnemyFollowersWith(..)
            | Target::RandomAllyWhere(..)
            | Target::RandomOtherFollowers(_)
            | Target::RandomEnemyFollowersExceptEngaged(_)
            | Target::RandomEnemyFollowersAtkAtMost(..)
            | Target::RandomEnemyFollowersNotChosen(..)
            | Target::RandomAllyHandCardsMatching(..)
            | Target::RandomAllySuperEvolved(_)
            | Target::RandomAllyNamed(..)
            | Target::RandomAllyWithLastWords(_)
    )
}

/// ランダムな選択の `Remember(t)` と、後の段が使う対象（`Target::Remembered`）。
/// ランダムでない対象は `(None, t)`。
pub(super) fn remember_pick(target: &Target) -> (Option<Effect>, Target) {
    if is_random_pick(target) {
        (Some(Effect::Remember(target.clone())), Target::Remembered)
    } else {
        (None, target.clone())
    }
}

/// デッキの検索の名詞句を `CardFilter` にする。スクリプトが書く部分だけを読み、フィルターで表せない修飾は、狭いフィルターにせず文を未対応にする。
/// `all` は「…すべて」：デッキ全体に働く文（`Effect::ModifyDeckCosts`）では名詞句の「すべて」がフィルターの意味ではないので、読む側が決める。
pub(in crate::parse) fn np_card_filter(np: &Np, all: bool) -> Option<CardFilter> {
    if np.named.is_some()
        || np.keyword != Keywords::NONE
        || np.life_at_most.is_some()
        || np.life_exact.is_some()
        || np.original_cost_at_least.is_some()
        || np.spellboost
        || np.other
        || np.unevolved
        || np.damaged
        || (np.all && !all)
        || np.max_atk
        || np.same_name_as_chosen
        || np.not_tribe.is_some()
        || np.ally_filter.is_some()
        || np.last_words
        || np.super_evolved
        || np.not_chosen
        || np.except_engaged
        || np.max_life
        || np.atk_at_most.is_some()
    {
        return None;
    }
    Some(CardFilter {
        kind: match np.kind {
            NKind::Follower => Some(CardKind::Follower),
            NKind::Spell => Some(CardKind::Spell),
            NKind::Amulet => Some(CardKind::Amulet),
            NKind::Any | NKind::Crest => None,
        },
        class: np.class,
        tribe: np.tribe.unwrap_or(Tribes::NONE),
        min_cost: np.cost_exact,
        max_cost: np.max_cost.or(np.cost_exact),
        ..CardFilter::ANY
    })
}
