//! Closing idle tables.

use super::{lock, render_events, Engine, Post};
use crate::bot::outbox::OutMsg;
use crate::game::Table;

impl Engine {
    /// Close tables untouched for [`super::EngineConfig::idle`].
    pub async fn sweep(&self) -> usize {
        let posts: Vec<Post> = {
            let mut tables = lock(&self.tables);
            tables
                .sweep(self.config.idle)
                .into_iter()
                .flat_map(|(channel, table)| match table {
                    Table::Game(mut g) => {
                        let events = g.end();
                        let mut p = vec![Post::Send {
                            channel,
                            msg: OutMsg::text("This Headcase game went quiet, so I've closed it."),
                        }];
                        p.extend(render_events(&g, channel, &events));
                        p
                    }
                    Table::Lobby(l) => l
                        .message
                        .map(|m| Post::Edit {
                            channel,
                            message: m,
                            msg: OutMsg::text("This Headcase table closed: nobody started it."),
                        })
                        .into_iter()
                        .collect(),
                })
                .collect()
        };
        let n = posts.len();
        self.perform(posts).await;
        n
    }
}
