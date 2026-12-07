//! OCRテキストとカタログのカード名の曖昧な照合。
//!
//! 候補はすべてのカード名とスタイル名（スタイル名は親カードと同じカードIDを指す）。
//! 手札の名前は次のカードに隠れるため、OCRテキストを候補名の接頭辞と照合する。
//! `truncated` が真なら、接頭辞より後ろの文字に加算するコストを下げる。
//! 採用には `MAX_RATE` 以下のコスト率と `MIN_MARGIN` 以上のマージンを要する。
//! 誤ったカードIDを返すより `None` を返すことを優先する。

use cardsim_data::CardCatalog;
use std::collections::{HashMap, HashSet};

/// OCRが混同しやすい2文字を置換するコスト（ツ/ッ、の/0、怠/立 …）。
const CONFUSION_COST: f32 = 0.3;
/// 名前が切れうるとき、一致した接頭辞より後ろの候補文字1文字あたりのコスト。
const TAIL_COST_TRUNCATED: f32 = 0.05;
/// 名前全体が見えるべきときの同じコスト。
const TAIL_COST_FULL: f32 = 0.7;
/// `cost / ocr_len` がこの値以下のときだけ受け入れる。
const MAX_RATE: f32 = 0.42;
/// 別カードの最良候補とのコスト差がこの値以上のときだけ受け入れる。
const MIN_MARGIN: f32 = 0.9;
/// 照合を試すには正規化したOCRテキストがこの文字数以上要る。
const MIN_LEN: usize = 2;

/// 紛らわしい文字の組の id。
fn build_group_map() -> HashMap<char, u8> {
    const GROUPS: &[&str] = &[
        "ツッシ",
        "ソンノの0o2",
        "ヤャ",
        "ユュ",
        "ヨョ",
        "アァ",
        "イィ",
        "ウゥワ",
        "エェ工",
        "オォ",
        "カヵか刀力",
        "ケヶ",
        "つっ",
        "やゃ",
        "ゆゅ",
        "よょ",
        "あぁ",
        "いぃ",
        "うぅ",
        "えぇ",
        "おぉ",
        "ロ口",
        "ニ二",
        "ハ八",
        "ト卜",
        "タ夕",
        "ー一",
        "怠立忌",
        "へヘべベぺペ",
        "りリ",
        "ぱばはパバハ",
        "ぴびひピビヒ",
        "ぷぶふプブフ",
        "ぽぼほポボホ",
        "がか",
        "ガカ",
        "ぎきギキ",
        "ぐくグク",
        "げけゲケ",
        "ごこゴコ",
        "ざさザサ",
        "じしジシ",
        "ずすズス",
        "ぜせゼセ",
        "ぞそゾソ",
        "だたダタ",
        "ぢちヂチ",
        "づつヅツ",
        "でてデテ",
        "どとドト",
        "1lI|",
        "日曰目",
        "人入",
        "未末",
        "土士時十",
        "金全",
        "竜童",
        "黄昔",
        "示ミ",
    ];
    let mut map = HashMap::new();
    for (gid, g) in GROUPS.iter().enumerate() {
        let id = (gid + 1) as u8;
        for ch in g.chars() {
            map.insert(ch, id);
        }
    }
    map
}

/// 候補名と、それが同定するカードID（優先するIDが先頭）。
#[derive(Clone, Debug)]
struct Entry {
    name: String,
    norm: Vec<char>,
    groups: Vec<u8>,
    ids: Vec<u32>,
}

/// OCRテキストの照合結果。
#[derive(Clone, Debug, PartialEq)]
pub struct NameMatch {
    /// 一致した名前が指す優先カードID。
    pub card_id: u32,
    /// 一致した名前。カタログの表記（スタイル名もありうる）。
    pub name: String,
    /// 一致の重みつき編集コスト。
    pub cost: f32,
    /// 別カードの最良候補のコスト（無ければ `f32::INFINITY`）。
    pub runner_up: f32,
}

