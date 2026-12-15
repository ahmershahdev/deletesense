# DeleteSense webhook chart

Install this chart to surface Kubernetes deletion impact during admission. The webhook starts in warn mode with
`failurePolicy: Ignore`. Review its warnings and [opt in by namespace][admission] when you are ready to enforce the
supported checks.

## Prerequisites

- A Kubernetes context that can install the chart and register an admission webhook.
- A serving certificate and CA bundle, or an existing cert-manager issuer.
- Helm with OCI registry support.

## Install with cert-manager

The chart creates a Certificate and uses cainjector to populate the admission registration's CA bundle.

```sh
helm upgrade --install guard oci://ghcr.io/ahmershahdev/charts/deletesense --version 1.0.3 \
  --namespace platform --create-namespace \
  --set tls.mode=certManager --set tls.issuer.kind=ClusterIssuer \
  --set tls.issuer.name=platform-ca --wait
```

## Install with an existing certificate

Create a TLS Secret in the release namespace with `tls.crt` and `tls.key`. For the example below, its certificate must
cover `guard-deletesense.platform.svc`. Save the signing CA in `ca.pem`.

```sh
helm upgrade --install guard oci://ghcr.io/ahmershahdev/charts/deletesense --version 1.0.3 \
  --namespace platform --set tls.secretName=deletesense-tls \
  --set-file tls.caBundle=ca.pem --wait
```

The webhook reloads its serving files when the Secret rotates. When the signing CA changes, update `tls.caBundle`
through Helm during the rotation.

## Verify the chart

```sh
cosign verify --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  --certificate-identity 'https://github.com/ahmershahdev/deletesense/.github/workflows/release.yml@refs/tags/v1.0.3' \
  ghcr.io/ahmershahdev/charts/deletesense:1.0.3
```

See the [admission guide][admission] for warning examples, enforcement scope, and rollback procedures.

[Project website][website] · [Changelog][changelog] · [Maintainer website][maintainer] · [Email support][support]

[admission]: https://github.com/ahmershahdev/deletesense/blob/main/docs/admission.md
[changelog]: https://github.com/ahmershahdev/deletesense/blob/main/CHANGELOG.md
[website]: https://deletesense.ahmershah.dev/
[maintainer]: https://ahmershah.dev/
[support]: mailto:support@ahmershah.dev
