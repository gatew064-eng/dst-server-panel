//! The HTTPS listener is only enabled by an explicit --https flag. It shares
//! the local API and authorization rules, but has its own authority and origin.
use super::{guarded, shutdown, Any, Server};
use axum::{
    extract::{Request, State},
    middleware::{self, Next},
    response::Response,
    Router,
};
use hyper::server::conn::http1;
use hyper_util::{
    rt::{TokioIo, TokioTimer},
    service::TowerToHyperService,
};
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::{
    net::TcpListener,
    task::JoinSet,
    time::{sleep, timeout},
};
use tokio_rustls::{
    rustls::{
        pki_types::{pem::PemObject, CertificateDer, PrivateKeyDer},
        ServerConfig,
    },
    TlsAcceptor,
};

pub(super) struct Config {
    host: String,
    cert: PathBuf,
    key: PathBuf,
    acceptor: TlsAcceptor,
}
impl Config {
    pub(super) fn new(host: String, cert: PathBuf, key: PathBuf) -> Any<Self> {
        let host = host.to_ascii_lowercase();
        if host.len() > 253
            || host.split('.').any(|label| {
                label.is_empty()
                    || label.len() > 63
                    || label.starts_with('-')
                    || label.ends_with('-')
                    || !label
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            })
        {
            return Err("HTTPS 需要 IPv4 地址或域名，不带协议、路径或端口".into());
        }
        let acceptor = Self::load(&cert, &key)?;
        Ok(Self {
            host,
            cert,
            key,
            acceptor,
        })
    }
    fn load(cert: &std::path::Path, key: &std::path::Path) -> Any<TlsAcceptor> {
        let chain = CertificateDer::pem_file_iter(cert)?.collect::<Result<Vec<_>, _>>()?;
        let key = PrivateKeyDer::from_pem_file(key)?;
        let mut cfg = ServerConfig::builder_with_provider(Arc::new(
            tokio_rustls::rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(chain, key)?;
        cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
        Ok(TlsAcceptor::from(Arc::new(cfg)))
    }
}
async fn protect(
    State((authority, server)): State<(Arc<str>, Arc<Server>)>,
    req: Request,
    next: Next,
) -> Response {
    guarded(req, next, Some((&authority, &server))).await
}
pub(super) async fn serve(
    listener: TcpListener,
    app: Router,
    mut tls: Config,
    server: Arc<Server>,
) -> Any<()> {
    let authority: Arc<str> = format!("{}:{}", tls.host, listener.local_addr()?.port()).into();
    println!("营火 · HTTPS https://{authority}/");
    let app = app.layer(middleware::from_fn_with_state(
        (authority, server.clone()),
        protect,
    ));
    // The root-owned deployment hook publishes a verified pair, then signals
    // the main process only. Open connections and game children keep running.
    let mut reload = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::hangup())?;
    let mut connections = JoinSet::new();
    let quit = shutdown(server);
    tokio::pin!(quit);
    // Limit slow handshakes and idle sockets on a small host. Never do a TLS
    // handshake in the accept loop, so a single client cannot stall the UI.
    loop {
        tokio::select! {
            biased;
            _=&mut quit => break,
            Some(())=reload.recv() => {
                match Config::load(&tls.cert,&tls.key) {
                    Ok(updated)=>{ tls.acceptor=updated; println!("营火 · 已重新加载 HTTPS 证书"); }
                    Err(e)=>eprintln!("营火 · 证书更新失败，继续使用当前证书 · {e}"),
                }
            },
            Some(_)=connections.join_next(), if !connections.is_empty() => {},
            accepted=listener.accept(), if connections.len()<48 => {
                let Ok((stream,_))=accepted else { sleep(Duration::from_millis(150)).await; continue };
                let acceptor=tls.acceptor.clone();
                let service=TowerToHyperService::new(app.clone());
                connections.spawn(async move {
                    let Ok(Ok(socket))=timeout(Duration::from_secs(7),acceptor.accept(stream)).await else {return};
                    let mut builder=http1::Builder::new();
                    builder.timer(TokioTimer::new()).header_read_timeout(Duration::from_secs(15)).max_headers(80).max_buf_size(65536);
                    let connection=builder.serve_connection(TokioIo::new(socket),service);
                    let _=timeout(Duration::from_secs(180),connection).await;
                });
            }
        }
    }
    drop(listener);
    // Let /api/exit write its reply. The shared shutdown flag blocks new writes.
    let _ = timeout(Duration::from_secs(2), async {
        while connections.join_next().await.is_some() {}
    })
    .await;
    connections.shutdown().await;
    Ok(())
}
