"""Reconcile the App's single release branch and PR from a clean main checkout."""

import json
import os
import re
import subprocess
import sys
from pathlib import Path

from create_release_draft import find_release

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from bump_version import read_cargo_version
from git_repository import find_release_baseline

BRANCH = "release/next"
REF = f"refs/heads/{BRANCH}"
BOT = "verslot-release[bot]"
FILES = ("Cargo.toml", "Cargo.lock", "CHANGELOG.md")


def run(*args):
    return subprocess.check_output(args, encoding="utf-8").strip()


def api(path, *args):
    return json.loads(run("gh", "api", f"repos/{os.environ['GITHUB_REPOSITORY']}/{path}", *args))


def validate_branch(sha, email):
    # The release branch ruleset also restricts writes to the App.
    metadata = run("git", "show", "-s", "--format=%ae%n%ce%n%s%n%P", sha).splitlines()
    if (len(metadata) != 4 or metadata[:2] != [email, email]
            or not re.fullmatch(r"chore\(release\): prepare v\d+\.\d+\.\d+", metadata[2])
            or not re.fullmatch("[0-9a-f]{40}", metadata[3])):
        raise RuntimeError("Unexpected release branch commit. Inspect it before retrying.")
    run("git", "merge-base", "--is-ancestor", metadata[3], "HEAD")
    if set(run("git", "diff", "--name-only", metadata[3], sha).splitlines()) != set(FILES):
        raise RuntimeError("Unexpected files on release branch")


def update(result, previous, email):
    repo = os.environ["GITHUB_REPOSITORY"]
    owner = repo.split("/")[0]
    prs = api(f"pulls?state=open&base=main&head={owner}:{BRANCH}")
    if len(prs) > 1 or any(
        pr["user"]["login"] != BOT or pr["head"]["repo"]["full_name"] != repo
        for pr in prs
    ):
        raise RuntimeError("Unexpected release PR owner or duplicate PR")
    pr = prs[0] if prs else None
    remote = run("git", "ls-remote", "origin", REF)
    sha = remote.split()[0] if remote else ""
    if pr and pr["head"]["sha"] != sha:
        raise RuntimeError("Release branch changed during preparation")
    if sha:
        run("git", "fetch", "--no-tags", "origin", sha)
        validate_branch(sha, email)
    lease = f"--force-with-lease={REF}:{sha}"
    if result["status"] == "no_release":
        if pr:
            api(f"pulls/{pr['number']}", "-X", "PATCH", "-f", "state=closed")
        if sha:
            run("git", "push", lease, "origin", f":{REF}")
        return

    title = f"chore(release): prepare v{result['version']}"
    url = f"{os.environ['GITHUB_SERVER_URL']}/{repo}"
    body = (f"{result['release_notes']}\n\n---\nPrevious version: {previous}\n\n"
            f"Compare: {url}/compare/{previous}...main\n\n"
            "This PR is automatically maintained. Merging it triggers the release workflow.")
    run("git", "add", "--", *FILES)
    # Set title before pushing so the synchronize event sees the new version.
    if pr and (pr["title"] != title or pr["body"] != body):
        api(f"pulls/{pr['number']}", "-X", "PATCH", "-f", f"title={title}", "-f", f"body={body}")
    if not sha or run("git", "rev-parse", f"{sha}^") != run("git", "rev-parse", "HEAD") or (
        run("git", "write-tree") != run("git", "rev-parse", f"{sha}^{{tree}}")
    ):
        run("git", "-c", f"user.name={BOT}", "-c", f"user.email={email}", "commit", "-m", title)
        run("git", "push", lease, "origin", f"HEAD:{REF}")
    if not pr:
        pr = api("pulls", "-f", "base=main", "-f", f"head={BRANCH}", "-f",
                 f"title={title}", "-f", f"body={body}")
    if not any(label["name"] == "release" for label in pr["labels"]):
        api(f"issues/{pr['number']}/labels", "-f", "labels[]=release")


def main():
    root = Path.cwd()
    previous, baseline = find_release_baseline(root)
    current = read_cargo_version(Path("Cargo.toml").read_text(encoding="utf-8"))
    release = find_release(previous)
    # A failed publication blocks new preparation until it succeeds or a
    # maintainer explicitly retires that immutable tag.
    abandoned = os.environ.get("ABANDONED_RELEASE_TAG") == previous
    if current != baseline or (not abandoned and (not release or release["draft"])):
        print("Waiting for the pending release. Publication will refresh main.")
        return
    result = json.loads(run(sys.executable, "scripts/main.py", "pre-release", "--json"))
    if result["status"] == "already_prepared":
        return
    if result["status"] not in ("prepared", "no_release"):
        raise RuntimeError("Unexpected preparation result")
    if run("git", "ls-remote", "origin", "refs/heads/main").split()[0] != run("git", "rev-parse", "HEAD"):
        print("A newer main update superseded this run.")
        return
    user_id = run("gh", "api", "users/verslot-release%5Bbot%5D", "--jq", ".id")
    update(result, previous, f"{user_id}+{BOT}@users.noreply.github.com")


if __name__ == "__main__":
    main()
