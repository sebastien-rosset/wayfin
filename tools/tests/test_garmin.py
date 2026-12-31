"""Tests for tools/garmin.py, which builds the watch app (ADR-0043). No SDK is needed."""

import pathlib
import sys
import tempfile
import time
import types
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))

import garmin  # noqa: E402


class Sdk(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.home = pathlib.Path(folder.name)
        self.sdk = self.home / "sdk"
        (self.sdk / "bin").mkdir(parents=True)
        self.key = self.home / ".Garmin" / "developer_key.der"
        self.key.parent.mkdir()
        self.key.write_bytes(b"key")

    def test_the_sdk_of_the_environment(self):
        self.assertEqual(garmin.find_sdk({"CONNECTIQ_SDK": str(self.sdk)}, self.home, "linux"), self.sdk)

    def test_the_sdk_the_manager_has_as_current(self):
        for platform, place in garmin.MANAGER.items():
            config = self.home / place / "current-sdk.cfg"
            config.parent.mkdir(parents=True, exist_ok=True)
            config.write_text(f"{self.sdk}\n")
            self.assertEqual(garmin.find_sdk({}, self.home, platform), self.sdk)

    def test_the_download_tools_choice_is_found_on_a_mac(self):
        config = self.home / ".Garmin/ConnectIQ" / "current-sdk.cfg"
        config.parent.mkdir(parents=True)
        config.write_text(f"{self.sdk}\n")
        self.assertEqual(garmin.find_sdk({}, self.home, "darwin"), self.sdk)

    def test_on_a_mac_the_compiler_is_shown_the_downloaded_devices(self):
        downloaded = self.home / ".Garmin/ConnectIQ/Devices/fenix847mm"
        downloaded.mkdir(parents=True)
        expected = self.home / "Library/Application Support/Garmin/ConnectIQ/Devices/fenix847mm"
        garmin.link_devices(self.home, "linux")
        self.assertFalse(expected.exists())
        garmin.link_devices(self.home, "darwin")
        garmin.link_devices(self.home, "darwin")
        self.assertTrue(expected.is_dir())

    def test_devices_of_garmins_own_manager_are_left_alone(self):
        (self.home / ".Garmin/ConnectIQ/Devices/fenix847mm").mkdir(parents=True)
        own = self.home / "Library/Application Support/Garmin/ConnectIQ/Devices"
        (own / "venu").mkdir(parents=True)
        garmin.link_devices(self.home, "darwin")
        self.assertFalse(own.is_symlink())
        self.assertEqual([p.name for p in own.iterdir()], ["venu"])

    def test_an_empty_folder_the_simulator_made_is_replaced(self):
        (self.home / ".Garmin/ConnectIQ/Fonts/Roboto").mkdir(parents=True)
        wanted = self.home / "Library/Application Support/Garmin/ConnectIQ/Fonts"
        wanted.mkdir(parents=True)
        garmin.link_devices(self.home, "darwin")
        self.assertTrue((wanted / "Roboto").is_dir())

    def test_no_sdk_and_a_wrong_one_are_said(self):
        with self.assertRaises(garmin.Problem):
            garmin.find_sdk({}, self.home, "linux")
        with self.assertRaises(garmin.Problem):
            garmin.find_sdk({"CONNECTIQ_SDK": str(self.home / "nowhere")}, self.home, "linux")

    def test_no_key_is_said(self):
        self.assertEqual(garmin.find_key({}, self.home), self.key)
        self.key.unlink()
        with self.assertRaises(garmin.Problem):
            garmin.find_key({}, self.home)

    def test_the_manifest_has_the_default_device(self):
        self.assertIn(garmin.DEVICE, garmin.products(garmin.APP / "manifest.xml"))

    def test_compile_commands(self):
        build = garmin.compile_command(self.sdk, self.key, "build", "fenix847mm", "linux")
        self.assertEqual(build[0], str(self.sdk / "bin" / "monkeyc"))
        self.assertIn("-d", build)
        self.assertNotIn("-t", build)
        self.assertIn("-t", garmin.compile_command(self.sdk, self.key, "test", "fenix847mm", "linux"))
        package = garmin.compile_command(self.sdk, self.key, "package", "fenix847mm", "win32")
        self.assertEqual(package[0], str(self.sdk / "bin" / "monkeyc.bat"))
        self.assertNotIn("-d", package)
        self.assertIn("-e", package)

    def test_only_a_clear_pass_passes(self):
        self.assertTrue(garmin.passed("Test: a\nPASSED (passed=4, failed=0, errors=0)\n"))
        self.assertFalse(garmin.passed("FAILED (passed=3, failed=1, errors=0)\n"))
        self.assertFalse(garmin.passed(""))

    def test_a_failing_compiler_stops_the_run(self):
        env = {"CONNECTIQ_SDK": str(self.sdk)}
        calls = []

        def failing(command, **_):
            calls.append(command)
            return types.SimpleNamespace(returncode=1, stdout="", stderr="")

        with self.assertRaises(garmin.Problem):
            garmin.run("test", garmin.DEVICE, env, self.home, "linux", execute=failing)
        self.assertEqual(len(calls), 1)

    def simulator(self, reports, status=0, kind="test"):
        """Runs the tests against a monkeydo that prints `reports` in turn."""
        left, started = list(reports), []

        def execute(command, **_):
            out = left.pop(0) if command[0].endswith("monkeydo") else ""
            code = status if command[0].endswith("monkeydo") else 0
            return types.SimpleNamespace(returncode=code, stdout=out, stderr="")

        garmin.run(kind, garmin.DEVICE, {"CONNECTIQ_SDK": str(self.sdk)}, self.home, "linux",
                   execute=execute, start=started.append, wait=lambda _: None)
        return left, started

    def test_a_simulator_that_is_running_is_not_started_again(self):
        _, started = self.simulator(["PASSED (passed=4, failed=0, errors=0)"])
        self.assertEqual(started, [])

    def test_the_simulator_is_started_once_and_waited_for(self):
        left, started = self.simulator(["", "", "PASSED (passed=4, failed=0, errors=0)"])
        self.assertEqual(started, [[str(self.sdk / "bin" / "connectiq")]])
        self.assertEqual(left, [])

    def test_a_failing_report_is_not_tried_again(self):
        with self.assertRaises(garmin.Problem):
            self.simulator(["FAILED (passed=3, failed=1, errors=0)", "PASSED"])

    def test_the_report_decides_not_monkeydos_exit_status(self):
        self.simulator(["PASSED (passed=4, failed=0, errors=0)"], status=1)

    def test_a_simulator_that_never_answers_fails(self):
        with self.assertRaises(garmin.Problem):
            self.simulator([""] * garmin.TRIES)

    def test_run_starts_the_simulator_when_none_answers(self):
        left, started = self.simulator(["Unable to connect to simulator.\n", ""], kind="run")
        self.assertEqual(started, [[str(self.sdk / "bin" / "connectiq")]])
        self.assertEqual(left, [])

    def test_run_uses_a_simulator_that_is_running(self):
        _, started = self.simulator([""], kind="run")
        self.assertEqual(started, [])

    def test_run_gives_up_on_a_simulator_that_never_answers(self):
        with self.assertRaises(garmin.Problem):
            self.simulator(["Unable to connect to simulator.\n"] * garmin.TRIES, kind="run")

    def test_an_unknown_device_is_refused(self):
        env = {"CONNECTIQ_SDK": str(self.sdk)}
        with self.assertRaises(garmin.Problem):
            garmin.run("build", "toaster", env, self.home, "linux", execute=None)


# SPEC-0232, criterion 5: the app says which build it is.
class Build(unittest.TestCase):

    def test_the_stamp_names_the_commit_and_the_time(self):
        text = garmin.build_stamp("1a2b3c4", time.struct_time((2026, 12, 30, 12, 5, 0, 2, 364, 0)), False)
        self.assertIn('const BUILD = "1a2b3c4 12-30 12:05";', text)

    def test_the_stamp_is_written_into_the_sources(self):
        with tempfile.TemporaryDirectory() as folder:
            app = pathlib.Path(folder)
            garmin.write_stamp(app, "abc", False)
            self.assertIn('BUILD = "abc ', (app / "source" / "generated" / "Build.mc").read_text())

    def test_only_a_build_for_the_simulator_leaves_the_radio_alone(self):
        # The simulator of a Mac crashes on the first Bluetooth call.
        now = time.localtime()
        for kind, simulated in (("run", "true"), ("test", "true"), ("build", "false"), ("package", "false")):
            text = garmin.build_stamp("abc", now, garmin.simulated(kind))
            self.assertIn(f"const SIMULATED = {simulated};", text, kind)


if __name__ == "__main__":
    unittest.main()
