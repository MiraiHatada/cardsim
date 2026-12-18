//! コピーを手札・場に加える規則。
use cardsim_core::effect::Event;
use cardsim_core::{Actor, CardKind, Watch, Zone};

use super::fin;
use crate::parse::body::{Body, LastRef};
use crate::parse::cursor::Cur;
use crate::parse::parts::{
    ADDS, BANISH_THEN, CARD_COPIES, COPY_OF_IT, COPY_TO_FIELD, ENEMY_DECK_RANDOM, FACE_DOWN,
    HAND_LEFT, INTO_HAND, ONE_CARD, ONE_CARD_EACH, OWN, SAME_NAME, THAT_ONE, TO_OWN_FIELD, WO,
    take_parts,
};
use crate::parse::{Ctx, Effect, Target, Trigger, Value};

/// 「それのコピー1枚を自分の場に出す。」で、「それ」が能力の選択ではなく、場で消滅したフォロワーのとき（(card:11064120)） → `Effect::CopyBanishedToBoard` [rule:copy.banished]。
/// 消滅したフォロワーは選ばれていないので、`body.last` は「それ」を指さない。
/// 消滅直前のユニット全体が必要なので、相手のフォロワーの消滅を見張る条件でだけ読む。
pub(super) fn rule_copy_banished_to_board(
    cur: &mut Cur<'_>,
    body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    let mut probe = *cur;
    probe.eat(COPY_OF_IT).then_some(())?;
    if probe.take_u8()? != 1 {
        return None;
    }
    probe.eat(TO_OWN_FIELD).then_some(())?;
    fin(&mut probe).then_some(())?;
    if !matches!(body.last, LastRef::None) {
        return None;
    }
    if body.trigger
        != Some(Trigger::On(
            Watch::on(Event::Banished)
                .by(Actor::Enemy)
                .at(Zone::FIELD)
                .kind(CardKind::Follower),
        ))
    {
        return None;
    }
    *cur = probe;
    body.set_last(LastRef::Summoned);
    Some(Effect::CopyBanishedToBoard)
}

/// 「それのコピー1枚を自分の場に出す。」 → `Effect::CopyChosenToBoard(slot)`。
/// 「それ」は能力自身の「…を選ぶ」が選んだもの。それ以外のコピーは core に形が無い（`Effect::CopyToBoard` は「これのコピー」）。
pub(super) fn rule_copy_chosen_to_board(
    cur: &mut Cur<'_>,
    body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    cur.eat(COPY_OF_IT).then_some(())?;
    if cur.take_u8()? != 1 {
        return None;
    }
    cur.eat(TO_OWN_FIELD).then_some(())?;
    fin(cur).then_some(())?;
    let LastRef::Chosen(slot) = body.last else {
        return None;
    };
    // コピーは盤面の新しいユニット：この文の後の「それ」はコピー（「それは「…」を持つ。」）。
    body.set_last(LastRef::Summoned);
    Some(Effect::CopyChosenToBoard(slot))
}

/// 「これのコピーn枚を自分の場に出す。」 → `Effect::CopyToBoard(This, n)`。
/// この文の後の「それ」はコピー。
pub(super) fn rule_copy_this_to_board(
    cur: &mut Cur<'_>,
    body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    cur.eat("これのコピー").then_some(())?;
    let n = cur.take_u8()?;
    cur.eat(TO_OWN_FIELD).then_some(())?;
    fin(cur).then_some(())?;
    body.set_last(LastRef::Summoned);
    Some(Effect::CopyToBoard(
        Target::This,
        Value::Const(i32::from(n)),
    ))
}

/// それを消滅させ、コピー1枚を自分の場に出す文 → `Effect::StealCopy(Chosen(n))`。
/// 「それ」は能力が選んだカード。
/// 別のユニットのコピーは core に形が無い（`Effect::CopyChosenToBoard` は手札のカードの「それのコピー」）ので、選んだものだけを読む。
pub(super) fn rule_steal_copy(cur: &mut Cur<'_>, body: &mut Body, _ctx: &Ctx) -> Option<Effect> {
    cur.eat(BANISH_THEN).then_some(())?;
    cur.eat(COPY_TO_FIELD).then_some(())?;
    fin(cur).then_some(())?;
    let LastRef::Chosen(slot) = body.last else {
        return None;
    };
    Some(Effect::StealCopy(Target::Chosen(slot)))
}

/// 「それと同名のカード1枚を（非公開で）自分の手札に加える。」 → `Effect::AddChosenCardToHand(slot)`。
/// 新しいカードが、文の後の「それ」の指すもの（「それのコストを-3する。」）。
pub(super) fn rule_add_chosen_copy(
    cur: &mut Cur<'_>,
    body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    take_parts(cur, &[THAT_ONE, "と", SAME_NAME, ONE_CARD, WO]).then_some(())?;
    let _ = cur.eat("非公開で");
    cur.eat("自分の手札に加える").then_some(())?;
    fin(cur).then_some(())?;
    let LastRef::Chosen(slot) = body.last else {
        return None;
    };
    body.set_last(LastRef::Added);
    Some(Effect::AddChosenCardToHand(slot))
}

