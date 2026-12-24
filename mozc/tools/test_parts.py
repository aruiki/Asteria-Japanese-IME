"""parts.py のテスト。`python -m unittest discover -s mozc/tools -p "test_*.py"` で動く。"""
import json
import pathlib
import subprocess
import tempfile
import unittest

import parts

NAME = "AsteriaMitsume64.msi"


def git(root: pathlib.Path, *args: str) -> None:
    subprocess.run(["git", "-C", str(root), "-c", "core.autocrlf=false", *args], check=True, capture_output=True)


def tree(root: pathlib.Path, newline: bytes = b"\n") -> pathlib.Path:
    for folder in parts.INPUTS[NAME]:
        (root / folder).mkdir(parents=True)
        (root / folder / "a.txt").write_bytes(b"one" + newline + b"two" + newline)
    git(root, "init", "-q")
    git(root, "add", "-A")
    return root


class PartsTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = pathlib.Path(self.tmp.name)

    def test_line_endings_do_not_count(self):
        lf, crlf = tree(self.dir / "lf"), tree(self.dir / "crlf", b"\r\n")
        self.assertEqual(parts.inputs_hash(NAME, lf), parts.inputs_hash(NAME, crlf))

    def test_any_change_in_the_inputs_forces_a_rebuild(self):
        root = tree(self.dir / "r")
        table = {NAME: {"inputs": parts.inputs_hash(NAME, root)}}
        self.assertIsNotNone(parts.reusable(NAME, table, root))
        self.assertIsNone(parts.reusable(NAME, {}, root))
        added = root / parts.INPUTS[NAME][1] / "b.txt"
        added.write_bytes(b"")
        git(root, "add", "-A")
        self.assertIsNone(parts.reusable(NAME, table, root))
        added.unlink()
        git(root, "add", "-A")
        self.assertIsNotNone(parts.reusable(NAME, table, root))
        (root / parts.INPUTS[NAME][0] / "a.txt").write_bytes(b"changed\n")
        self.assertIsNone(parts.reusable(NAME, table, root))

    def test_files_received_during_the_build_do_not_count(self):
        root = tree(self.dir / "r")
        table = {NAME: {"inputs": parts.inputs_hash(NAME, root)}}
        models = root / parts.INPUTS[NAME][1] / "models" / "small"
        models.mkdir(parents=True)
        (models / "model.safetensors").write_bytes(b"weights")
        self.assertIsNotNone(parts.reusable(NAME, table, root))

    def test_a_different_file_is_refused(self):
        p = self.dir / "x.msi"
        p.write_bytes(b"abc")
        good = {"size": 3, "sha256": parts.file_sha256(p)}
        self.assertTrue(parts.matches(p, good))
        p.write_bytes(b"abd")
        self.assertFalse(parts.matches(p, good))

    def test_the_committed_table_is_well_formed(self):
        table = json.loads(parts.TABLE.read_text(encoding="utf-8"))
        self.assertLessEqual(set(table), set(parts.INPUTS))
        for part in table.values():
            self.assertRegex(part["tag"], r"^v\d+\.\d+\.\d+$")
            self.assertRegex(part["sha256"], r"^[0-9a-f]{64}$")
            self.assertRegex(part["inputs"], r"^[0-9a-f]{64}$")
            self.assertGreater(part["size"], 0)


if __name__ == "__main__":
    unittest.main()
