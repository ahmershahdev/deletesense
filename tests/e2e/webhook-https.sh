#!/usr/bin/env bash
set -euo pipefail
umask 077

binary="${1:-target/debug/deletesense-webhook}"
scratch="$(mktemp -d)"
pid=""

cleanup() {
  if [[ -n "$pid" ]]; then
    kill -TERM "$pid" 2>/dev/null || true
    wait "$pid" || true
  fi
  rm -f "$scratch/cert.pem" "$scratch/key.pem" "$scratch/config" "$scratch/server.log"
  rmdir "$scratch"
}
trap cleanup EXIT

openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -noenc -days 1 \
  -subj /CN=DeleteSense-test -addext subjectAltName=IP:127.0.0.1 \
  -keyout "$scratch/key.pem" -out "$scratch/cert.pem"
cat > "$scratch/config" <<'YAML'
apiVersion: v1
kind: Config
current-context: fixture
contexts:
  - name: fixture
    context: {cluster: fixture, user: fixture}
clusters:
  - name: fixture
    cluster: {server: 'https://127.0.0.1:1'}
users:
  - name: fixture
    user: {}
YAML

DELETESENSE_LISTEN=127.0.0.1:18443 DELETESENSE_TLS_CERT="$scratch/cert.pem" \
  DELETESENSE_TLS_KEY="$scratch/key.pem" KUBECONFIG="$scratch/config" \
  "$binary" > "$scratch/server.log" 2>&1 &
pid=$!

url=https://127.0.0.1:18443
curl_tls=(curl --proto '=https' --silent --show-error --max-time 2 --cacert "$scratch/cert.pem")
started=false
for attempt in {1..30}; do
  if "${curl_tls[@]}" --fail "$url/livez" 2>/dev/null; then
    started=true
    break
  fi
  sleep 1
done
if [[ "$started" != true ]]; then
  cat "$scratch/server.log" >&2
  exit 1
fi

[[ "$("${curl_tls[@]}" --output /dev/null --write-out '%{http_code}' "$url/readyz")" == 503 ]]
"${curl_tls[@]}" --fail -H 'Content-Type: application/json' --data-binary @- "$url/validate" <<'JSON' | jq -e '
  .apiVersion == "admission.k8s.io/v1" and .response.uid == "tls-fixture" and
  .response.allowed and (.response.warnings | any(contains("unknown")))
'
{"apiVersion":"admission.k8s.io/v1","kind":"AdmissionReview","request":{"uid":"tls-fixture","operation":"DELETE","name":"fixture","namespace":"default","kind":{"kind":"Secret"}}}
JSON
