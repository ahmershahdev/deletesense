# DeleteSense roadmap

GitHub milestones use the same names and dates. A milestone is done when every item is ticked, CI is green on `main`
and the README describes what now works. Each item is one pull request, or several if it would pass the size limit.

## M1 MVP: kubectl deletesense

Target: 2027-03-28. Ask what breaks if a Secret, ConfigMap or Service is deleted, on a real cluster.

- [x] Cargo workspace with formatting, clippy, unit tests and CI
- [x] Graph engine with typed links and effects
- [x] Extractors for Pods, Deployments, StatefulSets, DaemonSets, Jobs and CronJobs
- [x] Service selectors and Ingress backends
- [x] `kubectl deletesense secret/name` with table and JSON output and exit codes
- [x] A kind test that compares the prediction with what really breaks

## M2 Wider coverage

Target: 2027-04-11. The links people forget.

- [x] ServiceAccounts, Roles, bindings and image pull Secrets
- [x] Volumes, claims, StorageClasses and PriorityClasses
- [x] Gateway API routes and NetworkPolicy selectors
- [x] Custom resources through user-written reference rules
- [x] Namespace mode: everything outside a namespace that depends on it
- [x] Unknowns listed clearly when permission is missing

## M3 Admission webhook

Target: 2027-04-25. Catch the delete before it happens.

- [x] Axum webhook with a watched in-memory graph
- [x] Warn mode by default and block mode by namespace label
- [x] Override annotation that records who and why
- [x] Safe paths for the garbage collector, namespace deletion and dry runs
- [x] Latency budget with a load test on 10,000 objects
- [x] Metrics for warnings, blocks, overrides and graph age

## M4 Kubewarden policy

Target: 2027-05-09. The same protection for clusters that already run Kubewarden.

- [x] Policy compiled to WebAssembly with settings validation
- [x] Direct reference checks through context-aware calls
- [x] Unit tests and end-to-end tests with `kwctl`
- [x] Signed policy published to GHCR
- [x] Guide: when to use the policy and when to use the webhook

## M5 Packaging and v1.0.0

Target: 2027-05-23. Installable in one command on every platform.

- [x] Linux, macOS and Windows binaries with checksums and signatures
- [x] Krew manifest in this repository with an install test
- [x] Helm chart with a values schema and certificate options
- [x] Docs: every supported link, its effect and an example
- [x] Demo with a recorded terminal session
- [x] Signed v1.0.0 release and public package repositories
- [ ] Register the package repositories with Artifact Hub
