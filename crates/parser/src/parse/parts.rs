//! 効果文を組み立てる句の部品。
//!
//! 規則は公式の文面の1文をそのまま写さず、部品を順に読む。
//! 部品は主語（誰が）・対象（何を）・述語（どうする）・接続（なら・とき）などの意味の切れ目で切る。
//! 繰り返し使う語はここに定数で持つ。

use super::cursor::Cur;

// ------------------------------------------------------------ 主語・所有 ----

/// 自分側の所有。
pub(super) const OWN: &str = "自分の";
/// 相手側の所有。
pub(super) const ENEMY: &str = "相手の";
/// 自分の行為の主語。
pub(super) const SELF: &str = "自分が";
/// このカードの行為の主語。
pub(super) const THIS: &str = "これが";
/// このカードの所有。
pub(super) const THIS_OF: &str = "これの";
/// 選んだカードを指す主語。
pub(super) const THAT: &str = "それは";

// ------------------------------------------------------------------ 場所 ----

/// 場にあるものを指す。
pub(super) const FIELD_OF: &str = "場の";
/// 場（移動先、または何かがある場所）。
pub(super) const INTO_FIELD: &str = "場に";
/// 場での出来事。
pub(super) const ON_FIELD: &str = "場で";
/// 手札にあるものを指す。
pub(super) const HAND_OF: &str = "手札の";
/// 手札への移動先。
pub(super) const INTO_HAND: &str = "手札に";
/// デッキにあるものを指す。
pub(super) const DECK_OF: &str = "デッキの";
/// デッキという移動元。
pub(super) const FROM_DECK: &str = "デッキから";
/// デッキ（移動先、または何かがある場所）。
pub(super) const INTO_DECK: &str = "デッキに";

// ------------------------------------------------------------------ 対象 ----

/// フォロワー。
pub(super) const FOLLOWER: &str = "フォロワー";
/// リーダー。
pub(super) const LEADER: &str = "リーダー";
/// アミュレット。
pub(super) const AMULET: &str = "アミュレット";
/// カード。
pub(super) const CARD: &str = "カード";
/// コピー。
pub(super) const COPY: &str = "コピー";

// ------------------------------------------------------------------ 修飾 ----

/// 全部。
pub(super) const ALL: &str = "すべて";
/// ほかの。
pub(super) const OTHER: &str = "他の";
/// ランダム。
pub(super) const RANDOM: &str = "ランダム";
/// 1枚。
pub(super) const ONE_CARD: &str = "1枚";
/// 1枚ずつ。
pub(super) const ONE_CARD_EACH: &str = "1枚ずつ";
/// 元のコストが最大。
pub(super) const HIGHEST_ORIGINAL_COST: &str = "元のコスト最大の";
/// コストが最小。
pub(super) const LOWEST_COST: &str = "コスト最小の";
/// 重複する。
pub(super) const DUPLICATE: &str = "重複する";
/// 非公開で。
pub(super) const FACE_DOWN: &str = "非公開で";
/// それぞれ1枚になるように。
pub(super) const ONE_EACH: &str = "それぞれ1枚になるように";

// ------------------------------------------------------------------ 述語 ----

/// 場に出る。
pub(super) const ENTERS_FIELD: &str = "場に出た";
/// 破壊される。
pub(super) const DESTROYED: &str = "破壊された";
/// 攻撃する。
pub(super) const ATTACKS: &str = "攻撃する";
/// プレイする。
pub(super) const PLAYS: &str = "プレイした";
/// ダメージを受けている。
pub(super) const DAMAGED: &str = "ダメージを受けている";
/// ダメージを受けて（その後の出来事へ続く形）。
pub(super) const TAKES_DAMAGE: &str = "ダメージを受けて";
/// 消滅させる。
pub(super) const BANISH: &str = "消滅";
/// 変身する。
pub(super) const TRANSFORMS: &str = "変身する";
/// 加える。
pub(super) const ADDS: &str = "加える";
/// 引く。
pub(super) const DRAWS: &str = "引く";
/// 捨てる。
pub(super) const DISCARDS: &str = "捨てる";
/// 枚数。
pub(super) const COUNT: &str = "枚数";
/// 種類。
pub(super) const KINDS: &str = "種類";

