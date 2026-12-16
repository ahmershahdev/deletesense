# DeleteSense for Kubewarden

Detect direct references on deletion of supported Kubernetes Secrets, ConfigMaps, and Services. Use the [full-graph
webhook][webhook] when your admission setup needs transitive impact analysis.

## Prerequisites

- A cluster with Kubewarden installed and an available Policy Server.
- `kwctl` to scaffold the policy manifest, and Cosign to verify the OCI module.
- Context-aware access to the resources listed in the [admission guide][admission].

## Verify and scaffold the policy

The following package pins the signed WebAssembly module by digest.

```sh
module='registry://ghcr.io/ahmershahdev/deletesense-policy@sha256:eff79c28f73aa19c2b4465e37bc7b9f4c1b32a684959ccd9c4bfddc20261bf90'
cosign verify --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  --certificate-identity 'https://github.com/ahmershahdev/deletesense/.github/workflows/ci.yml@refs/heads/main' \
  "${module#registry://}"
kwctl scaffold manifest --type ClusterAdmissionPolicy --title deletesense-direct \
  --allow-context-aware "$module" > deletesense.yaml
```

## Start in monitor mode

Before applying the manifest, select the intended namespaces and set `spec.mode: monitor`. Review the scaffolded rules
and context-aware permissions against the [admission guide][admission]. Then apply the manifest with `kubectl apply -f
deletesense.yaml` and review the results from a representative deletion before moving to enforcement.

The policy allows Kubernetes controller cleanup, dry runs, and deletions in terminating namespaces. Read the [coverage
table][coverage] for supported references and the differences between the policy and webhook.

[Project website][site] · [Changelog][changes] · [Maintainer website][maintainer] · [Email support][support]

[webhook]: https://artifacthub.io/packages/helm/deletesense-helm/deletesense
[admission]: https://github.com/ahmershahdev/deletesense/blob/main/docs/admission.md#start-kubewarden-in-monitor-mode
[coverage]: https://github.com/ahmershahdev/deletesense/blob/main/docs/admission.md
[site]: https://deletesense.ahmershah.dev/
[changes]: https://github.com/ahmershahdev/deletesense/blob/main/CHANGELOG.md
[maintainer]: https://ahmershah.dev/
[support]: mailto:support@ahmershah.dev
