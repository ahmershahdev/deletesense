use std::{env, ffi::OsString, io, net::SocketAddr, path::PathBuf, time::Duration};

use axum::Router;
use axum_server::tls_rustls::RustlsConfig;
use deletesense_webhook::{cluster, router};
use tokio::{net::TcpListener, signal, sync::watch, time};

#[tokio::main(worker_threads = 2)]
async fn main() -> io::Result<()> {
    let address: SocketAddr = env::var("DELETESENSE_LISTEN")
        .unwrap_or_else(|_| "127.0.0.1:8443".into())
        .parse()
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
    let tls = tls_paths(
        address,
        env::var_os("DELETESENSE_TLS_CERT"),
        env::var_os("DELETESENSE_TLS_KEY"),
    )?;
    let client = kube::Client::try_default().await.ok();
    let receiver = client
        .clone()
        .map_or_else(|| watch::channel(None).1, cluster::watch);
    let app = router(receiver, client);
    if let Some((cert, key)) = tls {
        serve_tls(address, app, cert, key).await
    } else {
        axum::serve(TcpListener::bind(address).await?, app)
            .with_graceful_shutdown(shutdown())
            .await
    }
}

fn tls_paths(
    address: SocketAddr,
    cert: Option<OsString>,
    key: Option<OsString>,
) -> io::Result<Option<(PathBuf, PathBuf)>> {
    match (cert, key) {
        (Some(cert), Some(key)) if !cert.is_empty() && !key.is_empty() => {
            Ok(Some((cert.into(), key.into())))
        }
        (None, None) if address.ip().is_loopback() => Ok(None),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "set DELETESENSE_TLS_CERT and DELETESENSE_TLS_KEY for HTTPS",
        )),
    }
}

async fn serve_tls(
    address: SocketAddr,
    app: Router,
    cert: PathBuf,
    key: PathBuf,
) -> io::Result<()> {
    let tls = RustlsConfig::from_pem_file(&cert, &key).await?;
    let reload = tls.clone();
    let refresh = tokio::spawn(async move {
        let mut interval = time::interval(Duration::from_secs(30));
        interval.set_missed_tick_behavior(time::MissedTickBehavior::Skip);
        interval.tick().await;
        loop {
            interval.tick().await;
            if reload.reload_from_pem_file(&cert, &key).await.is_err() {
                eprintln!(
                    "DeleteSense could not reload the serving certificate. Retaining the previous TLS configuration."
                );
            }
        }
    });
    let handle = axum_server::Handle::new();
    let server = axum_server::bind_rustls(address, tls)
        .handle(handle.clone())
        .serve(app.into_make_service());
    tokio::pin!(server);
    let result = tokio::select! {
        result = &mut server => result,
        () = shutdown() => {
            handle.graceful_shutdown(Some(Duration::from_secs(5)));
            server.await
        }
    };
    refresh.abort();
    result
}

async fn shutdown() {
    #[cfg(unix)]
    if let Ok(mut terminate) = signal::unix::signal(signal::unix::SignalKind::terminate()) {
        tokio::select! {
            _ = signal::ctrl_c() => {},
            _ = terminate.recv() => {},
        }
        return;
    }
    let _ = signal::ctrl_c().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_loopback_requires_a_complete_certificate_configuration() {
        let local = SocketAddr::from(([127, 0, 0, 1], 8443));
        let exposed = SocketAddr::from(([0, 0, 0, 0], 8443));
        assert!(tls_paths(local, None, None).unwrap().is_none());
        assert!(tls_paths(exposed, None, None).is_err());
        assert!(tls_paths(local, Some("tls.crt".into()), None).is_err());
        assert!(
            tls_paths(exposed, Some("tls.crt".into()), Some("tls.key".into()))
                .unwrap()
                .is_some()
        );
    }
}
