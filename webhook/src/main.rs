use std::{env, io, net::SocketAddr};

use deletesense_webhook::{cluster, router};
use tokio::{net::TcpListener, sync::watch};

#[tokio::main(worker_threads = 2)]
async fn main() -> io::Result<()> {
    let address: SocketAddr = env::var("DELETESENSE_LISTEN")
        .unwrap_or_else(|_| "127.0.0.1:8443".into())
        .parse()
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
    if !address.ip().is_loopback() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the development HTTP listener must use loopback",
        ));
    }
    let receiver = match kube::Client::try_default().await {
        Ok(client) => cluster::watch(client),
        Err(_) => watch::channel(None).1,
    };
    axum::serve(TcpListener::bind(address).await?, router(receiver))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
}
