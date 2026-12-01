"""Provide ordinary, dim, and success output through standard-library logging."""

import logging
import os
import sys

ANSI_STYLES = {
    "dim": (2, 22),
    "green": (32, 39),
    "yellow": (33, 39),
    "red": (31, 39),
    "cyan": (36, 39),
}


class ConsoleFormatter(logging.Formatter):
    def format(self, record: logging.LogRecord) -> str:
        lines = super().format(record).splitlines() or [""]
        prefix = getattr(record, "prefix", "  ")
        text = prefix + "\n  ".join(lines)
        style = ANSI_STYLES.get(getattr(record, "style", ""))
        stream = sys.stderr if getattr(record, "stderr", False) else sys.stdout
        if (
            style
            and stream.isatty()
            and "NO_COLOR" not in os.environ
            and os.environ.get("TERM") != "dumb"
        ):
            start, reset = style
            return f"\x1b[{start}m{text}\x1b[{reset}m"
        return text


class ConsoleHandler(logging.StreamHandler):
    def emit(self, record: logging.LogRecord) -> None:
        self.stream = sys.stderr if getattr(record, "stderr", False) else sys.stdout
        super().emit(record)


class Logger:
    def __init__(self) -> None:
        self._logger = logging.getLogger("verslot.scripts")
        self._logger.setLevel(logging.INFO)
        self._logger.propagate = False
        if not self._logger.handlers:
            handler = ConsoleHandler()
            handler.setFormatter(ConsoleFormatter())
            self._logger.addHandler(handler)

    def info(
        self,
        message: str,
        *,
        stderr: bool = False,
        extra: dict[str, object] | None = None,
    ) -> None:
        self._logger.info(message, extra={"stderr": stderr, **(extra or {})})

    def dim(self, message: str, *, extra: dict[str, object] | None = None) -> None:
        self.info(message, extra={"style": "dim", **(extra or {})})

    def success(self, message: str) -> None:
        self.info(
            message,
            extra={"prefix": "✔ "},
        )

    def command(self, message: str) -> None:
        self.dim(message, extra={"prefix": "$ "})


logger = Logger()