// ------------------------------------------------------------ 接続・格 ----

/// 並べる語や比べる相手の「と」。
pub(super) const AND: &str = "と";
/// または。
pub(super) const OR: &str = "か";
/// 起点。
pub(super) const FROM: &str = "から";
/// 着点・相手。
pub(super) const TO: &str = "に";
/// 対象。
pub(super) const WO: &str = "を";
/// 主語。
pub(super) const GA: &str = "が";
/// 所有。
pub(super) const NO: &str = "の";
/// 手段。
pub(super) const DE: &str = "で";
/// とき。
pub(super) const WHEN: &str = "とき、";
/// なら。
pub(super) const IF: &str = "なら、";

/// このバトル中に。
pub(super) const THIS_BATTLE: &str = "このバトル中に";
/// このターン中に。
pub(super) const THIS_TURN: &str = "このターン中に";

// ---------------------------------------------------- 決まった言い回しの句 ----
//
// 可変の枠（数値・タイプ・キーワード・対象）を持たない句も、意味の切れ目で部品に分けて持つ。
// テストはこの定数をつないで入力を作る（公式の文面をそのまま写さないため）。

/// 手札。
pub(super) const HAND: &str = "手札";
/// 手札の左から。
pub(super) const HAND_LEFT: &str = "手札左から";
/// 相手のデッキのランダムなカード（コピーの句の前）。
pub(super) const ENEMY_DECK_RANDOM: &str = "相手のデッキからランダム";
/// コピーの句の頭。
pub(super) const CARD_COPIES: &str = "枚のコピー";

/// このバトル中に破壊された自分の。
pub(super) const DESTROYED_THIS_BATTLE: &str = "このバトル中に破壊された自分の";
/// 同名のカード1枚。
pub(super) const SAME_NAME_ONE: &str = "と同名のカード1枚";
/// 同名のカード（「と」の後ろ）。
pub(super) const SAME_NAME: &str = "同名のカード";

