//! 盤面の変更や乱数の消費なしに、カードが読む数の現在値を返す。

use alloc::boxed::Box;

use super::{
    CardDb, CardId, CardKind, Ctx, Effect, Game, InstanceId, MAX_BOARD, ReserveCard, Seat, Value,
};
use crate::state::{ReserveState, Unseen};

/// 選択肢が順に働く能力や、まだ働いていない選択肢から1つが働く能力の進み具合。選択肢の番号は0始まり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OptionProgress {
    /// 次に働く選択肢の番号。ランダムに選ぶ場合や、残りの選択肢が無い場合は `None`。
    pub next: Option<u8>,
    /// もう働かない番号の集合。ビット `i` = `i` 番。
    pub spent: u8,
}

/// 選択肢の進み具合を記録する効果を探す。条件や「ターンに1回」の中も探す。
fn progressing(effect: &Effect) -> Option<&Effect> {
    match effect {
        Effect::InTurn(_) | Effect::NextUnusedOption(_) | Effect::RandomUnusedOption(_) => {
            Some(effect)
        }
        _ => effect.nested().into_iter().find_map(progressing),
    }
}

/// 手札のカードをプレイした形と、解決時に参照する値。
pub(super) struct PlayedForm {
    /// 場に出るカード。【結晶】のアミュレットの形では、手札での変化の無い新しいカードになる。
    pub card: ReserveCard,
    /// 解決するカードID。
    pub id: CardId,
    /// 「これのコスト」で読むコスト。
    pub cost: u8,
    /// `SpellboostsFrom` が参照するプレイ時のスペルブースト回数。
    pub spellboosts: u8,
}

/// プレイした時点で決まる値と、実際にプレイしたカードの形。
pub(super) struct AtPlay {
    /// 場に出る前の【連携】の数 [rule:rally.not-self]。
    pub rally: u16,
    /// 【奥義】のゲージ。
    pub gauge: u32,
    /// 融合素材の異なるカードIDの数。
    pub fused_kinds: usize,
    pub played: PlayedForm,
}

/// `played_as` からプレイ時のカードと値を求める。`None` は元の形。
/// スペルの形では手札のカードを使う。アミュレットの形では手札での変化を引き継がない。
pub(super) fn played_form_of(
    db: &CardDb,
    mut card: ReserveCard,
    played_as: Option<CardId>,
) -> Result<PlayedForm, Unseen> {
    let (own, state) = card.seen()?;
    let mut cost = state.cost(db.get(own));
    let mut spellboosts = state.spellboosts;
    let mut id = own;
    if let Some(form) = played_as {
        // 別の形のコストには手札でのコスト変更を反映しない。
        cost = db.get(form).cost;
        id = form;
        if db.get(form).kind != CardKind::Spell {
            card = ReserveCard::new(card.id, form);
            spellboosts = 0;
        }
    }
    Ok(PlayedForm {
        card,
        id,
        cost,
        spellboosts,
    })
}

impl Game {
    /// 手札のカードの奥義ゲージ。持ち主のターン数とカード自身の進化回数の合計 [rule:ougi.gauge]。
    pub(super) fn gauge_of(&self, seat: Seat, state: &ReserveState) -> u32 {
        self.player(seat).turns_taken + u32::from(state.evolutions_seen)
    }

    /// `seat` の手札の `card` の奥義ゲージ。手札に無いか、中身が分からなければ `None`。
    pub fn ougi_gauge(&self, seat: Seat, card: InstanceId) -> Option<u32> {
        let hand_card = self.player(seat).hand.iter().find(|h| h.id == card)?;
        let (_, state) = hand_card.seen().ok()?;
        Some(self.gauge_of(seat, state))
    }

    /// 場のカードかクレスト `source` が読む `value` の現在値。
    /// `source` が存在しないか、評価に必要な札の中身が不明なら `None`。
    pub fn board_value(&self, db: &CardDb, source: InstanceId, value: &Value) -> Option<i32> {
        let (seat, fused_kinds) = match self.find_unit(source) {
            Some((seat, i)) => (seat, self.player(seat).board[i].fused_kinds),
            None => {
                let seat = [Seat::First, Seat::Second].into_iter().find(|&seat| {
                    self.player(seat)
                        .leader_area
                        .crests
                        .iter()
                        .any(|c| c.id == source)
                })?;
                (seat, 0)
            }
        };
        let mut ctx = self.eval_ctx(seat, 0, false);
        ctx.source = Some(source);
        ctx.fused_kinds = usize::from(fused_kinds);
        self.eval_value(db, value, &ctx).ok()
    }

