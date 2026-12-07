//! 「それ」「これ」や名詞句が指す対象を読む。

use super::noun::{NKind, Side, Zone, mods, take_np};
use super::{Body, CardKind, Ctx, Cur, Target};

pub(super) fn take_pronoun(cur: &mut Cur<'_>, body: &Body) -> Option<String> {
    if cur.eat("それ") {
        return Some(format!("{:?}", body.last));
    }
    if cur.eat("これ") {
        return Some("this".into());
    }
    None
}

pub(super) fn take_target(cur: &mut Cur<'_>, body: &Body, ctx: &Ctx) -> Option<Target> {
    if cur.eat("それ") {
        return body.last_target();
    }
    if cur.eat("これ") {
        return Some(Target::This);
    }
    if cur.eat("交戦相手") {
        return Some(Target::Engaged);
    }
    if cur.eat("体力最小のリーダーすべて") {
        return Some(Target::MinLifeLeaders);
    }
    // 「体力最大のリーダーすべて」：今のライフが大きいリーダー。
    if cur.eat("体力最大のリーダーすべて") {
        return Some(Target::MaxLifeLeaders);
    }
    if cur.eat("リーダーすべて") {
        return Some(Target::AllLeaders);
    }
    let mut np = take_np(cur, ctx)?;
    // 「自分の場の（クラス）・フォロワー左から1枚」（(card:10423310)）。
    if np.side == Side::Own
        && np.zone == Zone::Board
        && np.kind == NKind::Follower
        && np.modifiers() == mods::CLASS
        && np.count.is_none()
        && !np.all
        && cur.eat("左から1枚")
    {
        return Some(Target::LeftmostAllyFollowerOfClass(np.class?));
    }
    // 「自分の場の（クラス）・フォロワーすべて」：発生源がフォロワーでなければ「他の」の除外は空なので、`OtherAllyFollowersOfClass` と同じ。
    if np.all
        && np.side == Side::Own
        && np.zone == Zone::Board
        && np.kind == NKind::Follower
        && np.modifiers() == mods::CLASS
        && ctx.kind != CardKind::Follower
    {
        np.other = true;
    }
    // 「相手の場の攻撃力n以下のフォロワーからランダムX枚」：Xは能力自身の値（`Target::RandomEnemyFollowersAtkAtMost`）。
    if np.random_x {
        let atk = np.atk_at_most?;
        if np.side != Side::Enemy
            || np.zone != Zone::Board
            || np.kind != NKind::Follower
            || np.modifiers() != mods::ATK_AT_MOST
        {
            return None;
        }
        return Some(Target::RandomEnemyFollowersAtkAtMost(
            atk,
            body.value_of_x()?,
        ));
    }
    // まだ選んでいない相手フォロワーからランダムに1枚：ランダムな選択は能力自身の最後の選択が取ったものを外す。
    if np.not_chosen {
        if np.side != Side::Enemy
            || np.zone != Zone::Board
            || np.kind != NKind::Follower
            || np.modifiers() != mods::NOT_CHOSEN
        {
            return None;
        }
        let slot = body.choices.len().checked_sub(1)?;
        return Some(Target::RandomEnemyFollowersNotChosen(slot, np.random?));
    }
    np.to_target()
}
