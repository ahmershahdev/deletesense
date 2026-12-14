#!/usr/bin/env bash
set -euo pipefail

site=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
reports=${1:-$(mktemp -d)}
mkdir -p "$reports"
reports=$(cd "$reports" && pwd)
if [[ ${OSTYPE:-} == msys ]]; then
  export MSYS_NO_PATHCONV=1
  site=$(cd "$site" && pwd -W)
  reports=$(cd "$reports" && pwd -W)
fi
network="deletesense-qa-$$"
image="$network"
workers=()
users=()
cleanup() {
  docker rm -f "${users[@]}" "${workers[@]}" >/dev/null 2>&1 || true
  docker network rm "$network" >/dev/null 2>&1 || true
}
trap cleanup EXIT
docker build --tag "$image" --file "$site/tests/Dockerfile.qa" "$site"
docker network create --internal "$network" >/dev/null

start_worker() {
  local alias=$1 name="$network-$1"
  workers+=("$name")
  docker run -d --name "$name" --network "$network" --network-alias "$alias" \
    --cap-drop ALL --security-opt no-new-privileges "$image" >/dev/null
  for attempt in {1..40}; do
    if docker exec "$name" node -e 'fetch("http://127.0.0.1:8787/robots.txt",{signal:AbortSignal.timeout(1000)}).then(r=>{if(!r.ok)process.exitCode=1},()=>{process.exitCode=1})'; then
      return
    fi
    sleep 1
  done
  docker logs "$name"
  return 1
}

start_worker worker
profiles=(desktop keyboard mobile)
pids=()
for profile in "${profiles[@]}"; do
  name="$network-user-$profile"
  users+=("$name")
  mkdir -p "$reports/$profile"
  docker run --init --shm-size=256m --name "$name" --network "$network" \
    --cap-drop ALL --security-opt no-new-privileges \
    -e DELETESENSE_TEST_URL=http://worker:8787 \
    "$image" node node_modules/playwright/cli.js test --project "$profile" --workers 1 --output /tmp/report \
    >"$reports/$profile.log" 2>&1 &
  pids+=("$!")
done
failed=0
for index in "${!profiles[@]}"; do
  wait "${pids[index]}" || failed=1
  docker cp "${users[index]}:/tmp/report/." "$reports/${profiles[index]}" || failed=1
  cat "$reports/${profiles[index]}.log"
done

start_worker worker-stress
docker run --rm --init --network "$network" --cap-drop ALL --security-opt no-new-privileges \
  -e DELETESENSE_TEST_URL=http://worker-stress:8787 \
  "$image" node tests/traffic.mjs | tee "$reports/stress.log"
exit "$failed"
