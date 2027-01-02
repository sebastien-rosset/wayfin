"""tools/android_sdk.py: what it installs, and that it installs nothing under unaccepted licences."""

import os
import pathlib
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))

import android_sdk  # noqa: E402

PACKAGES = "platforms/android-1\nndk/2.0.0\n"


class AndroidSdk(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.sdk = pathlib.Path(self.directory.name)

    def install(self, package):
        (self.sdk / package).mkdir(parents=True)
        (self.sdk / package / "package.xml").touch()

    def run_main(self, accepted=None, installs=True):
        environment = {"ANDROID_HOME": str(self.sdk), "ANDROID_SDK_PACKAGES": PACKAGES}
        if accepted:
            environment["ANDROID_SDK_ACCEPT_LICENSES"] = accepted

        def cli(command, **_):
            if installs:
                for package in command[command.index("install") + 1:]:
                    self.install(package)

        with mock.patch.dict(os.environ, environment, clear=True), \
                mock.patch("shutil.which", return_value="android"), \
                mock.patch("subprocess.run", side_effect=cli) as run:
            android_sdk.main()
        return run

    def test_installs_only_what_is_missing_without_metrics(self):
        self.install("ndk/2.0.0")
        command = self.run_main(accepted="1").call_args.args[0]
        self.assertEqual(command[1], "--no-metrics")
        self.assertEqual(command[command.index("install") + 1:], ["platforms/android-1"])

    def test_asks_for_the_licences(self):
        with self.assertRaisesRegex(SystemExit, "ANDROID_SDK_ACCEPT_LICENSES=1"):
            self.run_main()

    def test_nothing_to_install_needs_no_licences(self):
        self.install("ndk/2.0.0")
        self.install("platforms/android-1")
        self.run_main().assert_not_called()

    def test_fails_when_a_package_did_not_arrive(self):
        with self.assertRaisesRegex(SystemExit, "not installed"):
            self.run_main(accepted="1", installs=False)


if __name__ == "__main__":
    unittest.main()
