//! コストを払って働く能力の見出し。

use crate::parse::cursor::Cur;

/// 「【土の秘術_n】…」「【ネクロマンス_n】…」のヘッダー：コストを払って本体の残りを働かせる。
pub(in crate::parse) enum PayHeader {
    Sigil(u8),
    Necromancy(u8),
    /// 【リアニメイト_n】を行う（またはm回行う）。複数は「と」でつなぐ。
    Reanimate(Vec<(u8, Option<u8>)>),
}

/// 「【リアニメイト_n】」 → (n, 「をm回行う」のm)。
fn take_reanimate(probe: &mut Cur<'_>) -> Option<(u8, Option<u8>)> {
    let token = probe.take_tag()?;
    let rest = token.strip_prefix("リアニメイト_")?;
    let n = rest.parse().ok()?;
    // 「を3回行う」（「を行う」も「を」で始まるので両方を見る）。
    let mut repeat = *probe;
    let times = if repeat.eat("を")
        && let Some(times) = repeat.take_u8()
        && repeat.eat("回行う")
    {
        *probe = repeat;
        Some(times)
    } else {
        None
    };
    Some((n, times))
}

pub(in crate::parse) fn take_pay_header(cur: &mut Cur<'_>) -> Option<PayHeader> {
    let mut probe = *cur;
    let token = probe.take_tag()?;
    let header = if let Some(rest) = token.strip_prefix("土の秘術_") {
        PayHeader::Sigil(rest.parse().ok()?)
    } else if let Some(rest) = token.strip_prefix("ネクロマンス_") {
        PayHeader::Necromancy(rest.parse().ok()?)
    } else if token.starts_with("リアニメイト_") {
        let mut reanimate = *cur;
        let first = take_reanimate(&mut reanimate)?;
        let mut items = vec![first];
        // 「と【リアニメイト_m】」の連なり。
        loop {
            let mut after = reanimate;
            if !after.eat("と") {
                break;
            }
            let Some(next) = take_reanimate(&mut after) else {
                break;
            };
            items.push(next);
            reanimate = after;
        }
        probe = reanimate;
        PayHeader::Reanimate(items)
    } else {
        return None;
    };
    let _ = probe.eat("を行う");
    // 「【リアニメイト_2】を行う。」は本体の残りの前で文を終える。
    let _ = probe.eat("。");
    *cur = probe;
    Some(header)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::test_support::*;
    use crate::parse::*;

    #[test]
    fn reanimate_header() {
        // 「を行う」も「を」で始まるので、「をn回行う」が前方一致で消費してはいけない。
        let mut cur = Cur::new("【リアニメイト_2】を行う。");
        assert!(matches!(
            take_pay_header(&mut cur),
            Some(PayHeader::Reanimate(items)) if items == [(2, None)]
        ));
        assert!(cur.done(), "rest={:?}", cur.rest());

        let mut cur = Cur::new("【リアニメイト_2】を3回行う。");
        assert!(matches!(
            take_pay_header(&mut cur),
            Some(PayHeader::Reanimate(items)) if items == [(2, Some(3))]
        ));
        assert!(cur.done(), "rest={:?}", cur.rest());
    }

    #[test]
    fn a_reanimate_chain_is_one_step_for_each() {
        // 「【リアニメイト_n】と【リアニメイト_m】を行う。」：リアニメイトごとに1段（`best_shape` は `parse_card` が区切りの後に置くもので、本体の残りが残す空の `Seq` を落とす）。
        let reanimate = crate::morph::best_shape(sentence(
            "【リアニメイト_7】と【リアニメイト_6】を行う。",
            &Names::default(),
            CardKind::Follower,
        ));
        assert_eq!(
            reanimate,
            Effect::Seq(vec![Effect::Reanimate(7), Effect::Reanimate(6)])
        );
    }
}
