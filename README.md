<!-- markdownlint-disable MD033 -->
<p align="center">
  <img src="site/public/assets/mark.svg" width="88" height="88" alt="DeleteSense logo">
</p>
<h1 align="center">DeleteSense</h1>
<p align="center">Preview what a Kubernetes deletion will break and guard against risky deletes.</p>
<p align="center">
  <a href="https://deletesense.ahmershah.dev/">Interactive demo</a> ·
  <a href="#preview-a-deletion">Install</a> ·
  <a href="https://github.com/ahmershahdev/deletesense/wiki">Wiki</a> ·
  <a href="https://github.com/ahmershahdev/deletesense/releases/latest">Releases</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>
<!-- markdownlint-enable MD033 -->

## Packages on Artifact Hub

| [Krew plugin][catalog-krew] | [Helm chart][catalog-helm] | [Kubewarden policy][catalog-policy] |
| --- | --- | --- |
| [![DeleteSense Krew logo](docs/media/package-logos/krew.svg)][catalog-krew] | [![DeleteSense Helm logo](docs/media/package-logos/helm.svg)][catalog-helm] | [![DeleteSense Kubewarden logo](docs/media/package-logos/kubewarden.svg)][catalog-policy] |
| Preview deletions with kubectl. | Deploy the admission webhook. | Protect direct references with Kubewarden. |

[catalog-krew]: https://artifacthub.io/packages/krew/deletesense-krew/deletesense
[catalog-helm]: https://artifacthub.io/packages/helm/deletesense-helm/deletesense
[catalog-policy]: https://artifacthub.io/packages/kubewarden/deletesense-kubewarden/deletesense

## Explore the website

The demo uses a sample checkout application to show when a deletion takes effect and which resource fields refer to it.
The screenshots show the sample running through the Cloudflare Worker.

| Secret · fails on restart | Service · immediately disruptive |
| --- | --- |
| ![Secret deletion preview with three dependent workloads](docs/media/generated/secret-restart.png) | ![Service deletion preview with an Ingress backend reference](docs/media/generated/service-impact.png) |
| **ConfigMap · degraded behavior** | **Installation guide** |
| ![ConfigMap deletion preview with an optional workload reference](docs/media/generated/configmap-impact.png) | ![Website guide with Krew installation and first preview commands](docs/media/generated/installation-guide.png) |

## Project walkthrough and write-ups

