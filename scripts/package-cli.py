from pathlib import Path
import sys
import tarfile
from zipfile import ZIP_DEFLATED, ZipFile


def main(platform, build):
    windows = platform.startswith("windows-")
    executable = "kubectl-deletesense.exe" if windows else "kubectl-deletesense"
    extension = ".zip" if windows else ".tar.gz"
    name = f"kubectl-deletesense-{platform}"
    packages = Path("packages")
    packages.mkdir(exist_ok=True)
    archive = packages / (name + extension)

    files = (build / executable, Path("LICENSE"))
    archive_class = ZipFile if windows else tarfile.open
    options = {"compression": ZIP_DEFLATED} if windows else {}
    with archive_class(archive, "w" if windows else "w:gz", **options) as bundle:
        add = bundle.write if windows else bundle.add
        for file in files:
            add(file, arcname=f"{name}/{file.name}")

    with archive_class(archive, "r") as bundle:
        if windows:
            bundle.extractall("package-check")
        else:
            bundle.extractall("package-check", filter="data")


if __name__ == "__main__":
    main(sys.argv[1], Path(sys.argv[2]))
