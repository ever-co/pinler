// SPDX-License-Identifier: Apache-2.0
//! A request body has to keep coming. Without this somebody who sends one byte now and then holds a connection, and
//! everything the server keeps for its request, for as long as they like.

use std::pin::Pin;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use axum::BoxError;
use axum::body::Bytes;
use ever_pinler_http::BodyTooSlow;
use hyper::body::{Body, Frame, SizeHint};
use tokio::time::{Instant, Sleep};

/// How slowly a body may come: it has some time to begin with, and more for every byte that is there.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pace {
    /// The time without a byte.
    pub grace: Duration,
    /// So many bytes buy one second more.
    pub bytes_a_second: u32,
}

impl Pace {
    fn time_for(self, received: u64) -> Duration {
        let bought = received.saturating_mul(1000) / u64::from(self.bytes_a_second.max(1));
        self.grace.saturating_add(Duration::from_millis(bought))
    }
}

/// A body that ends with [`BodyTooSlow`] once it falls behind its pace. The time runs from the first moment somebody
/// waits for it, so a server that is busy with the head takes nothing away from the client.
pub(crate) struct Paced<B> {
    body: B,
    pace: Pace,
    received: u64,
    waiting: Option<Waiting>,
}

struct Waiting {
    since: Instant,
    alarm: Pin<Box<Sleep>>,
}

impl<B> Paced<B> {
    pub(crate) fn new(body: B, pace: Pace) -> Self {
        Self {
            body,
            pace,
            received: 0,
            waiting: None,
        }
    }

    /// Ready when the time for what has come is over.
    fn is_late(&mut self, context: &mut Context<'_>) -> Poll<()> {
        let time = self.pace.time_for(self.received);
        let waiting = self.waiting.get_or_insert_with(|| Waiting {
            since: Instant::now(),
            alarm: Box::pin(tokio::time::sleep(time)),
        });
        let end = waiting.since + time;
        if waiting.alarm.deadline() != end {
            waiting.alarm.as_mut().reset(end);
        }
        waiting.alarm.as_mut().poll(context)
    }
}

impl<B> Body for Paced<B>
where
    B: Body<Data = Bytes> + Unpin,
    B::Error: Into<BoxError>,
{
    type Data = Bytes;
    type Error = BoxError;

    fn poll_frame(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, BoxError>>> {
        let paced = self.get_mut();
        let Poll::Ready(frame) = Pin::new(&mut paced.body).poll_frame(context) else {
            ready!(paced.is_late(context));
            return Poll::Ready(Some(Err(BodyTooSlow.into())));
        };
        let Some(frame) = frame else {
            return Poll::Ready(None);
        };
        if let Some(data) = frame.as_ref().ok().and_then(Frame::data_ref) {
            let more = u64::try_from(data.len()).unwrap_or(u64::MAX);
            paced.received = paced.received.saturating_add(more);
        }
        Poll::Ready(Some(frame.map_err(Into::into)))
    }

    fn is_end_stream(&self) -> bool {
        self.body.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.body.size_hint()
    }
}

#[cfg(test)]
mod tests {
    use axum::body;
    use futures_util::stream;

    use super::*;

    const PACE: Pace = Pace {
        grace: Duration::from_secs(30),
        bytes_a_second: 10,
    };

    /// Reads `parts` parts of `bytes` bytes, each after `pause`, and says how much came and how long it took.
    async fn read(parts: usize, bytes: usize, pause: Duration) -> (Option<usize>, Duration) {
        let sent = stream::unfold(0, move |part| async move {
            if part == parts {
                return None;
            }
            tokio::time::sleep(pause).await;
            Some((Ok::<_, BoxError>(vec![b'a'; bytes]), part + 1))
        });
        let paced = Paced::new(body::Body::from_stream(Box::pin(sent)), PACE);
        let begun = Instant::now();
        let read = body::to_bytes(body::Body::new(paced), usize::MAX).await;
        let came = match read {
            Ok(bytes) => Some(bytes.len()),
            Err(error) => {
                assert!(ever_pinler_http::came_too_slowly(&error), "{error:?}");
                None
            }
        };
        (came, begun.elapsed())
    }

    #[tokio::test(start_paused = true)]
    async fn a_body_that_keeps_coming_may_take_longer_than_its_first_time() {
        let (came, took) = read(60, 10, Duration::from_secs(1)).await;
        assert_eq!(came, Some(600));
        assert_eq!(took.as_secs(), 60);
    }

    #[tokio::test(start_paused = true)]
    async fn a_body_that_trickles_in_ends_soon_after_its_first_time() {
        let (came, took) = read(1000, 1, Duration::from_secs(10)).await;
        assert_eq!(came, None);
        assert_eq!(took.as_secs(), 30, "three bytes bought {took:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_body_that_stops_half_way_is_given_up() {
        let (came, took) = read(1, 10, Duration::from_secs(3600)).await;
        assert_eq!(came, None);
        assert_eq!(took.as_secs(), 30);
    }
}
