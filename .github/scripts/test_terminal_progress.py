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
                f"⠋  Downloading {target}\n   {'█' * 12}{'░' * 12}  50%  \x1b[90m2.05 kB / 4.10 kB\x1b[0m\r"
                f"⠙  Downloading {target}\n   {'█' * 24}  100%  4.10 kB / 4.10 kB\r"
                f"⠹  Downloading {target} 4.10 kB\r"
            )
            ending = f"\x1b[2K⠹  Installing {target}\r\x1b[2K"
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

    def test_download_summary_only_in_redirected_logs(self):
        summary = "   Downloaded node@18.20.8 4.10 kB\n"
        with self.assertRaisesRegex(AssertionError, "Missing completed download summary"):
            self.check("redirected", self.output("redirected").replace(summary, ""))
        with self.assertRaisesRegex(AssertionError, "retained a download summary"):
            self.check("pty", summary + self.output("pty"))


class InstallationOutputTests(unittest.TestCase):
    def test_requires_both_install_and_duplicate_results(self):
        installed = "✔  Installed node@22.0.0\n"
        duplicate = "   Already installed node@22.0.0\n"
        stderr = (
            "Preparing node@22.0.0\nDownloading node@22.0.0\n"
            "Downloaded 100 B/100 B (100%)\nDownloaded 100 B\n"
            "Downloaded node@22.0.0 100 B\nInstalling node@22.0.0\n"
            "expected invalid archive failure: invalid archive\n" * 2
        )
        for mode in ["pty", "redirected"]:
            with self.subTest(mode=mode):
                progress = stderr
                if mode == "pty":
                    progress = "⠋\r\x1b[2K" + stderr.replace("Downloaded node@22.0.0 100 B\n", "")
                stdout = (installed + duplicate) * 2 + "1 passed; 0 failed"
                checker.check_output(checker.TESTS[1], mode, stdout, progress)
                for missing in [installed, duplicate]:
                    with self.assertRaisesRegex(AssertionError, "duplicate results"):
                        checker.check_output(
                            checker.TESTS[1], mode, stdout.replace(missing, "", 1), progress
                        )


if __name__ == "__main__":
    unittest.main()
