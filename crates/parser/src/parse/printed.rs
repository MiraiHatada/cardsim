//! カードの印刷された性質を文面から読む。常時の書き換えの変換表は、引用された付与の文にも使う。

use super::{
    AMULET, CARD, CardMeta, Cur, DE, DESTROYED, FOLLOWER, FaithDef, FaithGain, GA, Keywords,
    Markup, Names, OWN, PLAYS, ParsedCard, Rewrite, SELF, WO, keyword_of, take_parts,
};

/// 常時の書き換えの文と `Rewrite` の対応表。
pub(super) const REWRITE_LINES: &[(&str, Rewrite)] = &[
    ("1ターンに2回攻撃できる。", Rewrite::AttacksPerTurn(2)),
    ("1ターンに3回攻撃できる。", Rewrite::AttacksPerTurn(3)),
    (
        "フォロワーやリーダーを攻撃できない。",
        Rewrite::CannotAttack,
    ),
    (
        "能力によって破壊できない。",
        Rewrite::IndestructibleByAbilities,
    ),
    ("【守護】を無視して攻撃できる。", Rewrite::IgnoreWard),
    ("場を離れる場合、これを消滅。", Rewrite::BanishOnLeave),
    (
        "受ける4以上のダメージを3にする。",
        Rewrite::DamageCap { at_least: 4, to: 3 },
    ),
    ("相手は能力でこれしか選べない。", Rewrite::ChoiceLock),
    ("プレイできない。", Rewrite::Unplayable),
    (
        concat!(
            "自分のフォロワーの【ファンファーレ】",
            "や【エンハンス】は働かない。",
        ),
        Rewrite::SuppressFollowerFanfare,
    ),
    (
        "自分が選ぶ【モード】の数を+1する。",
        Rewrite::ModeCountPlus(1),
    ),
];

/// 文全体が表の文面と一致するときだけ `Rewrite` を返す。
pub(super) fn rewrite_of_sentence(text: &str) -> Option<Rewrite> {
    REWRITE_LINES
        .iter()
        .find(|(sentence, _)| *sentence == text)
        .map(|(_, rewrite)| *rewrite)
}

/// 印刷された書き換えを読む。信仰への付与に限る `ModeCountPlus` は除く。
fn rewrite_of_printed_line(text: &str) -> Option<Rewrite> {
    rewrite_of_sentence(text).filter(|rewrite| !matches!(rewrite, Rewrite::ModeCountPlus(_)))
}

/// 行全体がキーワードのタグ1つだけか（「【守護】」）。
fn keyword_only_line(line: &str) -> Option<Keywords> {
    let line = line.trim();
    let rest = line.strip_prefix('【')?;
    let end = rest.find('】')?;
    let kw = keyword_of(&rest[..end])?;
    rest[end + '】'.len_utf8()..]
        .trim()
        .is_empty()
        .then_some(kw)
}

