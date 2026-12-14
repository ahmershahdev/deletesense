#!/usr/bin/env bash
set -euo pipefail

chart=charts/deletesense
work=$(mktemp -d)
cluster="deletesense-helm-$$-$RANDOM"
export KUBECONFIG="$work/kubeconfig"
trap 'kind delete cluster --name "$cluster"; rm -f -- "$work/kubeconfig" "$work/tls.crt" "$work/tls.key"; rmdir -- "$work"' EXIT

openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj '/CN=guard-deletesense.platform.svc' \
  -addext 'subjectAltName=DNS:guard-deletesense.platform.svc' \
  -keyout "$work/tls.key" -out "$work/tls.crt" 2>/dev/null
helm lint "$chart" --strict --set-file tls.caBundle="$work/tls.crt"
helm template guard "$chart" -n platform --set tls.mode=certManager --set tls.issuer.name=cluster-ca |
  grep -F 'cert-manager.io/inject-ca-from: "platform/guard-deletesense"'
if helm template guard "$chart" --set tls.mode=certManager >/dev/null 2>&1; then exit 1; fi

image=kindest/node:v1.37.0@sha256:a1ed56cfb0e7b93589bdf97c8cd566405a265939e3620fc4f5de89adff580ae5
kind create cluster --name "$cluster" --image "$image" --wait 120s
kubectl create namespace platform
kubectl create namespace billing
kubectl label namespace billing deletesense.ahmershah.dev/mode=block
kubectl -n platform create secret tls deletesense-tls --key="$work/tls.key" --cert="$work/tls.crt"
helm upgrade --install guard "$chart" -n platform --set-file tls.caBundle="$work/tls.crt" --wait --timeout 3m

kubectl -n billing create configmap settings --from-literal=colour=navy
kubectl -n billing apply -f - <<'YAML'
apiVersion: apps/v1
kind: Deployment
metadata:
  name: receiver
spec:
  selector:
    matchLabels: {app: receiver}
  template:
    metadata:
      labels: {app: receiver}
    spec:
      containers:
        - name: fixture
          image: example.invalid/fixture:unused
          imagePullPolicy: Never
          envFrom:
            - configMapRef: {name: settings}
YAML

for _ in {1..20}; do
  output=$(kubectl -n billing delete configmap settings --dry-run=server 2>&1)
  if [[ "$output" == *'DeleteSense found references'* ]]; then break; fi
  sleep 1
done
[[ "$output" == *'DeleteSense found references'* ]]
if output=$(kubectl -n billing delete configmap settings --wait=false 2>&1); then
  printf '%s\n' "$output"
  exit 1
fi
[[ "$output" == *'DeleteSense blocked this deletion'* ]]
kubectl -n billing get configmap settings
