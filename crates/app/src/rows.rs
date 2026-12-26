//! 経過ごとに対戦ログの1行を作る。
//!
//! 伏せた値が文に入らないよう、公開範囲を反映した [`MomentEvent`] を受け取る。
//! 見ている席を基準に「自分」と「相手」を使い分ける。

use cardsim_core::{
    AbilityHome, AttackTarget, CardDb, CardDef, CardId, Game, InstanceId, KeywordChange, Keywords,
    LeaderMarkChange, Seat, StatsChange,
};
use cardsim_data::CardCatalog;
use cardsim_describe::card_name;
use cardsim_locale::SideName;

use crate::labels::Labels;
use crate::moments::{MomentEvent, board_card};

/// ログの1行を色ごとに分けた部分。画面で色を付けるのは [`LogPart::Damage`] と [`LogPart::Heal`]。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LogPart {
    Plain(String),
    Damage(String),
    Heal(String),
}

impl LogPart {
    pub fn text(&self) -> &str {
        match self {
            Self::Plain(text) | Self::Damage(text) | Self::Heal(text) => text,
        }
    }
}

/// 行を作るのに要るもの。
#[derive(Clone, Copy)]
pub(crate) struct RowContext<'a> {
    pub db: &'a CardDb,
    pub catalog: &'a CardCatalog,
    pub labels: Labels,
    pub viewer: Seat,
    /// 段の持ち主。段の外ではターンの持ち主。出来事の側がこれと違うときは側を書く。
    pub owner: Seat,
    pub in_section: bool,
}

impl RowContext<'_> {
    fn side(&self, seat: Seat) -> SideName {
        self.labels.side(seat, self.viewer)
    }

    /// `seat` が段やターンの持ち主と異なるときだけ、どちらのプレイヤーかを返す。
    fn other_side(&self, seat: Seat) -> Option<SideName> {
        (seat != self.owner).then(|| self.side(seat))
    }

    fn name(&self, card: CardId) -> &str {
        card_name(self.catalog, card)
    }
}

