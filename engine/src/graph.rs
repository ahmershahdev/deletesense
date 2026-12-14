use std::{
    collections::{HashMap, HashSet},
    fmt,
};

use petgraph::{
    Direction::Incoming,
    graph::{DiGraph, NodeIndex},
    visit::EdgeRef,
};

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Kind {
    ClusterRole,
    ClusterRoleBinding,
    ConfigMap,
    CronJob,
    Custom { group: String, kind: String },
    DaemonSet,
    Deployment,
    Gateway,
    GrpcRoute,
    HttpRoute,
    Ingress,
    Job,
    Namespace,
    NetworkPolicy,
    PersistentVolume,
    PersistentVolumeClaim,
    Pod,
    PriorityClass,
    Role,
    RoleBinding,
    Secret,
    Service,
    ServiceAccount,
    StatefulSet,
    StorageClass,
    TcpRoute,
    TlsRoute,
    UdpRoute,
}

impl fmt::Display for Kind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Custom { group, kind } => write!(formatter, "{kind}.{group}"),
            Self::GrpcRoute => formatter.write_str("GRPCRoute"),
            Self::HttpRoute => formatter.write_str("HTTPRoute"),
            Self::TcpRoute => formatter.write_str("TCPRoute"),
            Self::TlsRoute => formatter.write_str("TLSRoute"),
            Self::UdpRoute => formatter.write_str("UDPRoute"),
            _ => write!(formatter, "{self:?}"),
        }
    }
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ResourceId {
    pub kind: Kind,
    pub namespace: String,
    pub name: String,
}

impl ResourceId {
    pub fn new(kind: Kind, namespace: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            kind,
            namespace: namespace.into(),
            name: name.into(),
        }
    }

    pub fn belongs_to_namespace(&self, namespace: &str) -> bool {
        self.namespace == namespace || (self.kind == Kind::Namespace && self.name == namespace)
    }
}

impl fmt::Display for ResourceId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.namespace.is_empty() {
            write!(formatter, "{}/", self.namespace)?;
        }
        write!(formatter, "{}/{}", self.kind, self.name)
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Effect {
    Now,
    OnRestart,
    Degraded,
}

impl fmt::Display for Effect {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Now => "now",
            Self::OnRestart => "on-restart",
            Self::Degraded => "degraded",
        })
    }
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Link {
    pub from: ResourceId,
    pub to: ResourceId,
    pub field: String,
    pub effect: Effect,
}

#[derive(Default)]
pub struct DependencyGraph {
    indices: HashMap<ResourceId, NodeIndex>,
    links: DiGraph<(), Link>,
}

impl DependencyGraph {
    pub fn add_link(&mut self, link: Link) {
        let from = self.node(&link.from);
        let to = self.node(&link.to);
        if !self
            .links
            .edges_connecting(from, to)
            .any(|edge| *edge.weight() == link)
        {
            self.links.add_edge(from, to, link);
        }
    }

    fn node(&mut self, resource: &ResourceId) -> NodeIndex {
        *self
            .indices
            .entry(resource.clone())
            .or_insert_with(|| self.links.add_node(()))
    }

    /// Returns links reachable by following incoming references from the target.
    ///
    /// Each effect applies to its own link. The walk does not infer that every transitive
    /// dependent experiences the same effect as a direct dependent.
    pub fn impact(&self, target: &ResourceId) -> Vec<&Link> {
        let Some(&root) = self.indices.get(target) else {
            return Vec::new();
        };
        let mut pending = vec![root];
        let mut visited = HashSet::from([root]);
        let mut impact = Vec::new();
        while let Some(node) = pending.pop() {
            for edge in self.links.edges_directed(node, Incoming) {
                let source = edge.source();
                if source == root {
                    continue;
                }
                impact.push(edge.weight());
                if visited.insert(source) {
                    pending.push(source);
                }
            }
        }
        impact.sort_unstable();
        impact
    }

    pub fn namespace_impact(&self, namespace: &str) -> Vec<&Link> {
        let mut impact: Vec<_> = self
            .links
            .edge_weights()
            .filter(|link| {
                link.to.belongs_to_namespace(namespace)
                    && !link.from.belongs_to_namespace(namespace)
            })
            .collect();
        impact.sort_unstable();
        impact
    }
}
