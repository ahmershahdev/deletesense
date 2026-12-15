# DeleteSense webhook chart

The webhook starts in warn mode and the Kubernetes registration uses `failurePolicy: Ignore`.
Install with a TLS Secret you already manage, or use a cert-manager issuer.

## Verify the chart

```sh
cosign verify --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  --certificate-identity 'https://github.com/ahmershahdev/deletesense/.github/workflows/release.yml@refs/tags/v1.0.2' \
  ghcr.io/ahmershahdev/charts/deletesense:1.0.2
```

## Use an existing TLS Secret

Create the Secret in the release namespace with `tls.crt` and `tls.key`. Its certificate must cover
`guard-deletesense.platform.svc` for the release and namespace below. Use the PEM-encoded signing CA
in `ca.pem`.

```sh
helm upgrade --install guard oci://ghcr.io/ahmershahdev/charts/deletesense --version 1.0.2 -n platform \
  --set tls.secretName=deletesense-tls --set-file tls.caBundle=ca.pem --wait
```

The webhook reloads its serving files when the Secret rotates. If the signing CA changes, update
`tls.caBundle` through Helm as part of the rotation.

## Use cert-manager

Install cert-manager first and provide an existing issuer. The chart creates the Certificate and
configures cainjector to populate the admission registration's CA bundle.

```sh
helm upgrade --install guard oci://ghcr.io/ahmershahdev/charts/deletesense --version 1.0.2 -n platform --create-namespace \
  --set tls.mode=certManager --set tls.issuer.kind=ClusterIssuer \
  --set tls.issuer.name=platform-ca --wait
```

See the [admission guide][admission] to opt in to blocking after reviewing warnings.
The [project changelog][changelog] covers application releases.

Maintained by [Syed Ahmer Shah](https://ahmershah.dev/). Email [support@ahmershah.dev](mailto:support@ahmershah.dev).

[admission]: https://github.com/ahmershahdev/deletesense/blob/main/docs/admission.md
[changelog]: https://github.com/ahmershahdev/deletesense/blob/main/CHANGELOG.md
