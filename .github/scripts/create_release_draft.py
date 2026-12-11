"""Validate release artifacts and create or complete a GitHub Release draft."""

import hashlib
import json
import os
import re
import subprocess
import tempfile
import time
from pathlib import Path
from urllib.error import HTTPError
from urllib.request import Request, urlopen

TARGETS = {
    "x86_64-pc-windows-msvc": "zip",
    "aarch64-apple-darwin": "tar.gz",
    "x86_64-unknown-linux-gnu": "tar.gz",
}
STABLE_TAG = r"v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)"


def fetch_github_json(path):
    repository = os.environ["GITHUB_REPOSITORY"]
    api_url = os.environ["GITHUB_API_URL"]
    request = Request(f"{api_url}/repos/{repository}/{path}")
    request.add_header("Accept", "application/vnd.github+json")
    request.add_unredirected_header("Authorization", f"Bearer {os.environ['GH_TOKEN']}")
    try:
        with urlopen(request, timeout=30) as response:
            if response.status != 200:
                raise RuntimeError(f"GitHub request failed: {path} ({response.status})")
            return json.load(response)
    except HTTPError as error:
        raise RuntimeError(f"GitHub request failed: {path} ({error.code})") from error


def find_release(tag):
    # The release-by-tag endpoint does not return drafts.
    page = 1
    while True:
        releases = fetch_github_json(f"releases?per_page=100&page={page}")
        matches = [release for release in releases if release["tag_name"] == tag]
        if len(matches) > 1:
            raise RuntimeError(f"Multiple Releases use {tag}")
        if matches:
            return matches[0]
        if len(releases) < 100:
            return None
        page += 1