/// 持つ。
pub(super) const HAS: &str = "を持つ";
/// それ（対象）。
pub(super) const THAT_ONE: &str = "それ";
/// 進化後。
pub(super) const EVOLVED: &str = "進化後";
/// 超進化後。
pub(super) const SUPER_EVOLVED: &str = "超進化後";
/// ある。
pub(super) const EXISTS: &str = "ある";
/// ない。
pub(super) const NOT_EXISTS: &str = "ない";
/// 攻撃力。
pub(super) const ATTACK: &str = "攻撃力";
/// 体力。
pub(super) const LIFE: &str = "体力";
/// ターン。
pub(super) const TURN: &str = "ターン";
/// 自分のターンごとに1回働く印。
pub(super) const ONCE_PER_TURN: &str = "自分のターンごとに1回、";
/// Xを、プレイしたカードの元のコストとする定義。
pub(super) const X_PLAYED_COST: &str = "Xはプレイしたカードの元のコストである";
/// 手札で働く印。
pub(super) const IN_HAND: &str = "手札で働く。";
/// 証拠・アミュレット。
pub(super) const CLUE_AMULET: &str = "証拠・アミュレット";
/// 主語の後の、攻撃するとき。
pub(super) const ATTACKS_WHEN: &str = "が攻撃するとき、";
/// 攻撃するとき。
pub(super) const ATTACKING_WHEN: &str = "攻撃するとき、";
/// フォロワーが場に出たとき。
pub(super) const FOLLOWER_ENTERS: &str = "フォロワーが場に出たとき、";
/// キーワードを持つフォロワーが場に出たとき。
pub(super) const HAS_FOLLOWER_ENTERS: &str = "を持つフォロワーが場に出たとき、";
/// キーワードを持つフォロワーが破壊されたとき。
pub(super) const HAS_FOLLOWER_DESTROYED: &str = "を持つフォロワーが破壊されたとき、";
/// フォロワーが超進化したとき。
pub(super) const FOLLOWER_SUPER_EVOLVES: &str = "フォロワーが超進化したとき、";
/// 破壊されなかった。
pub(super) const NOT_DESTROYED: &str = "破壊されなかった";
/// それを消滅（後に述語が続く形）。
pub(super) const BANISH_THEN: &str = "それを消滅して、";
/// それのコピー。
pub(super) const COPY_OF_IT: &str = "それのコピー";
/// 枚を自分の場に出す。
pub(super) const TO_OWN_FIELD: &str = "枚を自分の場に出す";
/// 合計によって。
pub(super) const COST_SUM: &str = "合計によって";
/// 【融合】した。
pub(super) const FUSED: &str = "【融合】した";
/// コピー1枚を自分の場に出す。
pub(super) const COPY_TO_FIELD: &str = "コピー1枚を自分の場に出す";
/// と同名のカード1枚を自分の場に出す。
pub(super) const SAME_NAME_TO_FIELD: &str = "と同名のカード1枚を自分の場に出す";
/// 【スペルブースト時】を持つ。
pub(super) const SPELLBOOST_HAS: &str = "【スペルブースト時】を持つ";
/// 回スペルブーストする。
pub(super) const SPELLBOOSTS: &str = "回スペルブーストする";
/// は攻撃力/体力が2倍になる。
pub(super) const DOUBLE_STATS: &str = "は攻撃力/体力が2倍になる";
/// 自分のデッキすべてのコスト（後に述語が続く形）。
pub(super) const HALVE_DECK_COST_HEAD: &str = "自分のデッキすべてのコストを";
/// 半分にする。
pub(super) const HALVE: &str = "半分にする";
/// 元のコスト。
pub(super) const ORIGINAL_COST: &str = "元のコスト";
/// 【ラストワード】。
pub(super) const LAST_WORDS: &str = "【ラストワード】";
/// 下にある。
pub(super) const DECK_BOTTOM: &str = "下にある";
/// 死神のカード。
pub(super) const REAPER_CARD: &str = "死神のカード";
/// 勝利のカード。
pub(super) const WIN_CARD: &str = "勝利のカード";
/// 変身させる。
pub(super) const TRANSFORMS_TO: &str = "変身させる";
/// デッキという対象。
pub(super) const DECK_WO: &str = "デッキを";
/// X・Y・Zを主語とする定義の頭。
pub(super) const SPLIT_FAITH_HEAD: &str = "X/Y/Zは";
/// 合計が信仰値になるように。
pub(super) const SPLIT_FAITH_MID: &str = "合計が信仰値になるように";
/// ランダムに決まる。
pub(super) const SPLIT_FAITH_TAIL: &str = "ランダムに決まる";
/// ダメージを割りふる。
pub(super) const SPLIT_DAMAGE: &str = "ダメージを割りふる";

// -------------------------------------------------------------- つなぎ方 ----

/// 部品を順に読み、全部一致したときだけ位置を進める。
pub(super) fn take_parts(cur: &mut Cur<'_>, parts: &[&str]) -> bool {
    let mut probe = *cur;
    for part in parts {
        if !probe.eat(part) {
            return false;
        }
    }
    *cur = probe;
    true
}

/// `text` が部品の並びで始まるか。
pub(super) fn starts_with_parts(text: &str, parts: &[&str]) -> bool {
    let mut rest = text;
    for part in parts {
        let Some(after) = rest.strip_prefix(part) else {
            return false;
        };
        rest = after;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_partial_match_leaves_the_cursor_alone() {
        // 規則は一致しなかったときに文字を消費しない。途中まで合った部品の並びも同じ。
        let mut cur = Cur::new("自分の手札");
        assert!(!take_parts(&mut cur, &[OWN, HAND_OF, CARD]));
        assert_eq!(cur.rest(), "自分の手札");
    }

    #[test]
    fn every_part_advances_the_cursor() {
        let mut cur = Cur::new("自分の手札のカード");
        assert!(take_parts(&mut cur, &[OWN, HAND_OF, CARD]));
        assert_eq!(cur.rest(), "");
    }

    #[test]
    fn starts_with_parts_needs_every_part() {
        assert!(starts_with_parts("自分の手札のカード", &[OWN, HAND_OF]));
        assert!(!starts_with_parts("自分の手札のカード", &[OWN, CARD]));
        // 途中まで合っても、最後の部品が違えば始まらない。
        assert!(!starts_with_parts("自分の手札", &[OWN, HAND_OF, CARD]));
    }
}
