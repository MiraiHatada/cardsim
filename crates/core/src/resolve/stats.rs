//! 進化・ステータスの変化・手札のコストを扱う。

use super::{
    CardDb, CardFilter, CardKind, Ctx, Evolution, EvolveKind, Game, InstanceId, ReserveMutation,
    ReserveZone, Seat, WatchCommon,
};
use crate::effect::{Event, EvolutionKind, EvolutionMethod};
use crate::moments::StatsChange;
use crate::random::Halt;

impl Game {
    pub(super) fn evolve_by_effect(
        &mut self,
        db: &CardDb,
        id: InstanceId,
        kind: EvolveKind,
    ) -> Result<(), Halt> {
        let Some((seat, i)) = self.find_unit(id) else {
            return Ok(());
        };
        let u = &self.player(seat).board[i];
        if !u.is_follower() || u.evolution != Evolution::None {
            return Ok(());
        }
        let super_evolve = kind.is_super();
        if let Some(common) = self.apply_evolution(db, id, super_evolve, false)? {
            self.after_evolution(db, common, EvolutionMethod::Effect);
        }
        Ok(())
    }

    /// 進化した後の段。効果による進化と、進化の行動の両方が通る。進化の能力が先に働く [rule:evolve.ally-evolved-order]。
    pub(super) fn after_evolution(
        &mut self,
        db: &CardDb,
        common: WatchCommon,
        by: EvolutionMethod,
    ) {
        let seat = common.seat;
        let id = common.actor().expect("an evolved event has an actor");
        let card = common.card.expect("an evolved event has a card");
        let super_evolve = common.super_evolved;
        let kind = if super_evolve {
            EvolutionKind::SuperEvolved
        } else {
            EvolutionKind::Evolved
        };
        let event = common.event(Event::Evolved { kind, method: by });
        self.queue_triggers(db, seat, id, card, &event, super_evolve);
        self.queue_stat_raised(db, common);
        // 手札で働く能力 → 信仰 → クレストと場のカードの順に積む [rule:evolve.ally-evolved-order] [rule:resolve.same-trigger-order]。
        self.queue_evolution_stage(db, by, common);
    }

    /// 場のユニットへの+攻撃力／+体力。
    /// 手札・デッキのカードへの同じ変化は [`Game::mutate_reserve`] を通す（記録の当て先をまとめて1つの `Mutate` にするため）。
    ///
    /// 控えの札が変化を受けるのはフォロワーのときだけ。
    /// 攻撃力はフォロワーだけ、体力はフォロワーとリーダーだけが持つ値なので [rule:stats.holders]、手札やデッキのスペル・アミュレットを名指す変化は何もしない。
    /// 【アクセラレート】・【結晶】を持つカードは手札ではフォロワー（ほかの形は別の記録）なので、変化を受ける。
    pub(super) fn buff(&mut self, db: &CardDb, id: InstanceId, atk: i32, life: i32) {
        if let Some((seat, i)) = self.find_unit(id) {
            let u = &mut self.player_mut(seat).board[i];
            u.add_atk(atk);
            u.life += life;
            u.max_life += life;
            // 能力を積んでからステータス変更を記録する。照合と `commit` には同じ `Occurrence` を使う。
            let change = StatsChange::Added {
                atk,
                life,
                until: None,
            };
            let occurrence = self
                .stats_changed_occurrence(db, id, change)
                .expect("the buffed unit is on the board");
            let common = WatchCommon::from_occurrence(&occurrence);
            if atk > 0 || life > 0 {
                self.queue_stat_raised(db, common);
            }
            self.commit(occurrence);
            // 相手のフォロワーの体力に-Xを加えたとき（(card:10314110)）。下げられた側の相手のクレスト・場のカードが働く。
            // 体力だけ（攻撃力の-Xでは働かない）。ダメージによる体力の減少は含まない（別の出来事） [rule:stat-down.life-only]。
            if life < 0 {
                self.queue_enemy_life_lowered(db, common);
            }
        }
    }

    /// 「それは攻撃力/体力がnになる」（(card:10113110)、(card:10364110)）。
    /// 攻撃力の指定はそれまでの期限つきの変更も消す [rule:stats.set-overrides]。
    /// 増減ではないので「+された」「-された」の誘発は働かない [rule:stat-up.plus] [rule:stat-down.set-not-minus]。
    /// 体力は今の体力と最大値の両方をnにする [rule:stats.set-life]。
    /// 書き込むのは場のユニットだけ。手札・デッキのカードには書き込まない（スペル・アミュレットはそもそも攻撃力・体力を持たない）。
    pub(super) fn set_stats(
        &mut self,
        db: &CardDb,
        id: InstanceId,
        atk: Option<i32>,
        life: Option<i32>,
    ) {
        let Some((seat, i)) = self.find_unit(id) else {
            return;
        };
        let u = &mut self.player_mut(seat).board[i];
        if let Some(atk) = atk {
            u.set_atk(atk);
        }
        if let Some(life) = life {
            u.max_life = life;
            u.life = life;
        }
        self.commit_stats_changed(db, id, StatsChange::Set { atk, life });
    }

    /// 手札・デッキのカードのコストを変える操作を、1つの `Mutate` として積む。
    /// デッキにあるカード（この能力の前の段がデッキに戻したもの）も探すので、「デッキに戻したカードでもコストが下がる」が働く [rule:resolve.queue-order]。
    /// 内部のコストは負でもよい。表示と支払いでは0に丸めるが、後の加算は負の値から始まる [rule:cost.negative]。
    /// `SetCost` は期限つきの変更も消す。後から働く `AddCost` は指定した値に加算する [rule:stats.set-overrides]。
    /// ターン終了時の処理がすべて終わってから期限が切れる [rule:stats.until-turn-end]。
    ///
    /// `ids` は `target_units` が選んだ個体。
    /// カードは両方のプレイヤーの手札とデッキにある（相手の手札全体のコストを+1する効果(card:90044310) は相手のカードを変える）。
    pub(super) fn change_hand_cost(
        &mut self,
        db: &CardDb,
        ctx: &Ctx,
        ids: &[InstanceId],
        op: ReserveMutation,
    ) {
        self.mutate_reserve(db, ctx.reserve_at.clone(), ids, op);
    }

    /// デッキにある自分のフォロワー全体のステータスを変える。変化はデッキのフォロワーだけが受ける。
    /// 1つの `Mutate` として積む（(card:10714112)）。
    pub(super) fn buff_deck_followers(&mut self, db: &CardDb, seat: Seat, atk: i32, life: i32) {
        let filter = CardFilter {
            kind: Some(CardKind::Follower),
            ..CardFilter::ANY
        };
        self.mutate_reserve_zone(
            db,
            seat,
            ReserveZone::Deck,
            filter,
            ReserveMutation::Buff { atk, life },
        );
    }
}
