use super::*;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Accepts every connection, reads the request to the end of its headers as a real server
/// would, then writes `then` and holds the socket open. Answering before the request has
/// been read races the client: hyper refuses a response that arrives while it is still
/// sending (`UnexpectedMessage`), which is a fault in the fixture, not the bound under test.
async fn serve(then: &'static [u8]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut request = Vec::new();
            let mut chunk = [0u8; 1024];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                match socket.read(&mut chunk).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => request.extend_from_slice(&chunk[..n]),
                }
            }
            let _ = socket.write_all(then).await;
            held.push(socket);
        }
    });
    format!("http://{addr}/asset")
}

/// The bound the test may wait before calling the client hung. The idle bound is one second;
/// this is the slack for a loaded CI host, and still far below "forever".
const HUNG: Duration = Duration::from_secs(20);

#[tokio::test]
async fn a_server_that_never_answers_fails_the_request_within_the_idle_bound() {
    let url = serve(b"").await;
    let client = client("shall-silent-a", true, 0, 1).unwrap();
    let started = Instant::now();
    let outcome = tokio::time::timeout(HUNG, client.get(&url).send())
        .await
        .expect("a server that accepted and never answered held the request past the bound");
    let err = Error::from(outcome.expect_err("a silent server produced a response"));
    assert!(started.elapsed() < HUNG);
    assert!(
        err.to_string().contains("timed out"),
        "the error does not say the server went silent: {err}"
    );
}

#[tokio::test]
async fn a_body_that_stops_arriving_fails_within_the_idle_bound() {
    // The headers promise 1000 bytes and ten arrive: the transfer started, then went quiet.
    let url = serve(b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\n0123456789").await;
    let client = client("shall-silent-b", true, 0, 1).unwrap();
    let response = client.get(&url).send().await.expect("headers arrived");
    let outcome = tokio::time::timeout(HUNG, response.bytes())
        .await
        .expect("a body that went silent held the read past the bound");
    let err = Error::from(outcome.expect_err("a truncated, silent body read as complete"));
    assert!(err.to_string().contains("timed out"), "{err}");
}

#[test]
fn the_idle_bound_is_part_of_the_key() {
    let _bounded = client("shall-silent-c", false, 0, 1).unwrap();
    let _unbounded = client("shall-silent-c", false, 0, 0).unwrap();
    assert_eq!(mine("shall-silent-c"), 2);
}

#[test]
fn a_download_client_is_bounded_by_the_command_idle_setting() {
    // Nobody in this process has set the bound, so the download client carries the default.
    let _ = shall::core::download::client(true, "shall-silent-d").unwrap();
    let _ = client(
        "shall-silent-d",
        true,
        0,
        shall::core::executor::DEFAULT_COMMAND_IDLE_TIMEOUT_SECS,
    )
    .unwrap();
    assert_eq!(
        mine("shall-silent-d"),
        1,
        "the download client is not the one bounded by command_idle_timeout_secs"
    );
}
