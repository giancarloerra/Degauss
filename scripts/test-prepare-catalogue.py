"""Run the catalogue publisher against the same limits as the device reader."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


class Publication(unittest.TestCase):
    def test_publisher_refuses_values_the_device_cannot_read(self):
        script = Path(__file__).with_name("prepare-catalogue.py")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            files = [root / "assets/systems.toml", root / "deploy/Scripts/.config/degauss/systems.toml"]
            for file in files:
                file.parent.mkdir(parents=True)
                file.write_text("[[systems]]\nid='NES'\nname='Nintendo'\nfolders=['NES']\nrbf='_Console/NES'\nextensions=['nes']\n")
            def run(revision, minimum):
                return subprocess.run([sys.executable, script, "--root", root, "--revision", str(revision),
                                       "--minimum", minimum, "--summary", "Updated media support"],
                                      text=True, capture_output=True)
            maximum = 2**64 - 1
            self.assertEqual(run(maximum, "4294967295.0.0").returncode, 0)
            meta = root / "catalogue/revision.json"
            original = meta.read_bytes()
            self.assertEqual(json.loads(original)["revision"], maximum)
            for revision, version in [(0, "1.3.0"), (maximum+1, "1.3.0"),
                                      (1, "１.3.0"), (1, "1.4294967296.0")]:
                self.assertNotEqual(run(revision, version).returncode, 0)
            valid = files[0].read_text()
            for invalid in ("[[systems]]\nid='NES'\n",valid + valid.replace("'NES'", "'nes'"),
                            valid + "[[systems.launch]]\nextensions=['x']\ntype='invalid'\nindex=1\n"):
                for file in files:
                    file.write_text(invalid)
                self.assertNotEqual(run(1, "1.3.0").returncode, 0)
                self.assertEqual(meta.read_bytes(), original)


if __name__ == "__main__":
    unittest.main()
