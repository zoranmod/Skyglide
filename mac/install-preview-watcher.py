"""Install a per-user draft checker on the maintainer's Mac only."""
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys

LABEL = "com.zoranmod.skyglide.preview"
DOMAIN = f"gui/{os.getuid()}"
HOME = Path.home()
REPO = Path(__file__).resolve().parents[1]
DEST = HOME / "Library/Application Support/SkyGlidePreview"
PLIST = HOME / "Library/LaunchAgents" / (LABEL + ".plist")


def stop():
    if subprocess.run(["launchctl", "print", DOMAIN + "/" + LABEL],
                      stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0:
        subprocess.run(["launchctl", "bootout", DOMAIN + "/" + LABEL], check=True)


def install():
    gh = os.environ.get("SKYGLIDE_GH") or shutil.which("gh")
    if not gh or not Path(gh).is_absolute() or not os.access(gh, os.X_OK):
        sys.exit("Set SKYGLIDE_GH to the absolute path to GitHub CLI.")
    env = {"SKYGLIDE_GH": gh, "GH_PROMPT_DISABLED": "1", "GH_NO_UPDATE_NOTIFIER": "1",
           "PATH": "/usr/bin:/bin:/usr/sbin:/sbin"}
    role = subprocess.check_output([gh, "api", "--hostname", "github.com", "repos/zoranmod/Skyglide",
                                    "--jq", ".permissions.push"], text=True, env=dict(os.environ, **env))
    if role.strip() != "true":
        sys.exit("The GitHub CLI needs draft access.")
    os.umask(0o077)
    verifier = DEST / "target/preview-tools/verify-preview"
    for directory in (DEST / "assets", DEST / "tools", verifier.parent, PLIST.parent):
        directory.mkdir(mode=0o700, parents=True, exist_ok=True)
    subprocess.run(["/usr/bin/swiftc", str(REPO / "mac/verify-preview.swift"), "-o", str(verifier) + ".new"],
                   check=True)
    stop()
    os.replace(str(verifier) + ".new", verifier)
    for file in ("assets/update.pub", "tools/preview.py"):
        shutil.copyfile(REPO / file, DEST / file)
    # Keep a reviewed snapshot outside the checkout. Never run code from drafts.
    config = dict(Label=LABEL, RunAtLoad=True, StartInterval=300, ProcessType="Background",
                  ProgramArguments=["/usr/bin/python3", "-I", "-B", str(DEST / "tools/preview.py"), "watch"],
                  EnvironmentVariables=env, WorkingDirectory=str(DEST),
                  StandardErrorPath=str(DEST / "errors.log"), StandardOutPath=str(DEST / "ready.log"))
    PLIST.write_bytes(plistlib.dumps(config))
    subprocess.run(["launchctl", "bootstrap", DOMAIN, PLIST], check=True)
    print("Enabled a five-minute SkyGlide draft check for this login.")


if __name__ == "__main__":
    if sys.argv[1:] == ["--disable"]:
        stop()
        PLIST.unlink(missing_ok=True)
    elif len(sys.argv) == 1:
        install()
    else:
        sys.exit("Usage: install-preview-watcher.py [--disable]")