| Resource | What it covers |
| --- | --- |
| [Portfolio project](https://ahmershah.dev/projects/deletesense) | Screenshots, engineering decisions, and all three packages. |
| [Narrated walkthrough](https://ahmershah.dev/projects/deletesense/walkthrough-720.mp4) | The public impact preview and a recorded Secret deletion in kind. |
| [Technical article](https://ahmershah.dev/blogs/a-kubernetes-delete-can-succeed-while-the-next-pod-fails) | Why an existing Pod can stay Ready while a new Pod fails, and how to test both outcomes. |
| [Engineering case study](https://ahmershah.dev/blogs/deletesense-case-study-kubernetes-deletion-impact) | Reference modeling, incomplete reads, admission trade-offs, and lessons from publishing. |

## The problem

Kubernetes deletes a Secret that twelve Deployments still use without a word. Running pods keep working, so the damage
shows up hours later when something restarts. Ownership trees do not help, because a Deployment does not own the
Secret it mounts, so the most dangerous links are missing from the picture.

## What makes it different

- Follows workload environment, volume, and image pull references, Service selectors, and Ingress backends
- Answers one question, "what breaks if I delete this?", and explains each answer with the exact field
- Separates what breaks now from what breaks at the next restart
- Requests Secret metadata using Kubernetes content negotiation

## Status

The kubectl plugin previews direct workload, networking, RBAC, storage, and priority references.
The engine also models workload identities, image pull Secrets, RBAC bindings, named storage and priority
references, NetworkPolicy selectors, and Gateway API routes.
The webhook accepts Kubernetes v1 admission reviews and watches built-in dependency sources. It
also discovers supported Gateway API routes and grants at startup. It warns when it finds dependencies or when its
snapshot is incomplete. The [Helm chart](charts/deletesense/README.md) installs the webhook with your TLS certificate.

Set `DELETESENSE_LISTEN`, `DELETESENSE_TLS_CERT`, and `DELETESENSE_TLS_KEY` to serve HTTPS. Without a
certificate and key, the development endpoint only listens on loopback. The webhook serves `/validate`, `/livez`, and
`/readyz`. Configure the Kubernetes webhook with `failurePolicy: Ignore`. Watch permissions apply to dependency sources
and exclude Secrets.

The default admission mode is `warn`. Label a namespace `deletesense.ahmershah.dev/mode=block` to reject deletions with
known direct `now` or `on-restart` effects. The webhook checks the live Namespace before denying a request. Degraded
effects, incomplete reads, and dry runs use warnings. Cluster-scoped deletions stay in warn mode.
The webhook permits garbage collection and namespace cleanup.
CI checks a 250 ms p95 budget for warning decisions over a graph with 10,000 dependent Pods.
Scrape `/metrics` for Prometheus counters for warning, block, and override decisions and a gauge for graph snapshot age.

The Kubewarden policy builds for `wasm32-wasip1`. It checks direct workload and ServiceAccount references to Secrets,
workload references to ConfigMaps, and Ingress backends that reference Services. Required context reads are listed in
[policy/metadata.yaml](policy/metadata.yaml). The webhook follows transitive dependencies in its watched graph.
See the [admission guide](docs/admission.md) for coverage, signed policy verification and how to enable enforcement.

To override a block, set `deletesense.ahmershah.dev/override-reason` on the resource before requesting deletion.
Use a non-empty reason of up to 1,024 bytes. DeleteSense attaches the reason and the deleting identity to the admission
audit annotations when it applies the override.
The tasks for each milestone are in [docs/roadmap.md](docs/roadmap.md).
The [reference guide](docs/references.md) lists supported Kubernetes fields, effects and examples.
The [website](site/README.md) includes a sample impact preview and a guide to installing and using the kubectl plugin.

| Milestone | Target | Result |
| --- | --- | --- |
| M1 MVP: kubectl deletesense | 2027-03-28 | Ask what breaks if a Secret, ConfigMap or Service is deleted, on a real cluster. |
| M2 Wider coverage | 2027-04-11 | The links people forget. |
| M3 Admission webhook | 2027-04-25 | Catch the delete before it happens. |
| M4 Kubewarden policy | 2027-05-09 | The same protection for clusters that already run Kubewarden. |
| M5 Packaging and v1.0.0 | 2027-05-23 | Installable in one command on every platform. |

## Preview a deletion

The [release workflow](.github/workflows/release.yml) packages the plugin for Linux, macOS and Windows.
Each [GitHub release](https://github.com/ahmershahdev/deletesense/releases) provides `SHA256SUMS` and
Sigstore bundles for the archives and checksum list.
The [release guide](docs/distribution.md) describes signature verification and package locations.

With [Krew](https://krew.sigs.k8s.io/docs/user-guide/setup/install/) installed, add the DeleteSense index once.

```sh
kubectl krew index add deletesense https://github.com/ahmershahdev/deletesense.git
kubectl krew install deletesense/deletesense
```

You can also install a [signed binary](docs/distribution.md#verify-a-download) or build from a checkout with
`cargo install --path cli --locked`. The [Helm chart](charts/deletesense/README.md) installs the webhook, and the
[admission guide](docs/admission.md) covers Kubewarden installation and safe rollout.

```sh
kubectl deletesense secret/checkout-token -n shop
kubectl deletesense service/checkout -n shop --output json
kubectl deletesense gateway/public -n infra
kubectl deletesense namespace/shop
```

The plugin reads the current kubeconfig context unless you specify `--context`. It needs `get` access to target metadata
and `list` access for the following scans. Restricted reads appear as unknowns.

An incomplete preview retains the references it verified and exits with code 2. Both output formats show which reads
were incomplete. A forbidden Secret metadata request never falls back to downloading the Secret.

| Target | Lists |
| --- | --- |
| Secret | Workloads and ServiceAccounts in the target namespace |
| ConfigMap | Workloads in the target namespace |
| Service | Ingresses and Gateway API ReferenceGrants in the target namespace, plus Gateway API Routes cluster-wide |
| Gateway | Gateway API Routes cluster-wide |
| Pod | Services in the target namespace and NetworkPolicies cluster-wide |
| Namespace | RBAC bindings, PersistentVolumes, policies, Gateway API Routes, and configured cross-namespace sources |
| ServiceAccount | Workloads in the target namespace and RBAC bindings cluster-wide |
| Role | RoleBindings in the target namespace |
| ClusterRole | RBAC bindings cluster-wide |
| PersistentVolumeClaim | Workloads in the target namespace and PersistentVolumes cluster-wide |
| PersistentVolume | PersistentVolumeClaims cluster-wide |
| StorageClass | Workloads, PersistentVolumes, and PersistentVolumeClaims cluster-wide |
| PriorityClass | Workloads cluster-wide |

Service and Gateway previews discover the Gateway API resources served by the cluster. A cluster without Gateway API
can still preview Service references from Ingresses.
Pod previews also read the Pod namespace metadata to evaluate NetworkPolicy namespace selectors.
Namespace previews show supported direct references from outside the named namespace, including cluster-scoped sources.
The report retains the referenced object and field. Gateway API ReferenceGrants are listed in the target namespace.

| Code | Meaning |
| --- | --- |
| 0 | No supported references found and all required reads succeeded |
| 1 | At least one reference found and all required reads succeeded |
| 2 | One or more required reads were incomplete |
| 3 | Invalid usage, missing target, or another operational error |

### Custom resource references

Pass a JSON rules file to look for references from your custom resources.

```sh
kubectl deletesense secret/reader-token -n tools --rules references.json
```

```json
{
  "rules": [
    {
      "source": { "apiVersion": "reporting.example.dev/v1", "kind": "Report" },
      "target": "secret",
      "namePath": "/spec/credentials/secretName",
      "effect": "on-restart"
    }
  ]
}
```

`namePath` selects an optional string using a [JSON Pointer](https://www.rfc-editor.org/rfc/rfc6901).
For namespaced targets the rule uses the source namespace by default. Add `namespacePath` to read a namespace field
from the source for cross-namespace references. Effects are `now`, `on-restart`, and `degraded`.
The plugin needs `list` access for each matching source kind. Cross-namespace rules need a cluster-wide list.

To preview a custom target, use its case-sensitive kind and API group together.

```sh
kubectl deletesense Report.reporting.example.dev/sales -n tools --rules references.json
```

Set `target` to `Report.reporting.example.dev` and `targetScope` to `namespaced` or `cluster` in matching rules.
The plugin discovers the custom target scope and requests its metadata. Missing rules appear as an unknown result.

## Recorded deletion demo

The CLI predicts an `on-restart` failure for a Deployment that reads a Secret. After the test deletes
the Secret in kind, the original Pod stays ready and its replacement reports `CreateContainerConfigError`.

![DeleteSense predicts the restart failure, and the replacement Pod fails after the Secret is removed.](docs/demos/generated/secret-restart.gif)

Replay the [terminal recording](docs/demos/generated/secret-restart.cast) with
`asciinema play docs/demos/generated/secret-restart.cast`.

## Architecture

```mermaid
flowchart LR
    Operator["kubectl deletesense"] --> CLI["Rust CLI"]
    API["Kubernetes API server"] -->|DELETE admission review| Webhook["Axum webhook"]
    API -->|DELETE admission review| Kubewarden["Kubewarden policy server"]
    CLI -->|Read metadata and list sources| API
    API -->|Watch dependency sources| Webhook
    CLI --> Engine["Reference extractors and dependency graph"]
    Webhook --> Engine
    Kubewarden --> Policy["DeleteSense WASM policy"]
    Policy -->|Direct checks through context reads| Kubewarden
```

### Dependency data model

The engine keeps this graph in memory. Each link records the referring object, referenced object, field path, and effect.

```mermaid
erDiagram
    RESOURCE_ID ||--o{ DEPENDENCY_LINK : "refers from"
    RESOURCE_ID ||--o{ DEPENDENCY_LINK : "refers to"
    RESOURCE_ID {
        string kind PK
        string namespace PK
        string name PK
    }
    DEPENDENCY_LINK {
        ResourceId from
        ResourceId to
        string field
        Effect effect
    }
```

### Stack

| Component | Technology |
| --- | --- |
| Reference engine | Rust, petgraph, Kubernetes typed resources |
| CLI | clap, kube-rs, Tokio |
| Admission webhook | Axum, Tokio, kube-rs, Helm, Prometheus metrics |
| Kubewarden policy | Kubewarden Policy SDK, WebAssembly with WASI |
| Demo website | HTML, CSS, JavaScript, Cloudflare Workers, Playwright |
| Integration and release | kind, kwctl, GitHub Actions, Sigstore Cosign, GHCR |

## Out of scope

Deleting or cleaning up resources, finding unused resources, a general cluster dashboard, cloud resources outside
Kubernetes.

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md) first. Report security problems as described in [SECURITY.md](SECURITY.md).

## Maintainer

[Syed Ahmer Shah](https://ahmershah.dev/) maintains DeleteSense.
For project and package support, contact [support@ahmershah.dev](mailto:support@ahmershah.dev).

## License

[Apache-2.0](LICENSE).
