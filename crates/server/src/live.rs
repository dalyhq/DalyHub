//! Живые обновления сайта: сервер говорит, что изменилось, страница перечитывает нужное.

use std::convert::Infallible;

use axum::{
    extract::State,
    response::{Sse, sse::Event},
};
use futures_util::{Stream, StreamExt};
use serde::Serialize;
use tokio::sync::broadcast;
use tokio_stream::wrappers::{BroadcastStream, errors::BroadcastStreamRecvError};
use uuid::Uuid;

use crate::{auth::Me, state::AppState};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    Home,
    Friends,
    Notifications,
    Me,
    Agent,
    Services,
    People,
}
impl What {
    fn name(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Friends => "friends",
            Self::Notifications => "notifications",
            Self::Me => "me",
            Self::Agent => "agent",
            Self::Services => "services",
            Self::People => "people",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum To {
    All,
    Admins,
    One(Uuid),
}

pub struct Live(broadcast::Sender<(To, What)>);
impl Default for Live {
    fn default() -> Self {
        Self(broadcast::channel(512).0)
    }
}
impl Live {
    pub fn send(&self, to: To, what: What) {
        // Никто не смотрит — и сообщать некому
        let _ = self.0.send((to, what));
    }
    pub fn one(&self, id: Uuid, what: What) {
        self.send(To::One(id), what);
    }
}

/// `event: home` и так далее. Отставший читатель получает `event: all`: перечитать всё.
pub async fn stream(State(st): State<AppState>, me: Me) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let (id, admin) = (me.user.id, me.user.admin());
    let events = BroadcastStream::new(st.live.0.subscribe()).filter_map(move |event| {
        let name = match event {
            Ok((To::All, what)) => what.name(),
            Ok((To::Admins, what)) if admin => what.name(),
            Ok((To::One(who), what)) if who == id => what.name(),
            Ok(_) => return std::future::ready(None),
            Err(BroadcastStreamRecvError::Lagged(_)) => "all",
        };
        std::future::ready(Some(Ok(Event::default().event(name).data("1"))))
    });
    Sse::new(events).keep_alive(axum::response::sse::KeepAlive::default())
}
