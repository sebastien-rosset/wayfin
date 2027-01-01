"""Fixture tests for tools/check-deps.py (ADR-0003, ADR-0014).

Each test builds a small throwaway workspace with the real crate names and fake external crates,
then runs the checker on it. Run: python3 -m unittest discover -s tools/tests
"""

import importlib.util
import pathlib
import subprocess
import sys
import tempfile
import textwrap
import unittest

HERE = pathlib.Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("check_deps", HERE.parent / "check-deps.py")
check_deps = importlib.util.module_from_spec(SPEC)
sys.modules["check_deps"] = check_deps
SPEC.loader.exec_module(check_deps)

# Internal dependencies of the minimal fixture workspace (mirrors the real one).
MEMBERS = {
    "config": [],
    "engine-api": [],
    "transport": [],
    "geodesy": [],
    "navcore": ["engine-api", "geodesy"],
    "ingest": ["engine-api", "navcore"],
    "chart": ["engine-api", "navcore"],
    "envstore": ["engine-api", "navcore"],
    "route": ["engine-api", "navcore", "geodesy", "chart", "envstore"],
    "chart-render": ["engine-api", "chart"],
    "engine": ["engine-api", "navcore", "chart", "route"],
    "cli": ["engine-api", "engine"],
}


class Fixture:
    def __init__(self, tmp: pathlib.Path):
        # Fake external crates live outside the workspace directory: Cargo makes any path
        # crate inside it a workspace member.
        self.root = tmp / "ws"
        self.vendor_dir = tmp / "vendor"
        self.root.mkdir()
        self.extra: dict[str, list[str]] = {name: [] for name in MEMBERS}
        self.vendor: dict[str, str] = {}
        self.allow: set[str] = set()

    def fake(self, name: str, body: str = "", package: str | None = None) -> None:
        """A fake external crate under vendor/<name>, outside the workspace directory."""
        self.vendor[name] = textwrap.dedent(f"""\
            [package]
            name = "{package or name}"
            version = "0.1.0"
            edition = "2024"
            """) + textwrap.dedent(body)

    def add(self, member: str, toml: str) -> None:
        self.extra[member].append(textwrap.dedent(toml))

    def write(self) -> None:
        r = self.root
        (r / "Cargo.toml").write_text('[workspace]\nresolver = "3"\nmembers = ["crates/*"]\n')
        for name, deps in MEMBERS.items():
            d = r / "crates" / name
            (d / "src").mkdir(parents=True)
            (d / "src" / "lib.rs").write_text("")
            lines = [f'[package]\nname = "{name}"\nversion = "0.0.0"\nedition = "2024"\n',
                     "[dependencies]"]
            lines += [f'{dep} = {{ path = "../{dep}" }}' for dep in deps]
            (d / "Cargo.toml").write_text("\n".join(lines) + "\n" + "\n".join(self.extra[name]))
        for name, manifest in self.vendor.items():
            d = self.vendor_dir / name
            (d / "src").mkdir(parents=True)
            (d / "src" / "lib.rs").write_text("")
            (d / "Cargo.toml").write_text(manifest)
        (r / "tools").mkdir()
        (r / "tools" / "allowed-deps.txt").write_text("\n".join(sorted(self.allow)) + "\n")
        subprocess.run(["cargo", "generate-lockfile", "--offline"], cwd=r, check=True,
                       capture_output=True)

    def errors(self) -> list[str]:
        self.write()
        return check_deps.check(self.root)


class CheckDepsTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.fx = Fixture(pathlib.Path(self._tmp.name))

    def tearDown(self):
        self._tmp.cleanup()

    def assertReaches(self, errors, core, forbidden):
        hits = [e for e in errors if e.startswith(f"core crate {core} reaches {forbidden} ")]
        self.assertTrue(hits, f"expected {core} -> {forbidden} in {errors}")
        return hits[0]

    def test_clean_workspace_passes(self):
        self.assertEqual(self.fx.errors(), [])

    def test_transitive_windowing_crate_reported_with_its_path(self):
        self.fx.fake("winit")
        self.fx.fake("plot-helper", '[dependencies]\nwinit = { path = "../winit" }\n')
        self.fx.allow |= {"plot-helper", "winit"}
        self.fx.add("navcore", 'plot-helper = { path = "../../../vendor/plot-helper" }\n')
        errors = self.fx.errors()
        msg = self.assertReaches(errors, "navcore", "winit")
        self.assertIn("navcore -> plot-helper -> winit", msg)
        self.assertReaches(errors, "route", "winit")  # inherited through navcore

    def test_dev_dependency_counts_only_for_the_crate_declaring_it(self):
        self.fx.fake("winit")
        self.fx.allow.add("winit")
        self.fx.add("geodesy", '[dev-dependencies]\nwinit = { path = "../../../vendor/winit" }\n')
        errors = self.fx.errors()
        self.assertReaches(errors, "geodesy", "winit")
        self.assertFalse([e for e in errors if e.startswith("core crate navcore")], errors)

    def test_optional_gpu_feature_is_caught(self):
        self.fx.fake("wgpu")
        self.fx.allow.add("wgpu")
        self.fx.add("chart", 'wgpu = { path = "../../../vendor/wgpu", optional = true }\n'
                             '[features]\nrender = ["dep:wgpu"]\n')
        self.assertReaches(self.fx.errors(), "chart", "wgpu")

    def test_wasm_only_transitive_browser_binding_is_allowed(self):
        self.fx.fake("wasm-bindgen")
        self.fx.fake("timezones", '[target.\'cfg(target_arch = "wasm32")\'.dependencies]\n'
                                  'wasm-bindgen = { path = "../wasm-bindgen" }\n')
        self.fx.allow |= {"timezones", "wasm-bindgen"}
        self.fx.add("envstore", 'timezones = { path = "../../../vendor/timezones" }\n')
        self.assertEqual(self.fx.errors(), [])

    def test_direct_browser_binding_in_core_is_rejected(self):
        self.fx.fake("wasm-bindgen")
        self.fx.allow.add("wasm-bindgen")
        self.fx.add("envstore", '[target.\'cfg(target_arch = "wasm32")\'.dependencies]\n'
                                'wasm-bindgen = { path = "../../../vendor/wasm-bindgen" }\n')
        errors = self.fx.errors()
        self.assertTrue([e for e in errors if "envstore depends directly on wasm-bindgen" in e],
                        errors)

    def test_feature_enabled_elsewhere_is_not_blamed_on_core(self):
        self.fx.fake("wgpu")
        self.fx.fake("lib2", '[dependencies]\nwgpu = { path = "../wgpu", optional = true }\n'
                             '[features]\ngpu = ["dep:wgpu"]\n')
        self.fx.allow |= {"lib2", "wgpu"}
        self.fx.add("chart", 'lib2 = { path = "../../../vendor/lib2" }\n')
        self.fx.add("engine", 'lib2 = { path = "../../../vendor/lib2", features = ["gpu"] }\n')
        errors = self.fx.errors()
        self.assertEqual([e for e in errors if e.startswith("core crate")], [])
        # The engine does ship it, which it may not (ADR-0003).
        self.assertTrue(errors and all(e.startswith("engine reaches wgpu ") for e in errors), errors)

    def test_external_crate_with_a_workspace_name_is_external(self):
        self.fx.fake("route", package="route")
        self.fx.add("ingest", 'route = { path = "../../../vendor/route" }\n')
        errors = self.fx.errors()
        self.assertIn("ingest depends on route, which is not in tools/allowed-deps.txt "
                      "(add it with a decision record)", errors)

    def test_only_the_engine_and_the_chart_compiler_may_use_the_stores(self):
        self.assertEqual(
            check_deps.RESTRICTED_INTERNAL["database"], {"chart-compiler", "engine"}
        )
        self.assertEqual(
            check_deps.RESTRICTED_INTERNAL_DEV["database"], {"chart-compiler", "engine"}
        )

    def test_renderer_reached_from_core_is_rejected(self):
        self.fx.add("route", 'chart-render = { path = "../chart-render" }\n')
        errors = self.fx.errors()
        self.assertIn("route depends on chart-render; only ['cli', 'head'] may", errors)
        self.assertReaches(errors, "route", "chart-render")

    def test_the_engine_may_use_the_renderer_in_its_tests_only(self):
        self.fx.add("engine", '''
            [dev-dependencies]
            chart-render = { path = "../chart-render" }
            ''')
        self.assertEqual(self.fx.errors(), [])

    def test_the_engine_may_not_depend_on_the_renderer(self):
        self.fx.add("engine", 'chart-render = { path = "../chart-render" }\n')
        self.assertIn("engine depends on chart-render; only ['cli', 'head'] may", self.fx.errors())

    def test_the_engine_reaches_no_gpu_or_windowing_crate(self):
        self.fx.fake("winit")
        self.fx.fake("wgpu")
        self.fx.allow.update({"winit", "wgpu"})
        self.fx.add("chart-render", 'wgpu = { path = "../../../vendor/wgpu" }\n')
        self.fx.add("route", 'winit = { path = "../../../vendor/winit" }\n')
        errors = self.fx.errors()
        self.assertTrue(any(e.startswith("engine reaches winit ") for e in errors), errors)
        self.assertFalse(any(e.startswith("engine reaches wgpu ") for e in errors), errors)

    def test_geodesy_depends_on_no_workspace_crate(self):
        self.fx.add("geodesy", 'engine-api = { path = "../engine-api" }\n')
        self.assertIn("geodesy may not depend on ['engine-api']", self.fx.errors())

    def test_engine_api_may_use_geodesy_and_config_only(self):
        self.fx.add("engine-api", 'geodesy = { path = "../geodesy" }\n'
                                  'config = { path = "../config" }\n')
        self.assertEqual(self.fx.errors(), [])

    def test_engine_api_may_not_depend_on_another_workspace_crate(self):
        self.fx.add("engine-api", 'transport = { path = "../transport" }\n')
        self.assertIn("engine-api may not depend on ['transport']", self.fx.errors())

    def test_the_cli_may_use_only_the_api_and_the_engine(self):
        self.fx.add("cli", 'navcore = { path = "../navcore" }\n')
        self.assertIn("cli may not depend on ['navcore']", self.fx.errors())

    def test_the_cli_may_build_test_data_with_other_crates(self):
        self.fx.add("cli", '[dev-dependencies]\nnavcore = { path = "../navcore" }\n')
        self.assertEqual(self.fx.errors(), [])

    def test_nothing_may_depend_on_the_cli(self):
        self.fx.add("transport", 'cli = { path = "../cli" }\n')
        self.assertIn("transport depends on cli, which nothing may depend on", self.fx.errors())

    def test_similar_names_are_not_forbidden(self):
        for name in ("iced-x86", "metal-io", "glam", "gltf"):
            self.fx.fake(name)
            self.fx.allow.add(name)
            self.fx.add("geodesy", f'{name} = {{ path = "../../../vendor/{name}" }}\n')
        self.assertEqual(self.fx.errors(), [])

    def test_one_report_per_forbidden_crate(self):
        self.fx.fake("raw-window-handle")
        self.fx.fake("winit", '[dependencies]\nraw-window-handle = { path = "../raw-window-handle" }\n')
        self.fx.allow |= {"winit", "raw-window-handle"}
        self.fx.add("geodesy", 'winit = { path = "../../../vendor/winit" }\n')
        errors = [e for e in self.fx.errors() if e.startswith("core crate geodesy")]
        self.assertEqual(len(errors), 1, errors)


if __name__ == "__main__":
    unittest.main()
