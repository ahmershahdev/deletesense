#!/usr/bin/env bash
set -euo pipefail

directory="${1:?Specify an installation directory}"
archive="$directory/helm-v4.3.3-linux-amd64.tar.gz"
mkdir -p -- "$directory"
curl --fail --silent --show-error --location --retry 3 --max-time 120 \
  --proto '=https' --proto-redir '=https' \
  https://get.helm.sh/helm-v4.3.3-linux-amd64.tar.gz --output "$archive"
printf '%s  %s\n' '6cdf79e68da335e67f615c89c9ff090ff4733dbfef5ee8fd5f93ffbdd7460656' "$archive" |
  sha256sum --check --strict
tar -xzf "$archive" -C "$directory" --strip-components=1 linux-amd64/helm
