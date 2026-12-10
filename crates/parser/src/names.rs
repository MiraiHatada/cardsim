//! カード名・タイプ名・キーワード名・クラス名を文面から照合する。

use std::collections::{HashMap, HashSet};

use cardsim_core::{CardId, Class, Keywords, Tribes};
use cardsim_data::CardCatalog;

use crate::parse::Cur;

#[derive(Default)]
pub struct Names {
    /// カード名 → ID（`cardsim_data` と同じく最小のIDを採る）。
    pub cards: HashMap<String, CardId>,
    /// フォロワーでないカード。
    pub not_followers: HashSet<CardId>,
    /// タイプ名 → ビット。長い順（「アーティファクト」を「アート」より先に）。
    pub tribes: Vec<(String, Tribes)>,
    pub classes: Vec<(String, Class)>,
    /// 土の印のトークン（土の印のタイプのアミュレット）。「自分の場の土の印を+nする」用。
    pub sigil_token: Option<CardId>,
}

impl Names {
    pub fn build(catalog: &CardCatalog) -> Self {
        let mut cards: HashMap<String, CardId> = HashMap::new();
        let mut not_followers = HashSet::new();
        let mut tribes: HashMap<String, Tribes> = HashMap::new();
        let mut sigil_token = None;
        for meta in catalog.iter() {
            cards
                .entry(meta.def.name.clone())
                .and_modify(|e| *e = (*e).min(meta.def.id))
                .or_insert(meta.def.id);
            if meta.def.kind != cardsim_core::CardKind::Follower {
                not_followers.insert(meta.def.id);
            }
            // 土の印のタイプを持つトークンのアミュレットを、名前ではなくデータから探す。
            if meta.is_token
                && meta.def.kind == cardsim_core::CardKind::Amulet
                && meta.def.tribes.matches(Tribes::EARTH_SIGIL)
                && sigil_token.is_none()
            {
                sigil_token = Some(meta.def.id);
            }
            // タイプ名が1つのカードから、名前とビットの対応を収集する。
            if meta.tribes.len() == 1 {
                let name = meta.tribes[0].clone();
                // 1つのビットを探す。
                let mut bit = 0u32;
                while bit < 32 && !meta.def.tribes.matches(Tribes::from_id(bit)) {
                    bit += 1;
                }
                if bit < 32 {
                    let t = Tribes::from_id(bit);
                    tribes
                        .entry(name)
                        .and_modify(|e| *e = e.union(t))
                        .or_insert(t);
                }
            }
        }
        let mut tribes: Vec<(String, Tribes)> = tribes.into_iter().collect();
        tribes.sort_by_key(|(name, _)| std::cmp::Reverse(name.chars().count()));
        let classes = [
            ("ニュートラル", Class::Neutral),
            ("エルフ", Class::Forest),
            ("ロイヤル", Class::Sword),
            ("ウィッチ", Class::Rune),
            ("ドラゴン", Class::Dragon),
            ("ナイトメア", Class::Abyss),
            ("ビショップ", Class::Haven),
            ("ネメシス", Class::Portal),
        ]
        .into_iter()
        .map(|(n, c)| (n.to_string(), c))
        .collect();
        Names {
            cards,
            not_followers,
            tribes,
            classes,
            sigil_token,
        }
    }

    /// 「『X』」 → XのカードID。
    pub fn take_card(&self, cur: &mut Cur<'_>) -> Option<CardId> {
        let rest = cur.rest();
        let body = rest.strip_prefix('『')?;
        let end = body.find('』')?;
        let name = &body[..end];
        let id = self.cards.get(name)?;
        cur.eat(&rest[..end + '』'.len_utf8() + '『'.len_utf8()]);
        Some(*id)
    }

    /// 「（タイプ）・」 → タイプのビット。
    pub fn take_tribe(&self, cur: &mut Cur<'_>) -> Option<Tribes> {
        for (name, tribe) in &self.tribes {
            let prefix_len = name.len() + '・'.len_utf8();
            if cur.rest().starts_with(name.as_str()) && cur.rest()[name.len()..].starts_with('・')
            {
                cur.eat(&cur.rest()[..prefix_len]);
                return Some(*tribe);
            }
        }
        None
    }

    /// 「（タイプ）」の直後に「・」ではなく `suffix` が続く形：「アサイラントでない」。
    pub fn take_tribe_before(&self, cur: &mut Cur<'_>, suffix: &str) -> Option<Tribes> {
        for (name, tribe) in &self.tribes {
            if cur.rest().starts_with(name.as_str()) && cur.rest()[name.len()..].starts_with(suffix)
            {
                cur.eat(&cur.rest()[..name.len() + suffix.len()]);
                return Some(*tribe);
            }
        }
        None
    }

    pub fn take_class(&self, cur: &mut Cur<'_>) -> Option<Class> {
        for (name, class) in &self.classes {
            if cur.eat(name) {
                return Some(*class);
            }
        }
        None
    }
}

/// 【…】のキーワード名 → ビット（静的なキーワードでないトークンは `None`）。
pub(crate) fn keyword_of(token: &str) -> Option<Keywords> {
    Some(match token {
        "守護" => Keywords::WARD,
        "疾走" => Keywords::STORM,
        "突進" => Keywords::RUSH,
        "必殺" => Keywords::BANE,
        "ドレイン" => Keywords::DRAIN,
        "潜伏" => Keywords::AMBUSH,
        "威圧" => Keywords::INTIMIDATE,
        "オーラ" => Keywords::AURA,
        "バリア" => Keywords::BARRIER,
        _ => return None,
    })
}
