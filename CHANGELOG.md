# Changelog

## [1.0.3](https://github.com/ahmershahdev/deletesense/releases/tag/v1.0.3) · 2026-12-15

- Improve the Krew, Helm, and Kubewarden package documentation with installation, expected behavior, and verification
  steps.
- Feature the Krew package logo in the Artifact Hub README and screenshot gallery.

## [1.0.2](https://github.com/ahmershahdev/deletesense/releases/tag/v1.0.2) · 2026-12-15

- Give the Krew plugin, Helm chart, and Kubewarden policy their own DeleteSense marks.
- Publish the maintainer website and support email in the documentation and Artifact Hub listings.

## [1.0.0](https://github.com/ahmershahdev/deletesense/releases/tag/v1.0.0) · 2026-12-14

The first stable release.

- Preview deletion impact with the kubectl plugin. Reports include field paths, timing, and reads that were incomplete.
- Trace supported workload, networking, storage, access, and custom-resource references.
- Run the admission webhook in warn mode, or opt in to blocking risky deletions by namespace.
- Use the signed Kubewarden policy for direct Secret, ConfigMap, and Service checks.
- Install with the Krew index or download signed CLI archives for Linux, macOS, and Windows.
- Deploy the webhook with the signed Helm chart and container image.

[Compare with the previous release candidate][compare]

[compare]: https://github.com/ahmershahdev/deletesense/compare/v0.1.0-rc.1...v1.0.0
