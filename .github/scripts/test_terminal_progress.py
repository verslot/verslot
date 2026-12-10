"""Regression checks for the native terminal acceptance parser."""

import unittest

import check_terminal_progress as checker


class ReporterOutputTests(unittest.TestCase):
    def output(self, mode):
        target = "node@18.20.8"
        if mode == "pty":
            stages = f"⠋  Preparing node@18\r\x1b[2K⠙  Preparing {target}\r"
            amounts = (
                f"\x1b[36m⠋\x1b[0m  Downloading {target} 1.02 kB\r"
                f"\x1b[36m⠙\x1b[0m  Downloading {target} 1.02 kB\r"
                f"Downloading {target} {'█' * 13}{'░' * 11} 50%  2.05 kB/4.10 kB\r"
                f"Downloading {target} {'█' * 24} 100%  4.10 kB/4.10 kB\r"
                f"⠹  Downloading {target} 4.10 kB\r"
            )
            ending = f"\x1b[2K   Downloaded {target} 4.10 kB\n⠹  Installing {target}\r\x1b[2K"
        else:
            stages = (
                f"   Preparing node@18\n   Preparing {target}\n   Downloading {target}\n"
            )
            amounts = (
                "Downloaded 1.02 kB\n"
                "Downloaded 2.05 kB/4.10 kB (50%)\n"
                "Downloaded 4.10 kB/4.10 kB (100%)\n"
                "Downloaded 4.10 kB\n"
            )
            ending = f"   Downloaded {target} 4.10 kB\n   Installing {target}"
        return f"{stages}{amounts}{ending}\nstage output smoke complete\n"

    def check(self, mode, output):
        checker.check_output(checker.TESTS[0], mode, "1 passed; 0 failed", output)

    def test_accepts_target_bearing_terminal_and_redirected_progress(self):
        for mode in ["pty", "redirected"]:
            with self.subTest(mode=mode):
                self.check(mode, self.output(mode))

    def test_rejects_missing_preparation_or_target(self):
        for mode in ["pty", "redirected"]:
            for removed in ["Preparing node@18", " node@18.20.8"]:
                with (
                    self.subTest(mode=mode, removed=removed),
                    self.assertRaises(AssertionError),
                ):
                    self.check(mode, self.output(mode).replace(removed, ""))

    def test_rejects_a_spinner_that_does_not_advance_at_the_same_byte_count(self):
        output = self.output("pty").replace("⠙", "⠋")
        with self.assertRaisesRegex(AssertionError, "Spinner did not advance"):
            self.check("pty", output)

    def test_rejects_unscaled_byte_counts(self):
        for mode in ["pty", "redirected"]:
            with self.subTest(mode=mode), self.assertRaises(AssertionError):
                self.check(mode, self.output(mode).replace("1.02 kB", "1024 bytes"))

    def test_requires_clearing_the_installation_progress(self):
        output = self.output("pty").replace(
            "\x1b[2K\nstage output smoke complete", "\nstage output smoke complete"
        )
        with self.assertRaisesRegex(AssertionError, "Installation progress was not cleared"):
            self.check("pty", output)

    def test_requires_a_completed_download_summary(self):
        for mode in ["pty", "redirected"]:
            output = self.output(mode).replace("   Downloaded node@18.20.8 4.10 kB\n", "")
            with self.subTest(mode=mode), self.assertRaisesRegex(
                AssertionError, "Missing completed download summary"
            ):
                self.check(mode, output)


if __name__ == "__main__":
    unittest.main()
