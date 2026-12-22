"""Exercise release preparation against isolated Git repositories."""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path
from textwrap import dedent
from unittest.mock import patch

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))

from pre_release import write_release_files


class PreReleaseTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="verslot-maintain-test-")
        self.addCleanup(self.temporary.cleanup)
        self.repository = Path(self.temporary.name)
        (self.repository / "scripts").mkdir()
        for source in SCRIPTS.glob("*.py"):
            shutil.copy2(source, self.repository / "scripts" / source.name)

    def git(self, *arguments):
        return subprocess.run(
            [
                "git",
                "-C",
                str(self.repository),
                "-c",
                "core.hooksPath=" + str(self.repository / "no-hooks"),
                "-c",
                "commit.gpgsign=false",
                "-c",
                "tag.gpgsign=false",
                "-c",
                "core.autocrlf=false",
                *arguments,
            ],
            check=True,
            capture_output=True,
            encoding="utf-8",
        ).stdout

    def fixture(self, version="0.8.0", tag=True, newline="\n"):
        files = {
            "Cargo.toml": f'[package]\nname = "verslot"\nversion = "{version}"\n\n[dependencies]\nother = "{version}"\n',
            "Cargo.lock": f'version = 4\n\n[[package]]\nname = "other"\nversion = "{version}"\n\n[[package]]\nname = "verslot"\nversion = "{version}"\n',
            "CHANGELOG.md": f"# Changelog\n\n## v{version} — 2026-11-01\n\n- Historical changes.\n",
        }
        for name, content in files.items():
            (self.repository / name).write_bytes(
                content.replace("\n", newline).encode("utf-8")
            )
        self.git("init", "--quiet", "-b", "main")
        self.git("config", "user.name", "Release tests")
        self.git("config", "user.email", "release-tests@example.invalid")
        self.git("add", ".")
        self.git("commit", "--quiet", "-m", "chore: initialize fixture")
        if tag:
            self.git("tag", f"v{version}")

    def commit(self, message):
        self.git("commit", "--quiet", "--allow-empty", "-m", message)

    def run_release(self, *arguments, success=True):
        result = subprocess.run(
            [
                sys.executable,
                str(self.repository / "scripts/main.py"),
                "pre-release",
                *arguments,
            ],
            check=False,
            cwd=self.repository.parent,
            capture_output=True,
            encoding="utf-8",
        )
        if success:
            self.assertEqual(result.returncode, 0, result.stderr)
        else:
            self.assertNotEqual(result.returncode, 0, result.stdout)
        return result.stdout + result.stderr

    def snapshot(self):
        return {
            path.relative_to(self.repository): (
                path.read_bytes(),
                path.stat().st_mtime_ns,
            )
            for path in self.repository.rglob("*")
            if path.is_file()
        }

    def assert_preflight_failure(self, message, *arguments):
        before = self.snapshot()
        self.assertIn(message, self.run_release(*arguments, success=False))
        self.assertEqual(self.snapshot(), before)

    def prepare_release_and_assert_version(self, version):
        self.run_release()
        manifest = tomllib.loads(
            (self.repository / "Cargo.toml").read_text(encoding="utf-8")
        )
        lockfile = tomllib.loads(
            (self.repository / "Cargo.lock").read_text(encoding="utf-8")
        )
        self.assertEqual(manifest["package"]["version"], version)
        self.assertEqual(
            [
                package["version"]
                for package in lockfile["package"]
                if package["name"] == "verslot"
            ],
            [version],
        )

    def test_json_status_and_idempotence(self):
        self.fixture()
        self.assertEqual(json.loads(self.run_release("--json")),
                         {"status": "no_release", "previous_version": "0.8.0"})
        self.commit("fix: handle missing files")
        before = self.snapshot()
        result = json.loads(self.run_release("--dry-run", "--json"))
        self.assertEqual(self.snapshot(), before)
        self.assertEqual(result["status"], "preview")
        self.assertEqual(result["version"], "0.8.1")
        self.assertEqual(result["bump"], "patch")
        self.assertIn("handle missing files", result["release_notes"])
        result["status"] = "prepared"
        self.assertEqual(json.loads(self.run_release("--json")), result)
        before = self.snapshot()
        result["status"] = "already_prepared"
        self.assertEqual(json.loads(self.run_release("--json")), result)
        self.assertEqual(self.snapshot(), before)

    def test_preview_apply_and_repeat_preserve_history_dependencies_and_newlines(self):
        self.fixture(newline="\r\n")
        for message in (
            "feat(cli): 支持新命令",
            "fix(storage): preserve installations",
            "perf(download): reuse buffers",
            "docs: internal note excluded",
        ):
            self.commit(message)
        before = self.snapshot()
        preview = self.run_release("--dry-run")
        self.assertEqual(self.snapshot(), before)
        for text in (
            "## v0.9.0",
            "### Features",
            "### Bug Fixes",
            "### Performance",
            "**cli** 支持新命令",
        ):
            self.assertIn(text, preview)
        self.assertNotIn("internal note", preview)
        self.run_release()
        manifest = self.repository / "Cargo.toml"
        lockfile = self.repository / "Cargo.lock"
        changelog = self.repository / "CHANGELOG.md"
        self.assertEqual(
            manifest.read_bytes(),
            before[Path("Cargo.toml")][0].replace(
                b'version = "0.8.0"', b'version = "0.9.0"'
            ),
        )
        self.assertEqual(
            lockfile.read_bytes(),
            before[Path("Cargo.lock")][0].replace(
                b'name = "verslot"\r\nversion = "0.8.0"',
                b'name = "verslot"\r\nversion = "0.9.0"',
            ),
        )
        self.assertTrue(
            changelog.read_bytes().endswith(
                before[Path("CHANGELOG.md")][0].split(b"\r\n\r\n", 1)[1]
            )
        )
        self.assertNotIn(b"\n", changelog.read_bytes().replace(b"\r\n", b""))
        prepared = self.snapshot()
        self.run_release()
        self.assertEqual(self.snapshot(), prepared)
        self.git("add", "Cargo.toml", "Cargo.lock", "CHANGELOG.md")
        self.commit("chore(release): prepare v0.9.0")
        prepared = self.snapshot()
        self.run_release("--dry-run")
        self.assertEqual(self.snapshot(), prepared)
        self.commit("fix(cli): include a later change")
        self.assert_preflight_failure("CHANGELOG.md does not match")

    def test_changelog_groups_list_oldest_commits_first(self):
        self.fixture()
        for message in (
            "feat(cli)!: add older feature",
            "fix(storage): repair older selection",
            "perf(download): improve older download",
            "refactor(storage)!: remove older layout",
            "feat(cli)!: add newer feature",
            "fix(storage): repair newer selection",
            "perf(download): improve newer download",
            "refactor(storage)!: remove newer layout",
        ):
            self.commit(message)
        expected_notes = (
            "### Breaking Changes\n\n"
            "- **cli** [**breaking**] add older feature\n"
            "- **storage** [**breaking**] remove older layout\n"
            "- **cli** [**breaking**] add newer feature\n"
            "- **storage** [**breaking**] remove newer layout\n\n"
            "### Features\n\n"
            "- **cli** [**breaking**] add older feature\n"
            "- **cli** [**breaking**] add newer feature\n\n"
            "### Bug Fixes\n\n"
            "- **storage** repair older selection\n"
            "- **storage** repair newer selection\n\n"
            "### Performance\n\n"
            "- **download** improve older download\n"
            "- **download** improve newer download"
        )
        self.assertIn(expected_notes, dedent(self.run_release("--dry-run")))
        self.run_release()
        changelog = (self.repository / "CHANGELOG.md").read_text(encoding="utf-8")
        self.assertIn(expected_notes, changelog)

    def test_fix_and_perf_trigger_patch_releases(self):
        self.fixture()
        self.commit("perf(cli): speed up version selection")
        self.prepare_release_and_assert_version("0.8.1")
        self.git("restore", "Cargo.toml", "Cargo.lock", "CHANGELOG.md")
        self.commit("fix(cli): repair selection")
        self.prepare_release_and_assert_version("0.8.1")

    def test_fix_alone_triggers_patch_release(self):
        self.fixture()
        self.commit("fix(cli): repair selection")
        self.prepare_release_and_assert_version("0.8.1")

    def test_no_release_for_documentation_or_no_commits(self):
        self.fixture()
        for message in (None, "docs: clarify help"):
            with self.subTest(message=message):
                if message:
                    self.commit(message)
                before = self.snapshot()
                self.run_release()
                self.assertEqual(self.snapshot(), before)

    def test_breaking_markers_and_multiline_footers(self):
        self.fixture()
        for message in (
            "refactor(storage)!: change the layout",
            "docs: describe migration\n\nBREAKING CHANGE: move installations\nto the new root\n\nRefs: #123",
            "feat(cli): add configuration\n\nBREAKING-CHANGE: remove legacy flags",
        ):
            with self.subTest(message=message):
                self.commit(message)
                self.prepare_release_and_assert_version("0.9.0")
                changelog = (self.repository / "CHANGELOG.md").read_text(
                    encoding="utf-8"
                )
                self.assertIn("### Breaking Changes", changelog)
                self.git("restore", "Cargo.toml", "Cargo.lock", "CHANGELOG.md")
        self.assertIn("move installations\n  to the new root", changelog)
        self.assertNotIn("Refs: #123", changelog)

    def test_breaking_change_after_one_zero_triggers_major(self):
        self.fixture("1.2.3")
        self.commit("fix(cli)!: remove an incompatible flag")
        self.prepare_release_and_assert_version("2.0.0")

    def test_baseline_uses_numeric_versions_and_ignores_unreachable_tags(self):
        self.fixture("0.10.0")
        self.git("tag", "v0.9.0")
        self.git("checkout", "--quiet", "-b", "other")
        self.commit("feat: unrelated branch change")
        self.git("tag", "v9.0.0")
        self.git("checkout", "--quiet", "main")
        self.commit("fix: repair discovery")
        self.prepare_release_and_assert_version("0.10.1")
        changelog = (self.repository / "CHANGELOG.md").read_text(encoding="utf-8")
        self.assertNotIn("unrelated branch change", changelog)

    def test_missing_tag_and_shallow_history_fail(self):
        self.fixture(tag=False)
        self.assert_preflight_failure("No stable release tag", "--dry-run")
        self.git("tag", "v0.8.0")
        (self.repository / ".git/shallow").write_text(
            self.git("rev-parse", "HEAD"), encoding="utf-8"
        )
        self.assert_preflight_failure("complete Git history")

    def test_mismatched_versions_and_incomplete_preparation_fail(self):
        self.fixture()
        self.commit("feat: extend discovery")
        manifest = self.repository / "Cargo.toml"
        lockfile = self.repository / "Cargo.lock"
        lockfile.write_bytes(lockfile.read_bytes().replace(b'"0.8.0"', b'"0.8.1"'))
        self.assert_preflight_failure("versions in Cargo.toml and Cargo.lock differ")
        manifest.write_bytes(manifest.read_bytes().replace(b'"0.8.0"', b'"0.8.1"'))
        self.assert_preflight_failure(
            "tag=v0.8.0, project=0.8.1, calculated=0.9.0", "--dry-run"
        )
        for path in (manifest, lockfile):
            path.write_bytes(path.read_bytes().replace(b'"0.8.1"', b'"0.9.0"'))
        self.assert_preflight_failure("CHANGELOG.md does not match")

    def test_existing_target_section_fails_without_overwriting(self):
        self.fixture()
        self.commit("fix: repair discovery")
        changelog = self.repository / "CHANGELOG.md"
        with changelog.open("a", encoding="utf-8") as output:
            output.write("\n## v0.8.1 — 2026-11-02\n\n- Manually prepared notes.\n")
        self.assert_preflight_failure("CHANGELOG.md already contains v0.8.1")

    def test_failed_file_replacement_restores_previous_files(self):
        self.fixture()
        paths = [
            self.repository / name
            for name in ("Cargo.toml", "Cargo.lock", "CHANGELOG.md")
        ]
        originals = {path: path.read_bytes() for path in paths}
        updates = {path: "replacement" for path in paths}
        replace = os.replace

        def fail_locked_file(source, destination):
            if destination.name == "Cargo.lock":
                raise PermissionError("File is locked")
            replace(source, destination)

        with (
            patch("pre_release.os.replace", side_effect=fail_locked_file),
            self.assertRaisesRegex(PermissionError, "File is locked"),
        ):
            write_release_files(updates, originals)
        self.assertEqual({path: path.read_bytes() for path in paths}, originals)
        self.assertEqual(list(self.repository.glob(".*.tmp")), [])
