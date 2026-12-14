# Contributing to DeleteSense

The plan is in [docs/roadmap.md](docs/roadmap.md), and the design and full rules are in [AGENTS.md](AGENTS.md). For a
change that is not on the roadmap, open an issue first.

1. Branch from `main` with a name such as `feat/short-name` or `fix/short-name`.
2. Make one coherent change and add tests for it.
3. Run `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`.
4. Run `bash scripts/check-pr.sh origin/main` to check the size and commit rules.
5. Open a pull request and fill in the template. It is squash merged when the checks pass and all threads are resolved.

On Linux with Docker, kind, kubectl, and jq available, run `cargo build --locked -p kubectl-deletesense` and
`bash tests/e2e/secret-restart.sh` to check deletion impact against an isolated Kubernetes cluster.

## Limits

| Rule | Limit |
| --- | --- |
| Changed lines in a pull request | 400 |
| Changed lines in a commit | 250 |
| Commit subject | 72 characters, imperative, no full stop |

Lock files and generated files do not count. Split larger work into pull requests that each leave `main` working.

Comments explain a non-obvious reason or constraint. Remove comments that repeat the code.
