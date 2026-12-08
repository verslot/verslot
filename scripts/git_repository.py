"""Read release tags and commit messages without mutating the repository."""

import re
import subprocess
from pathlib import Path

from bump_version import VERSION_PATTERN, Version


def read_git_output(repository: Path, *arguments: str) -> str:
    result = subprocess.run(
        ["git", "-C", str(repository), *arguments],
        check=False,
        capture_output=True,
        encoding="utf-8",
    )
    if result.returncode:
        raise RuntimeError(result.stderr.strip() or f"Git command failed: {arguments}")
    return result.stdout


def find_release_baseline(repository: Path) -> tuple[str, Version]:
    if (
        read_git_output(repository, "rev-parse", "--is-shallow-repository").strip()
        == "true"
    ):
        raise ValueError("A complete Git history with release tags is required")
    tags = read_git_output(
        repository, "tag", "--merged", "HEAD", "--list", "v*"
    ).splitlines()
    releases = [
        (Version.parse(tag[1:]), tag)
        for tag in tags
        if re.fullmatch(f"v{VERSION_PATTERN}", tag)
    ]
    if not releases:
        raise ValueError("No stable release tag is reachable from HEAD")
    version, tag = max(releases)
    return tag, version


def read_commit_messages(repository: Path, tag: str) -> list[str]:
    output = read_git_output(
        repository, "log", "--no-merges", "--reverse", "--format=%B%x00", f"{tag}..HEAD"
    )
    return [message.strip() for message in output.split("\0") if message.strip()]
