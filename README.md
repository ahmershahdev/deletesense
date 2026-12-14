# DeleteSense

Shows what will break before you delete a Kubernetes resource, and can stop the delete.

## The problem

Kubernetes deletes a Secret that twelve Deployments still use without a word. Running pods keep working, so the damage
shows up hours later when something restarts. Ownership trees do not help, because a Deployment does not own the
Secret it mounts, so the most dangerous links are missing from the picture.

## What makes it different

- Follows references, not only owners: mounts, environment, selectors, Ingress backends, RBAC subjects and more
- Answers one question, "what breaks if I delete this?", and explains each answer with the exact field
- Separates what breaks now from what breaks at the next restart
- The same engine runs in the command line and the admission webhook, so both give the same answer
- Never reads Secret values; it only needs names and references

## Status

The Rust engine traces workload references to Secrets and ConfigMaps, Service selectors, and Ingress backends.
Cluster discovery and enforcement are planned.
The tasks for each milestone are in [docs/roadmap.md](docs/roadmap.md).

| Milestone | Target | Result |
| --- | --- | --- |
| M1 MVP: kubectl deletesense | 2027-03-28 | Ask what breaks if a Secret, ConfigMap or Service is deleted, on a real cluster. |
| M2 Wider coverage | 2027-04-11 | The links people forget. |
| M3 Admission webhook | 2027-04-25 | Catch the delete before it happens. |
| M4 Kubewarden policy | 2027-05-09 | The same protection for clusters that already run Kubewarden. |
| M5 Packaging and v1.0.0 | 2027-05-23 | Installable in one command on every platform. |

## Stack

Rust (stable), kube-rs, Axum, Tokio, petgraph, clap, Kubewarden policy SDK, WebAssembly, Helm, kind, GitHub Actions.

Planned [Artifact Hub](https://artifacthub.io) listings: Krew kubectl plugin, Kubewarden policy, Helm chart.

## Out of scope

Deleting or cleaning up resources, finding unused resources, a general cluster dashboard, cloud resources outside
Kubernetes.

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md) first. Report security problems as described in [SECURITY.md](SECURITY.md).

## License

[Apache-2.0](LICENSE).
