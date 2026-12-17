"""Run project maintenance commands with Python 3.11 or later."""

import sys

# A dry run must not create __pycache__ directories.
sys.dont_write_bytecode = True

import argparse
import json
from io import TextIOWrapper
from pathlib import Path

from logger import logger
from pre_release import prepare_release


def show_result(result: dict[str, str]) -> None:
    if result["status"] == "no_release":
        logger.info("No release needed.")
        return
    target_version = result["version"]
    if result["status"] == "already_prepared":
        logger.info(f"Release v{target_version} is already prepared; no files changed.")
        return
    project_version = result["previous_version"]
    tag = f"v{project_version}"
    level = result["bump"]
    section = result["release_notes"]
    logger.info(f"\nVersion: {project_version} → {target_version} ({level})")
    logger.info(f"Baseline: {tag}")
    logger.info(
        "\nFiles would be updated: \n  Cargo.toml \n  Cargo.lock \n  CHANGELOG.md"
    )
    logger.info("\nRelease notes:")
    logger.info(f"\n{section}")

    if result["status"] == "preview":
        logger.dim("\nDry run complete. No files changed.")
        return
    logger.info("")
    logger.success(f"Prepared release v{target_version}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    pre_release = commands.add_parser("pre-release", help="prepare the next release")
    pre_release.add_argument(
        "--dry-run", action="store_true", help="preview without writing files"
    )
    pre_release.add_argument("--json", action="store_true", help="emit a JSON result")
    arguments = parser.parse_args()
    try:
        result = prepare_release(Path(__file__).resolve().parents[1], arguments.dry_run)
    except (OSError, ValueError, RuntimeError) as error:
        logger.info(f"Error: {error}", stderr=True)
        return 1
    if arguments.json:
        print(json.dumps(result, ensure_ascii=False))
    else:
        show_result(result)
    return 0


if __name__ == "__main__":
    for stream in (sys.stdout, sys.stderr):
        if isinstance(stream, TextIOWrapper):
            stream.reconfigure(encoding="utf-8")
    sys.exit(main())
