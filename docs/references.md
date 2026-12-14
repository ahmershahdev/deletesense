# Supported references

Each result identifies the dependent object, the object you would delete, the reference field and its effect.
The following examples use namespaced objects in `shop` unless a different namespace is shown.

| Effect | Meaning |
| --- | --- |
| `now` | The dependency can fail as soon as the resource disappears. |
| `on-restart` | A later start, replacement or mount can fail. |
| `degraded` | A reference can lose capacity, optional data or part of its intended behavior. |

Each effect belongs to the listed reference. A dependency deeper in the graph keeps its own effect.

## Workloads and identity

The Pod-spec field paths below begin at `spec` on a Pod, `spec.template.spec` on a Deployment, StatefulSet,
DaemonSet or Job, and `spec.jobTemplate.spec.template.spec` on a CronJob.
Environment extraction covers regular, init and ephemeral containers with their respective field prefixes.

| Workload field beneath the Pod spec | Target | Effect | Example |
| --- | --- | --- | --- |
| `containers[0].env[0].valueFrom.secretKeyRef.name` | Secret | `on-restart` or `degraded` when optional | `secretKeyRef.name: checkout-token` |
| `containers[0].env[0].valueFrom.configMapKeyRef.name` | ConfigMap | `on-restart` or `degraded` when optional | `configMapKeyRef.name: checkout-settings` |
| `containers[0].envFrom[0].secretRef.name` | Secret | `on-restart` or `degraded` when optional | `secretRef.name: checkout-token` |
| `containers[0].envFrom[0].configMapRef.name` | ConfigMap | `on-restart` or `degraded` when optional | `configMapRef.name: checkout-settings` |
| `volumes[0].secret.secretName` | Secret | `on-restart` or `degraded` when optional | `secretName: checkout-token` |
| `volumes[0].configMap.name` | ConfigMap | `on-restart` or `degraded` when optional | `configMap.name: checkout-settings` |
| `volumes[0].projected.sources[0].secret.name` | Secret | `on-restart` or `degraded` when optional | `secret.name: checkout-token` |
| `volumes[0].projected.sources[0].configMap.name` | ConfigMap | `on-restart` or `degraded` when optional | `configMap.name: checkout-settings` |
| `volumes[0].csi.nodePublishSecretRef.name` | Secret | `on-restart` | `nodePublishSecretRef.name: storage-auth` |
| `imagePullSecrets[0].name` | Secret | `on-restart` | `imagePullSecrets: [{name: registry-auth}]` |
| `serviceAccountName` or legacy `serviceAccount` | ServiceAccount | `on-restart` | `serviceAccountName: checkout`. The implicit account is `default`. |
| `priorityClassName` | PriorityClass | `on-restart` | `priorityClassName: checkout-critical` |

An optional Secret or ConfigMap reference is one with `optional: true` on that reference.

| Dependent | Field | Target | Effect | Example |
| --- | --- | --- | --- | --- |
| ServiceAccount | `imagePullSecrets[0].name` | Secret | `on-restart` | The checkout account uses `registry-auth`. |
| RoleBinding | `roleRef.name` | Role in its namespace or ClusterRole | `now` | A checkout RoleBinding refers to `checkout-reader`. |
| ClusterRoleBinding | `roleRef.name` | ClusterRole | `now` | A cluster binding refers to `observability-reader`. |
| RoleBinding or ClusterRoleBinding | `subjects[0].name` | ServiceAccount | `now` | A binding names the `checkout` account in `shop`. |

## Storage

