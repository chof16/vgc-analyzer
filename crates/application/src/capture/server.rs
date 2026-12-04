use super::{
    http::{drain, write_reply},
    listener::bind,
    routes::handle,
    state::Shared,
};
use std::{sync::Arc, time::Duration};
use tokio::{
    io::BufReader,
    net::{TcpListener, TcpStream},
    sync::Semaphore,
    task::AbortHandle,
};

pub(super) const PORTS: [u16; 5] = [47615, 47616, 47617, 47618, 47619];
const MAX_CONNECTIONS: usize = 4;
const CONNECTION_DEADLINE: Duration = Duration::from_secs(30);
const ACCEPT_RETRY_DELAY: Duration = Duration::from_millis(50);

pub(super) struct Bound {
    pub(super) port: u16,
    pub(super) task: AbortHandle,
}

pub(super) async fn start(ports: &[u16], shared: Arc<Shared>) -> Option<Bound> {
    for requested in ports {
        let Ok(listener) = bind(*requested).await else {
            continue;
        };
        let Ok(address) = listener.local_addr() else {
            continue;
        };
        let port = address.port();
        let task = tokio::spawn(accept_loop(listener, shared, port)).abort_handle();
        return Some(Bound { port, task });
    }
    None
}

async fn accept_loop(listener: TcpListener, shared: Arc<Shared>, port: u16) {
    let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    loop {
        let Ok((stream, peer)) = listener.accept().await else {
            tokio::time::sleep(ACCEPT_RETRY_DELAY).await;
            continue;
        };
        if !peer.ip().is_loopback() {
            continue;
        }
        let Ok(slot) = slots.clone().try_acquire_owned() else {
            continue;
        };
        let shared = shared.clone();
        tokio::spawn(async move {
            let _slot = slot;
            let _ =
                tokio::time::timeout(CONNECTION_DEADLINE, serve_connection(stream, shared, port))
                    .await;
        });
    }
}

async fn serve_connection(stream: TcpStream, shared: Arc<Shared>, port: u16) {
    let (read, mut write) = stream.into_split();
    let mut reader = BufReader::new(read);
    if let Some(reply) = handle(&mut reader, &shared, port).await {
        let _ = write_reply(&mut write, &reply).await;
        drain(&mut reader).await;
    }
}

#[cfg(test)]
#[path = "server_tests.rs"]
mod tests;
