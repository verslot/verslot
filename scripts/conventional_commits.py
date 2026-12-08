"""Parse Conventional Commits and choose the highest release level."""

import re
from dataclasses import dataclass


@dataclass(frozen=True)
class Commit:
    type: str
    scope: str
    subject: str
    breaking: bool
    breaking_notes: str


def parse_commits(messages: list[str]) -> list[Commit]:
    commits = []
    for message in messages:
        message = message.replace("\r\n", "\n")
        header = re.match(
            r"(?P<type>[a-z]+)(?:\((?P<scope>[^)\r\n]+)\))?(?P<breaking>!)?:[ \t]+(?P<subject>[^\r\n]+)",
            message,
            re.IGNORECASE,
        )
        if not header:
            continue
        notes = re.search(
            r"^BREAKING[ -]CHANGE:[ \t]*(?P<note>.*?)(?=\n[A-Za-z-]+(?::[ \t]|[ \t]#)|\Z)",
            message,
            re.MULTILINE | re.DOTALL,
        )
        commits.append(
            Commit(
                header["type"].lower(),
                header["scope"] or "",
                header["subject"],
                bool(header["breaking"] or notes),
                notes["note"].strip() if notes else "",
            )
        )
    return commits


def determine_release_level(commits: list[Commit]) -> str:
    if any(commit.breaking for commit in commits):
        return "breaking"
    if any(commit.type == "feat" for commit in commits):
        return "minor"
    if any(commit.type in ("fix", "perf") for commit in commits):
        return "patch"
    return "none"
