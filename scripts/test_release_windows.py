"""Windows release identity, archive contents and failure handling."""

from argparse import Namespace
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import release_windows as publisher
from release_windows import release_key, verify_manifest


VERSION = "2.0.0-alpha.0"
COMMIT = "0123456789abcdef" * 2 + "01234567"
KEY = "2.0.0-alpha.0-win-x64-0123456789ab"
MANIFEST = f'''(
    schema_version: 1,
    engine_version: "{VERSION}",
    build_id: "{COMMIT}",
    host_os: "windows",
    host_arch: "x86_64",
    editor: "me-editor.exe",
    cli: "me-cli.exe",
    player: Some("me-player.exe"),
)'''


class WindowsReleaseTest(unittest.TestCase):
    def test_release_key(self):
        self.assertEqual(release_key(VERSION, COMMIT, None, None), KEY)
        self.assertEqual(release_key(VERSION, COMMIT, "RC_1.2-3", f"mengine-v{VERSION}"), f"{KEY}-RC_1.2-3")
        self.assertEqual(release_key(VERSION, COMMIT, "a" * 48, None), f"{KEY}-{'a' * 48}")

    def test_release_key_rejects_tag_or_commit_mismatch(self):
        for commit, tag in ((COMMIT, "mengine-v2.0.0"), (COMMIT, f"v{VERSION}"), (COMMIT[:12], None), (COMMIT.upper(), None)):
            with self.subTest(commit=commit, tag=tag), self.assertRaises(ValueError):
                release_key(VERSION, commit, None, tag)

    def test_release_key_rejects_unsafe_revision(self):
        for revision in ("", ".", "..", "../escape", "a/b", "a\\b", "a:", "a.", "a ", "a" * 49):
            with self.subTest(revision=revision), self.assertRaises(ValueError):
                release_key(VERSION, COMMIT, revision, None)

    def test_manifest_matches(self):
        verify_manifest(MANIFEST, VERSION, COMMIT)

    def test_manifest_rejects_identity_mismatch(self):
        for original, invalid in ((VERSION, "2.0.0"), (COMMIT, "f" * 40), ('"windows"', '"linux"'), ('"x86_64"', '"aarch64"'),
                                  ('"me-editor.exe"', '"me-cli.exe"'), ('"me-cli.exe"', '"me-player.exe"'), ('Some("me-player.exe")', "None")):
            with self.subTest(field=original), self.assertRaises(ValueError):
                verify_manifest(MANIFEST.replace(original, invalid), VERSION, COMMIT)


