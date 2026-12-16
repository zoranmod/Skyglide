"""Coordinate a signed SkyGlide desktop release. The watcher never publishes."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
REPO = "zoranmod/Skyglide"
PENDING = "SkyGlide-updates.pending.json"
READY = "SkyGlide-updates.json"
MAC = "macOS-Universal.zip"
SUFFIXES = (MAC, "macOS-Installer.pkg", "Windows-Setup.exe", "Windows-x64.exe", "Windows-x64.zip")
INSTALLED = Path("/Applications/SkyGlide.app")
CACHE = Path.home() / "Library/Application Support/SkyGlideUpdates"
BUNDLE = "com.zoranmod.skyglide"
LIMIT = 32 * 1024 * 1024


def require(condition, message):
    if not condition:
        raise ValueError(message)


def version_tuple(value):
    require(re.fullmatch(r"(?:0|1)\.(0|[1-9][0-9]{0,5})\.(0|[1-9][0-9]{0,5})", value),
            "Expected a numeric 0.x preview or 1.x release")
    return tuple(map(int, value.split(".")))


def digest(data):
    return hashlib.sha256(data).hexdigest()


def api(endpoint, *args, binary=False):
    gh = os.environ.get("SKYGLIDE_GH") or shutil.which("gh")
    require(gh and Path(gh).is_absolute(), "Set SKYGLIDE_GH to an absolute gh executable")
    cmd = [gh, "api", "--hostname", "github.com", f"repos/{REPO}/{endpoint}", *args]
    if binary:
        cmd.extend(["-H", "Accept: application/octet-stream"])
    data = subprocess.check_output(cmd, timeout=90, stdin=subprocess.DEVNULL)
    return data if binary else json.loads(data)


def check_manifest(version, raw):
    version_tuple(version)
    require(0 < len(raw) <= 16384, "Invalid manifest length")
    records = json.loads(raw)
    names = {f"SkyGlide-{version}-{s}" for s in SUFFIXES}
    require(set(records) == names, "Expected five desktop packages for the same version")
    key = (ROOT / "assets/update.pub").read_text(encoding="ascii").strip()
    for entry in records.values():
        require(type(entry["size"]) is int and 1024 <= entry["size"] <= LIMIT
                and re.fullmatch("[0-9a-f]{64}", entry["sha256"])
                and re.fullmatch("[0-9a-f]{128}", entry["signature"]), "Invalid manifest entry")
    if sys.platform == "darwin":
        verifier = ROOT / "target/preview-tools/verify-preview"
        if verifier.is_file():
            cmd = [str(verifier)]
        else:
            cmd = ["/usr/bin/swift", str(ROOT / "mac/verify-preview.swift")]
        require(subprocess.run([*cmd, key], input=raw, timeout=60).returncode == 0,
                "Invalid release signature")
    else:
        from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey
        public = Ed25519PublicKey.from_public_bytes(bytes.fromhex(key))
        for name, entry in records.items():
            message = f"SkyGlide update v1\n{name}\n{entry['size']}\n{entry['sha256']}\n"
            public.verify(bytes.fromhex(entry["signature"]), message.encode("ascii"))
    return records


def check_file(data, entry):
    require(len(data) == entry["size"] and digest(data) == entry["sha256"], "Package changed")


def plist(app):
    return plistlib.loads((app / "Contents/Info.plist").read_bytes())


def verify_app(app, requirement=None):
    require(app.is_dir() and not app.is_symlink(), "Invalid app directory")
    cmd = ["/usr/bin/codesign", "--verify", "--strict", "--all-architectures"]
    if requirement:
        cmd.extend(["-R", "=" + requirement])
    subprocess.run([*cmd, app], check=True, timeout=30)


def extract_preview(path, app, version):
    # Only reconstruct the five regular files produced by mac/bundle.sh.
    files = {"Info.plist", "MacOS/SkyGlide", "Resources/LICENSE",
             "Resources/SkyGlide.icns", "_CodeSignature/CodeResources"}
    with zipfile.ZipFile(path) as archive:
        # ditto may include AppleDouble metadata on the signing machine.
        # Never extract those entries or use their names as output paths.
        entries = [i for i in archive.infolist()
                   if not i.is_dir() and not Path(i.filename).name.startswith("._")]
        prefix = "SkyGlide.app/Contents/"
        require(len(entries) == len(files) and {e.filename for e in entries} == {prefix + f for f in files}
                and sum(e.file_size for e in entries) <= LIMIT, "Unexpected Mac bundle contents")
        for f in files:
            dest = app / "Contents" / f
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(archive.read(prefix + f))
            dest.chmod(0o755 if f == "MacOS/SkyGlide" else 0o644)
    verify_app(app)
    info = plist(app)
    require(info.get("CFBundleIdentifier") == BUNDLE and info.get("CFBundleExecutable") == "SkyGlide"
            and info.get("CFBundleShortVersionString") == version and info.get("CFBundleVersion") == version
            and info.get("SkyGlidePreviewProtocol") == 1
            and not any(k in info for k in ("SkyGlideLocalUpdates", "SkyGlideSourceSHA256")),
            "Expected a public Mac preview with local update support")
    signature = subprocess.check_output(["/usr/bin/codesign", "-dv", app], stderr=subprocess.STDOUT)
    require(b"Signature=adhoc" in signature.splitlines(), "Expected ad hoc preview")
    for arch in ("arm64", "x86_64"):
        subprocess.run(["/usr/bin/lipo", app / "Contents/MacOS/SkyGlide", "-verify_arch", arch], check=True)


def prepare(version, data, entry, root, installed):
    check_file(data, entry)
    verify_app(installed)
    current = plist(installed)
    require(current.get("CFBundleIdentifier") == BUNDLE and current.get("SkyGlideLocalUpdates") is True
            and version_tuple(version) > version_tuple(current["CFBundleShortVersionString"]),
            "Expected an older opted-in SkyGlide installation")
    req = subprocess.check_output(["/usr/bin/codesign", "-d", "-r-", installed],
                                  stderr=subprocess.DEVNULL, text=True)
    matches = [s[14:] for s in req.splitlines() if s.startswith("designated => ")]
    require(len(matches) == 1 and "Apple Development:" in matches[0], "Unexpected local identity")
    verify_app(installed, matches[0])
    identity = subprocess.check_output(["/usr/bin/codesign", "-dv", "--verbose=3", installed],
                                      stderr=subprocess.STDOUT, text=True)
    signer = next((s[10:] for s in identity.splitlines() if s.startswith("Authority=Apple Development:")), None)
    require(signer and signer in matches[0], "Missing local Apple Development identity")
    sha = entry["sha256"]
    target = root / sha / "SkyGlide.update"

    def validate(app):
        verify_app(app, matches[0])
        info = plist(app)
        require(info.get("SkyGlideLocalUpdates") is True and info.get("SkyGlideSourceSHA256") == sha
                and info.get("CFBundleShortVersionString") == version and info.get("CFBundleIdentifier") == BUNDLE
                and info.get("CFBundleExecutable") == "SkyGlide" and info.get("SkyGlidePreviewProtocol") == 1,
                "Unexpected local package")

    require(not root.is_symlink() and not target.parent.is_symlink(), "Invalid cache location")
    root.mkdir(parents=True, mode=0o700, exist_ok=True)
    if target.exists():
        validate(target)
        return target
    with tempfile.TemporaryDirectory(dir=root) as work:
        work = Path(work)
        path = work / "public.zip"
        path.write_bytes(data)
        app = work / "SkyGlide.app"
        extract_preview(path, app, version)
        info = plist(app)
        info.update(SkyGlideLocalUpdates=True, SkyGlideSourceSHA256=sha)
        (app / "Contents/Info.plist").write_bytes(plistlib.dumps(info))
        subprocess.run(["/usr/bin/codesign", "--force", "--sign", signer, app],
                       check=True, timeout=90, stderr=subprocess.PIPE)
        validate(app)
        target.parent.mkdir(mode=0o700, exist_ok=True)
        require(not target.is_symlink() and not target.exists(), "Existing package changed")
        app.rename(target)
    validate(target)
    return target


def asset_map(release):
    items = release["assets"]
    assets = {a["name"]: a for a in items}
    require(len(assets) == len(items) == 6, "Expected five packages and one manifest")
    for a in items:
        require(a["state"] == "uploaded" and type(a["id"]) is int
                and 0 < a["size"] <= LIMIT and re.fullmatch("sha256:[0-9a-f]{64}", a["digest"]),
                "Incomplete release upload")
    return assets


def download(asset):
    data = api(f"releases/assets/{asset['id']}", binary=True)
    require(len(data) == asset["size"] and "sha256:" + digest(data) == asset["digest"],
            "GitHub asset digest mismatch")
    return data


def snapshot(release, version, commit):
    require(release["draft"] is True and release["prerelease"] is (version_tuple(version)[0] == 0)
            and release["tag_name"] == "v" + version and release["target_commitish"] == commit
            and re.fullmatch("[a-f0-9]{40}", commit), "Expected a draft with the correct channel and exact commit")
    return {name: (a["id"], a["size"], a["digest"]) for name, a in asset_map(release).items()}


def check_ci(commit):
    runs = api("actions/workflows/build.yml/runs?event=push&branch=main&head_sha=" + commit)["workflow_runs"]
    require(any(r["head_sha"] == commit and r["conclusion"] == "success" for r in runs),
            "Waiting for successful desktop builds for this commit")


def process(release, version, commit, *, publish=False):
    version_tuple(version)
    initial = snapshot(release, version, commit)
    assets = asset_map(release)
    name = PENDING if PENDING in assets else READY
    require(name in assets and assets[name]["size"] <= 16384, "Missing desktop manifest")
    require(name == READY or sys.platform == "darwin", "Waiting for the Mac to prepare this draft")
    check_ci(commit)
    records = check_manifest(version, download(assets[name]))
    require(set(records) | {name} == set(assets), "Unexpected release files")
    for filename, record in records.items():
        a = assets[filename]
        require(a["size"] == record["size"] and a["digest"] == "sha256:" + record["sha256"],
                "Draft does not match the signed manifest")
        if publish:
            check_file(download(a), record)
    if sys.platform == "darwin":
        mac = f"SkyGlide-{version}-{MAC}"
        prepare(version, download(assets[mac]), records[mac], CACHE, INSTALLED)
    endpoint = f"releases/{int(release['id'])}"
    require(snapshot(api(endpoint), version, commit) == initial, "Draft changed during verification")
    if name == PENDING:
        # Rename the already signed manifest in place. Never upload a development build.
        api(f"releases/assets/{assets[name]['id']}", "-X", "PATCH", "-f", "name=" + READY)
        initial[READY] = initial.pop(PENDING)
        require(snapshot(api(endpoint), version, commit) == initial, "Draft changed during handoff")
    print(f"SkyGlide {version} ready")
    if publish:
        # Only an explicit foreground invocation can reach this operation.
        require(api("commits/main")["sha"] == commit, "The main branch has moved")
        require(snapshot(api(endpoint), version, commit) == initial, "Draft changed before publication")
        preview = release["prerelease"]
        result = api(endpoint, "-X", "PATCH", "-F", "draft=false",
                     "-F", "prerelease=" + ("true" if preview else "false"),
                     "-f", "make_latest=" + ("false" if preview else "true"))
        require(result["draft"] is False and result["prerelease"] is preview
                and result["tag_name"] == "v" + version, "Publication unconfirmed")
        print(result["html_url"])


def main():
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("watch")
    for mode in ("prepare", "publish"):
        cmd = commands.add_parser(mode)
        cmd.add_argument("version")
        cmd.add_argument("commit")
    cmd = commands.add_parser("local")
    cmd.add_argument("version")
    cmd.add_argument("folder", type=Path)
    args = parser.parse_args()
    os.umask(0o077)
    if args.command == "local":
        records = check_manifest(args.version, (args.folder / READY).read_bytes())
        for file, record in records.items():
            check_file((args.folder / file).read_bytes(), record)
        mac = f"SkyGlide-{args.version}-{MAC}"
        root = Path(os.environ.get("SKYGLIDE_PREPARE_HOME", Path.home())) / "Library/Application Support/SkyGlideUpdates"
        prepare(args.version, (args.folder / mac).read_bytes(), records[mac], root, INSTALLED)
        return
    drafts = [r for r in api("releases?per_page=100") if r["draft"]]
    if args.command == "watch":
        failed = False
        for r in drafts:
            if any(a["name"] == PENDING for a in r["assets"]):
                try:
                    process(r, r["tag_name"][1:], r["target_commitish"])
                except Exception as exc:
                    print(f"Draft {r['id']} waiting ({type(exc).__name__})", file=sys.stderr)
                    failed = True
        return int(failed)
    matches = [r for r in drafts if r["tag_name"] == "v" + args.version]
    require(len(matches) == 1, "Expected exactly one matching draft")
    process(matches[0], args.version, args.commit, publish=args.command == "publish")


if __name__ == "__main__":
    sys.exit(main())
