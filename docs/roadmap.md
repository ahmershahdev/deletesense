# DeleteSense roadmap

GitHub milestones use the same names and dates. A milestone is done when every item is ticked, CI is green on `main`
and the README describes what now works. Each item is one pull request, or several if it would pass the size limit.

## M1 MVP: kubectl deletesense

Target: 2027-03-28. Ask what breaks if a Secret, ConfigMap or Service is deleted, on a real cluster.

- [ ] Cargo workspace with formatting, clippy, unit tests and CI
- [ ] Graph engine with typed links and effects
- [ ] Extractors for Pods, Deployments, StatefulSets, DaemonSets, Jobs and CronJobs
- [ ] Service selectors and Ingress backends
- [ ] `kubectl deletesense secret/name` with table and JSON output and exit codes
- [ ] A kind test that compares the prediction with what really breaks

## M2 Wider coverage

Target: 2027-04-11. The links people forget.

- [ ] ServiceAccounts, Roles, bindings and image pull Secrets
- [ ] Volumes, claims, StorageClasses and PriorityClasses
- [ ] Gateway API routes and NetworkPolicy selectors
- [ ] Custom resources through user-written reference rules
- [ ] Namespace mode: everything outside a namespace that depends on it
- [ ] Unknowns listed clearly when permission is missing

## M3 Admission webhook

Target: 2027-04-25. Catch the delete before it happens.

- [ ] Axum webhook with a watched in-memory graph
- [ ] Warn mode by default and block mode by namespace label
- [ ] Override annotation that records who and why
- [ ] Safe paths for the garbage collector, namespace deletion and dry runs
- [ ] Latency budget with a load test on 10,000 objects
- [ ] Metrics for warnings, blocks, overrides and graph age

## M4 Kubewarden policy

Target: 2027-05-09. The same protection for clusters that already run Kubewarden.

- [ ] Policy compiled to WebAssembly with settings validation
- [ ] Direct reference checks through context-aware calls
- [ ] Unit tests and end-to-end tests with `kwctl`
- [ ] Signed policy published to GHCR
- [ ] Guide: when to use the policy and when to use the webhook

## M5 Packaging and v1.0.0

Target: 2027-05-23. Installable in one command on every platform.

- [ ] Linux, macOS and Windows binaries with checksums and signatures
- [ ] Krew manifest in this repository with an install test
- [ ] Helm chart with a values schema and certificate options
- [ ] Docs: every supported link, its effect and an example
- [ ] Demo with a recorded terminal session
- [ ] Artifact Hub listings and the v1.0.0 release
