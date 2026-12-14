# DeleteSense webhook chart

The webhook starts in warn mode and the Kubernetes registration uses `failurePolicy: Ignore`.
Install with a TLS Secret you already manage, or use a cert-manager issuer.

## Use an existing TLS Secret

Create the Secret in the release namespace with `tls.crt` and `tls.key`. Its certificate must cover
`guard-deletesense.platform.svc` for the release and namespace below. Use the PEM-encoded signing CA
in `ca.pem`.

```sh
helm upgrade --install guard ./charts/deletesense -n platform \
  --set tls.secretName=deletesense-tls --set-file tls.caBundle=ca.pem --wait
```

The webhook reloads its serving files when the Secret rotates. If the signing CA changes, update
`tls.caBundle` through Helm as part of the rotation.

## Use cert-manager

Install cert-manager first and provide an existing issuer. The chart creates the Certificate and
configures cainjector to populate the admission registration's CA bundle.

```sh
helm upgrade --install guard ./charts/deletesense -n platform --create-namespace \
  --set tls.mode=certManager --set tls.issuer.kind=ClusterIssuer \
  --set tls.issuer.name=platform-ca --wait
```

The controller reads dependent workload and networking resources using `list` and `watch`.
It uses `get` on Namespaces to verify block-mode opt-in and termination immediately before denial.
See the [admission guide](../../docs/admission.md) to opt in to blocking after reviewing warnings.
