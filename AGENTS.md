# AGENTS.md: DeleteSense

Brief for coding agents and contributors. Read it before any work. The README is the public summary and
`docs/roadmap.md` holds the tasks.

## What we are building

Shows what will break before you delete a Kubernetes resource, and can stop the delete.

Kubernetes deletes a Secret that twelve Deployments still use without a word. Running pods keep working, so the damage
shows up hours later when something restarts. Ownership trees do not help, because a Deployment does not own the
Secret it mounts, so the most dangerous links are missing from the picture.

## Design

- Cargo workspace: `engine` (graph and rules, no I/O), `cli` (`kubectl-deletesense`), `webhook` (Axum), `policy`
  (Kubewarden, WebAssembly)
- Every link is `{from, to, field path, effect}`. Effect is `now`, `on-restart` or `degraded`
- One extractor per resource kind, each tested with small YAML fixtures
- Missing read permission is reported as an unknown, never as "safe to delete"
- Use metadata-only requests for Secrets. A test fails if Secret data is ever requested
- The webhook starts in warn mode and fails open. Blocking is opt-in per namespace
- Never block the garbage collector, the namespace controller or a namespace that is already terminating
- The Kubewarden policy covers direct references only; the webhook covers the full graph. Document the difference

## Stack

Rust (stable), kube-rs, Axum, Tokio, petgraph, clap, Kubewarden policy SDK, WebAssembly, Helm, kind, GitHub Actions.

Out of scope: deleting or cleaning up resources, finding unused resources, a general cluster dashboard, cloud
resources outside Kubernetes.

## How to work

1. Take the first open item in the current milestone in `docs/roadmap.md`. Do not start a later milestone early.
2. Check the current docs and stable versions of every library and Kubernetes API you touch. Do not rely on memory.
3. Create a branch from an up-to-date `main`: `feat/`, `fix/`, `docs/`, `test/`, `ci/` or `chore/` plus a short name.
4. Write the change and its tests, then run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and
   `cargo test --workspace`.
5. Open a pull request, tick the roadmap item in it, and update the README if behaviour changed.

## Rules

- Every commit reaches `main` through a pull request. Never push to `main`. Squash merge only, linear history, threads
  resolved.
- Keep pull requests small to medium: one roadmap item, at most 400 changed lines. Keep each commit to one coherent
  change of at most 250 lines. Lock files and generated files do not count. CI enforces both limits.
- Split a larger item into several pull requests that each leave `main` working.
- Commit subjects are short and imperative, at most 72 characters, with no full stop. No `Co-Authored-By` lines and no
  tool attribution lines.
- No redundant comments. Comment only a non-obvious reason or constraint, never what the code already says. No
  commented-out code, banner comments or TODO notes; use an issue.
- Every behaviour change ships with tests. A bug fix starts with a test that fails.
- Tests never call a real external service. Use containers, kind or small fixtures.
- Add a dependency only when it saves real work, and say why in the pull request.
- Grant the least permission that works, and explain each new permission in the pull request.
- No secrets, tokens, real customer data or personal notes in the repository.
- Claim only what works. Do not describe a planned feature as finished.
- Do not open issues, pull requests or comments on any upstream project unless the owner asks for that exact action.
