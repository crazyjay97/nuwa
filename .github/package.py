"""Package a native Nuwa release and check the extracted binaries without USB."""

import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile


def run_cli(executable, *args):
    return subprocess.check_output([str(executable), *args], text=True).strip()


def main(platform):
    windows = platform == "windows-x64"
    ext = ".exe" if windows else ""
    release = Path("target/release")
    launcher = "nuwa" + ext
    version_output = run_cli(release / launcher, "--version")
    match = re.fullmatch(r"Nuwa (\d+\.\d+\.\d+)", version_output)
    if not match:
        raise SystemExit(f"Unexpected version string: {version_output}")
    version = match.group(1)
    if os.getenv("GITHUB_REF_TYPE") == "tag" and os.getenv("GITHUB_REF_NAME") != f"v{version}":
        raise SystemExit(f"Expected tag v{version} for this CLI")

    name = f"nuwa-{version}-cli-{platform}"
    dist = Path("dist").resolve()
    dist.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        package = Path(tmp) / name
        package.mkdir()
        for filename in (launcher, "nuwa-cat1" + ext):
            shutil.copy2(release / filename, package)
        for filename in ("LICENSE", "README.md", "SKILL.md"):
            shutil.copy2(filename, package)
        shutil.copytree("docs", package / "docs")
        if windows:
            shutil.copy2("install.ps1", package)
        archive = shutil.make_archive(
            str(dist / name), "zip" if windows else "gztar", root_dir=tmp, base_dir=name
        )
        check = Path(tmp) / "check"
        shutil.unpack_archive(archive, check)
        cli = check / name / launcher
        if run_cli(cli, "--version") != version_output or "--recover" not in run_cli(
            cli, "cat1", "flash", "--help"
        ):
            raise SystemExit("Extracted CLI or adapter failed its smoke test")
        print(archive)


if __name__ == "__main__":
    main(sys.argv[1])
