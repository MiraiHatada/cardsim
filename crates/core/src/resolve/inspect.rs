//! 盤面の変更や乱数の消費なしに、カードが読む数の現在値を返す。

use alloc::boxed::Box;

use super::{CardDb, CardId, CardKind, Ctx, Game, InstanceId, MAX_BOARD, ReserveCard, Seat, Value};
use crate::state::{ReserveState, Unseen};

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
        let rally = self.player(seat).tally.followers_entered;

        let p = self.player_mut(seat);
        let hand_card = p.hand.remove(at);
        // プレイしているカードは自分自身を数える [rule:combo.count]。
        p.combo = p.combo.saturating_add(1);
        let (_, state) = hand_card.seen()?;
        let gauge = self.gauge_of(seat, state);
        let fused_kinds = state.fused_kinds();
        let played = played_form_of(db, hand_card, played_as)?;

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