class ReleaseFilesTest(unittest.TestCase):
    def setUp(self):
        scratch = publisher.ROOT / "tmp/docs-artifacts"
        scratch.mkdir(parents=True, exist_ok=True)
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory(dir=scratch)))
        self.enterContext(patch.object(publisher, "ROOT", self.root))
        self.enterContext(patch.object(publisher, "source_commit", return_value=COMMIT))
        (self.root / "Cargo.toml").write_text(f'[workspace.package]\nversion = "{VERSION}"\n', encoding="utf-8")
        self.args = Namespace(revision=None, tag=None, sign=False)

    def test_existing_release_is_preserved(self):
        destination = self.root / "dist/releases" / KEY
        destination.mkdir(parents=True)
        original = destination / "release.json"
        original.write_bytes(b"original")
        with self.assertRaises(FileExistsError):
            publisher.release(self.args)
        self.assertEqual(original.read_bytes(), b"original")

    def mock_build(self):
        self.enterContext(patch.object(publisher.sys, "platform", "win32"))
        self.enterContext(patch.object(publisher, "output", return_value="host: x86_64-pc-windows-msvc"))
        self.enterContext(patch.object(publisher, "runtime_dll"))
        self.enterContext(patch.object(publisher, "build"))
        self.enterContext(patch("builtins.print"))

    def test_failed_assembly_cleans_staging_without_publishing(self):
        self.mock_build()
        self.enterContext(patch.object(publisher, "assemble", side_effect=ValueError("bad manifest")))
        with self.assertRaisesRegex(ValueError, "bad manifest"):
            publisher.release(self.args)
        self.assertFalse((self.root / "dist/releases" / KEY).exists())
        self.assertEqual(list((self.root / "tmp/docs-artifacts").iterdir()), [])

    def test_signing_failure_never_publishes_unsigned_archives(self):
        self.mock_build()
        self.args.sign = True
        self.enterContext(patch.object(publisher, "assemble"))
        sign = self.enterContext(patch.object(publisher, "signing", side_effect=RuntimeError("signing failed")))
        with self.assertRaisesRegex(RuntimeError, "signing failed"):
            publisher.release(self.args)
        self.assertEqual(sign.call_args.args[0], "SignPrograms")
        self.assertFalse((self.root / "dist/releases" / KEY).exists())

    def test_signed_release_only_stages_six_downloads(self):
        self.mock_build()
        self.args.sign = True
        cert = self.root / "releases/windows/MEngine-CodeSigning.cer"
        cert.parent.mkdir(parents=True)
        cert.write_bytes(b"public certificate")

        def assemble(binaries, dll, install, version, build_id, work):
            install.mkdir()
            for name in publisher.HUB_FILES:
                (install / name).touch()
            (install.parent / f"MEngine-Editor-{KEY}.me-engine.zip").touch()

        def sign(action, folder):
            if action == "SignManifest":
                (folder / "SHA256SUMS.txt.p7s").touch()

        self.enterContext(patch.object(publisher, "assemble", side_effect=assemble))
        self.enterContext(patch.object(publisher, "signing", side_effect=sign))
        self.enterContext(patch.object(publisher, "check_hub", return_value=(None, None)))
        self.enterContext(patch.object(publisher, "check_player"))
        publisher.release(self.args)
        downloads = {p.name for p in (self.root / "dist/releases" / KEY).iterdir() if p.is_file()}
        self.assertEqual(downloads, {f"MEngine-{KEY}.zip", f"MEngine-Hub-{KEY}.zip", f"MEngine-Editor-{KEY}.me-engine.zip",
                                     "release.json", "SHA256SUMS.txt", "SHA256SUMS.txt.p7s"})

    def test_archive_and_checksum_scope(self):
        install = self.root / "Test Install"
        install.mkdir()
        (install / "me-hub.exe").write_bytes(b"hub")
        (install / "local.log").write_bytes(b"exclude")
        archive = self.root / "Hub.zip"
        extracted = publisher.pack_and_extract(archive, install, ["me-hub.exe"], "Hub", self.root)
        with zipfile.ZipFile(archive) as reader:
            self.assertEqual(reader.namelist(), ["Hub/me-hub.exe"])
        self.assertEqual((extracted / "me-hub.exe").read_bytes(), b"hub")
        publisher.write_index(self.root, VERSION, "win-x64-test", COMMIT, [archive], "rustc")
        index = self.root / "release.json"
        digest = hashlib.sha256(archive.read_bytes()).hexdigest()
        self.assertEqual(json.loads(index.read_bytes())["artifacts"], {"Hub.zip": {"bytes": archive.stat().st_size, "sha256": digest}})
        self.assertEqual((self.root / "SHA256SUMS.txt").read_text().splitlines(), [f"{digest}  Hub.zip", f"{hashlib.sha256(index.read_bytes()).hexdigest()}  release.json"])
        self.assertNotIn("signing", json.loads(index.read_bytes()))

    def test_signed_index_pins_the_certificate(self):
        cert = self.root / "MEngine-CodeSigning.cer"
        cert.write_bytes(b"public certificate")
        publisher.write_index(self.root, VERSION, "win-x64-test", COMMIT, [], "rustc", cert)
        signing = json.loads((self.root / "release.json").read_bytes())["signing"]
        self.assertEqual(signing["certificate_sha256"], hashlib.sha256(cert.read_bytes()).hexdigest())
        self.assertEqual(signing["signature"], "SHA256SUMS.txt.p7s")
        self.assertEqual(signing["authenticode"], ["me-hub.exe", "me-editor.exe", "me-cli.exe", "me-player.exe"])


if __name__ == "__main__":
    unittest.main()
