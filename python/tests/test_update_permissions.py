"""Tests for the reference data updater."""

import importlib.util
import subprocess
from pathlib import Path
from types import ModuleType

import pytest


def load_updater() -> ModuleType:
    path = Path(__file__).resolve().parents[2] / "scripts" / "update_permissions.py"
    spec = importlib.util.spec_from_file_location("update_permissions", path)
    assert spec is not None
    assert spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_current_revision_requires_main(monkeypatch: pytest.MonkeyPatch) -> None:
    updater = load_updater()
    monkeypatch.setattr(
        updater.subprocess,
        "run",
        lambda *args, **_: subprocess.CompletedProcess(args, 0, "abc\trefs/heads/main\n"),
    )
    assert updater.current_revision() == "abc"
    monkeypatch.setattr(
        updater.subprocess,
        "run",
        lambda *args, **_: subprocess.CompletedProcess(args, 0, ""),
    )
    with pytest.raises(ValueError, match="could not resolve"):
        updater.current_revision()


def test_update_replaces_data_after_downloads(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    updater = load_updater()
    target = tmp_path / "spec" / "permissions"
    target.mkdir(parents=True)
    (target / "old").write_text("old", encoding="utf-8")
    urls: list[str] = []

    def download(url: str) -> bytes:
        urls.append(url)
        return url.encode()

    monkeypatch.setattr(updater, "download", download)
    updater.update(tmp_path, "abc")
    assert len(urls) == len(updater.FILES)
    assert not (target / "old").exists()
    for name in updater.FILES:
        assert (target / name).read_bytes() == next(
            url.encode() for url in urls if url.endswith(name)
        )
    assert "/abc/" in (target / "SOURCE").read_text(encoding="utf-8")


def test_failed_download_preserves_existing_data(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    updater = load_updater()
    target = tmp_path / "spec" / "permissions"
    target.mkdir(parents=True)
    (target / "old").write_text("old", encoding="utf-8")

    def fail(_url: str) -> bytes:
        raise OSError("download failed")

    monkeypatch.setattr(updater, "download", fail)
    with pytest.raises(OSError, match="download failed"):
        updater.update(tmp_path, "abc")
    assert (target / "old").read_text(encoding="utf-8") == "old"
