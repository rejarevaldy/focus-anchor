"""Exercise release downloads/checksums in temporary directories, without network."""
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]


class TestReleaseInstaller(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix='focus-anchor-release-')
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.downloads = self.root / 'downloads'
        self.downloads.mkdir()
        package = self.root / 'package'
        package.mkdir()
        installer = package / 'install.sh'
        installer.write_text('#!/bin/sh\nprintf "%s" "${1:-default}" > "$(dirname "$0")/installed"\n')
        installer.chmod(0o755)
        asset = self.downloads / 'focus-anchor-linux-x86_64.tar.gz'
        with tarfile.open(asset, 'w:gz') as archive:
            archive.add(package, arcname='focus-anchor')
        self.digest = hashlib.sha256(asset.read_bytes()).hexdigest()
        (self.downloads / 'SHA256SUMS').write_text(self.digest + '  ' + asset.name + '\n')
        mock_bin = self.root / 'bin'
        mock_bin.mkdir()
        curl = mock_bin / 'curl'
        curl.write_text('''#!/usr/bin/env python3
import os, pathlib, shutil, sys
name = sys.argv[-3].rsplit('/', 1)[-1]
shutil.copyfile(pathlib.Path(os.environ['FOCUS_ANCHOR_FIXTURE_DOWNLOADS']) / name, sys.argv[-1])
''')
        curl.chmod(0o755)
        self.env = dict(os.environ, PATH=str(mock_bin) + os.pathsep + os.environ['PATH'],
                        FOCUS_ANCHOR_FIXTURE_DOWNLOADS=str(self.downloads),
                        FOCUS_ANCHOR_INSTALL_DIR=str(self.root / 'installed'),
                        FOCUS_ANCHOR_VERSION='v0.1.0')

    def run_installer(self, *args):
        return subprocess.run(['bash', str(ROOT / 'scripts/install-release.sh'), *args],
                              env=self.env, text=True, capture_output=True, timeout=10)

    def test_download_checks_and_installs_without_rust(self):
        result = self.run_installer('--with-rust-pet')
        self.assertEqual(result.returncode, 0, result.stderr)
        marker = self.root / 'installed' / self.digest / 'installed'
        self.assertEqual(marker.read_text(), '--with-rust-pet')
        self.assertEqual(self.run_installer().returncode, 0)
        self.assertEqual(marker.read_text(), 'default')

    def test_checksum_mismatch_stops_before_install(self):
        (self.downloads / 'SHA256SUMS').write_text('0' * 64 + '  focus-anchor-linux-x86_64.tar.gz\n')
        result = self.run_installer()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('checksum mismatch', result.stderr)
        self.assertFalse((self.root / 'installed').exists())

    def test_rejects_invalid_version_and_option(self):
        self.env['FOCUS_ANCHOR_VERSION'] = '../../bad'
        self.assertNotEqual(self.run_installer().returncode, 0)
        self.assertNotEqual(self.run_installer('--bad').returncode, 0)

    def test_rejects_unsupported_platform(self):
        uname = self.root / 'bin/uname'
        uname.write_text('#!/bin/sh\nprintf Darwin\n')
        uname.chmod(0o755)
        result = self.run_installer()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('Linux x86_64', result.stderr)


class TestReleasePackage(unittest.TestCase):
    def test_prebuilt_binary_is_present_and_runs(self):
        package = ROOT / 'dist/focus-anchor-linux-x86_64.tar.gz'
        if not package.exists():
            self.skipTest('Run scripts/package-release.sh first')
        with tarfile.open(package) as archive, tempfile.TemporaryDirectory() as directory:
            member = archive.getmember('focus-anchor/rust-pet/bin/achor')
            self.assertTrue(member.mode & 0o111)
            binary = Path(directory) / 'achor'
            binary.write_bytes(archive.extractfile(member).read())
            binary.chmod(0o755)
            output = subprocess.check_output([binary, '--help'], text=True, timeout=5)
            self.assertIn('Show desktop pet', output)
            self.assertIn('focus-anchor/install.sh', archive.getnames())


if __name__ == '__main__':
    unittest.main(verbosity=2)
