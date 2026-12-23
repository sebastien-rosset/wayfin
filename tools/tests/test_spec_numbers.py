"""Every spec and every decision record has its own number: two pull requests can each take the next one."""

import collections
import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent


class NumberTests(unittest.TestCase):
    def test_no_number_is_used_twice(self):
        for folder in ("specs", "adr"):
            names = collections.defaultdict(list)
            for path in (ROOT / folder).glob("*.md"):
                if match := re.match(r"(\d{4})-", path.name):
                    names[match[1]].append(path.name)
            twice = {number: sorted(files) for number, files in names.items() if len(files) > 1}
            with self.subTest(folder=folder):
                self.assertEqual(twice, {}, "renumber the newer file")


if __name__ == "__main__":
    unittest.main()
