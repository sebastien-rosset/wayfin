"""SPEC-0292, criterion 8: each publishing workflow uploads the SHA-256 beside each file."""

import pathlib
import re
import unittest

WORKFLOWS = pathlib.Path(__file__).resolve().parents[2] / ".github" / "workflows"
ASSETS = {
    "world-map.yml": ["world-map.bin"],
    "timezones.yml": ["timezones.tzf"],
    "magnetic.yml": ["WMM.COF", "WMMHR.COF"],
}


class PublishedSums(unittest.TestCase):
    # SPEC-0292, criterion 8
    def test_each_asset_has_its_sum_made_and_uploaded_after_it(self):
        for name, assets in ASSETS.items():
            text = (WORKFLOWS / name).read_text().replace("\\\n", " ")
            uploads = [line for line in text.splitlines() if "gh release upload" in line]
            for asset in assets:
                with self.subTest(workflow=name, asset=asset):
                    made = rf"sha256sum {re.escape(asset)} > {re.escape(asset)}\.sha256"
                    self.assertRegex(text, made)
                    order = " ".join(uploads)
                    file = re.search(rf"{re.escape(asset)}(?!\.sha256)", order)
                    total = order.find(f"{asset}.sha256")
                    self.assertIsNotNone(file)
                    self.assertGreater(total, file.start())
                    # The old sum is gone while the file is replaced, so none ever
                    # disagrees with its file.
                    gone = text.find(f'delete-asset "$TAG" {asset}.sha256')
                    self.assertGreaterEqual(gone, 0)
                    self.assertLess(gone, text.find("gh release upload"))

    # SPEC-0292, criterion 8
    def test_the_time_zone_file_is_published_when_its_sum_is_missing(self):
        text = (WORKFLOWS / "timezones.yml").read_text()
        step = text.split("id: published")[1].split("- name: Build")[0]
        self.assertIn("timezones.tzf.sha256", step)


if __name__ == "__main__":
    unittest.main()
