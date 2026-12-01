"""Run project maintenance commands with Python 3.11 or later."""

import sys

# A dry run must not create __pycache__ directories.
sys.dont_write_bytecode = True

import argparse
from io import TextIOWrapper
from pathlib import Path

from logger import logger
from pre_release import prepare_release


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    pre_release = commands.add_parser("pre-release", help="prepare the next release")
    pre_release.add_argument(
        "--dry-run", action="store_true", help="preview without writing files"
    )
    arguments = parser.parse_args()
    try:
        prepare_release(Path(__file__).resolve().parents[1], arguments.dry_run)
    except (OSError, ValueError, RuntimeError) as error:
        logger.info(f"Error: {error}", stderr=True)
        return 1
    return 0


if __name__ == "__main__":
    for stream in (sys.stdout, sys.stderr):
        if isinstance(stream, TextIOWrapper):
            stream.reconfigure(encoding="utf-8")
    sys.exit(main())
