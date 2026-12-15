# DeleteSense for Kubewarden

DeleteSense checks direct references before a Kubernetes Secret, ConfigMap or Service is deleted.
Start in monitor mode and scope enforcement to the namespaces you intend to protect.
The policy allows cleanup by Kubernetes controllers, dry runs and deletions in terminating namespaces.

## Install and verify

Use the signed OCI policy pinned by digest.

```sh
module='registry://ghcr.io/ahmershahdev/deletesense-policy@sha256:fb72bee5bcc59cc62621decd05d872b69a9b979b59045225ca737f2b41e9a7d5'
cosign verify --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  --certificate-identity 'https://github.com/ahmershahdev/deletesense/.github/workflows/ci.yml@refs/heads/main' \
  "${module#registry://}"
kwctl scaffold manifest --type ClusterAdmissionPolicy --title deletesense-direct \
  --allow-context-aware "$module" > deletesense.yaml
```

The [admission guide](https://github.com/ahmershahdev/deletesense/blob/main/docs/admission.md#start-kubewarden-in-monitor-mode)
lists the required reads and shows how to start in monitor mode before enabling enforcement.

See the [changelog](https://github.com/ahmershahdev/deletesense/blob/main/CHANGELOG.md) for release history.
