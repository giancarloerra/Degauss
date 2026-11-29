"""Run the catalogue publisher against the same limits as the device reader."""
from contextlib import redirect_stderr, redirect_stdout
from importlib.util import module_from_spec, spec_from_file_location
from io import StringIO
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch


class Publication(unittest.TestCase):
    def test_publisher_refuses_values_the_device_cannot_read(self):
        spec = spec_from_file_location("catalogue_publisher", Path(__file__).with_name("prepare-catalogue.py"))
        publisher = module_from_spec(spec)
        spec.loader.exec_module(publisher)
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            files = [root / "assets/systems.toml", root / "deploy/Scripts/.config/degauss/systems.toml"]
            for file in files:
                file.parent.mkdir(parents=True)
                file.write_text("[[systems]]\nid='NES'\nname='Nintendo'\nfolders=['NES']\nrbf='_Console/NES'\nextensions=['nes']\n")
            def run(revision, minimum):
                with redirect_stdout(StringIO()), redirect_stderr(StringIO()):
                    try:
                        publisher.main(["--root", str(root), "--revision", str(revision), "--minimum",
                                        minimum, "--summary", "Updated media support"])
                    except SystemExit as error:
                        return error.code
                    return 0
            maximum = 2**64 - 1
            # Publishing is a host operation even from a cross-compiling shell.
            with patch.dict(os.environ, {"CARGO_BUILD_TARGET": "wasm32-unknown-unknown"}):
                self.assertEqual(run(maximum, "4294967295.0.0"), 0)
            meta = root / "catalogue/revision.json"
            original = meta.read_bytes()
            self.assertEqual(json.loads(original)["revision"], maximum)
            for revision, version in [(0, "1.3.0"), (maximum+1, "1.3.0"),
                                      (1, "１.3.0"), (1, "1.4294967296.0")]:
                self.assertNotEqual(run(revision, version), 0)
            valid = files[0].read_text()
            for invalid in ("[[systems]]\nid='NES'\n",valid + valid.replace("'NES'", "'nes'"),
                            valid + "[[systems.launch]]\nextensions=['x']\ntype='invalid'\nindex=1\n"):
                for file in files:
                    file.write_text(invalid)
                self.assertNotEqual(run(1, "1.3.0"), 0)
                self.assertEqual(meta.read_bytes(), original)


if __name__ == "__main__":
    unittest.main()
