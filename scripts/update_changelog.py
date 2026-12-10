"""Render categorized release notes and preserve historical changelog sections."""

import re
from datetime import date

from bump_version import Version
from conventional_commits import Commit


def render_release_notes(commits: list[Commit]) -> str:
    groups = {
        "Breaking Changes": [commit for commit in commits if commit.breaking],
        "Features": [commit for commit in commits if commit.type == "feat"],
        "Bug Fixes": [commit for commit in commits if commit.type == "fix"],
        "Performance": [commit for commit in commits if commit.type == "perf"],
    }
    lines = []
    for group, entries in groups.items():
        if not entries:
            continue
        lines.extend([f"### {group}", ""])
        for commit in entries:
            scope = f"**{commit.scope}** " if commit.scope else ""
            breaking = "[**breaking**] " if commit.breaking else ""
            lines.append(f"- {scope}{breaking}{commit.subject}")
            if group == "Breaking Changes" and commit.breaking_notes:
                lines.extend(["", "  " + commit.breaking_notes.replace("\n", "\n  ")])
        lines.append("")
    return "\n".join(lines).rstrip()


def find_version_sections(changelog: str, version: Version) -> list[re.Match[str]]:
    escaped = re.escape(str(version))
    heading = rf"(?:v{escaped}|\[{escaped}\](?:\([^\r\n)]+\))?)"
    return list(
        re.finditer(
            rf"^##[ \t]+{heading}(?=\s|\Z)[^\r\n]*(?P<body>.*?)(?=^##[ \t]+|\Z)",
            changelog,
            re.MULTILINE | re.DOTALL,
        )
    )


def verify_prepared_changelog(changelog: str, version: Version, changes: str) -> str:
    sections = find_version_sections(changelog, version)
    if (
        len(sections) != 1
        or sections[0]["body"].replace("\r\n", "\n").strip() != changes
    ):
        raise ValueError(
            f"CHANGELOG.md does not match the calculated changes for v{version}; "
            "review or revert the release preparation"
        )
    return sections[0][0].rstrip()


def insert_release_section(
    changelog: str, version: Version, changes: str
) -> tuple[str, str]:
    if find_version_sections(changelog, version):
        raise ValueError(f"CHANGELOG.md already contains v{version}")
    first_heading = re.search(r"^##[ \t]+", changelog, re.MULTILINE)
    if not first_heading:
        raise ValueError("Expected version sections in CHANGELOG.md")
    newline = "\r\n" if "\r\n" in changelog else "\n"
    section = f"## v{version} — {date.today().isoformat()}\n\n{changes}"
    insertion = section.replace("\n", newline) + newline * 2
    index = first_heading.start()
    return changelog[:index] + insertion + changelog[index:], section
