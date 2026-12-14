#!/usr/bin/env bash
set -euo pipefail

krew="${1:?Specify the Krew binary}"
archives="${2:?Specify the archive directory}"
version=$(awk '$1 == "version:" { print $2 }' plugins/deletesense.yaml)
diff -u plugins/deletesense.yaml <(python3 scripts/generate-krew.py "$version" < "$archives/SHA256SUMS")
(cd "$archives" && sha256sum --check --strict SHA256SUMS)

for archive in "$archives"/kubectl-deletesense-*; do
  platform="${archive##*/kubectl-deletesense-}"
  os_name="${platform%%-*}"
  architecture="${platform#*-}"
  architecture="${architecture%%.*}"
  export KREW_ROOT="$archives/install-$os_name-$architecture"
  KREW_OS="$os_name" KREW_ARCH="$architecture" "$krew" install \
    --manifest=plugins/deletesense.yaml --archive="$archive"
  if [[ "$os_name-$architecture" == linux-amd64 ]]; then
    PATH="$KREW_ROOT/bin:$PATH" kubectl deletesense --version
  fi
done
