//! 場の個体に付いた変化の一覧。
//!
//! 個体が場に出た時点から指定の時点まで経過を順にたどる。前後の盤面の差から出来事を推測しない。
//! 例外は場に出た時点の値で、印刷の値との差を名前の無い変化として先頭に置く。
//! 進化の分、ダメージと回復は変化に入れない。
//!
//! 見る側が知らない経過で付いた変化も盤面には現れるので、カード名と期限を伏せて残す。

use cardsim_core::{
    BoardLoss, CardDb, CardDef, CardId, Evolution, Game, InstanceId, KeywordChange, Keywords,
    Moment, Seat, StatsChange, Unit, ViewEvent,
};
use cardsim_describe::card_name;

use crate::moments::{shows_lost_all_abilities, shows_lost_last_words, shows_moment};
use crate::rows::granted_quote;
use crate::session::Step;
use crate::timeline::LogView;

/// 場の個体に付いた変化の1件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrantView {
    /// 与えたカード。名前の分からないものは `None`。
    pub from: Option<GrantSource>,
    pub effect: GrantEffect,
    /// 中身の文。
    pub content: String,
    /// 期限の文。期限の無いものと分からないものは `None`。
    pub expiry: Option<String>,
}

/// 変化を与えたカード。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrantSource {
    pub name: String,
    /// 見ているプレイヤーが与えたか。
    pub mine: bool,
}

/// 変化の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrantEffect {
    /// 攻撃力と体力の増減。
    Stats {
        atk: i32,
        life: i32,
    },
    /// 攻撃力・体力の指定。指定していない方は `None`。
    Set {
        atk: Option<i32>,
        life: Option<i32>,
    },
    Keywords(Keywords),
    /// 印刷のキーワードを失った。
    LostKeywords(Keywords),
    /// 与えられた文章。
    Text {
        card: CardId,
        ability: u8,
    },
    LostLastWords,
    LostAllAbilities,
}

/// たどっている途中の1件。
#[derive(Clone, Debug)]
struct Entry {
    from: Option<GrantSource>,
    effect: GrantEffect,
    until: Option<Seat>,
    /// 期限の文を出すか。
    shows_until: bool,
}

/// 手 `step` の経過 `moment` の時点で場の個体 `unit` に付いている変化を、付いた順に返す。
/// `moment` は見える経過の中の添え字。省けば手の終わり。その時点までに場に出ていなければ空。
pub fn unit_grants(
    steps: &[Step],
    step: usize,
    moment: Option<usize>,
    unit: InstanceId,
    view: LogView<'_>,
) -> Vec<GrantView> {
    let moments = moments_until(steps, step, moment, view);
    let enters = |moment: &Moment| {
        matches!(
            moment.event,
            ViewEvent::Entered { unit: id, .. } | ViewEvent::Transformed { to: id, .. }
                if id == unit
        )
    };
    let entered = moments.iter().rposition(|(_, moment)| enters(moment));
    // 指定の時点より後に場に出た個体は、手の終わりの盤面にいても除く。
    if entered.is_none()
        && steps
            .get(step)
            .is_some_and(|step| step.moments.iter().any(enters))
    {
        return Vec::new();
    }
    // 場に出た経過が無い個体は、初めからいる。
    let (entry, rest) = match entered {
        Some(at) => (&moments[at].1.game, &moments[at + 1..]),
        None => {
            let Some(at) = steps
                .iter()
                .take(step.saturating_add(1))
                .position(|step| find(&step.game, unit).is_some())
            else {
                return Vec::new();
            };
            let after = moments.partition_point(|&(index, _)| index <= at);
            (&steps[at].game, &moments[after..])
        }
    };
    let Some((seat, found)) = find(entry, unit) else {
        return Vec::new();
    };
    let def = view.db.get(found.card);
    let mut history = History {
        def,
        view,
        entries: entry_changes(found, def, seat, view),
    };
    // 場に出る前に始まった段の中で変化を受けることもあるので、段の開始と終了は最初からたどる。
    let skipped = &moments[..moments.len() - rest.len()];
    let mut sections = Vec::new();
    for (_, moment) in skipped {
        history.follow_section(moment, &mut sections);
    }
    let mut ended = None;
    for (_, moment) in rest {
        let known = shows_moment(moment, view.visibility);
        history.follow_section(moment, &mut sections);
        let from = known.then(|| sections.last().cloned().flatten()).flatten();
        match moment.event {
            ViewEvent::TurnEnded { seat } => ended = Some(seat),
            ViewEvent::TurnStarted { .. } => {
                // 期限切れの出来事が無くても、次のターンが始まるまでに期限は切れる [rule:grant.expiry-seat]。
                if let Some(seat) = ended.take() {
                    history.expire(seat);
                }
            }
            ViewEvent::StatsChanged { unit: id, change } if id == unit => {
                history.stats(change, from, known);
            }
            ViewEvent::KeywordsChanged { unit: id, change } if id == unit => {
                history.keywords(change, from, known);
            }
            ViewEvent::TextGranted {
                unit: id,
                card,
                ability,
            } if id == unit => {
                history.push(GrantEffect::Text { card, ability }, from, None, known);
            }
            ViewEvent::LastWordsLost { unit: id } if id == unit => {
                history.lose_last_words(from, known);
            }
            // 変身は元の状態を引き継がない [rule:transform.state-not-kept]。
            ViewEvent::Transformed { from: id, .. } if id == unit => history.entries.clear(),
            _ => {}
        }
    }
    history.finish()
}

