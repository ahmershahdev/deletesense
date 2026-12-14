use std::{collections::BTreeMap, fmt::Debug, sync::Arc, time::Duration};

use deletesense_engine::{DependencyGraph, Kind, Link, workload};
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

type ObjectKey = (String, String);

enum Change {
    Begin,
    Load(ObjectKey, Vec<Link>),
    Finish,
    Apply(ObjectKey, Vec<Link>),
    Remove(ObjectKey),
    Unavailable,
}

#[derive(Default)]
struct Source {
    active: BTreeMap<ObjectKey, Vec<Link>>,
    staging: Option<BTreeMap<ObjectKey, Vec<Link>>>,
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
    let kinds = [
        Kind::Pod,
        Kind::Deployment,
        Kind::StatefulSet,
        Kind::DaemonSet,
        Kind::Job,
        Kind::CronJob,
    ];
    let sources = kinds
        .into_iter()
        .map(|kind| (kind, Source::default()))
        .collect();
    let (updates, read_updates) = mpsc::channel(256);
    let (publisher, reader) = watch::channel(None);
    tokio::spawn(publish(read_updates, sources, publisher));
    spawn(&client, &updates, Kind::Pod, workload::pod);
    spawn(&client, &updates, Kind::Deployment, workload::deployment);
    spawn(&client, &updates, Kind::StatefulSet, workload::stateful_set);
    spawn(&client, &updates, Kind::DaemonSet, workload::daemon_set);
    spawn(&client, &updates, Kind::Job, workload::job);
    spawn(&client, &updates, Kind::CronJob, workload::cron_job);
    reader
}

fn spawn<K>(
    client: &Client,
    updates: &mpsc::Sender<(Kind, Change)>,
    kind: Kind,
    extract: fn(&K) -> Vec<Link>,
) where
    K: Clone + Debug + DeserializeOwned + Resource<DynamicType = ()> + Send + Sync + 'static,
{
    let updates = updates.clone();
    let events =
        watcher::watcher(Api::all(client.clone()), watcher::Config::default()).default_backoff();
    tokio::spawn(async move {
        tokio::pin!(events);
        while let Some(event) = events.next().await {
            let change = match event {
                Ok(Event::Init) => Change::Begin,
                Ok(Event::InitDone) => Change::Finish,
                Ok(Event::InitApply(object)) => Change::Load(object_key(&object), extract(&object)),
                Ok(Event::Apply(object)) => Change::Apply(object_key(&object), extract(&object)),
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
                let mut graph = DependencyGraph::default();
                for link in sources.values().flat_map(|source| source.active.values()).flatten() {
                    graph.add_link(link.clone());
                }
                publisher.send_replace(Some(Arc::new(Snapshot {
                    graph, synchronized: sources.values().all(Source::synchronized),
                })));
                dirty = false;
            }
            _ = publisher.closed() => return,
        }
    }
}
