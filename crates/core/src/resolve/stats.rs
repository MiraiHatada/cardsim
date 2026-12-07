//! 進化・ステータスの変化・手札のコストを扱う。

use super::{
    CardDb, CardFilter, CardId, CardKind, Ctx, Evolution, EvolveKind, FaithGain, Game, InstanceId,
    ReserveMutation, ReserveZone, Seat, Trigger, ViewEvent,
};

impl Game {
    pub(super) fn evolve_by_effect(&mut self, db: &CardDb, id: InstanceId, kind: EvolveKind) {
        let Some((seat, i)) = self.find_unit(id) else {
            return;
        };
        let u = &self.player(seat).board[i];
        if !u.is_follower() || u.evolution != Evolution::None {
            return;
        }
        let card = u.card;
        let super_evolve = kind.is_super();
        self.apply_evolution(db, id, super_evolve);
        self.after_evolution(db, seat, id, card, super_evolve);
    }

    /// 進化した後の段。効果による進化と、進化の行動の両方が通る。進化の能力が先に働く [rule:evolve.ally-evolved-order]。
    pub(super) fn after_evolution(
        &mut self,
        db: &CardDb,
        seat: Seat,
        id: InstanceId,
        card: CardId,
        super_evolve: bool,
    ) {
        self.queue_triggers(db, seat, id, card, Trigger::AnyEvolution, super_evolve);
        self.queue_stat_raised(db, id);
        // 手札で働く能力 → 信仰 → 場のカード（とクレスト）の順に積む [rule:evolve.ally-evolved-order]。
        // クレストは場のカードと同じ段で、場のカードより先 [rule:evolve.ally-evolved-crest]。
        self.queue_hand_evolve_triggers(db, seat, id, super_evolve);
        // 信仰の段：信仰値の+1、次に信仰が得た能力（(card:10614120)）。
        // 手札の後、場のカードの前 [rule:evolve.ally-evolved-order] [rule:faith.evolve-step]。
        self.queue_faith_gain(db, seat, FaithGain::AllyEvolved);
        self.queue_faith_triggers(db, seat, Trigger::AllyFollowerEvolved, Some(id));
        // 持ち主のフォロワーが進化した場合（(card:10613110)）：場のカードは最後に積む [rule:evolve.ally-evolved-order]。
        self.queue_watchers(db, seat, Trigger::AllyFollowerEvolved, Some(id));
        // 持ち主のほかのフォロワーの超進化（(card:10252110)）：進化したフォロワー自身では働かない。
        if super_evolve {
            self.queue_watchers_except(
                db,
                seat,
                Trigger::OtherAllyFollowerSuperEvolved,
                Some(id),
                id,
            );
        }
    }

    /// 場のユニットへの+攻撃力／+体力。
    /// 手札・デッキのカードへの同じ変化は [`Game::mutate_reserve`] を通す（記録の当て先をまとめて1つの `Mutate` にするため）。
    ///
    /// 控えの札が変化を受けるのはフォロワーのときだけ。
    /// 攻撃力はフォロワーだけ、体力はフォロワーとリーダーだけが持つ値なので [rule:stats.what-has-stats]、手札やデッキのスペル・アミュレットを名指す変化は何もしない。
    /// 【アクセラレート】・【結晶】を持つカードは手札ではフォロワー（ほかの形は別の記録）なので、変化を受ける。
    pub(super) fn buff(&mut self, db: &CardDb, id: InstanceId, atk: i32, life: i32) {
        if let Some((seat, i)) = self.find_unit(id) {
            let u = &mut self.player_mut(seat).board[i];
            u.atk += atk;
            u.life += life;
            u.max_life += life;
            if atk > 0 || life > 0 {
                self.queue_stat_raised(db, id);
            }
            self.record(|| ViewEvent::StatsChanged { unit: id });
            // 相手のフォロワーの体力に-Xを加えたとき（(card:10314110)）。下げられた側の相手のクレスト・場のカードが働く。
            // 体力だけ（攻撃力の-Xでは働かない）。ダメージによる体力の減少は含まない（別の出来事） [rule:stat-down.life-only]。
            if life < 0 {
                self.queue_enemy_life_lowered(db, id);
            }
        }
    }

    /// 「それは攻撃力/体力がnになる」（(card:10113110)、(card:10364110)）。
    /// 値をその値にする。+/-の変化ではないので「+された」「-された」のトリガーは働かない [rule:stat-up.set-not-plus]。
    /// 体力は今の体力と最大値の両方をnにする [rule:stats.set-life]。
    /// 書き込むのは場のユニットだけ。手札・デッキのカードには書き込まない（スペル・アミュレットはそもそも攻撃力・体力を持たない）。
    pub(super) fn set_stats(&mut self, id: InstanceId, atk: Option<i32>, life: Option<i32>) {
        let Some((seat, i)) = self.find_unit(id) else {
            return;
        };
        let u = &mut self.player_mut(seat).board[i];
        if let Some(atk) = atk {
            u.atk = atk;
        }
        if let Some(life) = life {
            u.max_life = life;
            u.life = life;
        }
        self.record(|| ViewEvent::StatsChanged { unit: id });
    }

    /// 手札・デッキのカードのコストを変える操作を、1つの `Mutate` として積む。
    /// デッキにあるカード（この能力の前の段がデッキに戻したもの）も探すので、「デッキに戻したカードでもコストが下がる」が働く [rule:spellboost.queued]。
    /// 内部のコストは負でもよい。表示と支払いでは0に丸めるが、後の加算は負の値から始まる [rule:cost.negative]。
    /// 後の変化が勝つ。`SetCost` は「ターン終了まで」の変化も終わらせ、`AddCost` はその上に重なる [rule:cost.temp-expiry]。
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
