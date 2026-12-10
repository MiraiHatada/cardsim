use std::time::Instant;

use cardsim_app::{AgentOutcome, Match};
use gpui_kit::prelude::*;

use super::view::{PlayView, SelectionState};

impl PlayView {
    /// 相手の手番なら、別のスレッドでCPUに手を選ばせる。
    /// 計算開始から少なくとも `config.delay` が経過してから適用し、1手ごとの変化を目で追えるようにする。
    ///
    /// 画面か自分のタブが後ろにいる間は考え始めない。人間が指す対局が、見ていない間に進むのを防ぐ。
    /// 考えている途中の手は、そのまま終わらせて適用する。
    pub(super) fn schedule_agent(&mut self, cx: &mut Context<Self>) {
        if !self.in_front(cx) {
            return;
        }
        let Some(job) = self.game.as_mut().and_then(Match::start_agent) else {
            return;
        };
        let delay = self.config.delay;
        cx.spawn(async move |this, cx| {
            let started = Instant::now();
            let outcome = cx
                .background_executor()
                .spawn(async move { job.think() })
                .await;
            if let Some(rest) = delay.checked_sub(started.elapsed()) {
                cx.background_executor().timer(rest).await;
            }
            this.update(cx, |this, cx| {
                this.agent_moved(outcome, cx);
            })
            .ok();
        })
        .detach();
    }

    /// やめた対局の結果では、今の対局のログの位置も計測も動かさない。
    fn agent_moved(&mut self, outcome: AgentOutcome, cx: &mut Context<Self>) {
        let Some(game) = self.game.as_mut().filter(|game| game.owns(&outcome)) else {
            return;
        };
        self.metrics
            .borrow_mut()
            .agent_ms
            .push(outcome.elapsed.as_secs_f64() * 1000.0);
        if game.finish_agent(outcome) {
            self.selection = SelectionState::default();
        }
        self.changed(cx);
    }
}
