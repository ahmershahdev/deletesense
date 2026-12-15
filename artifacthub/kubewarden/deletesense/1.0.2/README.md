# DeleteSense for Kubewarden

DeleteSense checks direct references before a Kubernetes Secret, ConfigMap or Service is deleted.
Start in monitor mode and scope enforcement to the namespaces you intend to protect.
The policy allows cleanup by Kubernetes controllers, dry runs and deletions in terminating namespaces.

## Install and verify

Use the signed OCI policy pinned by digest.

```sh
module='registry://ghcr.io/ahmershahdev/deletesense-policy@sha256:52692e2463a792c1d021c292e48ab2983d7455ba65151db4788b66ebd1d57dd4'
cosign verify --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  --certificate-identity 'https://github.com/ahmershahdev/deletesense/.github/workflows/ci.yml@refs/heads/main' \
  "${module#registry://}"
kwctl scaffold manifest --type ClusterAdmissionPolicy --title deletesense-direct \
  --allow-context-aware "$module" > deletesense.yaml
```

The [admission guide][admission] lists the required reads and shows how to start in monitor mode before enabling enforcement.
See the [changelog][changelog] for release history.

Maintained by [Syed Ahmer Shah](https://ahmershah.dev/). Email [support@ahmershah.dev](mailto:support@ahmershah.dev).

[admission]: https://github.com/ahmershahdev/deletesense/blob/main/docs/admission.md#start-kubewarden-in-monitor-mode
[changelog]: https://github.com/ahmershahdev/deletesense/blob/main/CHANGELOG.md