/// 指した所までの経過と、その手の添え字。
fn moments_until<'a>(
    steps: &'a [Step],
    step: usize,
    moment: Option<usize>,
    view: LogView<'_>,
) -> Vec<(usize, &'a Moment)> {
    let mut out = Vec::new();
    for (index, current) in steps.iter().enumerate().take(step.saturating_add(1)) {
        let mut shown = 0;
        for found in &current.moments {
            out.push((index, found));
            if shows_moment(found, view.visibility) {
                if index == step && moment == Some(shown) {
                    break;
                }
                shown += 1;
            }
        }
    }
    out
}

fn find(game: &Game, unit: InstanceId) -> Option<(Seat, &Unit)> {
    [Seat::First, Seat::Second].into_iter().find_map(|seat| {
        game.player(seat)
            .board
            .iter()
            .find(|found| found.id == unit)
            .map(|found| (seat, found))
    })
}

/// 場に出た時点で印刷と違う所。期限つきの分は期限ごとに分ける。
/// 進化の分は変化に数えない [rule:evolve.bonus] [rule:evolve.super-bonus]。
fn entry_changes(unit: &Unit, def: &CardDef, seat: Seat, view: LogView<'_>) -> Vec<Entry> {
    let bonus = match unit.evolution {
        Evolution::None => 0,
        Evolution::Evolved => 2,
        Evolution::SuperEvolved => 3,
    };
    let mut atk = unit.atk - def.atk - bonus;
    let life = unit.max_life - def.life - bonus;
    // 印刷の能力が【ラストワード】だけなら、それを失った形と能力すべてを失った形は盤面の喪失の印で分ける。
    let lost_all = shows_lost_all_abilities(unit, view.db, seat, view.visibility)
        && (unit.board_loss == BoardLoss::All
            || def
                .card_abilities()
                .any(|(_, ability)| !ability.trigger.is_last_words()));
    // 能力すべてを失った後に持っているキーワードは、印刷と同じものも付け直した分。
    let printed = if lost_all {
        Keywords::NONE
    } else {
        def.marks()
    };
    let mut gained = unit.keywords.without(printed);
    let mut timed = Vec::new();
    for until in [Seat::First, Seat::Second] {
        let timed_atk = unit.atk_parts.until(until);
        let timed_words = unit.keyword_parts.until(until);
        atk -= timed_atk;
        gained = gained.without(timed_words);
        if timed_atk != 0 {
            let effect = GrantEffect::Stats {
                atk: timed_atk,
                life: 0,
            };
            timed.push((effect, Some(until)));
        }
        if timed_words != Keywords::NONE {
            timed.push((GrantEffect::Keywords(timed_words), Some(until)));
        }
    }
    let mut found = Vec::new();
    if atk != 0 || life != 0 {
        found.push((GrantEffect::Stats { atk, life }, None));
    }
    if lost_all {
        found.push((GrantEffect::LostAllAbilities, None));
    }
    if gained != Keywords::NONE {
        found.push((GrantEffect::Keywords(gained), None));
    }
    if !lost_all {
        let lost = def.marks().without(unit.keywords);
        if lost != Keywords::NONE {
            found.push((GrantEffect::LostKeywords(lost), None));
        }
        if shows_lost_last_words(unit, view.db, seat, view.visibility) {
            found.push((GrantEffect::LostLastWords, None));
        }
    }
    let entry = |(effect, until)| Entry {
        from: None,
        effect,
        until,
        shows_until: true,
    };
    // 手札で与えられた文章は、与えたカードも含めて、場に出れば相手にも読める [rule:copy.steal-reveals]。
    let texts = unit
        .granted
        .iter()
        .enumerate()
        .map(|(at, &(card, ability))| Entry {
            from: (at < usize::from(unit.hand_granted)).then(|| GrantSource {
                name: card_name(view.catalog, card).to_string(),
                mine: seat == view.viewer,
            }),
            ..entry((GrantEffect::Text { card, ability }, None))
        });
    let mut entries: Vec<Entry> = found.into_iter().map(entry).collect();
    entries.extend(texts);
    entries.extend(timed.into_iter().map(entry));
    entries
}

