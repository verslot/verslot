"""Check release preparation, branch leases and version binding without GitHub."""

import json
import os
import shutil
import sys
import tempfile
import unittest
from contextlib import chdir
from pathlib import Path
from unittest.mock import patch

import release_pr as pr
from check_release import check_release

ROOT = Path(__file__).resolve().parents[2]
EMAIL = "123+verslot-release[bot]@users.noreply.github.com"
REPO = "verslot/verslot"


class ReleaseTriggerTests(unittest.TestCase):
    def test_macos_keeps_required_check_and_runs_only_for_release_prs(self):
        ci = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
        matrix, macos = ci.split("\n  test:\n", 1)[1].split("\n  test-macos:\n", 1)
        self.assertIn("- ubuntu-latest\n          - windows-latest", matrix)
        self.assertNotIn("macos-latest", matrix)
        self.assertIn("steps: &test-steps", matrix)
        self.assertIn("check_terminal_progress.py", matrix)
        self.assertIn("terminal-acceptance-${{ env.TEST_OS }}", matrix)
        self.assertIn("name: test (macos-latest)", macos)
        self.assertIn("needs: commitlint\n    if: github.head_ref == 'release/next'\n", macos)
        self.assertIn("runs-on: macos-latest", macos)
        self.assertIn("TEST_OS: macos-latest", macos)
        self.assertIn("steps: *test-steps", macos)
        self.assertNotIn("continue-on-error", macos)

    def test_maintenance_runs_on_main_and_after_publication(self):
        workflows = ROOT / ".github" / "workflows"
        workflow = (workflows / "release-pr.yml").read_text(encoding="utf-8")
        self.assertIn("  push:\n    branches: [main]\n", workflow)
        self.assertIn("  workflow_call:", workflow)
        self.assertNotIn("pull_request_target", workflow)
        self.assertNotIn("github.event.pull_request", workflow)
        self.assertIn("ref: refs/heads/main", workflow)
        publish = (workflows / "release.yml").read_text(encoding="utf-8")
        self.assertIn("needs: publish\n    uses: ./.github/workflows/release-pr.yml", publish)