| Dependent | Field | Target | Effect | Example |
| --- | --- | --- | --- | --- |
| Workload | `volumes[0].persistentVolumeClaim.claimName` beneath the Pod spec | PersistentVolumeClaim | `on-restart` | The checkout workload mounts `checkout-data`. |
| PersistentVolumeClaim | `spec.volumeName` | PersistentVolume | `degraded` | `checkout-data` binds `pv-checkout`. |
| PersistentVolume | `spec.claimRef.name` | PersistentVolumeClaim | `degraded` | `pv-checkout` refers to `shop/checkout-data`. |
| PersistentVolume or PersistentVolumeClaim | `spec.storageClassName` | StorageClass | `degraded` | `storageClassName: regional-ssd` |
| StatefulSet | `spec.volumeClaimTemplates[0].spec.storageClassName` | StorageClass | `degraded` | The checkout claim template requests `regional-ssd`. |
| Workload | `volumes[0].ephemeral.volumeClaimTemplate.spec.storageClassName` beneath the Pod spec | StorageClass | `degraded` | A temporary volume requests `regional-ssd`. |

StorageClass links require an explicit class name. An empty name means the claim uses no class.

## Networking

| Dependent | Field | Target | Effect | Example |
| --- | --- | --- | --- | --- |
| Service | `spec.selector` | Matching Pod in the same namespace | `degraded` | The Service selector `app: checkout` matches the checkout Pods. |
| Ingress | `spec.defaultBackend.service.name` | Service | `now` | The default backend is `checkout`. |
| Ingress | `spec.rules[0].http.paths[0].backend.service.name` | Service | `now` | The `/checkout` path routes to `checkout`. |
| NetworkPolicy | `spec.podSelector` | Pod targeted by the policy | `degraded` | `matchLabels: {app: checkout}` selects the checkout Pods. |
| NetworkPolicy | `spec.ingress[0].from[0].podSelector` or `spec.egress[0].to[0].podSelector` | Matching peer Pod | `degraded` | The checkout policy selects peers with `app: cart`. |
| NetworkPolicy | `spec.ingress[0].from[0].namespaceSelector` or `spec.egress[0].to[0].namespaceSelector` | Namespace and its matching Pods | `degraded` | `matchLabels: {team: payments}` selects a peer namespace. |
| Gateway API route | `spec.parentRefs[0].name` | Gateway or Service parent | `now` | The checkout HTTPRoute attaches to the `public` Gateway. |
| Gateway API route | `spec.rules[0].backendRefs[0].name` | Service backend | `now` | A rule forwards to `shop/checkout`. |
| Gateway API route | `spec.rules[0].filters[0].requestMirror.backendRef.name` | Service mirror | `degraded` | A rule mirrors traffic to `checkout-shadow`. |
| Gateway API route | `spec.rules[0].backendRefs[0].filters[0].requestMirror.backendRef.name` | Service mirror | `degraded` | One backend uses a mirror named `checkout-shadow`. |

Service matching requires a non-empty selector and excludes ExternalName Services.
NetworkPolicy joins selectors to Pod and Namespace labels. When a peer contains both selectors, the Namespace
selector limits the scope and the Pod selector selects peers within it. IP blocks contain no Kubernetes object references.

Gateway routes include HTTPRoute, GRPCRoute, TCPRoute, TLSRoute and UDPRoute where the API is installed.
Service backends or mirrors in another namespace require a ReferenceGrant that permits the route kind, source
namespace and target Service. A ReferenceGrant controls whether a link exists.

## Custom resources and namespace previews

The CLI accepts [custom reference rules](../README.md#custom-resource-references). A rule can read a JSON Pointer
such as `/spec/credentials/name` and attach the configured effect to a Secret, ConfigMap, another supported
kind or a fully qualified custom kind. For example, a `Checkout` object in `shop` can use the same-namespace
Secret `checkout-token` with the effect `on-restart`.

```sh
kubectl deletesense secret/checkout-token -n shop --rules references.json
kubectl deletesense namespace/shop --output json
```

Namespace mode reports references from outside the namespace to the namespace or its members.
A missing read permission produces an unknown in the report. Readable dependencies still appear alongside unknowns.
See the [admission guide](admission.md) for webhook and Kubewarden coverage.