impl NameMatch {
    /// 正規化したOCRテキスト1文字あたりのコスト（小さいほどよい）。受入閾値は `MAX_RATE`。
    pub fn rate(&self, ocr: &str) -> f32 {
        let len = normalize(ocr).len().max(1) as f32;
        self.cost / len
    }

    /// 最良候補のコストと別カードの最良候補のコストの差 `runner_up - cost`（大きいほどよい）。
    /// 受入閾値は `MIN_MARGIN`。
    pub fn margin(&self) -> f32 {
        self.runner_up - self.cost
    }

    /// 両方の受入条件を通るか。
    pub fn accepted(&self, ocr: &str) -> bool {
        self.rate(ocr) <= MAX_RATE && self.margin() >= MIN_MARGIN
    }
}

/// 固定した候補集合に対する照合器。
pub struct NameMatcher {
    entries: Vec<Entry>,
    group_map: HashMap<char, u8>,
}

impl NameMatcher {
    /// カタログから候補を作る。`deck` があればデッキ内のカードIDとトークンだけを候補にする。
    pub fn from_catalog(catalog: &CardCatalog, deck: Option<&HashSet<u32>>) -> Self {
        let group_map = build_group_map();
        // id の優先：デッキにある、トークンでない、ローテーションにある、次に小さい id。
        let mut by_norm: HashMap<Vec<char>, Entry> = HashMap::new();
        let mut rank: HashMap<u32, (bool, bool, bool, u32)> = HashMap::new();
        for meta in catalog.iter() {
            let id = meta.def.id.raw();
            let in_deck = deck.is_some_and(|d| d.contains(&id));
            if deck.is_some() && !in_deck && !meta.is_token {
                continue;
            }
            rank.insert(id, (!in_deck, meta.is_token, !meta.rotation, id));
            let names = std::iter::once(meta.def.name.as_str())
                .chain(meta.styles.iter().map(|s| s.name.as_str()));
            for name in names {
                let norm = normalize(name);
                if norm.is_empty() {
                    continue;
                }
                let e = by_norm.entry(norm.clone()).or_insert_with(|| {
                    let groups = norm
                        .iter()
                        .map(|c| group_map.get(c).copied().unwrap_or(0))
                        .collect();
                    Entry {
                        name: name.to_string(),
                        norm,
                        groups,
                        ids: Vec::new(),
                    }
                });
                if !e.ids.contains(&id) {
                    e.ids.push(id);
                }
            }
        }
        let mut entries: Vec<Entry> = by_norm.into_values().collect();
        for e in &mut entries {
            e.ids.sort_by_key(|id| rank[id]);
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Self { entries, group_map }
    }

    /// 候補名の数。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `ocr` を照合する。
    /// `truncated` は名前の末尾が隠れうることを表す。
    /// テキストが短すぎる、どの名前からも遠すぎる、曖昧なら `None`。
    pub fn best(&self, ocr: &str, truncated: bool) -> Option<NameMatch> {
        let (m, _) = self.rank(ocr, truncated)?;
        m.accepted(ocr).then_some(m)
    }

    /// 最良候補と別カードの次点候補。
    /// 受入判定はしない（診断用）。
    /// 2つ目の値は次点候補の名前。
    pub fn rank(&self, ocr: &str, truncated: bool) -> Option<(NameMatch, String)> {
        let q = normalize(ocr);
        if q.len() < MIN_LEN || self.entries.is_empty() {
            return None;
        }
        let q_groups: Vec<u8> = q
            .iter()
            .map(|c| self.group_map.get(c).copied().unwrap_or(0))
            .collect();
        let tail = if truncated {
            TAIL_COST_TRUNCATED
        } else {
            TAIL_COST_FULL
        };
        let mut best_cost = f32::INFINITY;
        let mut best_i = 0;
        let mut costs = Vec::with_capacity(self.entries.len());
        for (i, e) in self.entries.iter().enumerate() {
            let c = prefix_cost(&q, &q_groups, &e.norm, &e.groups, tail);
            costs.push(c);
            if c < best_cost {
                best_cost = c;
                best_i = i;
            }
        }
        let best = &self.entries[best_i];
        let mut runner_up = f32::INFINITY;
        let mut runner_name = String::new();
        for (i, e) in self.entries.iter().enumerate() {
            if i == best_i || e.ids.iter().any(|id| best.ids.contains(id)) {
                continue;
            }
            let c = costs[i];
            if c < runner_up {
                runner_up = c;
                runner_name = e.name.clone();
            }
        }
        Some((
            NameMatch {
                card_id: best.ids[0],
                name: best.name.clone(),
                cost: best_cost,
                runner_up,
            },
            runner_name,
        ))
    }

    /// カタログ名かスタイル名が同定するカードIDすべて（正解の採点用）。
    pub fn ids_of_name(&self, name: &str) -> Vec<u32> {
        let norm = normalize(name);
        self.entries
            .iter()
            .filter(|e| e.norm == norm)
            .flat_map(|e| e.ids.iter().copied())
            .collect()
    }

    /// カードIDからカード名を引く。
    pub fn name_of_id(&self, id: u32) -> Option<String> {
        self.entries
            .iter()
            .find(|e| e.ids.contains(&id))
            .map(|e| e.name.clone())
    }

    /// 許可したカードID集合で候補を絞る。
    pub fn from_candidate_ids(catalog: &CardCatalog, allowed: Option<&HashSet<u32>>) -> Self {
        let group_map = build_group_map();
        let mut by_norm: HashMap<Vec<char>, Entry> = HashMap::new();
        let mut rank: HashMap<u32, (bool, bool, u32)> = HashMap::new();
        for meta in catalog.iter() {
            let id = meta.def.id.raw();
            if allowed.is_some_and(|a| !a.contains(&id)) {
                continue;
            }
            rank.insert(id, (meta.is_token, !meta.rotation, id));
            let names = std::iter::once(meta.def.name.as_str())
                .chain(meta.styles.iter().map(|s| s.name.as_str()));
            for name in names {
                let norm = normalize(name);
                if norm.is_empty() {
                    continue;
                }
                let e = by_norm.entry(norm.clone()).or_insert_with(|| {
                    let groups = norm
                        .iter()
                        .map(|c| group_map.get(c).copied().unwrap_or(0))
                        .collect();
                    Entry {
                        name: name.to_string(),
                        norm,
                        groups,
                        ids: Vec::new(),
                    }
                });
                if !e.ids.contains(&id) {
                    e.ids.push(id);
                }
            }
        }
        let mut entries: Vec<Entry> = by_norm.into_values().collect();
        for e in &mut entries {
            e.ids.sort_by_key(|id| rank[id]);
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Self { entries, group_map }
    }
}

/// `.damo` のデッキを読み込み、カードIDの集合を返す。
pub fn load_deck_ids(path: &std::path::Path) -> Result<HashSet<u32>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("failed to read deck '{}': {e}", path.display()))?;
    let file = cardsim_kamo::parse_deck(&text)
        .map_err(|e| format!("failed to parse deck '{}': {e}", path.display()))?;
    Ok(file
        .deck
        .cards
        .into_iter()
        .map(|card| card.value.id.raw())
        .collect())
}