class ReleaseFlowTests(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.enterContext(chdir(root))
        self.enterContext(patch.dict(os.environ, {
            "GITHUB_REPOSITORY": REPO,
            "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_CONFIG_COUNT": "0",
        }))
        self.git("init", "-b", "main")
        self.git("config", "user.name", "Developer")
        self.git("config", "user.email", "developer@example.invalid")
        self.git("config", "core.autocrlf", "false")
        self.git("init", "--bare", "-b", "main", "remote.git")
        self.git("remote", "add", "origin", str(root / "remote.git"))
        Path("scripts").mkdir()
        for source in (ROOT / "scripts").glob("*.py"):
            shutil.copy(source, "scripts")
        for filename, header in (("Cargo.toml", "[package]"), ("Cargo.lock", "[[package]]")):
            Path(filename).write_text(
                f'{header}\nname = "verslot"\nversion = "0.1.0"\n', encoding="utf-8"
            )
        Path("CHANGELOG.md").write_text("## v0.1.0\n\n- First\n", encoding="utf-8")
        self.git("add", "scripts", *pr.FILES)
        self.git("commit", "-m", "chore: init")
        self.git("tag", "v0.1.0")
        self.git("commit", "--allow-empty", "-m", "fix: correct path")
        self.base = self.git("rev-parse", "HEAD")
        self.api = self.enterContext(patch.object(pr, "api"))
        self.api.side_effect = [[], {"number": 1, "labels": []}, {}]
        self.prepare()

    def git(self, *args):
        return pr.run("git", *args)

    def prepare(self):
        result = json.loads(pr.run(sys.executable, "scripts/main.py", "pre-release", "--json"))
        pr.update(result, EMAIL)
        return result["release_notes"]

    def check(self, title="chore(release): prepare v0.1.1", publishing=False):
        return check_release(Path.cwd(), title, self.git("rev-parse", "HEAD"), publishing)

    def test_create_validate_and_retry(self):
        self.assertEqual(self.api.call_args_list[-1].args[0], "issues/1/labels")
        self.assertEqual(str(self.check()[0]), "0.1.1")
        with self.assertRaisesRegex(ValueError, "title"):
            self.check("chore(release): prepare v0.2.0")
        self.git("tag", "-a", "v0.1.1", "-m", "Release v0.1.1")
        with self.assertRaisesRegex(ValueError, "already exists"):
            self.check()
        self.check(publishing=True)
        self.git("commit", "--allow-empty", "-m", "fix: another")
        with self.assertRaisesRegex(ValueError, "three release files"):
            self.check(publishing=True)

    def test_release_merge_before_tag_defers_preparation(self):
        with patch.object(pr, "find_release", return_value={"draft": False}), \
                patch.object(pr, "update") as update:
            pr.main()
            update.assert_not_called()

    def test_update_one_pr_then_close_when_no_release_needed(self):
        head = self.git("rev-parse", "HEAD")
        existing = {
            "number": 1, "head": {"sha": head, "repo": {"full_name": REPO}},
            "user": {"login": pr.BOT}, "labels": [{"name": "release"}],
            "title": "old", "body": "old",
        }
        self.git("switch", "--detach", self.base)
        self.git("commit", "--allow-empty", "-m", "feat: add tool")
        base = self.git("rev-parse", "HEAD")
        self.api.side_effect = [[existing], {}]
        notes = self.prepare()
        self.assertIn(f"body={notes}", self.api.call_args.args)
        self.assertIn("title=chore(release): prepare v0.2.0", self.api.call_args.args)
        self.assertEqual(self.git("rev-parse", "HEAD^"), base)
        self.check("chore(release): prepare v0.2.0")
        existing["head"]["sha"] = self.git("rev-parse", "HEAD")
        self.api.side_effect = [[existing], {}]
        pr.update({"status": "no_release"}, EMAIL)
        self.assertEqual(self.git("ls-remote", "origin", pr.REF), "")

    def test_refuse_foreign_branch_and_stale_release(self):
        self.git("commit", "--allow-empty", "-m", "chore: unexpected change")
        self.git("push", "origin", f"HEAD:{pr.REF}")
        self.api.side_effect = [[]]
        with self.assertRaisesRegex(RuntimeError, "Unexpected release branch"):
            pr.update({"status": "no_release"}, EMAIL)
        with patch.object(pr, "find_release", return_value={"draft": True}), \
                patch.object(pr, "update") as update:
            pr.main()
            update.assert_not_called()

    def test_reject_inconsistent_release_files(self):
        Path("CHANGELOG.md").write_text("## v9.9.9\n\n## v0.1.1\n\n- Fix\n", encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "top"):
            self.check()
        lock = Path("Cargo.lock")
        lock.write_text(lock.read_text().replace("0.1.1", "0.1.2"))
        with self.assertRaisesRegex(ValueError, "Cargo versions"):
            self.check()

    def test_block_unpublished_tag_until_explicitly_abandoned(self):
        self.git("tag", "v0.1.1")
        self.git("commit", "--allow-empty", "-m", "fix: correct release")
        self.git("push", "origin", "HEAD:refs/heads/main")
        with patch.object(pr, "find_release", return_value={"draft": True}), \
                patch.object(pr, "update") as update, \
                patch.dict(os.environ, {"ABANDONED_RELEASE_TAG": "v0.1.0"}):
            pr.main()
            update.assert_not_called()
            os.environ["ABANDONED_RELEASE_TAG"] = "v0.1.1"
            original = pr.run

            def run(*args):
                return "123" if args[0] == "gh" else original(*args)

            with patch.object(pr, "run", side_effect=run):
                pr.main()
            self.assertEqual(update.call_args.args[0]["version"], "0.1.2")
            self.assertEqual(update.call_args.args[1:], (EMAIL,))

    def test_reject_wrong_target_on_retry(self):
        self.git("tag", "v0.1.1", self.base)
        with self.assertRaisesRegex(ValueError, "already exists"):
            self.check(publishing=True)
