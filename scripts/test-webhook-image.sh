#!/usr/bin/env bash
set -euo pipefail

image="${1:?Specify a webhook image}"
fixture=$(mktemp -d)
container=
cleanup() {
  if [[ -n "$container" ]]; then
    docker rm -f "$container" >/dev/null
  fi
  rm -f -- "$fixture/tls.crt" "$fixture/tls.key"
  rmdir -- "$fixture"
}
trap cleanup EXIT

openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj '/CN=localhost' \
  -addext 'subjectAltName=DNS:localhost' -keyout "$fixture/tls.key" -out "$fixture/tls.crt" 2>/dev/null
chmod 0644 "$fixture/tls.key" "$fixture/tls.crt"
container=$(docker run -d --read-only --cap-drop=ALL --security-opt=no-new-privileges \
  --publish 127.0.0.1::8443 \
  -e DELETESENSE_TLS_CERT=/tls.crt -e DELETESENSE_TLS_KEY=/tls.key \
  --mount "type=bind,src=$fixture/tls.crt,dst=/tls.crt,readonly" \
  --mount "type=bind,src=$fixture/tls.key,dst=/tls.key,readonly" "$image")
port=$(docker port "$container" 8443/tcp)
origin="https://localhost:${port##*:}"
for _ in {1..30}; do
  if curl --fail --silent --max-time 3 --cacert "$fixture/tls.crt" "$origin/livez" >/dev/null; then
    test "$(curl --silent --max-time 3 --output /dev/null --write-out '%{http_code}' \
      --cacert "$fixture/tls.crt" "$origin/readyz")" = 503
    exit 0
  fi
  sleep 1
done
docker logs "$container"
exit 1