    /// 場のカードかクレスト `source` の選択肢の進み具合。自分と相手のどちらからも見える [rule:visible.random-option]。
    /// `source` が見つからない場合や、選択肢の進み具合を記録する能力が無い場合は `None`。
    /// 進み具合はカードごとに記録するので、該当する能力は1枚につき高々1つとする。
    pub fn option_progress(&self, db: &CardDb, source: InstanceId) -> Option<OptionProgress> {
        let (seat, seq_step, used, effect) = if let Some((seat, i)) = self.find_unit(source) {
            let unit = &self.player(seat).board[i];
            let effect = unit.abilities(db).find_map(|(card, ai, _)| {
                progressing(&db.get(card).abilities[usize::from(ai)].effect)
            })?;
            (seat, unit.seq_step, unit.options_used, effect)
        } else {
            let (seat, crest) = [Seat::First, Seat::Second].into_iter().find_map(|seat| {
                let crests = &self.player(seat).leader_area.crests;
                crests
                    .iter()
                    .find(|c| c.id == source)
                    .map(|crest| (seat, crest))
            })?;
            let effect = db
                .get(crest.card)
                .card_abilities()
                .find_map(|(_, ability)| progressing(&ability.effect))?;
            (seat, crest.seq_step, crest.options_used, effect)
        };
        Some(match effect {
            Effect::InTurn(options) => OptionProgress {
                next: (!options.is_empty()).then(|| (usize::from(seq_step) % options.len()) as u8),
                spent: 0,
            },
            Effect::NextUnusedOption(options) => OptionProgress {
                next: self
                    .unused_options(seat, source, options.len())
                    .first()
                    .map(|&i| i as u8),
                spent: used,
            },
            Effect::RandomUnusedOption(_) => OptionProgress {
                next: None,
                spent: used,
            },
            _ => unreachable!("progressing returns only the effects above"),
        })
    }

    /// `card` のプレイ時に決まる値を求める。手札を離れた後、場に出る前に呼ぶ。
    pub(super) fn values_at_play(
        &self,
        db: &CardDb,
        seat: Seat,
        card: ReserveCard,
        played_as: Option<CardId>,
    ) -> Result<AtPlay, Unseen> {
        let (_, state) = card.seen()?;
        let rally = self.player(seat).tally.followers_entered;
        let gauge = self.gauge_of(seat, state);
        let fused_kinds = state.fused_kinds();
        // 【アクセラレート】や【結晶】では、実際にプレイした形の能力を解決する。
        // スペルの形では手札のカードを使い、アミュレットの形では手札での変化を引き継がずに場に出す。
        let played = played_form_of(db, card, played_as)?;
        Ok(AtPlay {
            rally,
            gauge,
            fused_kinds,
            played,
        })
    }

    /// `seat` の手札の `card` を今プレイしたときの `value` の値。
    /// 複製した盤面でカードを手札から除き、【コンボ】を1増やす。フォロワーやアミュレットは場に空きがあれば置く。
    /// 場に置けなくても「これ」の攻撃力・体力・カウントはプレイするカードから読む。
    /// `card` が手札にないか、評価に必要な札の中身が不明なら `None`。
    pub fn play_value(
        &self,
        db: &CardDb,
        seat: Seat,
        card: InstanceId,
        value: &Value,
    ) -> Option<i32> {
        let at = self.player(seat).hand.iter().position(|h| h.id == card)?;
        let mut board = self.clone();
        let ctx = board.preview_play(db, seat, at).ok()?;
        board.eval_value(db, value, &ctx).ok()
    }

    /// 複製した盤面で手札の `at` 番をプレイした状態にし、解決の文脈を返す。能力は誘発させない。
    fn preview_play(&mut self, db: &CardDb, seat: Seat, at: usize) -> Result<Ctx, Unseen> {
        // 隠れた領域の記録は値の計算に要らない。
        self.history.unseal();
        let hand_card = &self.player(seat).hand[at];
        let played_as = self.try_played_form(db, seat, hand_card)?;
        let enhance = match played_as {
            Some(_) => 0,
            None => self.enhance_level(db, seat, hand_card)?,
        };
        let p = self.player_mut(seat);
        let hand_card = p.hand.remove(at);
        // プレイしているカードは自分自身を数える [rule:combo.count]。
        p.combo = p.combo.saturating_add(1);
        let AtPlay {
            rally,
            gauge,
            fused_kinds,
            played,
        } = self.values_at_play(db, seat, hand_card, played_as)?;

        let mut ctx = self.eval_ctx(seat, enhance, false);
        ctx.gauge = Some(gauge);
        ctx.fused_kinds = fused_kinds;
        ctx.this_cost = Some(played.cost);
        ctx.this_spellboosts = played.spellboosts;
        ctx.rally = Some(rally);

        let kind = db.get(played.id).kind;
        if matches!(kind, CardKind::Follower | CardKind::Amulet) {
            let mut card = played.card;
            card.id = self.alloc_id();
            let unit = self.fresh_unit(db, &card)?;
            if self.player(seat).board.len() < MAX_BOARD {
                self.arrive_unit(db, seat, unit, None, None);
                ctx.source = Some(card.id);
            } else {
                // 場の数には入れず、「これ」の攻撃力などだけを読めるようにする。
                ctx.unplaced = Some(Box::new(unit));
            }
        }
        Ok(ctx)
    }
}
