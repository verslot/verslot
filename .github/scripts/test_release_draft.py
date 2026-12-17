"""Exercise the Release draft workflow with local artifacts and mocked GitHub calls."""

import os
import unittest
from hashlib import sha256
from pathlib import Path
from subprocess import CompletedProcess
from tempfile import TemporaryDirectory
from unittest.mock import patch

import create_release_draft as draft

TAG = "v1.2.3"
COMMIT = "a" * 40
TAG_OBJECT = "b" * 40
CHANGELOG = """# Changelog

## Unreleased

- Future change.

## [1.2.30](https://github.test/compare/v1.2.3...v1.2.30) - 2026-11-13

- Other release.

## [1.2.3](https://github.test/compare/v1.2.2...v1.2.3) - 2026-11-12

### Fixed

- Preserve shim paths.

## v1.2.2 — 2026-11-11

- Previous release.
"""


class ReleaseDraftTests(unittest.TestCase):
    def setUp(self):
        scratch = Path(
            self.enterContext(TemporaryDirectory(prefix="verslot-release-test-"))
        )
        self.enterContext(
            patch.dict(
                os.environ,
                {
                    "RUNNER_TEMP": str(scratch),
                    "GITHUB_WORKSPACE": str(scratch),
                    "RELEASE_VERSION": TAG[1:],
                    "PREVIOUS_TAG": "v1.2.2",
                    "BUILD_SHA": COMMIT,
                    "PR_NUMBER": "42",
                    "GITHUB_STEP_SUMMARY": str(scratch / "summary"),
                    "GITHUB_API_URL": "https://api.github.test",
                    "GITHUB_SERVER_URL": "https://github.test",
                    "GITHUB_REPOSITORY": "verslot/verslot",
                    "GITHUB_RUN_ID": "12345",
                    "GH_TOKEN": "test-token",
                },
            )
        )
        self.remote_commit = COMMIT
        self.release = None
        self.asset_bytes = {}
        self.calls = []
        self.uploads_before_failure = None
        self.delayed_release_reads = 0
        self.enterContext(
            patch.object(draft, "fetch_github_json", side_effect=self.github_response)
        )
        self.enterContext(
            patch.object(draft.subprocess, "run", side_effect=self.github_cli)
        )
        self.sleep = self.enterContext(patch.object(draft.time, "sleep"))

        self.changelog = scratch / "CHANGELOG.md"
        self.changelog.write_text(CHANGELOG, encoding="utf-8")
        self.installer_source = scratch / "scripts" / "install.ps1"
        self.installer_source.parent.mkdir()
        self.installer_source.write_bytes(b"# tagged installer\n")
        artifact_root = scratch / "verslot-artifacts"
        for target, extension in {
            "x86_64-pc-windows-msvc": "zip",
            "aarch64-apple-darwin": "tar.gz",
            "x86_64-unknown-linux-gnu": "tar.gz",
        }.items():
            directory = artifact_root / f"verslot-{target}"
            directory.mkdir(parents=True)
            archive = directory / f"verslot-{TAG}-{target}.{extension}"
            data = f"fixture-{target}".encode()
            archive.write_bytes(data)
            archive.with_name(f"{archive.name}.sha256").write_text(
                f"{sha256(data).hexdigest()}  {archive.name}\n",
                encoding="utf-8",
            )
            (directory / "build-info.txt").write_text(
                f"commit={COMMIT}\nversion=1.2.3\ntarget={target}\n",
                encoding="utf-8",
            )
        windows = artifact_root / "verslot-x86_64-pc-windows-msvc"
        self.archive = windows / f"verslot-{TAG}-x86_64-pc-windows-msvc.zip"
        self.evidence = windows / "build-info.txt"
        self.installer = windows / "install.ps1"
        self.installer.write_bytes(self.installer_source.read_bytes())

    def github_response(self, path):
        if path == f"git/matching-refs/tags/{TAG}":
            return [{"ref": f"refs/tags/{TAG}"}]
        if path == f"git/ref/tags/{TAG}":
            return {"object": {"type": "tag", "sha": TAG_OBJECT}}
        if path == f"git/tags/{TAG_OBJECT}":
            return {"object": {"type": "commit", "sha": self.remote_commit}}
        if path == "releases?per_page=100&page=1":
            if self.release is None:
                return []
            if self.delayed_release_reads:
                self.delayed_release_reads -= 1
                return []
            return [self.release]
        self.fail(f"Unexpected GitHub API request: {path}")

    def github_cli(self, command, *, check):
        self.assertEqual(command[:2], ["gh", "release"])
        self.assertEqual(command[3], TAG)
        self.assertEqual(command[-2:], ["--repo", "verslot/verslot"])
        action = command[2]
        self.calls.append(action)
        if action == "create":
            self.assertIn("--draft", command)
            self.assertIn("--verify-tag", command)
            notes = Path(command[command.index("--notes-file") + 1]).read_text(
                encoding="utf-8"
            )
            self.release = {
                "tag_name": TAG, "name": command[command.index("--title") + 1],
                "draft": True, "prerelease": False, "body": notes, "assets": [],
            }
        elif action == "upload":
            if self.release is None:
                self.fail("Expected a Release draft before uploading assets")
            for asset in command[4:-2]:
                if self.uploads_before_failure == 0:
                    return CompletedProcess(command, 1)
                asset = Path(asset)
                self.asset_bytes[asset.name] = asset.read_bytes()
                self.release["assets"].append({"name": asset.name})
                if self.uploads_before_failure is not None:
                    self.uploads_before_failure -= 1
        elif action == "edit":
            self.assertIn("--draft=false", command)
            self.assertIn("--latest", command)
            self.assertEqual(len(self.release["assets"]), 7)
            self.release["draft"] = False
        elif action == "download":
            name = command[command.index("--pattern") + 1]
            directory = Path(command[command.index("--dir") + 1])
            (directory / name).write_bytes(self.asset_bytes[name])
        else:
            self.fail(f"Unexpected GitHub CLI command: {command}")
        return CompletedProcess(command, 0)

    def test_rejects_corrupt_archive(self):
        self.archive.write_bytes(b"corrupt")
        with self.assertRaisesRegex(RuntimeError, "Checksum mismatch"):
            draft.create_release_draft()
        self.assertEqual(self.calls, [])

    def test_rejects_mismatched_build_evidence(self):
        self.evidence.write_text(
            self.evidence.read_text(encoding="utf-8").replace("1.2.3", "1.2.4"),
            encoding="utf-8",
        )
        with self.assertRaisesRegex(RuntimeError, "Build evidence does not match"):
            draft.create_release_draft()
        self.assertEqual(self.calls, [])

    def test_rejects_an_installer_from_another_commit(self):
        self.installer.write_bytes(b"# unrelated installer\n")
        with self.assertRaisesRegex(RuntimeError, "Installer does not match"):
            draft.create_release_draft()
        self.assertEqual(self.calls, [])

    def test_requires_the_tagged_commit(self):
        self.remote_commit = "c" * 40
        with self.assertRaisesRegex(RuntimeError, "remote tag no longer points"):
            draft.create_release_draft()
        self.assertEqual(self.calls, [])

    def test_requires_exactly_one_changelog_section_for_the_tag(self):
        for content in (
            CHANGELOG.replace("## [1.2.3]", "## [1.2.4]"),
            CHANGELOG + "\n## v1.2.3 — 2026-11-12\n\n- Duplicate release.\n",
        ):
            with self.subTest(content=content):
                self.changelog.write_text(content, encoding="utf-8")
                with self.assertRaisesRegex(
                    RuntimeError, "Expected exactly one CHANGELOG.md section for v1.2.3"
                ):
                    draft.create_release_draft()
        self.assertEqual(self.calls, [])

    def test_waits_for_the_draft_and_completes_a_partial_upload_without_overwriting(
        self,
    ):
        self.delayed_release_reads = 2
        self.uploads_before_failure = 2
        with self.assertRaisesRegex(
            RuntimeError, "Could not upload all Release assets"
        ):
            draft.create_release_draft()
        if self.release is None:
            self.fail("Expected a Release draft after the partial upload")
        self.assertEqual(len(self.release["assets"]), 2)
        self.assertEqual(self.sleep.call_count, 2)
        notes = self.release["body"]
        self.assertIn("### Fixed\n\n- Preserve shim paths.", notes)
        self.assertNotRegex(notes, "Future change|Other release|Previous release")
        self.assertIn("/compare/v1.2.2...v1.2.3", notes)
        self.assertNotIn(COMMIT, notes)
        summary = Path(os.environ["GITHUB_STEP_SUMMARY"]).read_text(encoding="utf-8")
        self.assertIn(COMMIT, summary)
        self.assertIn("/pull/42/checks", summary)
        self.assertNotIn("## Installation", notes)
        self.assertNotIn("## Build environments and runtime dependencies", notes)
        self.assertNotIn("<details>", notes)
        self.assertNotIn("Record the independently tested environments", notes)

        self.uploads_before_failure = None
        original_evidence = self.evidence.read_bytes()
        self.evidence.write_bytes(original_evidence + b"changed runner\n")
        with self.assertRaisesRegex(
            RuntimeError, "different artifacts or a different workflow run"
        ):
            draft.create_release_draft()
        self.evidence.write_bytes(original_evidence)

        draft.create_release_draft()
        self.assertFalse(self.release["draft"])
        self.assertEqual(len(self.release["assets"]), 7)
        self.assertEqual(self.asset_bytes["install.ps1"], self.installer_source.read_bytes())
        self.assertEqual(self.calls.count("create"), 1)
        self.assertEqual(self.calls.count("download"), 9)

    def test_preserves_published_release_and_existing_assets(self):
        draft.create_release_draft()
        if self.release is None:
            self.fail("Expected a Release draft after creation")
        calls = self.calls.copy()
        draft.create_release_draft()
        self.assertEqual(self.calls[len(calls):], ["download"] * 7)

        self.release["draft"] = True
        self.asset_bytes[self.release["assets"][0]["name"]] = b"different"
        with self.assertRaisesRegex(RuntimeError, "Existing asset differs"):
            draft.create_release_draft()
        self.assertEqual(self.calls.count("upload"), calls.count("upload"))

    def test_rejects_changed_installer_in_an_existing_draft(self):
        draft.create_release_draft()
        self.asset_bytes["install.ps1"] = b"changed"
        with self.assertRaisesRegex(RuntimeError, "Existing asset differs"):
            draft.create_release_draft()

    def test_installer_digest_binds_a_partial_draft_to_its_original_inputs(self):
        self.uploads_before_failure = 2
        with self.assertRaisesRegex(RuntimeError, "Could not upload"):
            draft.create_release_draft()
        self.installer.write_bytes(b"# changed tagged input\n")
        self.installer_source.write_bytes(self.installer.read_bytes())
        self.uploads_before_failure = None
        with self.assertRaisesRegex(RuntimeError, "different artifacts"):
            draft.create_release_draft()

    def test_create_annotated_tag_and_ref(self):
        with patch.object(draft, "fetch_github_json", side_effect=[
            [], {"object": {"type": "tag", "sha": TAG_OBJECT}},
            {"object": {"type": "commit", "sha": COMMIT}},
        ]), patch.object(draft, "create_git_object", return_value={"sha": TAG_OBJECT}) as create:
            draft.ensure_tag(TAG, COMMIT)
        self.assertEqual(create.call_count, 2)
        self.assertEqual(create.call_args_list[0].kwargs["object"], COMMIT)
        create.assert_called_with("refs", ref=f"refs/tags/{TAG}", sha=TAG_OBJECT)

    def test_corrupted_upload_stays_private(self):
        original = self.github_cli

        def corrupt(command, *, check):
            result = original(command, check=check)
            if command[2] == "upload":
                self.release["assets"][0]["digest"] = "sha256:invalid"
            return result

        with patch.object(draft.subprocess, "run", side_effect=corrupt):
            with self.assertRaisesRegex(RuntimeError, "Existing asset differs"):
                draft.create_release_draft()
        self.assertTrue(self.release["draft"])
        self.assertNotIn("edit", self.calls)
