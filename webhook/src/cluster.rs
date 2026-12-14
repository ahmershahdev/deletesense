use std::{collections::BTreeMap, fmt::Debug, sync::Arc, time::Duration};

use deletesense_engine::{Kind, access, network, storage, workload};
use futures_util::StreamExt;
use kube::{
    Api, Client, Resource,
    runtime::{
        WatchStreamExt,
        watcher::{self, Event},
    },
};
use serde::de::DeserializeOwned;
use tokio::{
    sync::{mpsc, watch},
    time::{self, MissedTickBehavior},
};

use crate::{GraphReader, Snapshot};

mod gateway_watch;
mod selectors;

use selectors::{Projection, block_namespaces, build_graph};

type ObjectKey = (String, String);

enum Change {
    Begin,
    Load(ObjectKey, Projection),
    Finish,
    Apply(ObjectKey, Projection),
    Remove(ObjectKey),
    Unavailable,
}

#[derive(Default)]
struct Source {
    active: BTreeMap<ObjectKey, Projection>,
    staging: Option<BTreeMap<ObjectKey, Projection>>,
    ready: bool,
    initialized: bool,
}

impl Source {
    fn update(&mut self, change: Change) {
        match change {
            Change::Begin => self.staging = Some(BTreeMap::new()),
            Change::Load(key, links) => {
                self.staging
                    .get_or_insert_with(BTreeMap::new)
                    .insert(key, links);
            }
            Change::Finish => {
                self.active = self.staging.take().unwrap_or_default();
                self.ready = true;
                self.initialized = true;
            }
            Change::Apply(key, links) => {
                self.active.insert(key, links);
                self.ready = self.initialized;
            }
            Change::Remove(key) => {
                self.active.remove(&key);
                self.ready = self.initialized;
            }
            Change::Unavailable => self.ready = false,
        }
    }

    fn synchronized(&self) -> bool {
        self.ready && self.staging.is_none()
    }
}

pub fn watch(client: Client) -> GraphReader {
    let (publisher, reader) = watch::channel(None);
    tokio::spawn(start(client, publisher));
    reader
}

async fn start(client: Client, publisher: watch::Sender<Option<Arc<Snapshot>>>) {
    let kinds = [
        Kind::Pod,
        Kind::Deployment,
        Kind::StatefulSet,
        Kind::DaemonSet,
        Kind::Job,
        Kind::CronJob,
        Kind::ServiceAccount,
        Kind::RoleBinding,
        Kind::ClusterRoleBinding,
        Kind::PersistentVolume,
        Kind::PersistentVolumeClaim,
        Kind::Ingress,
        Kind::Service,
        Kind::Namespace,
        Kind::NetworkPolicy,
    ];
    let mut sources: BTreeMap<_, _> = kinds
        .into_iter()
        .map(|kind| (kind, Source::default()))
        .collect();
    let (updates, read_updates) = mpsc::channel(256);
    let (resources, discovery_complete) = gateway_watch::discover(&client).await;
    for (kind, resource) in resources {
        sources.insert(kind.clone(), Source::default());
        let projection_kind = kind.clone();
        subscribe(
            Api::all_with(client.clone(), &resource),
            &updates,
            kind,
            move |object| gateway_watch::projection(&projection_kind, object),
        );
    }
    spawn(&client, &updates, Kind::Pod, selectors::pod);
    spawn(&client, &updates, Kind::Deployment, workload::deployment);
    spawn(&client, &updates, Kind::StatefulSet, workload::stateful_set);
    spawn(&client, &updates, Kind::DaemonSet, workload::daemon_set);
    spawn(&client, &updates, Kind::Job, workload::job);
    spawn(&client, &updates, Kind::CronJob, workload::cron_job);
    spawn(
        &client,
        &updates,
        Kind::ServiceAccount,
        access::service_account,
    );
    spawn(&client, &updates, Kind::RoleBinding, access::role_binding);
    spawn(
        &client,
        &updates,
        Kind::ClusterRoleBinding,
        access::cluster_role_binding,
    );
    spawn(
        &client,
        &updates,
        Kind::PersistentVolume,
        storage::persistent_volume,
    );
    spawn(
        &client,
        &updates,
        Kind::PersistentVolumeClaim,
        storage::persistent_volume_claim,
    );
    spawn(&client, &updates, Kind::Ingress, network::ingress);
    spawn(&client, &updates, Kind::Service, selectors::service);
    spawn(&client, &updates, Kind::Namespace, selectors::namespace);
    spawn(&client, &updates, Kind::NetworkPolicy, selectors::policy);
    drop(updates);
    publish(read_updates, sources, publisher, discovery_complete).await;
}

fn spawn<K, T>(
    client: &Client,
    updates: &mpsc::Sender<(Kind, Change)>,
    kind: Kind,
    extract: fn(&K) -> T,
) where
    K: Clone + Debug + DeserializeOwned + Resource<DynamicType = ()> + Send + Sync + 'static,
    T: Into<Projection> + 'static,
{
    subscribe(Api::all(client.clone()), updates, kind, extract);
}

