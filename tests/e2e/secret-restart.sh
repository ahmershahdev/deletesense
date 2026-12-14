#!/usr/bin/env bash
set -euo pipefail
umask 077

binary="${1:-target/debug/kubectl-deletesense}"
cluster="deletesense-e2e-$$"
scratch="$(mktemp -d)"
export KUBECONFIG="$scratch/config"

cleanup() {
  kind delete cluster --name "$cluster"
  rm -f "$KUBECONFIG" "$scratch/report.json" "$scratch/limited-config"
  rmdir "$scratch"
}
trap cleanup EXIT

image="kindest/node:v1.37.0@sha256:a1ed56cfb0e7b93589bdf97c8cd566405a265939e3620fc4f5de89adff580ae5"
kind create cluster --name "$cluster" --image "$image" --wait 120s
kubectl create secret generic checkout-settings --from-literal=mode=fixture
kubectl apply -f tests/e2e/checkout.yaml
kubectl rollout status deployment/checkout --timeout=180s
original="$(kubectl get pods -l app=checkout -o jsonpath='{.items[0].metadata.name}')"

status=0
"$binary" secret/checkout-settings --output json > "$scratch/report.json" || status=$?
[[ "$status" -eq 1 ]]
jq -e '
  .unknown == [] and
  any(.links[]; .effect == "on-restart" and .from.kind == "Deployment" and
    .from.name == "checkout" and .field == "spec.template.spec.containers[0].env[0].valueFrom.secretKeyRef.name")
' "$scratch/report.json"

if [[ "${DELETESENSE_DEMO:-0}" == 1 ]]; then
  printf '\n$ kubectl deletesense secret/checkout-settings\n'
  status=0
  PATH="$(dirname "$binary"):$PATH" kubectl deletesense secret/checkout-settings || status=$?
  [[ "$status" -eq 1 ]]
fi

kubectl create role deletesense-preview --verb=list --resource=pods
kubectl create rolebinding deletesense-preview --role=deletesense-preview --user=deletesense-preview
kubectl config view --raw --minify -o json |
  jq '.users[0].user.as = "deletesense-preview"' > "$scratch/limited-config"

status=0
KUBECONFIG="$scratch/limited-config" "$binary" secret/checkout-settings --output json > "$scratch/report.json" || status=$?
[[ "$status" -eq 2 ]]
jq -e '
  (.unknown | index("read target metadata (HTTP 403)")) != null and
  (.unknown | index("list Deployment (HTTP 403)")) != null and
  any(.links[]; .from.kind == "Pod" and .effect == "on-restart")
' "$scratch/report.json"

printf '\n$ kubectl delete secret checkout-settings\n'
kubectl delete secret checkout-settings
printf '\n$ kubectl scale deployment checkout --replicas=2\n'
kubectl scale deployment checkout --replicas=2
for attempt in {1..60}; do
  if kubectl get pods -l app=checkout -o json | jq -e '
    any(.items[]; any(.status.containerStatuses[]?; .state.waiting.reason == "CreateContainerConfigError"))
  ' >/dev/null; then
    kubectl wait --for=condition=Ready "pod/$original" --timeout=30s
    printf '\n$ kubectl get pods -l app=checkout\n'
    kubectl get pods -l app=checkout
    exit 0
  fi
  sleep 2
done

kubectl get pods -l app=checkout
echo "A replacement pod did not report the predicted configuration error." >&2
exit 1