struct History<'a> {
    def: &'a CardDef,
    view: LogView<'a>,
    entries: Vec<Entry>,
}

impl History<'_> {
    /// 段の出入りを追う。与え手の分からない段は `None` を積む。
    fn follow_section(&self, moment: &Moment, sections: &mut Vec<Option<GrantSource>>) {
        match moment.event {
            ViewEvent::AbilityFired { seat, card, .. }
            | ViewEvent::DirectAbilityStarted { seat, card, .. } => {
                sections.push(
                    shows_moment(moment, self.view.visibility).then(|| GrantSource {
                        name: card_name(self.view.catalog, card).to_string(),
                        mine: seat == self.view.viewer,
                    }),
                );
            }
            ViewEvent::AbilityEnded { .. } => {
                sections.pop();
            }
            _ => {}
        }
    }

    fn push(
        &mut self,
        effect: GrantEffect,
        from: Option<GrantSource>,
        until: Option<Seat>,
        shows_until: bool,
    ) {
        self.entries.push(Entry {
            from,
            effect,
            until,
            shows_until,
        });
    }

    /// 同じプレイヤーのターン終了まで続く変化は一緒に切れる [rule:grant.expiry-seat] [rule:stats.until-turn-end]。
    fn expire(&mut self, seat: Seat) {
        self.entries.retain(|entry| entry.until != Some(seat));
    }

    fn stats(&mut self, change: StatsChange, from: Option<GrantSource>, known: bool) {
        match change {
            StatsChange::Added { atk, life, until } => {
                if atk != 0 || life != 0 {
                    self.push(GrantEffect::Stats { atk, life }, from, until, known);
                }
            }
            StatsChange::Set { atk, life } => {
                // 指定より前の同じ欄の増減は残らない [rule:stats.set-overrides]。
                self.entries.retain_mut(|entry| match &mut entry.effect {
                    GrantEffect::Stats {
                        atk: added_atk,
                        life: added_life,
                    } => {
                        if atk.is_some() {
                            *added_atk = 0;
                        }
                        if life.is_some() {
                            *added_life = 0;
                        }
                        *added_atk != 0 || *added_life != 0
                    }
                    GrantEffect::Set {
                        atk: set_atk,
                        life: set_life,
                    } => {
                        if atk.is_some() {
                            *set_atk = None;
                        }
                        if life.is_some() {
                            *set_life = None;
                        }
                        set_atk.is_some() || set_life.is_some()
                    }
                    _ => true,
                });
                self.push(GrantEffect::Set { atk, life }, from, None, known);
            }
            StatsChange::Expired { seat, .. } => self.expire(seat),
            StatsChange::Healed { .. } => {}
        }
    }

    /// 今持っているキーワード。
    fn held(&self) -> Keywords {
        self.entries
            .iter()
            .fold(self.def.marks(), |held, entry| match entry.effect {
                GrantEffect::Keywords(words) => held.union(words),
                GrantEffect::LostKeywords(words) => held.without(words),
                GrantEffect::LostAllAbilities => Keywords::NONE,
                _ => held,
            })
    }

    fn keywords(&mut self, change: KeywordChange, from: Option<GrantSource>, known: bool) {
        match change {
            KeywordChange::Gained { keywords, until } => {
                if until.is_none() {
                    // 期限なしで付与された印は期限が来ても残る [rule:grant.until-opponent-turn-end-own]。
                    self.entries
                        .retain_mut(|entry| match (&mut entry.effect, entry.until) {
                            (GrantEffect::Keywords(timed), Some(_)) => {
                                *timed = timed.without(keywords);
                                *timed != Keywords::NONE
                            }
                            _ => true,
                        });
                }
                // 見る側が知らない経過では、盤面に増えた分だけを出す。
                let keywords = if known {
                    keywords
                } else {
                    keywords.without(self.held())
                };
                if keywords != Keywords::NONE {
                    self.push(GrantEffect::Keywords(keywords), from, until, known);
                }
            }
            KeywordChange::Lost { keywords } => self.lose(keywords, from),
            KeywordChange::BarrierSpent => self.lose(Keywords::BARRIER, from),
            KeywordChange::AllAbilitiesLost => {
                // 攻撃力・体力の変化は残る [rule:silence.keeps-buffs]。
                self.entries.retain(|entry| {
                    matches!(
                        entry.effect,
                        GrantEffect::Stats { .. } | GrantEffect::Set { .. }
                    )
                });
                self.push(GrantEffect::LostAllAbilities, from, None, known);
            }
            KeywordChange::Expired { seat, .. } => self.expire(seat),
        }
    }

    /// まだ失っていない印刷のキーワード。付け直した分は数えない。
    fn printed_marks(&self) -> Keywords {
        self.entries
            .iter()
            .fold(self.def.marks(), |printed, entry| match entry.effect {
                GrantEffect::LostKeywords(words) => printed.without(words),
                GrantEffect::LostAllAbilities => Keywords::NONE,
                _ => printed,
            })
    }

    /// `words` を失う。付いた分は一覧から消し、印刷の分は初めて失うときに「失った」を1件置く。
    fn lose(&mut self, words: Keywords, from: Option<GrantSource>) {
        let still = self.printed_marks();
        let printed = still.without(still.without(words));
        self.entries.retain_mut(|entry| match &mut entry.effect {
            GrantEffect::Keywords(added) => {
                *added = added.without(words);
                *added != Keywords::NONE
            }
            _ => true,
        });
        if printed != Keywords::NONE {
            self.push(GrantEffect::LostKeywords(printed), from, None, false);
        }
    }

    /// 印刷の分と、その時点で付いていた分を失う [rule:grant.lose-lastword]。
    /// キーワードと同じく、付いた分は一覧から消し、印刷の分は初めて失うときに「失った」を1件置く。
    fn lose_last_words(&mut self, from: Option<GrantSource>, known: bool) {
        let db = self.view.db;
        self.entries.retain(|entry| {
            !matches!(entry.effect, GrantEffect::Text { card, ability }
                if is_last_words(db, card, ability))
        });
        let already = self.entries.iter().any(|entry| {
            matches!(
                entry.effect,
                GrantEffect::LostLastWords | GrantEffect::LostAllAbilities
            )
        });
        let printed = !already
            && self
                .def
                .card_abilities()
                .any(|(_, ability)| ability.trigger.is_last_words());
        if printed {
            self.push(GrantEffect::LostLastWords, from, None, known);
        }
    }

    fn finish(self) -> Vec<GrantView> {
        let LogView {
            db,
            catalog,
            viewer,
            labels,
            ..
        } = self.view;
        let lang = labels.lang();
        self.entries
            .into_iter()
            .filter_map(|entry| {
                let content = match entry.effect {
                    GrantEffect::Stats { atk, life } => lang.stats_delta(atk, life),
                    GrantEffect::Set { atk, life } => lang.stats_set(atk, life),
                    GrantEffect::Keywords(words) => labels.keyword_phrases(words),
                    GrantEffect::LostKeywords(words) => {
                        let phrases = labels.keyword_phrases(words);
                        if phrases.is_empty() {
                            return None;
                        }
                        lang.lost_content(&phrases)
                    }
                    GrantEffect::Text { card, ability } => {
                        match granted_quote(db, catalog, labels, card, ability) {
                            Some(quote) => lang.quoted(&quote),
                            None => lang.unknown_ability().to_string(),
                        }
                    }
                    GrantEffect::LostLastWords => lang.lost_content(lang.last_words_phrase()),
                    GrantEffect::LostAllAbilities => lang.all_abilities_lost().to_string(),
                };
                if content.is_empty() {
                    return None;
                }
                let expiry = entry
                    .until
                    .filter(|_| entry.shows_until)
                    .map(|seat| lang.expiry_text(labels.side(seat, viewer)));
                Some(GrantView {
                    from: entry.from,
                    effect: entry.effect,
                    content,
                    expiry,
                })
            })
            .collect()
    }
}

/// 雛形 `ability` が【ラストワード】の文章か。
fn is_last_words(db: &CardDb, card: CardId, ability: u8) -> bool {
    db.contains(card)
        && db
            .get(card)
            .abilities
            .get(usize::from(ability))
            .is_some_and(|ability| ability.trigger.is_last_words())
}
