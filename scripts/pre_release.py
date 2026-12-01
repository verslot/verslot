"""Validate release state, preview changes, and write the three release files."""

import os
import shutil
import tempfile
from pathlib import Path

from bump_version import bump_version, read_cargo_version, replace_cargo_version
from conventional_commits import determine_release_level, parse_commits
from git_repository import find_release_baseline, read_commit_messages, read_git_output
from logger import logger
from update_changelog import (
    insert_release_section,
    render_release_notes,
    verify_prepared_changelog,
)


def write_release_files(updates: dict[Path, str], originals: dict[Path, bytes]) -> None:
    temporary_files = {}
    replaced_files = []
    try:
        for path, content in updates.items():
            descriptor, name = tempfile.mkstemp(
                prefix=f".{path.name}.", suffix=".tmp", dir=path.parent
            )
            temporary_files[path] = Path(name)
            with os.fdopen(descriptor, "wb") as temporary:
                temporary.write(content.encode("utf-8"))
            shutil.copymode(path, name)
        for path in updates:
            os.replace(temporary_files[path], path)
            replaced_files.append(path)
    except OSError:
        for path in reversed(replaced_files):
            temporary_files[path].write_bytes(originals[path])
            shutil.copymode(path, temporary_files[path])
            os.replace(temporary_files[path], path)
        raise
    finally:
        for path in temporary_files.values():
            path.unlink(missing_ok=True)


def prepare_release(repository: Path, dry_run: bool) -> None:
    originals = {}
    for name in ("Cargo.toml", "Cargo.lock", "CHANGELOG.md"):
        path = repository / name
        if path.is_symlink():
            raise ValueError(f"Expected a regular file: {name}")
        originals[path] = path.read_bytes()
    contents = {path.name: data.decode("utf-8") for path, data in originals.items()}
    project_version = read_cargo_version(contents["Cargo.toml"])
    if project_version != read_cargo_version(contents["Cargo.lock"]):
        raise ValueError("Verslot versions in Cargo.toml and Cargo.lock differ")
    tag, released_version = find_release_baseline(repository)
    commits = parse_commits(read_commit_messages(repository, tag))
    level = determine_release_level(commits)
    target_version = bump_version(released_version, level)
    if project_version not in (released_version, target_version):
        raise ValueError(
            f"Version mismatch: tag={tag}, project={project_version}, calculated={target_version}"
        )

    logger.command("pre-release --dry-run")

    if level == "none":
        logger.info("No release needed.")
        return
    if read_git_output(repository, "tag", "--list", f"v{target_version}").strip():
        raise ValueError(
            f"Tag v{target_version} already exists outside the release baseline history"
        )

    changes = render_release_notes(commits)
    if project_version == target_version:
        section = verify_prepared_changelog(
            contents["CHANGELOG.md"], target_version, changes
        )
        logger.info(f"Release v{target_version} is already prepared; no files changed.")
        logger.info(section)
        return

    changelog, section = insert_release_section(
        contents["CHANGELOG.md"], target_version, changes
    )
    updates = {
        repository / "Cargo.toml": replace_cargo_version(
            contents["Cargo.toml"], "[package]", target_version
        ),
        repository / "Cargo.lock": replace_cargo_version(
            contents["Cargo.lock"], "[[package]]", target_version
        ),
        repository / "CHANGELOG.md": changelog,
    }

    logger.info(f"\nVersion: {project_version} → {target_version} ({level})")
    logger.info(f"Baseline: {tag}")
    logger.info(
        "\nFiles would be updated: \n  Cargo.toml \n  Cargo.lock \n  CHANGELOG.md"
    )
    logger.info("\nRelease notes:")
    logger.info(f"\n{section}")

    if dry_run:
        logger.dim("\nDry run complete. No files changed.")
        return
    write_release_files(updates, originals)

    logger.info(f"Prepared release v{target_version}.")
