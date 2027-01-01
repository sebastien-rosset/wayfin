"""SPEC-0311, criterion 16: Android backs up an app's files unless it is told not to."""

import pathlib
import unittest
from xml.etree import ElementTree

ANDROID = pathlib.Path(__file__).resolve().parents[2] / "crates" / "head-android" / "android"
NAMESPACE = "{http://schemas.android.com/apk/res/android}"
# What holds secrets: the data directory's folder, and the preferences file of the Keystore store
# (`android-native-keyring-store`, under its default name).
HELD_BACK = {("file", "secrets/"), ("sharedpref", "keyring-default.xml")}


def rules(attribute: str) -> ElementTree.Element:
    manifest = ElementTree.parse(ANDROID / "AndroidManifest.xml").getroot()
    named = manifest.find("application").get(NAMESPACE + attribute, "")
    assert named.startswith("@xml/"), f"the manifest names no {attribute}"
    return ElementTree.parse(ANDROID / "res" / "xml" / f"{named[5:]}.xml").getroot()


def excluded(element: ElementTree.Element) -> set:
    return {(one.get("domain"), one.get("path")) for one in element.findall("exclude")}


class AndroidBackup(unittest.TestCase):
    def test_up_to_android_11(self):
        # SPEC-0311, criterion 16.
        self.assertLessEqual(HELD_BACK, excluded(rules("fullBackupContent")))

    def test_from_android_12(self):
        # SPEC-0311, criterion 16.
        root = rules("dataExtractionRules")
        for way in ("cloud-backup", "device-transfer"):
            with self.subTest(way):
                self.assertLessEqual(HELD_BACK, excluded(root.find(way)))

    def test_the_build_packs_the_rules(self):
        # SPEC-0311, criterion 16.
        build = (ANDROID.parents[2] / "tools" / "build_apk.py").read_text()
        self.assertIn('"compile", "--dir"', build)


if __name__ == "__main__":
    unittest.main()
