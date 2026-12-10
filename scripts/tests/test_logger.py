"""Verify logging records, console styles, and output streams."""

from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
import logging
from pathlib import Path
import sys
import unittest
from unittest.mock import patch


sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from logger import Logger, logger


class TerminalOutput(StringIO):
    def isatty(self):
        return True


class LoggerTests(unittest.TestCase):
    def test_info_accepts_custom_prefix_and_stream(self):
        output, errors = StringIO(), StringIO()
        with redirect_stdout(output), redirect_stderr(errors):
            logger.info("First line\nSecond line", extra={"prefix": "> ", "stderr": True})
        self.assertEqual(output.getvalue(), "")
        self.assertEqual(errors.getvalue(), "> First line\n  Second line\n")

    def test_command_displays_shell_prompt_on_stdout(self):
        output = StringIO()
        with redirect_stdout(output):
            logger.command("git status")
        self.assertEqual(output.getvalue(), "$ git status\n")

    def test_both_styles_preserve_multiline_output_and_indentation(self):
        for write_message in (logger.info, logger.dim):
            with self.subTest(method=write_message.__name__):
                output, errors = StringIO(), StringIO()
                with redirect_stdout(output), redirect_stderr(errors):
                    write_message("first line\n\n  nested line")
                self.assertEqual(output.getvalue(), "  first line\n  \n    nested line\n")
                self.assertEqual(errors.getvalue(), "")

    def test_empty_messages_and_windows_line_endings(self):
        for message, expected in (
            ("", "  \n"),
            ("first\r\nsecond\r\n", "  first\n  second\n"),
        ):
            with self.subTest(message=message):
                output = StringIO()
                with redirect_stdout(output):
                    logger.info(message)
                self.assertEqual(output.getvalue(), expected)

    def test_ordinary_output_can_use_stderr(self):
        output, errors = StringIO(), StringIO()
        with redirect_stdout(output), redirect_stderr(errors):
            logger.info("Error: Version mismatch\nReview Cargo.toml", stderr=True)
        self.assertEqual(errors.getvalue(), "  Error: Version mismatch\n  Review Cargo.toml\n")
        self.assertEqual(output.getvalue(), "")

    def test_messages_remain_literal_and_unwrapped(self):
        message = "[red]" + "long changelog entry " * 20 + "[/red]"
        for write_message in (logger.info, logger.dim):
            with self.subTest(method=write_message.__name__):
                output = StringIO()
                with redirect_stdout(output):
                    write_message(message)
                self.assertEqual(output.getvalue(), f"  {message}\n")

    def test_dim_matches_node_faint_intensity_style(self):
        output = TerminalOutput()
        with patch("logger.os.environ", {"TERM": "xterm"}):
            with redirect_stdout(output):
                logger.info("Ordinary output")
                logger.dim("Secondary output\nSecond line")
        self.assertEqual(
            output.getvalue(),
            "  Ordinary output\n\x1b[2m  Secondary output\n  Second line\x1b[22m\n",
        )

    def test_style_extra_formats_prefix_and_message(self):
        for style, start, reset in (
            ("dim", 2, 22),
            ("green", 32, 39),
            ("yellow", 33, 39),
            ("red", 31, 39),
            ("cyan", 36, 39),
        ):
            with self.subTest(style=style):
                output = TerminalOutput()
                with patch("logger.os.environ", {"TERM": "xterm"}):
                    with redirect_stdout(output):
                        logger.info("Message", extra={"prefix": "> ", "style": style})
                self.assertEqual(output.getvalue(), f"\x1b[{start}m> Message\x1b[{reset}m\n")

    def test_no_color_and_dumb_terminals_disable_gray(self):
        for environment in ({"NO_COLOR": "1"}, {"TERM": "dumb"}):
            with self.subTest(environment=environment):
                output = TerminalOutput()
                with patch("logger.os.environ", {"TERM": "xterm", **environment}):
                    with redirect_stdout(output):
                        logger.dim("Secondary output")
                self.assertEqual(output.getvalue(), "  Secondary output\n")

    def test_both_styles_emit_standard_logging_records(self):
        backend = logging.getLogger("verslot.scripts")
        with redirect_stdout(StringIO()):
            with patch.object(backend, "handle", wraps=backend.handle) as emit_record:
                logger.info("Ordinary output")
                logger.dim("Secondary output")
        records = [call.args[0] for call in emit_record.call_args_list]
        self.assertEqual([record.levelno for record in records], [logging.INFO, logging.INFO])
        self.assertEqual([getattr(record, "style", "") for record in records], ["", "dim"])
        self.assertEqual(
            [record.getMessage() for record in records],
            ["Ordinary output", "Secondary output"],
        )

    def test_repeated_initialization_does_not_duplicate_output_or_change_root_logger(self):
        root = logging.getLogger()
        handlers, level = root.handlers[:], root.level
        output = StringIO()
        with redirect_stdout(output):
            Logger().info("Once")
            Logger().dim("Twice")
        self.assertEqual(output.getvalue(), "  Once\n  Twice\n")
        self.assertEqual(root.handlers, handlers)
        self.assertEqual(root.level, level)
