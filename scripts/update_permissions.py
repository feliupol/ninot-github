#!/usr/bin/env python3
"""Pin the permissions data to the current upstream revision."""

from pathlib import Path
import shutil
import subprocess
import tempfile
from urllib.request import urlopen

REPOSITORY = "github/docs"
DATA_PATH = "src/github-apps/data/fpt-2022-11-28"
FILES = (
    "fine-grained-pat-permissions.json",
    "fine-grained-pat.json",
    "server-to-server-permissions.json",
    "server-to-server-rest.json",
    "user-to-server-rest.json",
)
ROOT = Path(__file__).resolve().parent.parent


def current_revision() -> str:
    """Resolve the upstream main branch."""
    result = subprocess.run(
        ["git", "ls-remote", f"https://github.com/{REPOSITORY}", "refs/heads/main"],
        check=True,
        capture_output=True,
        text=True,
    )
    fields = result.stdout.split()
    if len(fields) != 2 or fields[1] != "refs/heads/main":
        raise ValueError("could not resolve upstream main branch")
    return fields[0]


def download(url: str) -> bytes:
    """Fetch one upstream file."""
    with urlopen(url) as response:
        return response.read()


def update(root: Path, revision: str) -> None:
    """Download all files before replacing the current data."""
    spec = root / "spec"
    target = spec / "permissions"
    with tempfile.TemporaryDirectory(dir=spec) as temporary:
        staged = Path(temporary) / "permissions"
        staged.mkdir()
        for name in FILES:
            url = f"https://raw.githubusercontent.com/{REPOSITORY}/{revision}/{DATA_PATH}/{name}"
            (staged / name).write_bytes(download(url))
        source = f"https://github.com/{REPOSITORY}/tree/{revision}/{DATA_PATH}\n"
        (staged / "SOURCE").write_text(source, encoding="utf-8")
        if target.exists():
            shutil.rmtree(target)
        staged.rename(target)


def main() -> None:
    revision = current_revision()
    update(ROOT, revision)
    print(f"pinned {REPOSITORY}@{revision}")


if __name__ == "__main__":
    main()
