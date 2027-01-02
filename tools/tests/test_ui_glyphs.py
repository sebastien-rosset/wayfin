"""The app's screens use no character that a phone's font may lack: it shows as an empty box."""

import pathlib
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
# Seen drawn on an Android phone. Draw any other symbol as a path.
DRAWN = set("·‹›−")


class GlyphTests(unittest.TestCase):
    def test_screens_use_only_characters_a_phone_draws(self):
        found = []
        screens = sorted((ROOT / "crates" / "head" / "src").rglob("*.slint"))
        self.assertTrue(screens)
        for path in screens:
            for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                code = line.split("//")[0]
                found += [
                    f"{path.name}:{number} U+{ord(char):04X}"
                    for char in code
                    if not char.isascii() and char not in DRAWN
                ]
        self.assertEqual(found, [], "draw these as paths")


if __name__ == "__main__":
    unittest.main()
