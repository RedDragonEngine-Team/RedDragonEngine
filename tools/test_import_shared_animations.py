"""Run with python -m unittest tools.test_import_shared_animations."""
import contextlib
import hashlib
import io
import json
from pathlib import Path
import tempfile
import unittest

from tools.import_shared_animations import install


class LibraryImport(unittest.TestCase):
    def setUp(self):
        storage = tempfile.TemporaryDirectory()
        self.addCleanup(storage.cleanup)
        self.library = Path(storage.name) / "library"
        self.source = Path(storage.name) / "source"
        self.library.mkdir()
        self.source.mkdir()
        self.sample = self.source / "renamed.fbx"
        self.sample.write_bytes(b"fixture")
        self.target = self.library / "Local_Test.fbx"
        self.write_manifest("EngineMixamo/Local_Test.fbx")

    def write_manifest(self, ref):
        manifest = {"clips": [{"relative_ref": ref, "source": "Test.fbx",
                               "sha256": hashlib.sha256(b"fixture").hexdigest()}]}
        (self.library / "local_clips.json").write_text(json.dumps(manifest), encoding="utf8")

    def sync(self, *sources):
        with contextlib.redirect_stdout(io.StringIO()):
            return install(sources, self.library)

    def test_hash_match_and_repeat(self):
        self.assertEqual(self.sync(), 1)
        self.assertEqual(self.sync(self.source), 0)
        self.assertEqual(self.target.read_bytes(), self.sample.read_bytes())
        self.assertEqual(self.sync(), 0)
        self.assertEqual(self.sync(self.source), 0)

    def test_existing_modified_file_is_preserved(self):
        self.target.write_bytes(b"local")
        self.assertEqual(self.sync(self.source), 1)
        self.assertEqual(self.target.read_bytes(), b"local")

    def test_wrong_content_is_not_imported(self):
        self.sample.write_bytes(b"different")
        self.assertEqual(self.sync(self.source), 1)
        self.assertFalse(self.target.exists())

    def test_relative_path_cannot_escape(self):
        self.write_manifest("EngineMixamo/Local_/../../escape.fbx")
        with self.assertRaises(ValueError):
            self.sync(self.source)