/// 経過の行の文。手の行と同じことを言う出来事と、段の頭になる出来事は `None`。
///
/// ユニットの名前は出来事の直後の盤面 `game` から引く。
pub(crate) fn row(event: MomentEvent, game: &Game, ctx: &RowContext<'_>) -> Option<Vec<LogPart>> {
    let lang = ctx.labels.lang();
    let unit = |id: InstanceId| board_card(game, id).map_or("?", |card| ctx.name(card));
    let colored = |(head, tail): (String, String), part: fn(String) -> LogPart| {
        vec![LogPart::Plain(head), part(tail)]
    };
    let text = match event {
        MomentEvent::TurnStarted { .. }
        | MomentEvent::TurnEnded { .. }
        | MomentEvent::AbilityFired { .. }
        | MomentEvent::DirectAbilityStarted { .. }
        | MomentEvent::AbilityEnded { .. }
        | MomentEvent::PutInCemetery { .. }
        | MomentEvent::DeckOut { .. } => return None,
        MomentEvent::Played { seat, card } => {
            if !ctx.in_section {
                return None;
            }
            lang.play_text(ctx.other_side(seat), ctx.name(card))
        }
        MomentEvent::Attacked { attacker, target } => {
            if !ctx.in_section {
                return None;
            }
            let target = match target {
                AttackTarget::Leader => lang.target_leader(),
                AttackTarget::Unit(id) => unit(id),
            };
            lang.attack_text(unit(attacker), target)
        }
        MomentEvent::Evolved {
            unit: id,
            super_evolve,
        } => {
            if !ctx.in_section {
                return None;
            }
            if super_evolve {
                lang.super_evolved_moment(unit(id))
            } else {
                lang.evolved_moment(unit(id))
            }
        }
        MomentEvent::UnitDamaged { unit: id, amount } => {
            return Some(colored(lang.damage_text(unit(id), amount), LogPart::Damage));
        }
        MomentEvent::LeaderDamaged { seat, amount } => {
            return Some(colored(
                lang.leader_damage_text(ctx.side(seat), amount),
                LogPart::Damage,
            ));
        }
        MomentEvent::LeaderHealed { seat, amount } => {
            return Some(colored(
                lang.leader_heal_text(ctx.side(seat), amount),
                LogPart::Heal,
            ));
        }
        MomentEvent::LeaderLifeSet { seat, life } => lang.leader_life_text(ctx.side(seat), life),
        MomentEvent::LeaderMarksChanged { seat, change } => {
            let name = lang.leader_name(ctx.side(seat));
            match change {
                LeaderMarkChange::Gained { marks, .. } => {
                    lang.gained_text(&name, &ctx.labels.leader_marks_phrase(marks))
                }
                LeaderMarkChange::DamageTakenPlus { amount } => {
                    lang.damage_taken_plus_text(&name, amount)
                }
                LeaderMarkChange::BarrierSpent => {
                    lang.lost_text(&name, &ctx.labels.keyword_phrases(Keywords::BARRIER))
                }
                LeaderMarkChange::Expired { marks, .. } => {
                    lang.keywords_expired_text(&name, &ctx.labels.leader_marks_phrase(marks))
                }
            }
        }
        MomentEvent::Destroyed { card, .. } => lang.destroyed_text(ctx.name(card)),
        MomentEvent::Banished { card, .. } => lang.banished_text(ctx.name(card)),
        MomentEvent::ReturnedToHand { card, .. } => lang.returned_text(ctx.name(card)),
        MomentEvent::SentToCemetery { card, .. } => lang.sent_to_cemetery_text(ctx.name(card)),
        MomentEvent::Entered { seat, card, .. } => {
            lang.entered_text(ctx.other_side(seat), ctx.name(card))
        }
        MomentEvent::Transformed { card, .. } => lang.transformed_text(ctx.name(card)),
        MomentEvent::StatsChanged { unit: id, change } => {
            let name = unit(id);
            match change {
                StatsChange::Added { atk, life, .. } => lang.stats_added_text(name, atk, life),
                StatsChange::Set { atk, life } => lang.stats_set_text(name, atk, life),
                StatsChange::Healed { amount } => {
                    return Some(colored(lang.heal_text(name, amount), LogPart::Heal));
                }
                StatsChange::Expired { atk, .. } => lang.stats_expired_text(name, atk),
            }
        }
        MomentEvent::KeywordsChanged { unit: id, change } => {
            let name = unit(id);
            let phrases = |keywords| {
                let phrases = ctx.labels.keyword_phrases(keywords);
                (!phrases.is_empty()).then_some(phrases)
            };
            match change {
                KeywordChange::Gained { keywords, .. } => {
                    lang.gained_text(name, &phrases(keywords)?)
                }
                KeywordChange::Lost { keywords } => lang.lost_text(name, &phrases(keywords)?),
                KeywordChange::BarrierSpent => lang.lost_text(name, &phrases(Keywords::BARRIER)?),
                KeywordChange::AllAbilitiesLost => lang.all_abilities_lost_text(name),
                KeywordChange::Expired { keywords, .. } => {
                    lang.keywords_expired_text(name, &phrases(keywords)?)
                }
            }
        }
        MomentEvent::TextGranted {
            unit: id,
            card,
            ability,
        } => match granted_quote(ctx.db, ctx.catalog, ctx.labels, card, ability) {
            Some(quote) => lang.gained_text(unit(id), &lang.quoted(&quote)),
            None => lang.unknown_ability_text(unit(id)),
        },
        MomentEvent::LastWordsLost { unit: id } => {
            lang.lost_text(unit(id), lang.last_words_phrase())
        }
        MomentEvent::CountdownChanged {
            unit: id,
            countdown,
        } => lang.countdown_changed_text(unit(id), countdown),
        MomentEvent::SigilsChanged { unit: id } => {
            let kind = board_card(game, id)
                .and_then(|card| ctx.db.contains(card).then(|| ctx.db.get(card)))
                .and_then(CardDef::sigil_kind);
            let count = [Seat::First, Seat::Second]
                .into_iter()
                .flat_map(|seat| game.player(seat).board.iter())
                .find(|u| u.id == id)
                .map(|u| u.sigils);
            lang.sigils_changed_text(unit(id), ctx.labels.sigil_name(kind), count)
        }
        MomentEvent::CrestGained { seat, card } => {
            lang.crest_gained_text(ctx.other_side(seat), ctx.name(card))
        }
        MomentEvent::CrestLost { seat, card } => {
            lang.crest_lost_text(ctx.other_side(seat), ctx.name(card))
        }
        MomentEvent::FaithChanged { seat, faith, value } => {
            lang.faith_changed_text(ctx.other_side(seat), ctx.name(faith), value)
        }
        MomentEvent::Drawn { seat, card } => {
            lang.draw_text(ctx.other_side(seat), card.map(|card| ctx.name(card)))
        }
        MomentEvent::AddedToHand { seat, card } => {
            lang.add_to_hand_text(ctx.other_side(seat), card.map(|card| ctx.name(card)))
        }
        MomentEvent::Burned { seat, card, .. } => {
            lang.burned_text(ctx.other_side(seat), card.map(|card| ctx.name(card)))
        }
        MomentEvent::Discarded { seat, card } => {
            lang.discarded_text(ctx.other_side(seat), card.map(|card| ctx.name(card)))
        }
        MomentEvent::CemeteryChanged { seat, amount } => {
            lang.cemetery_changed_text(ctx.other_side(seat), amount)
        }
        MomentEvent::BanishedFromHand { seat, count } => {
            lang.banished_from_hand_text(ctx.other_side(seat), count)
        }
        MomentEvent::HandReduced { seat, count } => {
            lang.hand_reduced_text(ctx.other_side(seat), count)
        }
    };
    Some(vec![LogPart::Plain(text)])
}

/// `card` の能力 `ability` として与えた文章。文面の「」から1つに決まるときだけ返す。
///
/// 与える文章の雛形（[`AbilityHome::Granted`]）が `ability` の指すものだけであることが条件。
/// さらに、キーワードを持たせる文を除いて「」内の文が1種類だけなら、その文を返す。
/// 違う文章を出すより出さない方を選ぶ。
pub(crate) fn granted_quote(
    db: &CardDb,
    catalog: &CardCatalog,
    labels: Labels,
    card: CardId,
    ability: u8,
) -> Option<String> {
    if !db.contains(card) {
        return None;
    }
    let mut templates = db
        .get(card)
        .abilities
        .iter()
        .enumerate()
        .filter(|(_, ability)| ability.home == AbilityHome::Granted);
    let (index, _) = templates.next()?;
    if index != usize::from(ability) || templates.next().is_some() {
        return None;
    }
    let meta = catalog.get(card)?;
    let mut quotes = meta.text.quotations();
    if let Some(evo) = &meta.evo_text {
        quotes.extend(evo.quotations());
    }
    quotes.retain(|quote| !labels.lang().is_keyword_sentence(quote));
    quotes.sort();
    quotes.dedup();
    match quotes.as_slice() {
        [quote] => Some(quote.clone()),
        _ => None,
    }
}
