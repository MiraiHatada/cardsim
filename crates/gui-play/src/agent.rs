use cardsim_app::AgentOutcome;
use gpui_kit::prelude::*;

use super::view::PlayView;

impl PlayView {
    /// 相手の手番なら、別のスレッドでCPUに手を選ばせる。
    /// 選んだ手は `Match` が保持し、手と手の間が過ぎたらまとめ役が対局に入れる。
    ///
    /// 画面か自分のタブが後ろにいる間は考え始めない。人間が指す対局が、見ていない間に進むのを防ぐ。
    /// すでに始めた思考は中断せず、結果を保持して前に戻ってから適用する。
    pub(super) fn schedule_agent(&mut self, cx: &mut Context<Self>) {
        let Some(job) = self
            .game
            .as_mut()
            .zip(self.director.as_mut())
            .and_then(|(game, director)| director.start_agent(game))
        else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move { job.think() })
                .await;
            this.update(cx, |this, cx| {
                this.agent_moved(outcome, cx);
            })
            .ok();
        })
        .detach();
    }

    /// やめた対局の結果では、今の対局のログの位置も計測も動かさない。
    fn agent_moved(&mut self, outcome: AgentOutcome, cx: &mut Context<Self>) {
        if !self.game.as_ref().is_some_and(|game| game.owns(&outcome)) {
            return;
        }
        self.metrics
            .borrow_mut()
            .agent_ms
            .push(outcome.elapsed.as_secs_f64() * 1000.0);
        let moved = self.direct(cx, |director, game| {
            let before = game.session().len();
            director.receive_agent(game, outcome);
            game.session().len() != before
        });
        if moved == Some(true) {
            self.selection.clear();
        }
        self.changed(cx);
    }
}