def sha256(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def read_release_artifacts(artifact_root, tag, commit):
    files = {}
    build_evidence = {}
    artifact_digests = []
    for target, extension in TARGETS.items():
        directory = artifact_root / f"verslot-{target}"
        archive = directory / f"verslot-{tag}-{target}.{extension}"
        checksum = archive.with_name(f"{archive.name}.sha256")
        digest = sha256(archive)
        if (
            checksum.read_text(encoding="utf-8-sig").rstrip("\r\n")
            != f"{digest}  {archive.name}"
        ):
            raise RuntimeError(f"Checksum mismatch for {archive.name}")

        evidence_path = directory / "build-info.txt"
        evidence = evidence_path.read_text(encoding="utf-8-sig")
        required = {f"commit={commit}", f"version={tag[1:]}", f"target={target}"}
        if not required.issubset(evidence.splitlines()):
            raise RuntimeError(f"Build evidence does not match {tag} for {target}")

        files[archive.name] = archive
        files[checksum.name] = checksum
        build_evidence[target] = evidence.rstrip()
        artifact_digests.append(f"{digest}/{sha256(evidence_path)}")
    installer = artifact_root / "verslot-x86_64-pc-windows-msvc" / "install.ps1"
    source = Path(os.environ["GITHUB_WORKSPACE"]) / "install.ps1"
    if installer.read_bytes() != source.read_bytes():
        raise RuntimeError("Installer does not match the tagged source")
    files[installer.name] = installer
    artifact_digests.append(sha256(installer))
    return files, build_evidence, artifact_digests


def find_successful_tagged_ci(tag, commit):
    remote = fetch_github_json(f"git/ref/tags/{tag}")["object"]
    if remote["type"] == "tag":
        remote = fetch_github_json(f"git/tags/{remote['sha']}")["object"]
    if remote["type"] != "commit" or remote["sha"] != commit:
        raise RuntimeError("The remote tag no longer points to the workflow commit")

    runs = fetch_github_json(
        f"actions/workflows/ci.yml/runs?head_sha={commit}&event=push&per_page=100"
    )
    for run in runs["workflow_runs"]:
        if (
            run["head_sha"] == commit
            and run["head_branch"] == "main"
            and run["event"] == "push"
            and run["status"] == "completed"
            and run["conclusion"] == "success"
        ):
            return run["html_url"]
    raise RuntimeError("No successful main CI run was found for the tagged commit")


def read_release_changes(changelog_path, tag):
    changelog = changelog_path.read_text(encoding="utf-8-sig")
    version = re.escape(tag[1:])
    # Match both vX.Y.Z headings and Markdown-linked version headings.
    heading = rf"(?:v{version}|\[{version}\](?:\([^\r\n)]+\))?)"
    sections = re.findall(
        rf"(?ms)^##[ \t]+{heading}(?=\s|\Z)[^\n]*(.*?)(?=^##[ \t]+|\Z)",
        changelog,
    )
    if len(sections) != 1:
        raise RuntimeError(f"Expected exactly one CHANGELOG.md section for {tag}")
    changes = sections[0].strip("\r\n")
    if not changes.strip():
        raise RuntimeError(f"CHANGELOG.md section for {tag} is empty")
    return changes


def write_release_notes(path, tag, commit, changes, ci_url, run_marker, build_evidence):
    repository_url = (
        f"{os.environ['GITHUB_SERVER_URL']}/{os.environ['GITHUB_REPOSITORY']}"
    )
    notes = [
        f"## Verslot {tag}",
        "",
        changes,
        "",
        f"Changes: {repository_url}/blob/{commit}/CHANGELOG.md",
        f"Commit: {commit}",
        f"CI: {ci_url}",
        f"Release build: {repository_url}/actions/runs/{os.environ['GITHUB_RUN_ID']}",
        run_marker,
        "",
        "## Installation",
        "",
        "On Windows x64, run this in your current PowerShell session:",
        "",
        "```powershell",
        f"irm {repository_url}/releases/download/{tag}/install.ps1 | iex",
        "```",
        "",
        "The script verifies the ZIP, runs setup and configures your user and current-session PATH.",
        "No administrator privileges are required. Re-running upgrades but never downgrades.",
        "Use `verslot self update` for subsequent updates. See the",
        f"[Windows installation guide]({repository_url}/blob/{tag}/docs/windows-installation.md)",
        "for inspect-first installation, PATH conflicts and manual removal.",
        "",
        "For manual installation on Windows, macOS or Linux:",
        "",
        "1. Download the archive for your platform and its matching `.sha256` file from this release.",
        (
            "2. Compare the digest in the `.sha256` file with `Get-FileHash <archive> -Algorithm SHA256` on Windows, "
            "`shasum -a 256 <archive>` on macOS, or `sha256sum <archive>` on Linux."
        ),
        (
            r"3. Extract the archive. From that directory, run `.\verslot.exe setup`"
            " in PowerShell or `./verslot setup` on macOS or Linux."
        ),
        "4. Prepend the shim directory printed by `setup` to `PATH` and run `verslot --version`.",
        "",
        "## Build environments and runtime dependencies",
    ]
    for target, evidence in build_evidence.items():
        notes.extend(
            [
                "",
                f"<details><summary>{target}</summary>",
                "",
                "```text",
                evidence,
                "```",
                "</details>",
            ]
        )
    notes.extend(
        [
            "",
            "Record the independently tested environments before publishing this draft.",
            "",
        ]
    )
    path.write_text("\n".join(notes), encoding="utf-8", newline="\n")


def run_release_command(*arguments, error_message):
    result = subprocess.run(
        ["gh", "release", *arguments, "--repo", os.environ["GITHUB_REPOSITORY"]],
        check=False,
    )
    if result.returncode:
        raise RuntimeError(error_message)


def create_release_draft():
    tag = os.environ.get("GITHUB_REF_NAME", "")
    commit = os.environ.get("GITHUB_SHA", "")
    if os.environ.get("GITHUB_REF_TYPE") != "tag" or not re.fullmatch(STABLE_TAG, tag):
        raise RuntimeError("Expected a stable version tag")
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise RuntimeError("Expected the tagged commit SHA")

    runner_temp = Path(os.environ["RUNNER_TEMP"])
    files, evidence, digests = read_release_artifacts(
        runner_temp / "verslot-artifacts", tag, commit
    )
    ci_url = find_successful_tagged_ci(tag, commit)
    changes = read_release_changes(
        Path(os.environ["GITHUB_WORKSPACE"]) / "CHANGELOG.md", tag
    )
    run_marker = f"<!-- verslot-release-run:{os.environ['GITHUB_RUN_ID']} {' '.join(digests)} -->"
    notes_path = runner_temp / "verslot-release-notes.md"
    write_release_notes(notes_path, tag, commit, changes, ci_url, run_marker, evidence)

    release = find_release(tag)
    if release is None:
        run_release_command(
            "create",
            tag,
            "--draft",
            "--verify-tag",
            "--title",
            f"Verslot {tag}",
            "--notes-file",
            notes_path,
            error_message="Could not create the Release draft",
        )
        # A new draft may not appear in the releases list immediately.
        for attempt in range(10):
            release = find_release(tag)
            if release is not None:
                break
            if attempt < 9:
                time.sleep(1)

    if release is None or not release["draft"] or release["tag_name"] != tag:
        raise RuntimeError("The Release is not a draft for this tag")
    if run_marker not in (release.get("body") or ""):
        raise RuntimeError(
            "The existing draft belongs to different artifacts or a different workflow run"
        )

    existing = {asset["name"] for asset in release["assets"] if asset is not None}
    if not existing.issubset(files):
        raise RuntimeError("The draft contains unexpected assets")
    if existing:
        with tempfile.TemporaryDirectory(
            prefix="verslot-existing-assets-", dir=runner_temp
        ) as download_directory:
            for name in sorted(existing):
                run_release_command(
                    "download",
                    tag,
                    "--pattern",
                    name,
                    "--dir",
                    download_directory,
                    error_message=f"Could not download existing asset {name}",
                )
                if sha256(Path(download_directory) / name) != sha256(files[name]):
                    raise RuntimeError(f"Existing asset differs from this run: {name}")

    missing = [path for name, path in files.items() if name not in existing]
    if missing:
        release = find_release(tag)
        if release is None or not release["draft"]:
            raise RuntimeError("The Release is no longer a draft")
        run_release_command(
            "upload", tag, *missing, error_message="Could not upload all Release assets"
        )

    release = find_release(tag)
    names = (
        [asset["name"] for asset in release["assets"] if asset is not None]
        if release
        else []
    )
    if (
        release is None
        or not release["draft"]
        or len(names) != len(files)
        or set(names) != files.keys()
    ):
        raise RuntimeError("The draft does not contain the expected release assets")
    print(f"Draft Release {tag} is ready for manual review.")


if __name__ == "__main__":
    create_release_draft()