/// `q` と `c` の最もよい接頭辞の重みつき編集距離。
/// 接頭辞より後ろの `c` の文字1文字あたり `tail` を足す。
fn prefix_cost(q: &[char], q_groups: &[u8], c: &[char], c_groups: &[u8], tail: f32) -> f32 {
    let n = c.len();
    if n == 0 {
        return q.len() as f32;
    }
    if n < 64 {
        let mut prev = [0.0f32; 64];
        let mut cur = [0.0f32; 64];
        for (j, p) in prev.iter_mut().enumerate().take(n + 1) {
            *p = j as f32;
        }
        for (i, &qc) in q.iter().enumerate() {
            let qg = q_groups[i];
            cur[0] = (i + 1) as f32;
            for j in 1..=n {
                let sub = prev[j - 1] + sub_cost(qc, qg, c[j - 1], c_groups[j - 1]);
                let del = prev[j] + 1.0;
                let ins = cur[j - 1] + 1.0;
                cur[j] = sub.min(del).min(ins);
            }
            prev[..=n].copy_from_slice(&cur[..=n]);
        }
        (0..=n)
            .map(|j| prev[j] + tail * (n - j) as f32)
            .fold(f32::INFINITY, f32::min)
    } else {
        let mut prev: Vec<f32> = (0..=n).map(|j| j as f32).collect();
        let mut cur = vec![0.0f32; n + 1];
        for (i, &qc) in q.iter().enumerate() {
            let qg = q_groups[i];
            cur[0] = (i + 1) as f32;
            for j in 1..=n {
                let sub = prev[j - 1] + sub_cost(qc, qg, c[j - 1], c_groups[j - 1]);
                let del = prev[j] + 1.0;
                let ins = cur[j - 1] + 1.0;
                cur[j] = sub.min(del).min(ins);
            }
            std::mem::swap(&mut prev, &mut cur);
        }
        (0..=n)
            .map(|j| prev[j] + tail * (n - j) as f32)
            .fold(f32::INFINITY, f32::min)
    }
}

