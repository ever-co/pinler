// SPDX-License-Identifier: Apache-2.0
//! Accepts connections and answers what comes over them.

use std::io::ErrorKind;
use std::net::SocketAddr;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::{ConnectInfo, Request};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::service::TowerToHyperService;
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use tower::ServiceExt as _;

use crate::pace::{Pace, Paced};

/// How long a client has for the head of a request. A connection on which no further request comes ends then too.
/// Without it somebody who opens many connections and says nothing keeps everybody else out.
const HEAD_WITHIN: Duration = Duration::from_secs(60);

/// How slowly the body of a request may come. A body of 2 MB, the longest one, has a little over four minutes this way,
/// which a bad mobile connection needs, and one that comes byte by byte has half a minute.
const PACE: Pace = Pace {
    grace: Duration::from_secs(30),
    bytes_a_second: 10_000,
};

/// How slowly a client may send.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Patience {
    /// How long the head of a request may take.
    pub head: Duration,
    /// How slowly its body may come.
    pub body: Pace,
}

/// The patience of a server that runs.
pub(crate) const PATIENCE: Patience = Patience {
    head: HEAD_WITHIN,
    body: PACE,
};

/// How long to wait when the system has no connection left to give.
const AFTER_A_REFUSAL: Duration = Duration::from_secs(1);

/// Answers until it is told to stop, and then finishes what has begun. Dropped before that, it breaks everything off.
pub(crate) async fn serve(
    listener: TcpListener,
    router: Router,
    stopping: CancellationToken,
    patience: Patience,
) {
    let mut connections = JoinSet::new();
    loop {
        let accepted = tokio::select! {
            () = stopping.cancelled() => break,
            Some(_) = connections.join_next() => continue,
            accepted = listener.accept() => accepted,
        };
        match accepted {
            Ok((stream, from)) => {
                let stopping = stopping.clone();
                connections.spawn(answer(stream, from, router.clone(), stopping, patience));
            }
            Err(error) if is_of_the_client(error.kind()) => {}
            Err(error) => {
                tracing::error!(%error, "no connection can be accepted");
                tokio::time::sleep(AFTER_A_REFUSAL).await;
            }
        }
    }
    drop(listener);
    while connections.join_next().await.is_some() {}
}

/// The client went away before it was its turn.
fn is_of_the_client(error: ErrorKind) -> bool {
    matches!(
        error,
        ErrorKind::ConnectionAborted | ErrorKind::ConnectionRefused | ErrorKind::ConnectionReset
    )
}

async fn answer(
    stream: TcpStream,
    from: SocketAddr,
    router: Router,
    stopping: CancellationToken,
    patience: Patience,
) {
    // An answer is written in one go, so waiting to fill a packet only makes it late.
    let _ = stream.set_nodelay(true);
    let router = router.map_request(move |request: Request<Incoming>| {
        let paced = |body| Body::new(Paced::new(body, patience.body));
        let mut request = request.map(paced);
        request.extensions_mut().insert(ConnectInfo(from));
        request
    });
    let connection = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(patience.head)
        .serve_connection(TokioIo::new(stream), TowerToHyperService::new(router))
        .with_upgrades();
    let mut connection = std::pin::pin!(connection);
    let ended = tokio::select! {
        ended = connection.as_mut() => ended,
        () = stopping.cancelled() => {
            connection.as_mut().graceful_shutdown();
            connection.await
        }
    };
    if let Err(error) = ended {
        tracing::debug!(%error, "a connection broke off");
    }
}

#[cfg(test)]
mod tests {
    use axum::routing::{get, post};
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    use super::*;

    const SHORT: Duration = Duration::from_millis(300);

    /// As patient with a body as with a head, and a byte buys a thousandth of a second.
    const HURRIED: Patience = Patience {
        head: SHORT,
        body: Pace {
            grace: SHORT,
            bytes_a_second: 1_000,
        },
    };