fn subscribe<K, T>(
    api: Api<K>,
    updates: &mpsc::Sender<(Kind, Change)>,
    kind: Kind,
    extract: impl Fn(&K) -> T + Send + 'static,
) where
    K: Clone + Debug + DeserializeOwned + Resource + Send + Sync + 'static,
    T: Into<Projection> + 'static,
{
    let updates = updates.clone();
    let events = watcher::watcher(api, watcher::Config::default()).default_backoff();
    tokio::spawn(async move {
        tokio::pin!(events);
        while let Some(event) = events.next().await {
            let change = match event {
                Ok(Event::Init) => Change::Begin,
                Ok(Event::InitDone) => Change::Finish,
                Ok(Event::InitApply(object)) => {
                    Change::Load(object_key(&object), extract(&object).into())
                }
                Ok(Event::Apply(object)) => {
                    Change::Apply(object_key(&object), extract(&object).into())
                }
                Ok(Event::Delete(object)) => Change::Remove(object_key(&object)),
                Err(_) => Change::Unavailable,
            };
            if updates.send((kind.clone(), change)).await.is_err() {
                return;
            }
        }
        let _ = updates.send((kind, Change::Unavailable)).await;
    });
}

fn object_key(object: &impl Resource) -> ObjectKey {
    let metadata = object.meta();
    (
        metadata.namespace.clone().unwrap_or_default(),
        metadata.name.clone().unwrap_or_default(),
    )
}

async fn publish(
    mut updates: mpsc::Receiver<(Kind, Change)>,
    mut sources: BTreeMap<Kind, Source>,
    publisher: watch::Sender<Option<Arc<Snapshot>>>,
    discovery_complete: bool,
) {
    let mut dirty = false;
    let mut refresh = time::interval(Duration::from_millis(100));
    refresh.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            update = updates.recv() => match update {
                Some((kind, change)) => {
                    if let Some(source) = sources.get_mut(&kind) {
                        source.update(change);
                        dirty = true;
                    }
                }
                None => { publisher.send_replace(None); return; }
            },
            _ = refresh.tick(), if dirty => {
                let records = sources.values().flat_map(|source| source.active.values());
                let block_namespaces = block_namespaces(records.clone());
                let graph = build_graph(records);
                publisher.send_replace(Some(Arc::new(Snapshot {
                    graph, synchronized: discovery_complete && sources.values().all(Source::synchronized), block_namespaces,
                    published_at: std::time::Instant::now(),
                })));
                dirty = false;
            }
            _ = publisher.closed() => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        convert::Infallible,
        sync::atomic::{AtomicUsize, Ordering},
    };

    use axum::http::{Request, Response};
    use kube::client::Body;

    use super::*;

    #[test]
    fn relists_replace_the_previous_snapshot_atomically() {
        let old = ("shop".into(), "old".into());
        let new = ("shop".into(), "new".into());
        let mut store = Source::default();
        store.update(Change::Begin);
        store.update(Change::Load(old.clone(), Vec::new().into()));
        assert!(!store.synchronized());
        assert!(store.active.is_empty());
        store.update(Change::Finish);
        assert!(store.synchronized());
        store.update(Change::Begin);
        store.update(Change::Load(new.clone(), Vec::new().into()));
        assert!(!store.synchronized());
        assert!(store.active.contains_key(&old));
        assert!(!store.active.contains_key(&new));
        store.update(Change::Finish);
        assert!(store.synchronized());
        assert!(!store.active.contains_key(&old));
        assert!(store.active.contains_key(&new));
        store.update(Change::Unavailable);
        assert!(!store.synchronized());
        store.update(Change::Remove(new));
        assert!(store.synchronized());
        assert!(store.active.is_empty());
    }

    #[tokio::test]
    async fn graph_watchers_do_not_request_secrets() {
        let count = Arc::new(AtomicUsize::new(0));
        let service = {
            let count = count.clone();
            tower::service_fn(move |request: Request<Body>| {
                assert_eq!(request.method(), "GET");
                assert!(!request.uri().path().contains("/secrets"));
                if !request
                    .uri()
                    .path()
                    .starts_with("/apis/gateway.networking.k8s.io/")
                {
                    count.fetch_add(1, Ordering::Relaxed);
                }
                async move {
                    Ok::<_, Infallible>(Response::builder().status(403).body(Body::from(
                        b"{\"kind\":\"Status\",\"status\":\"Failure\",\"code\":403,\"reason\":\"Forbidden\",\"message\":\"denied\"}".to_vec()
                    )).unwrap())
                }
            })
        };
        let mut reader = watch(Client::new(service, "default"));
        time::timeout(Duration::from_secs(2), async {
            loop {
                reader.changed().await.unwrap();
                if count.load(Ordering::Relaxed) >= 15 {
                    break;
                }
            }
        })
        .await
        .unwrap();
        assert!(
            reader
                .borrow()
                .as_ref()
                .is_some_and(|snapshot| !snapshot.synchronized)
        );
    }
}