#[inline(always)]
fn sub_cost(qc: char, qg: u8, cc: char, cg: u8) -> f32 {
    if qc == cc {
        0.0
    } else if qg != 0 && qg == cg {
        CONFUSION_COST
    } else {
        1.0
    }
}

/// 名前かOCRの文字を正規化する。
/// 全角のASCIIを半角に、半角のカタカナを全角に、小文字に、長音の見間違いを「ー」にし、空白と句読点を落とす（OCRは「・」や括弧をしばしば分けるか落とす）。
pub fn normalize(s: &str) -> Vec<char> {
    const HALF_KANA: &str = "｡｢｣､･ｦｧｨｩｪｫｬｭｮｯｰｱｲｳｴｵｶｷｸｹｺｻｼｽｾｿﾀﾁﾂﾃﾄﾅﾆﾇﾈﾉﾊﾋﾌﾍﾎﾏﾐﾑﾒﾓﾔﾕﾖﾗﾘﾙﾚﾛﾜﾝ";
    const FULL_KANA: &str = "。「」、・ヲァィゥェォャュョッーアイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワン";
    let mut out = Vec::with_capacity(s.len());
    for ch in s.chars() {
        if let Some(&last) = out.last()
            && let Some(combined) = combine_dakuten(last, ch)
        {
            out.pop();
            out.push(combined);
            continue;
        }
        let mut c = ch;
        if ('\u{FF01}'..='\u{FF5E}').contains(&c) {
            c = char::from_u32(c as u32 - 0xFEE0).unwrap_or(c);
        } else if let Some(i) = HALF_KANA.chars().position(|h| h == c) {
            c = FULL_KANA.chars().nth(i).unwrap_or(c);
        }
        let c = c.to_ascii_lowercase();
        let c = match c {
            '-' | '‐' | '‑' | '–' | '—' | '―' | '−' | '一' | '～' | '~' | '〜' => {
                'ー'
            }
            _ => c,
        };
        if c.is_whitespace() || is_punct(c) {
            continue;
        }
        out.push(c);
    }
    // カード名が「ー」で始まることはない（常にコストバッジの縁の切れ端）。
    while out.first() == Some(&'ー') {
        out.remove(0);
    }
    out
}

