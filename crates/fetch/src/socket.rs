// SPDX-License-Identifier: Apache-2.0
//! A socket that closes at its deadline, also when whoever opened it forgot about it.

use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::task::{Context, Poll};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::OwnedSemaphorePermit;
use tokio::task::AbortHandle;
use tokio::time::{Instant, sleep_until};

/// What ends with a connection.
struct Held<T> {
    wire: T,
    /// Its place among the connections of its workspace.
    place: Option<OwnedSemaphorePermit>,
}

/// None once the time is over.
type Shared<T> = Mutex<Option<Held<T>>>;

/// The socket of one connection. Nothing is left of it once its time is over or its owner dropped it.
pub(crate) struct Socket<T> {
    held: Arc<Shared<T>>,
    timer: AbortHandle,
}

impl<T: Send + 'static> Socket<T> {
    pub(crate) fn new(wire: T, place: Option<OwnedSemaphorePermit>, deadline: Instant) -> Self {
        let held = Arc::new(Mutex::new(Some(Held { wire, place })));
        let timer = tokio::spawn(close_at(deadline, Arc::downgrade(&held)));
        Self {
            held,
            timer: timer.abort_handle(),
        }
    }
}

impl<T> Socket<T> {
    /// Takes the socket out with its place, to go on with it in another form. None once its time is over.
    pub(crate) fn take_out(&self) -> Option<(T, Option<OwnedSemaphorePermit>)> {
        let held = lock(&self.held).take()?;
        Some((held.wire, held.place))
    }
}

impl<T: Unpin> Socket<T> {
    /// Nobody holds the lock over a wait, so the timer can always close the socket.
    fn act<R>(&self, act: impl FnOnce(Pin<&mut T>) -> Poll<io::Result<R>>) -> Poll<io::Result<R>> {
        let mut held = lock(&self.held);
        let Some(held) = held.as_mut() else {
            let over = "it was open as long as it may";
            return Poll::Ready(Err(io::Error::new(io::ErrorKind::TimedOut, over)));
        };
        act(Pin::new(&mut held.wire))
    }
}

impl<T: AsyncRead + Unpin> AsyncRead for Socket<T> {
    fn poll_read(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        self.act(|wire| wire.poll_read(context, buffer))
    }
}

impl<T: AsyncWrite + Unpin> AsyncWrite for Socket<T> {
    fn poll_write(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.act(|wire| wire.poll_write(context, bytes))
    }

    fn poll_flush(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.act(|wire| wire.poll_flush(context))
    }

    fn poll_shutdown(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.act(|wire| wire.poll_shutdown(context))
    }
}

impl<T> Drop for Socket<T> {
    fn drop(&mut self) {
        self.timer.abort();
    }
}

fn lock<T>(held: &Shared<T>) -> MutexGuard<'_, Option<Held<T>>> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The timer keeps nothing open by itself: it only knows where the socket is as long as somebody has it.
async fn close_at<T>(deadline: Instant, held: Weak<Shared<T>>) {
    sleep_until(deadline).await;
    if let Some(held) = held.upgrade() {
        let ended = lock(&held).take();
        drop(ended);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _, DuplexStream, duplex};
    use tokio::sync::Semaphore;

    use super::*;

    /// A connection of a minute, and the other end of it.
    async fn opened(places: &Arc<Semaphore>) -> (Socket<DuplexStream>, DuplexStream) {
        let place = Arc::clone(places).acquire_owned().await.ok();
        let (wire, other) = duplex(64);
        let deadline = Instant::now() + Duration::from_mins(1);
        (Socket::new(wire, place, deadline), other)
    }

    #[tokio::test(start_paused = true)]
    async fn a_socket_nobody_uses_ends_at_its_deadline() {
        let places = Arc::new(Semaphore::new(2));
        let (mut forgotten, mut other) = opened(&places).await;
        let (taken, _beside) = opened(&places).await;
        forgotten.write_all(b"HI").await.expect("it is open");
        assert_eq!(other.read_u16().await.expect("two bytes"), 0x4849);
        assert_eq!(places.available_permits(), 0);

        let out = taken.take_out();
        assert!(out.is_some_and(|(_, place)| place.is_some()));
        assert_eq!(places.available_permits(), 1, "whoever took it dropped it");

        let ended = other.read(&mut [0; 8]).await;
        assert_eq!(ended.expect("an end"), 0, "the other side sees the end");
        assert_eq!(places.available_permits(), 2);
        let late = forgotten.write_all(b"LATE").await.expect_err("it is over");
        assert_eq!(late.kind(), io::ErrorKind::TimedOut);
        let late = forgotten.read_u8().await.expect_err("it is over");
        assert_eq!(late.kind(), io::ErrorKind::TimedOut);
        assert!(forgotten.take_out().is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn a_socket_that_is_dropped_gives_its_place_back_at_once() {
        let places = Arc::new(Semaphore::new(1));
        let (socket, _other) = opened(&places).await;
        assert_eq!(places.available_permits(), 0);
        drop(socket);
        assert_eq!(places.available_permits(), 1);
    }
}
