"""Validate release artifacts and tag, verify and publish a GitHub Release."""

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
        artifact_digests.append(f"{digest}/{sha256(evidence_path)}")
    installer = artifact_root / "verslot-x86_64-pc-windows-msvc" / "install.ps1"
    source = Path(os.environ["GITHUB_WORKSPACE"]) / "scripts" / "install.ps1"
    if installer.read_bytes() != source.read_bytes():
        raise RuntimeError("Installer does not match the tagged source")
    files[installer.name] = installer
    artifact_digests.append(sha256(installer))
    return files, artifact_digests


def create_git_object(path, **fields):
    result = subprocess.run(
        ["gh", "api", f"repos/{os.environ['GITHUB_REPOSITORY']}/git/{path}",
         "--input", "-"], input=json.dumps(fields), capture_output=True,
        encoding="utf-8", check=True,
    )
    return json.loads(result.stdout)


def ensure_tag(tag, commit):
    refs = fetch_github_json(f"git/matching-refs/tags/{tag}")
    if not any(ref["ref"] == f"refs/tags/{tag}" for ref in refs):
        obj = create_git_object(
            "tags", tag=tag, message=f"Release {tag}", object=commit, type="commit"
        )
        create_git_object("refs", ref=f"refs/tags/{tag}", sha=obj["sha"])
    verify_tag(tag, commit)


def verify_tag(tag, commit):
    remote = fetch_github_json(f"git/ref/tags/{tag}")["object"]
    if remote["type"] != "tag":
        raise RuntimeError("Expected an annotated release tag")
    remote = fetch_github_json(f"git/tags/{remote['sha']}")["object"]
    if remote["type"] != "commit" or remote["sha"] != commit:
        raise RuntimeError("The remote tag no longer points to the workflow commit")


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


def run_release_command(*arguments, error_message):
    result = subprocess.run(
        ["gh", "release", *arguments, "--repo", os.environ["GITHUB_REPOSITORY"]],
        check=False,
    )
    if result.returncode:
        raise RuntimeError(error_message)


def create_release_draft():
    tag = "v" + os.environ["RELEASE_VERSION"]
    previous = os.environ["PREVIOUS_TAG"]
    commit = os.environ["BUILD_SHA"]
    if not all(re.fullmatch(STABLE_TAG, value) for value in (tag, previous)):
        raise RuntimeError("Expected stable versions")
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise RuntimeError("Expected the squash commit SHA")

    runner_temp = Path(os.environ["RUNNER_TEMP"])
    files, digests = read_release_artifacts(
        runner_temp / "verslot-artifacts", tag, commit
    )
    changes = read_release_changes(
        Path(os.environ["GITHUB_WORKSPACE"]) / "CHANGELOG.md", tag
    )
    url = f"{os.environ['GITHUB_SERVER_URL']}/{os.environ['GITHUB_REPOSITORY']}"
    run_id = os.environ["GITHUB_RUN_ID"]
    fingerprint = hashlib.sha256(f"{run_id} {' '.join(digests)}".encode()).hexdigest()
    marker = f"<!-- verslot-release-run:{fingerprint} -->"
    notes = f"{changes}\n\nFull Changelog: {url}/compare/{previous}...{tag}\n\n{marker}"
    notes_path = runner_temp / "verslot-release-notes.md"
    notes_path.write_text(notes, encoding="utf-8", newline="\n")
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as summary:
        print(f"## {tag}\n\nCommit: {commit}\n\n[PR checks]({url}/pull/"
              f"{os.environ['PR_NUMBER']}/checks) · [Build]({url}/actions/runs/{run_id})",
              file=summary)
    ensure_tag(tag, commit)
    release = find_release(tag)
    if release is None:
        run_release_command(
            "create",
            tag,
            "--draft",
            "--verify-tag",
            "--title",
            tag,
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

    def verify_metadata(item):
        if not item or item["tag_name"] != tag or item["name"] != tag or item["prerelease"]:
            raise RuntimeError("Unexpected Release metadata")
        if (item.get("body") or "").replace("\r\n", "\n").rstrip() != notes:
            raise RuntimeError("Release notes differ or belong to different artifacts or a different workflow run")

    verify_metadata(release)
    existing = {asset["name"] for asset in release["assets"]}
    if not existing.issubset(files) or len(existing) != len(release["assets"]):
        raise RuntimeError("Unexpected or duplicate assets")
    missing = [path for name, path in files.items() if name not in existing]
    if missing and not release["draft"]:
        raise RuntimeError("Published Release is missing assets")

    # Verify existing bytes before resuming an upload, then verify all seven
    # server-side assets before making the draft public.
    def verify_assets(item):
        for asset in item["assets"]:
            name = asset["name"]
            expected = sha256(files[name])
            if asset.get("digest"):
                if asset["digest"] != f"sha256:{expected}":
                    raise RuntimeError(f"Existing asset differs from this run: {name}")
                continue
            with tempfile.TemporaryDirectory(dir=runner_temp) as directory:
                run_release_command(
                    "download", tag, "--pattern", name, "--dir", directory,
                    error_message=f"Could not download existing asset {name}",
                )
                if sha256(Path(directory) / name) != expected:
                    raise RuntimeError(f"Existing asset differs from this run: {name}")

    if missing:
        verify_assets(release)
        run_release_command(
            "upload", tag, *missing, error_message="Could not upload all Release assets"
        )
        release = find_release(tag)
        verify_metadata(release)
    names = [asset["name"] for asset in release["assets"]]
    if len(names) != len(files) or set(names) != files.keys():
        raise RuntimeError("The Release does not contain the expected assets")
    verify_assets(release)
    verify_tag(tag, commit)
    if release["draft"]:
        run_release_command(
            "edit", tag, "--draft=false", "--latest",
            error_message="Could not publish the verified draft",
        )
        published = find_release(tag)
        verify_metadata(published)
        if published["draft"]:
            raise RuntimeError("Release is still a draft")
    print(f"Verified public Release {tag}.")


if __name__ == "__main__":
    create_release_draft()