fn combine_dakuten(prev: char, d: char) -> Option<char> {
    if matches!(d, 'ﾞ' | '゛' | '\u{3099}') {
        match prev {
            'カ' => Some('ガ'),
            'キ' => Some('ギ'),
            'ク' => Some('グ'),
            'ケ' => Some('ゲ'),
            'コ' => Some('ゴ'),
            'サ' => Some('ザ'),
            'シ' => Some('ジ'),
            'ス' => Some('ズ'),
            'セ' => Some('ゼ'),
            'ソ' => Some('ゾ'),
            'タ' => Some('ダ'),
            'チ' => Some('ヂ'),
            'ツ' => Some('ヅ'),
            'テ' => Some('デ'),
            'ト' => Some('ド'),
            'ハ' => Some('バ'),
            'ヒ' => Some('ビ'),
            'フ' => Some('ブ'),
            'ヘ' => Some('ベ'),
            'ホ' => Some('ボ'),
            'ウ' => Some('ヴ'),
            'か' => Some('が'),
            'き' => Some('ぎ'),
            'く' => Some('ぐ'),
            'け' => Some('げ'),
            'こ' => Some('ご'),
            'さ' => Some('ざ'),
            'し' => Some('じ'),
            'す' => Some('ず'),
            'せ' => Some('ぜ'),
            'そ' => Some('ぞ'),
            'た' => Some('だ'),
            'ち' => Some('ぢ'),
            'つ' => Some('づ'),
            'て' => Some('で'),
            'と' => Some('ど'),
            'は' => Some('ば'),
            'ひ' => Some('び'),
            'ふ' => Some('ぶ'),
            'へ' => Some('べ'),
            'ほ' => Some('ぼ'),
            'う' => Some('ゔ'),
            _ => None,
        }
    } else if matches!(d, 'ﾟ' | '゜' | '\u{309A}') {
        match prev {
            'ハ' => Some('パ'),
            'ヒ' => Some('ピ'),
            'フ' => Some('プ'),
            'ヘ' => Some('ペ'),
            'ホ' => Some('ポ'),
            'は' => Some('ぱ'),
            'ひ' => Some('ぴ'),
            'ふ' => Some('ぷ'),
            'へ' => Some('ぺ'),
            'ほ' => Some('ぽ'),
            _ => None,
        }
    } else {
        None
    }
}

fn is_punct(c: char) -> bool {
    c.is_ascii_punctuation()
        || matches!(
            c,
            '・' | '･'
                | '·'
                | '•'
                | '‧'
                | '∙'
                | '、'
                | '。'
                | '「'
                | '」'
                | '『'
                | '』'
                | '《'
                | '》'
                | '〈'
                | '〉'
                | '【'
                | '】'
                | '〔'
                | '〕'
                | '“'
                | '”'
                | '‘'
                | '’'
                | '…'
                | '＆'
                | '゛'
                | '゜'
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_drops_punctuation_and_unifies_width() {
        assert_eq!(
            normalize("試作する《精霊》・テストア"),
            "試作する精霊テストア".chars().collect::<Vec<_>>()
        );
        assert_eq!(normalize("ＰＰ ＋１"), "pp1".chars().collect::<Vec<_>>());
        assert_eq!(normalize("ｶｰﾄﾞ"), "カード".chars().collect::<Vec<_>>());
        assert_eq!(
            normalize("ゼタ一ベア"),
            "ゼターベア".chars().collect::<Vec<_>>()
        );
    }

    fn test_prefix_cost(q: &[char], c: &[char], tail: f32) -> f32 {
        let map = build_group_map();
        let qg: Vec<u8> = q
            .iter()
            .map(|ch| map.get(ch).copied().unwrap_or(0))
            .collect();
        let cg: Vec<u8> = c
            .iter()
            .map(|ch| map.get(ch).copied().unwrap_or(0))
            .collect();
        prefix_cost(q, &qg, c, &cg, tail)
    }

    #[test]
    fn prefix_cost_handles_truncation_and_confusions() {
        let q = normalize("架空の旅人・リー");
        let c = normalize("架空の旅人・リーサ");
        assert!(test_prefix_cost(&q, &c, TAIL_COST_TRUNCATED) < 0.1);
        assert!(test_prefix_cost(&q, &c, TAIL_COST_FULL) > 0.5);
        let q = normalize("立惰なる架空の試作");
        let c = normalize("怠惰なる架空の試作");
        assert!((test_prefix_cost(&q, &c, TAIL_COST_FULL) - CONFUSION_COST).abs() < 1e-6);
        let q = normalize("試験0架空");
        let c = normalize("試験の架空");
        assert!((test_prefix_cost(&q, &c, TAIL_COST_FULL) - CONFUSION_COST).abs() < 1e-6);
    }
}
