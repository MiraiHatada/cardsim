use std::time::Instant;

use cardsim_app::{Opponent, Session};
use gpui_kit::prelude::*;

use super::view::{PlayView, SelectionState};

impl PlayView {
    /// 相手の手番なら、別のスレッドでCPUに手を選ばせる。
    /// 計算開始から少なくとも `config.delay` が経過してから適用し、1手ごとの変化を目で追えるようにする。
    pub(super) fn schedule_agent(&mut self, cx: &mut Context<Self>) {
        if self.thinking {
            return;
        }
        let Some(turn) = self.session.as_ref().and_then(Session::agent_turn) else {
            return;
        };
        let Some(mut opponent) = self.opponent.take() else {
            return;
        };
        self.thinking = true;
        let generation = self.generation;
        let delay = self.config.delay;
        let cards = self.cards.clone();
        cx.spawn(async move |this, cx| {
            let started = Instant::now();
            let think = cx.background_executor().spawn(async move {
                let agent_move = opponent.think(&cards, &turn);
                (opponent, agent_move)
            });
            let (opponent, agent_move) = think.await;
            if let Some(rest) = delay.checked_sub(started.elapsed()) {
                cx.background_executor().timer(rest).await;
            }
            this.update(cx, |this, cx| {
                this.agent_moved(generation, opponent, agent_move, cx);
            })
            .ok();
        })
        .detach();
    }

    fn agent_moved(
        &mut self,
        generation: u64,
        opponent: Opponent,
        agent_move: cardsim_app::AgentMove,
        cx: &mut Context<Self>,
    ) {
        if generation != self.generation {
            return;
        }
        self.thinking = false;
        self.opponent = Some(opponent);
        self.metrics
            .borrow_mut()
            .agent_ms
            .push(agent_move.elapsed.as_secs_f64() * 1000.0);
        if let Some(session) = self.session.as_mut()
            && session.apply_agent_move(&self.cards, agent_move)
        {
            self.selection = SelectionState::default();
        }
        self.changed(cx);
    }
}

/// 対局の `seed` から相手のCPU用の `seed` を生成する。
pub(super) const AGENT_SEED_SALT: u64 = 0x5EED_A6E7;
