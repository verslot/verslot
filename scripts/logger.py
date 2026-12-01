"""Provide ordinary and dim console output through standard-library logging."""

import logging
import os
import sys


class ConsoleFormatter(logging.Formatter):
    def format(self, record: logging.LogRecord) -> str:
        lines = super().format(record).splitlines() or [""]
        style = getattr(record, "style", "info")
        prefix = getattr(record, "prefix", "  ")
        text = prefix + "\n  ".join(lines)
        stream = sys.stderr if getattr(record, "stderr", False) else sys.stdout
        if (
            style == "dim"
            and stream.isatty()
            and "NO_COLOR" not in os.environ
            and os.environ.get("TERM") != "dumb"
        ):
            return f"\x1b[2m{text}\x1b[22m"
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
        self._logger.info(
            message, extra={"style": "info", "stderr": stderr, **(extra or {})}
        )

    def dim(self, message: str) -> None:
        self.info(message, extra={"style": "dim"})

    def command(self, message: str) -> None:
        self.info(message, extra={"prefix": "$ ", "style": "dim"})


logger = Logger()
