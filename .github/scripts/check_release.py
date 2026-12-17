"""Bind both builds to the Cargo version and the exact PR or squash commit."""

import os
import re
import sys
from pathlib import Path

from create_release_draft import read_release_changes

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from bump_version import read_cargo_version
from git_repository import read_git_output


def check_release(root, title, commit, publishing):
    def git(*args):
        return read_git_output(root, *args).strip()

    if git("rev-parse", "HEAD") != commit:
        raise ValueError("Wrong checkout")
    version = read_cargo_version((root / "Cargo.toml").read_text(encoding="utf-8"))
    if version != read_cargo_version((root / "Cargo.lock").read_text(encoding="utf-8")):
        raise ValueError("Cargo versions differ")
    tag = f"v{version}"
    if title != f"chore(release): prepare {tag}":
        raise ValueError("Release PR title does not match Cargo")
    changelog = root / "CHANGELOG.md"
    read_release_changes(changelog, tag)
    headings = re.findall(r"^##[ \t]+(\S+)", changelog.read_text(encoding="utf-8"), re.M)
    if not headings or headings[0] != tag:
        raise ValueError("Expected the release at the top of CHANGELOG.md")
    if set(git("diff", "--name-only", "HEAD^", "HEAD").splitlines()) != {
        "Cargo.toml", "Cargo.lock", "CHANGELOG.md"
    }:
        raise ValueError("Expected exactly the three release files")
    previous = read_cargo_version(git("show", "HEAD^:Cargo.toml"))
    if previous >= version or not git("tag", "--merged", "HEAD^", "--list", f"v{previous}"):
        raise ValueError("Expected a newer version based on a tagged parent version")
    if git("tag", "--list", tag):
        if not publishing or git("rev-parse", f"{tag}^{{commit}}") != commit:
            raise ValueError("Release tag already exists for another build")
    return version, previous


if __name__ == "__main__":
    version, previous = check_release(
        Path.cwd(), os.environ["PR_TITLE"], os.environ["BUILD_SHA"],
        os.environ["PUBLISHING"] == "true",
    )
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
        print(f"version={version}\nprevious=v{previous}", file=output)
