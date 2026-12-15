![DeleteSense Krew package logo][logo]

## Preview a Kubernetes delete

DeleteSense is a read-only kubectl plugin. Point it at a resource to see which workloads reference it, the fields that
hold those references, and when deletion could affect them.

## Install with Krew

With [Krew](https://krew.sigs.k8s.io/docs/user-guide/setup/install/) installed, add the DeleteSense index and install
the plugin.

```sh
kubectl krew index add deletesense https://github.com/ahmershahdev/deletesense.git
kubectl krew install deletesense/deletesense
kubectl deletesense --version
```

To update an existing installation, run `kubectl krew update` followed by `kubectl krew upgrade deletesense`.

## Inspect a resource

```sh
kubectl deletesense secret/checkout-token -n shop
kubectl deletesense service/checkout -n shop --output json
```

Substitute a resource and namespace in your current Kubernetes context. The report identifies immediate impact, impact
on restart, degraded behavior, and reads it was unable to complete. Secret discovery requests metadata only. The
[reference guide][references] lists the supported kinds, fields, and exit codes.

## Verify the download

Krew checks each archive against the SHA-256 checksum in the plugin manifest. Follow the [release verification
guide][verify] to check the signed checksum file and verify an archive independently.

[Interactive demo][demo] · [Changelog][changes] · [Maintainer website][maintainer] · [Email support][support]

[logo]: https://raw.githubusercontent.com/ahmershahdev/deletesense/main/docs/media/package-logos/krew.png
[demo]: https://deletesense.ahmershah.dev/
[references]: https://github.com/ahmershahdev/deletesense/blob/main/docs/references.md
[verify]: https://github.com/ahmershahdev/deletesense/blob/main/docs/distribution.md
[changes]: https://github.com/ahmershahdev/deletesense/blob/main/CHANGELOG.md
[maintainer]: https://ahmershah.dev/
[support]: mailto:support@ahmershah.dev