pub(super) fn rule_copy_hand_left(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    take_parts(cur, &[OWN, HAND_LEFT]).then_some(())?;
    let n = cur.take_u8()?;
    take_parts(
        cur,
        &[
            "枚のコピー",
            ONE_CARD_EACH,
            WO,
            FACE_DOWN,
            OWN,
            INTO_HAND,
            ADDS,
        ],
    )
    .then_some(())?;
    fin(cur).then_some(Effect::CopyHandLeft(n))
}

pub(super) fn rule_copy_enemy_hand(
    cur: &mut Cur<'_>,
    body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    cur.eat("相手の手札からランダム").then_some(())?;
    let n = cur.take_u8()?;
    copy_suffix(cur)?;
    fin(cur).then_some(())?;
    // コピーを手札に加えた後に、そのコストを変えるなどの文が続くことがある。後に続く代名詞「それ」は、手札に加えたコピーを指す。
    body.set_last(LastRef::Added);
    Some(Effect::CopyEnemyHand(n))
}

pub(super) fn rule_copy_enemy_deck(
    cur: &mut Cur<'_>,
    body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    cur.eat(ENEMY_DECK_RANDOM).then_some(())?;
    let n = cur.take_u8()?;
    copy_suffix(cur)?;
    fin(cur).then_some(())?;
    // 「それ」は手札に加えたコピーを指す。同じ能力の中なら `Added`、後の【超進化時】なら前の能力が加えたカード [rule:referent.evolve-and-super]。
    body.set_last(LastRef::Added);
    Some(Effect::CopyEnemyDeck(n))
}

/// コピーを1枚ずつ手札に加える、または1枚だけ加える、という結びの句。
fn copy_suffix(cur: &mut Cur<'_>) -> Option<()> {
    if take_parts(
        cur,
        &[
            CARD_COPIES,
            ONE_CARD_EACH,
            WO,
            FACE_DOWN,
            OWN,
            INTO_HAND,
            ADDS,
        ],
    ) {
        return Some(());
    }
    if take_parts(
        cur,
        &[CARD_COPIES, ONE_CARD, WO, FACE_DOWN, OWN, INTO_HAND, ADDS],
    ) {
        return Some(());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parts::*;
    use crate::parse::test_support::*;
    use crate::parse::*;

    #[test]
    fn the_copy_of_this_card_and_what_it_means() {
        // これのコピーを2枚自分の場に出し、後の「それ」がコピーを指す文は `CopyToBoard(This, n)` になる。
        let effect = sentence(
            "これのコピー2枚を自分の場に出す。それは-1/-2する。",
            &Names::default(),
            CardKind::Follower,
        );
        assert_eq!(
            effect,
            Effect::Seq(vec![
                Effect::CopyToBoard(Target::This, Value::Const(2)),
                Effect::Buff(Target::Summoned, -1, -2),
            ])
        );
    }

    #[test]
    fn a_chosen_card_is_banished_and_copied() {
        // 選んだカードを消滅させてコピーを場に出す文（(card:10272120)）→ `StealCopy(Chosen(0))`。
        let text = [
            ENEMY,
            FIELD_OF,
            "攻撃力2以下の",
            FOLLOWER,
            "2枚",
            WO,
            "選ぶ。",
            BANISH_THEN,
            COPY_TO_FIELD,
            "。",
        ]
        .concat();
        let abilities = abilities(&text, &Names::default(), CardKind::Spell);
        assert_eq!(abilities.len(), 1);
        assert_eq!(abilities[0].choices.len(), 1);
        assert_eq!(
            abilities[0].choices[0].filter,
            ChoiceFilter::EnemyFollowerAtkAtMost(2)
        );
        assert_eq!(abilities[0].effect, Effect::StealCopy(Target::Chosen(0)));
    }

    #[test]
    fn the_copy_of_a_banished_follower_needs_a_banished_watcher() {
        // 「それのコピー」の「それ」が空でも、消滅したフォロワーを指すことがある。
        // 相手のフォロワーの消滅を見張る条件なら、消滅直前のユニット全体を参照できる。
        let names = Names::default();
        let copy = [COPY_OF_IT, "1", TO_OWN_FIELD, "。"].concat();
        let trigger = [ENEMY, FOLLOWER, GA, "場で消滅したとき、"].concat();
        let condition = [OWN, TURN, IF].concat();
        let text = format!("{trigger}{condition}{copy}");
        let card = abilities(&text, &names, CardKind::Amulet);
        assert_eq!(card.len(), 1, "{text}");
        assert_eq!(
            card[0].effect,
            Effect::If(Cond::OwnTurn, Box::new(Effect::CopyBanishedToBoard)),
            "{text}"
        );
        // ほかの消滅の見張りと、見張りでない能力の空の「それ」は、消滅したフォロワーに読まない。
        for text in [
            format!("自分のカードが場で消滅したとき、{copy}"),
            format!("これが場で消滅したとき、{copy}"),
            format!("自分のターン開始時、{copy}"),
            format!("【ファンファーレ】{copy}"),
        ] {
            assert!(
                abilities(&text, &names, CardKind::Amulet).is_empty(),
                "{text}"
            );
        }
    }
}
