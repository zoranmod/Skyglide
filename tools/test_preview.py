"""Exercise the release gate without GitHub writes, key access or installation."""
from copy import deepcopy
import unittest
from unittest.mock import patch
from tools import preview as p


class Gate(unittest.TestCase):
    version = "0.1.9"
    preview = True

    def setUp(self):
        self.sha = "c" * 40
        packages = {f"SkyGlide-{self.version}-{s}": bytes([i]) * 1024 for i, s in enumerate(p.SUFFIXES)}
        manifest = {n: dict(sha256=p.digest(b), size=len(b)) for n, b in packages.items()}
        packages[p.PENDING] = b"fixture"
        self.assets = [dict(name=n, size=len(b), state="uploaded", id=i, digest="sha256:" + p.digest(b))
                       for i, (n, b) in enumerate(packages.items())]
        self.files = list(packages.values())
        self.release = dict(tag_name="v" + self.version, target_commitish=self.sha, id=17,
                            prerelease=self.preview, draft=True, assets=self.assets)
        self.actions = []
        self.patch(p, "api", side_effect=self.request)
        self.patch(p, "check_manifest", return_value=manifest)
        self.prepare = self.patch(p, "prepare", side_effect=lambda *a: self.actions.append("prepare"))
        self.patch(p.sys, "platform", new="darwin")

    def patch(self, obj, attr, **kwargs):
        mock = patch.object(obj, attr, **kwargs)
        self.addCleanup(mock.stop)
        return mock.start()

    def request(self, endpoint, *args, binary=False):
        if endpoint.startswith("actions/"):
            return {"workflow_runs": [dict(head_sha=self.sha, conclusion="success")]}
        if binary:
            return self.files[int(endpoint.split("/")[-1])]
        if endpoint == "commits/main":
            return {"sha": self.sha}
        if endpoint.startswith("releases/assets/"):
            self.assertEqual(args, ("-X", "PATCH", "-f", "name=" + p.READY))
            self.assets[-1]["name"] = p.READY
            self.actions.append("rename")
        if endpoint == "releases/17" and args:
            self.assertEqual(args, ("-X", "PATCH", "-F", "draft=false",
                                   "-F", "prerelease=" + str(self.preview).lower(),
                                   "-f", "make_latest=" + str(not self.preview).lower()))
            self.actions.append("publish")
            return dict(draft=False, prerelease=self.preview, tag_name="v" + self.version, html_url="fixture")
        return deepcopy(self.release)

    def run_gate(self, **kwargs):
        p.process(deepcopy(self.release), self.version, self.sha, **kwargs)

    def test_watcher_only_prepares_and_renames(self):
        self.run_gate()
        self.assertEqual(self.actions, ["prepare", "rename"])

    def test_no_rename_on_signing_failure(self):
        self.prepare.side_effect = ValueError("cannot sign")
        with self.assertRaises(ValueError):
            self.run_gate()
        self.assertFalse(self.actions)

    def test_no_rename_after_draft_change(self):
        self.prepare.side_effect = lambda *a: self.assets[0].update(id=99)
        with self.assertRaises(ValueError):
            self.run_gate()
        self.assertFalse(self.actions)

    def test_pc_must_wait_for_mac(self):
        p.sys.platform = "win32"
        with self.assertRaisesRegex(ValueError, "Waiting for the Mac"):
            self.run_gate(publish=True)
        self.assertFalse(self.actions)

    def test_ready_can_publish_explicitly(self):
        self.run_gate()
        p.sys.platform = "win32"
        self.run_gate(publish=True)
        self.assertEqual(self.actions, ["prepare", "rename", "publish"])

    def test_rejects_wrong_channel(self):
        self.release["prerelease"] = not self.preview
        with self.assertRaises(ValueError):
            self.run_gate(publish=True)
        self.assertFalse(self.actions)

    def test_ignores_published_and_changed_assets(self):
        self.release["draft"] = False
        with self.assertRaises(ValueError):
            self.run_gate()
        self.release["draft"] = True
        self.assets[0]["digest"] = "sha256:" + "0" * 64
        with self.assertRaises(ValueError):
            self.run_gate()
        self.assertFalse(self.actions)

    def test_rejects_invalid_ci_and_wrong_commit(self):
        with self.assertRaises(ValueError):
            p.process(self.release, self.version, "a" * 40)
        self.patch(p, "check_ci", side_effect=ValueError("build failed"))
        with self.assertRaises(ValueError):
            self.run_gate()
        self.assertFalse(self.actions)


class StableGate(Gate):
    version = "1.0.0"
    preview = False
