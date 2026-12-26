"""SPEC-0155: what the publishing workflow takes from PyPI."""

import hashlib
import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))

import timezone_releases as releases  # noqa: E402


class ReleasesTest(unittest.TestCase):
    def test_the_wheel_and_its_hash_are_taken_and_not_the_sources(self):
        document = {
            "urls": [
                {"filename": "tzdata-1.tar.gz", "url": "a", "digests": {"sha256": "x"}},
                {"filename": "tzdata-1-py3-none-any.whl", "url": "b", "digests": {"sha256": "y"}},
            ]
        }
        self.assertEqual(releases.wheel_of(document), ("b", "y"))

    def test_a_download_with_another_hash_is_refused(self):
        self.assertEqual(releases.checked(b"ok", hashlib.sha256(b"ok").hexdigest()), b"ok")
        with self.assertRaises(SystemExit):
            releases.checked(b"other", hashlib.sha256(b"ok").hexdigest())


if __name__ == "__main__":
    unittest.main()
