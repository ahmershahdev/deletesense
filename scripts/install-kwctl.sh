#!/usr/bin/env bash
set -euo pipefail

destination="${1:?Specify an installation directory}"
version=1.39.0
checksum=53500a4ab10fbf35e0aac28df9cec82be6dbbb5d8c48052ed9943ea16bd68003
directory="$(mktemp -d)"
trap 'rm -f -- "$directory/kwctl.zip"; rmdir -- "$directory"' EXIT

curl --fail --silent --show-error --location --retry 3 --max-time 120 \
  --proto '=https' --proto-redir '=https' \
  "https://github.com/kubewarden/adm-controller/releases/download/v$version/kwctl-linux-x86_64.zip" \
  --output "$directory/kwctl.zip"
printf '%s  %s\n' "$checksum" "$directory/kwctl.zip" | sha256sum --check --status
mkdir -p -- "$destination"
unzip -p "$directory/kwctl.zip" kwctl-linux-x86_64 > "$destination/kwctl"
chmod 0755 "$destination/kwctl"
