# Choose admission protection

Use the DeleteSense webhook when you need to see the wider impact of a deletion. Use the Kubewarden policy
when you already run Kubewarden and want to protect Secret, ConfigMap and Service deletions that have direct references.
Both permit cleanup by Kubernetes controllers and allow deletion when they cannot establish impact.

| | Webhook | Kubewarden policy |
| --- | --- | --- |
| Coverage | Watched graph, including transitive dependencies, supported Gateway routes and external namespace links | Direct workload and ServiceAccount references to Secrets, workload references to ConfigMaps, and Ingress backends for Services |
| Start observing | Warn mode returns admission warnings | Monitor mode records decisions through Kubewarden |
| Enforce | Opt in per namespace with `deletesense.ahmershah.dev/mode=block` | Set `spec.mode: protect` on a scoped ClusterAdmissionPolicy |
| Deny | Known direct effects that cause failures now or at restart | Known direct effects that cause failures now or at restart |
| Override | Records the requesting identity and the resource's override reason in the audit annotations | Uses the Kubewarden policy's scope and lifecycle |

The [kubectl plugin](../README.md#preview-a-deletion) shows the dependency fields and effects while you investigate.

## Start Kubewarden in monitor mode

Use an existing Kubewarden installation with a PolicyServer that can read the types in
[policy metadata](../policy/metadata.yaml). Confirm that its service account can get Namespaces and list and watch the
workload, ServiceAccount and Ingress kinds used by the policy. These reads resolve references and check for namespace
termination. The policy never reads Secret objects.

The signed v1.0.2 module below is pinned by digest to keep verification and deployment on the same artifact.

```sh
module='registry://ghcr.io/ahmershahdev/deletesense-policy@sha256:52692e2463a792c1d021c292e48ab2983d7455ba65151db4788b66ebd1d57dd4'
cosign verify --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  --certificate-identity 'https://github.com/ahmershahdev/deletesense/.github/workflows/ci.yml@refs/heads/main' \
  "${module#registry://}"

kwctl scaffold manifest --type ClusterAdmissionPolicy --title deletesense-direct \
  --allow-context-aware "$module" > deletesense.yaml
kubectl patch --local -f deletesense.yaml --type merge -o yaml -p '{
  "spec": {
    "mode": "monitor",
    "failurePolicy": "Ignore",
    "namespaceSelector": {"matchLabels": {"kubernetes.io/metadata.name": "shop"}}
  }
}' > deletesense-monitor.yaml
kubectl apply -f deletesense-monitor.yaml
kubectl wait --for=condition=PolicyActive clusteradmissionpolicy/deletesense-direct
```

Replace `shop` with the namespace you intend to observe. Review Kubewarden's policy logs before changing
`spec.mode` to `protect` in the saved manifest. Set `spec.settings.targets` to a non-empty subset of
`Secret`, `ConfigMap` and `Service` to limit evaluation. Missing context returns an admission warning
and allows deletion. See [Kubewarden's policy lifecycle](https://docs.kubewarden.io/admission-controller/latest/en/explanations/policy-lifecycle.html).

## Start the webhook in warn mode

Run the webhook with its [HTTPS settings](../README.md#status) and arrange for the API server to trust its
certificate. Register the `/validate` endpoint with `failurePolicy: Ignore`. Watch the admission warnings and
`/metrics`, then opt in to blocking only in the namespaces where you want to enforce it.

```sh
kubectl label namespace shop deletesense.ahmershah.dev/mode=block
```

Remove that label to return the namespace to warning mode. Garbage collection, namespace cleanup, dry runs and
terminating namespaces can proceed in block mode.