    async fn connect(patience: Patience) -> (TcpStream, CancellationToken) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let address = listener.local_addr().expect("an address");
        let from = |ConnectInfo(from): ConnectInfo<SocketAddr>| async move { from.to_string() };
        let router = Router::new()
            .route("/", get(from))
            .route("/length", post(async |body: String| body.len().to_string()));
        let stopping = CancellationToken::new();
        tokio::spawn(serve(listener, router, stopping.clone(), patience));
        let stream = TcpStream::connect(address).await.expect("a connection");
        (stream, stopping)
    }

    /// What comes until the server ends the connection.
    async fn rest(stream: &mut TcpStream) -> String {
        let mut text = Vec::new();
        let read = tokio::time::timeout(SHORT * 20, stream.read_to_end(&mut text));
        let _ = read.await.expect("the server ends the connection");
        String::from_utf8(text).expect("a text")
    }

    #[tokio::test]
    async fn a_client_that_does_not_finish_the_head_is_let_go() {
        let (mut stream, _stopping) = connect(HURRIED).await;
        stream
            .write_all(b"GET / HTTP/1.1\r\nhost: a")
            .await
            .expect("half a head");
        assert!(!rest(&mut stream).await.contains("200 OK"));
    }

    #[tokio::test]
    async fn a_connection_on_which_nothing_more_comes_ends() {
        let (mut stream, _stopping) = connect(HURRIED).await;
        stream
            .write_all(b"GET / HTTP/1.1\r\nhost: a\r\n\r\n")
            .await
            .expect("a request");
        assert!(rest(&mut stream).await.starts_with("HTTP/1.1 200 OK"));
    }

    #[tokio::test]
    async fn a_body_may_take_longer_than_the_head() {
        let slow_body = Patience {
            head: SHORT,
            body: PACE,
        };
        let (mut stream, _stopping) = connect(slow_body).await;
        let head =
            b"POST /length HTTP/1.1\r\nhost: a\r\nconnection: close\r\ncontent-length: 4\r\n\r\nab";
        stream.write_all(head).await.expect("the head");
        tokio::time::sleep(SHORT * 2).await;
        stream.write_all(b"cd").await.expect("the rest");
        let answer = rest(&mut stream).await;
        assert!(
            answer.starts_with("HTTP/1.1 200 OK") && answer.ends_with("\r\n\r\n4"),
            "{answer}"
        );
    }

    #[tokio::test]
    async fn a_body_that_trickles_in_is_not_waited_for() {
        let (stream, _stopping) = connect(HURRIED).await;
        let (mut answers, mut sends) = stream.into_split();
        let head = b"POST /length HTTP/1.1\r\nhost: a\r\ncontent-length: 1000\r\n\r\n";
        sends.write_all(head).await.expect("the head");
        let trickle = tokio::spawn(async move {
            while sends.write_all(b"a").await.is_ok() {
                tokio::time::sleep(SHORT / 10).await;
            }
        });
        let mut text = Vec::new();
        let read = tokio::time::timeout(SHORT * 20, answers.read_to_end(&mut text));
        let _ = read.await.expect("the server ends the connection");
        let answer = String::from_utf8(text).expect("a text");
        assert!(!answer.contains("200 OK"), "{answer}");
        trickle.abort();
    }

    #[tokio::test]
    async fn a_body_nobody_reads_holds_no_connection() {
        let (mut stream, _stopping) = connect(PATIENCE).await;
        let head = b"GET / HTTP/1.1\r\nhost: a\r\ncontent-length: 1000\r\n\r\nab";
        stream.write_all(head).await.expect("the head");
        assert!(rest(&mut stream).await.starts_with("HTTP/1.1 200 OK"));
    }

    #[tokio::test]
    async fn a_stop_ends_a_connection_that_waits_and_the_caller_is_known() {
        let (mut stream, stopping) = connect(PATIENCE).await;
        let here = stream.local_addr().expect("an address").to_string();
        stream
            .write_all(b"GET / HTTP/1.1\r\nhost: a\r\n\r\n")
            .await
            .expect("a request");
        let mut first = [0; 12];
        stream.read_exact(&mut first).await.expect("an answer");
        assert_eq!(&first, b"HTTP/1.1 200");
        stopping.cancel();
        assert!(rest(&mut stream).await.ends_with(&here));
    }
}
