# DeleteSense releases

[Download DeleteSense v1.0.0](https://github.com/ahmershahdev/deletesense/releases/tag/v1.0.0). The release
includes CLI archives for Linux and macOS on x64 and arm64, Windows on x64, and the webhook Helm chart.
The archive names contain the platform. Each archive and the checksum list has a Sigstore bundle.

## Install with Krew

```sh
kubectl krew index add deletesense https://github.com/ahmershahdev/deletesense.git
kubectl krew install deletesense/deletesense
```

## Verify a download

Download `SHA256SUMS`, `SHA256SUMS.sigstore.json` and the archive for your platform.

```sh
cosign verify-blob --bundle SHA256SUMS.sigstore.json \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  --certificate-identity 'https://github.com/ahmershahdev/deletesense/.github/workflows/release.yml@refs/tags/v1.0.0' \
  SHA256SUMS
sha256sum --check --ignore-missing SHA256SUMS
```

On macOS, use `shasum -a 256` on the archive and compare it with the signed list. On Windows, use
`Get-FileHash -Algorithm SHA256`. Extract the archive and put `kubectl-deletesense` or
`kubectl-deletesense.exe` on your PATH. Krew verifies the checksum in its manifest during installation.

## Package repositories

| Package | Source |
| --- | --- |
| CLI | [GitHub Releases](https://github.com/ahmershahdev/deletesense/releases/tag/v1.0.0) and the [Krew manifest](../plugins/deletesense.yaml) |
| Helm chart | [Helm install guide](../charts/deletesense/README.md) and the signed chart archive in [GitHub Releases](https://github.com/ahmershahdev/deletesense/releases/tag/v1.0.0) |
| Kubewarden | The signed policy and metadata linked from the [admission guide](admission.md) |

Artifact Hub indexes the following public package sources.

| Listing | Source | Branch |
| --- | --- | --- |
| [Helm chart][helm] | `oci://ghcr.io/ahmershahdev/charts/deletesense` | |
| [Kubewarden policy][policy] | `https://github.com/ahmershahdev/deletesense/artifacthub/kubewarden` | `main` |
| [Krew plugin][krew] | `https://github.com/ahmershahdev/deletesense` | `main` |

[helm]: https://artifacthub.io/packages/helm/deletesense-helm/deletesense
[policy]: https://artifacthub.io/packages/kubewarden/deletesense-kubewarden/deletesense
[krew]: https://artifacthub.io/packages/krew/deletesense-krew/deletesense
