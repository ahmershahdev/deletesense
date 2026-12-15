import re
import sys


PLATFORMS = (
    ("linux", "amd64"),
    ("linux", "arm64"),
    ("darwin", "amd64"),
    ("darwin", "arm64"),
    ("windows", "amd64"),
)

REPOSITORY = "https://github.com/ahmershahdev/deletesense"
WEBSITE = "https://deletesense.ahmershah.dev"
SCREENSHOTS = "https://raw.githubusercontent.com/ahmershahdev/deletesense/main/docs/media/generated"
KREW_LOGO = "https://raw.githubusercontent.com/ahmershahdev/deletesense/main/docs/media/package-logos/krew.svg"
MAINTAINER = "Syed Ahmer Shah"
MAINTAINER_WEBSITE = "https://ahmershah.dev/"
MAINTAINER_EMAIL = "support@ahmershah.dev"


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
    artifacthub.io/license: Apache-2.0""")
    if version == "v1.0.0":
        print("""    artifacthub.io/changes: |
      - kind: added
        description: First stable release of the kubectl deletion preview plugin.""")
    elif version == "v1.0.2":
        print("""    artifacthub.io/changes: |
      - kind: changed
        description: Add the Krew package logo and maintainer contact details.""")
    print(f"""    artifacthub.io/links: |
      - name: Website
        url: {WEBSITE}/
      - name: Changelog
        url: {REPOSITORY}/blob/main/CHANGELOG.md
      - name: Verify releases
        url: {REPOSITORY}/blob/main/docs/distribution.md
      - name: Maintainer website
        url: {MAINTAINER_WEBSITE}
    artifacthub.io/maintainers: |
      - name: {MAINTAINER}
        email: {MAINTAINER_EMAIL}
    artifacthub.io/screenshots: |
      - title: Secret deletion impact
        url: {SCREENSHOTS}/secret-restart.png
      - title: Service deletion impact
        url: {SCREENSHOTS}/service-impact.png
      - title: ConfigMap deletion impact
        url: {SCREENSHOTS}/configmap-impact.png
      - title: Installation guide
        url: {SCREENSHOTS}/installation-guide.png
    artifacthub.io/readme: |
      ![DeleteSense Krew logo]({KREW_LOGO})

      ## Install DeleteSense

      With [Krew](https://krew.sigs.k8s.io/docs/user-guide/setup/install/) installed, run:

      ```sh
      kubectl krew index add deletesense {REPOSITORY}.git
      kubectl krew install deletesense/deletesense
      kubectl deletesense secret/checkout-token -n shop
      ```

      Use a Kubernetes context with permission to read the target metadata and list supported reference sources.
      Preview output includes the field, effect, and any incomplete reads.
      Use `--output json` for automation.

      See the [reference guide]({REPOSITORY}/blob/main/docs/references.md) for supported resources and fields.
      Follow the [verification guide]({REPOSITORY}/blob/main/docs/distribution.md) for signed release archives.

      Maintained by [{MAINTAINER}]({MAINTAINER_WEBSITE}). Email [{MAINTAINER_EMAIL}](mailto:{MAINTAINER_EMAIL}) for support.
spec:
  version: {version}
  homepage: {WEBSITE}/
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
      uri: {REPOSITORY}/releases/download/{version}/{archive}
      sha256: {checksums[archive]}
      bin: {binary}
      files:
        - from: {directory}/{binary}
          to: {binary}
        - from: {directory}/LICENSE
          to: LICENSE""")


if __name__ == "__main__":
    main(sys.argv[1], sys.stdin)