pub(super) fn remove_special_lines(text: &str) -> String {
    text.lines()
        .filter(|line| {
            let line = line.trim();
            // 常時の書き換えの行とキーワードだけの行は、能力の後ろにあっても印刷された性質として扱う。
            rewrite_of_printed_line(line).is_none() && keyword_only_line(line).is_none()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn static_fields(markup: &Markup, faith_text: Option<&str>, card: &mut ParsedCard) {
    for segment in &markup.segments {
        let base = segment.base_text();
        if card.countdown.is_none() {
            card.countdown = find_countdown(&base);
        }
        for token in enhance_tokens(&base) {
            if !card.enhance.contains(&token) {
                card.enhance.push(token);
            }
        }
        // 区切りの先頭の【守護】…のトークンはカード自身のキーワード。
        let mut lines: Vec<&str> = Vec::new();
        for line in segment.lines.iter().filter(|l| !l.ev && !l.sev) {
            let text = line.text.trim();
            if let Some(rewrite) = rewrite_of_printed_line(text) {
                if !card.rewrites.contains(&rewrite) {
                    card.rewrites.push(rewrite);
                }
                continue;
            }
            // キーワードだけの行は、能力の文の後ろにあってもカードの性質。
            if let Some(kw) = keyword_only_line(text) {
                card.keywords = card.keywords | kw;
                continue;
            }
            lines.push(line.text.as_str());
        }
        let joined = lines.join("\n");
        let mut cur = Cur::new(&joined);
        loop {
            cur.skip_ws();
            let mut probe = cur;
            let Some(token) = probe.take_tag() else { break };
            if let Some(kw) = keyword_of(token) {
                card.keywords = card.keywords | kw;
                cur = probe;
                continue;
            }
            if token.starts_with("カウントダウン") {
                cur = probe;
                continue;
            }
            break;
        }
    }
    // 【スペルブースト時】は基本・進化・信仰の文から読む。
    let mut all = String::new();
    for segment in &markup.segments {
        for line in &segment.lines {
            all.push_str(&line.text);
            all.push('\n');
        }
    }
    if let Some(faith) = faith_text {
        all.push_str(faith);
    }
    card.has_spellboost = all.lines().any(|l| {
        let l = strip_tags(l);
        l.trim_start().starts_with("【スペルブースト時】")
    });
}

/// 文面のすべての【エンハンス_n】のしきい値。
fn enhance_tokens(text: &str) -> Vec<u8> {
    const PREFIX: &str = "【エンハンス_";
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(PREFIX) {
        let after = &rest[start + PREFIX.len()..];
        let Some(end) = after.find('】') else { break };
        if let Ok(n) = after[..end].parse() {
            out.push(n);
        }
        rest = &after[end + '】'.len_utf8()..];
    }
    out
}

fn find_countdown(text: &str) -> Option<u8> {
    const PREFIX: &str = "【カウントダウン_";
    let start = text.find(PREFIX)? + PREFIX.len();
    let rest = &text[start..];
    let end = rest.find('】')?;
    rest[..end].parse().ok()
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// このカード自身の【信仰】の文面。
/// データの紐づけが別のカードを指すなら、`faith_text` はそのカードの信仰の文面で、このカードの信仰ではない [rule:faith.linked]。
pub(crate) fn own_faith_text(meta: &CardMeta) -> Option<String> {
    match meta.def.faith_link {
        Some(owner) if owner != meta.def.id => None,
        _ => meta.faith_text.as_ref().map(cardsim_raw::markup),
    }
}

/// 「信仰値はnから始まる。／…とき、信仰値を+1する。」
pub(super) fn faith(markup: &str, names: &Names) -> Option<FaithDef> {
    let mut parts = markup.split("<hr>").map(str::trim);
    let start = parts
        .next()?
        .strip_prefix("信仰値は")?
        .strip_suffix("から始まる。")?
        .parse()
        .ok()?;
    let when = parts.next()?.strip_suffix("とき、信仰値を+1する。")?;
    // 候補ごとに頭から読み、部品の並びが文の全体に一致したときだけ採る（前の候補が途中まで読んだ所から続けない）。
    let whole = |sequence: &[&str]| {
        let mut cur = Cur::new(when);
        take_parts(&mut cur, sequence) && cur.rest().is_empty()
    };
    let gain = if whole(&[OWN, FOLLOWER, GA, "進化した"]) {
        FaithGain::AllyEvolved
    } else if whole(&[SELF, CARD, WO, "【エンハンス】", DE, PLAYS]) {
        FaithGain::EnhancedPlay
    } else if whole(&[SELF, "【モード】", WO, "選んだ"]) {
        FaithGain::ModePlay
    } else if whole(&[OWN, AMULET, GA, DESTROYED]) {
        FaithGain::AmuletDestroyed
    } else if let Some(rest) = when.strip_prefix("自分の『")
        && let Some(name) = rest.strip_suffix("』が場に出た")
    {
        FaithGain::CardEntered(*names.cards.get(name)?)
    } else {
        return None;
    };
    if parts.next().is_some() {
        return None;
    }
    Some(FaithDef { start, gain })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parts::*;
    use crate::parse::*;

    /// 【信仰】の増え方は、部品の並びが文の全体に一致した候補だけを採る。前の候補が途中まで読んだ所から次の候補を読まない。
    #[test]
    fn a_faith_gain_reads_only_a_whole_candidate() {
        // 文面を写さず、部品から組み立てる。
        let evolved = [OWN, FOLLOWER, GA, "進化した"].concat();
        let enhanced = [SELF, CARD, WO, "【エンハンス】", DE, PLAYS].concat();
        let text = |when: &str| format!("信仰値は3から始まる。<hr>{when}とき、信仰値を+1する。");
        let gain = |when: &str| faith(&text(when), &Names::default()).map(|def| def.gain);
        assert_eq!(gain(&enhanced), Some(FaithGain::EnhancedPlay));
        assert_eq!(gain(&format!("{evolved}{enhanced}")), None);
    }
}
