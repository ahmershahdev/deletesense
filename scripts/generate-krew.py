import re
import sys


PLATFORMS = (
    ("linux", "amd64"),
    ("linux", "arm64"),
    ("darwin", "amd64"),
    ("darwin", "arm64"),
    ("windows", "amd64"),
)


def main(version, sums):
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+(?:-rc\.[1-9][0-9]*)?", version):
        raise ValueError(f"Invalid release version {version!r}")
    checksums = {}
    for line in sums:
        digest, name = line.split()
        if name in checksums or not re.fullmatch(r"[0-9a-f]{64}", digest):
            raise ValueError(f"Invalid checksum entry for {name!r}")
        checksums[name] = digest

    print(f"""apiVersion: krew.googlecontainertools.github.com/v1alpha2
kind: Plugin
metadata:
  name: deletesense
  annotations:
    artifacthub.io/category: security
    artifacthub.io/displayName: DeleteSense
    artifacthub.io/license: Apache-2.0
spec:
  version: {version}
  homepage: https://github.com/ahmershahdev/deletesense
  shortDescription: Preview Kubernetes deletion impact
  description: |
    Show which resources depend on a Kubernetes object and how deleting it affects them.
  platforms:""")
    for os_name, architecture in PLATFORMS:
        directory = f"kubectl-deletesense-{os_name}-{architecture}"
        archive = directory + (".zip" if os_name == "windows" else ".tar.gz")
        binary = "kubectl-deletesense.exe" if os_name == "windows" else "kubectl-deletesense"
        print(f"""    - selector:
        matchLabels:
          os: {os_name}
          arch: {architecture}
      uri: https://github.com/ahmershahdev/deletesense/releases/download/{version}/{archive}
      sha256: {checksums[archive]}
      bin: {binary}
      files:
        - from: {directory}/{binary}
          to: {binary}
        - from: {directory}/LICENSE
          to: LICENSE""")


if __name__ == "__main__":
    main(sys.argv[1], sys.stdin)
