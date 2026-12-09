"""Write release/latest.json for VYBE's auto-updater.

Usage (after a signed `npm run tauri build`):
    python scripts/make-latest-json.py "Short release notes"

Reads the version from src-tauri/tauri.conf.json and the signature from the
built installer's .sig file. Upload latest.json together with the installer
to the GitHub release; the app checks
https://github.com/kacper-200/VYBE/releases/latest/download/latest.json
"""
import json
import pathlib
import sys
from datetime import datetime, timezone

ROOT = pathlib.Path(__file__).resolve().parent.parent
REPO = "kacper-200/VYBE"


def main() -> None:
    conf = json.loads((ROOT / "src-tauri" / "tauri.conf.json").read_text(encoding="utf-8"))
    version = conf["version"]
    setup = f"VYBE_{version}_x64-setup.exe"
    sig_path = ROOT / "src-tauri" / "target" / "release" / "bundle" / "nsis" / f"{setup}.sig"
    if not sig_path.exists():
        sys.exit(f"Missing {sig_path}. Build with TAURI_SIGNING_PRIVATE_KEY set.")
    notes = sys.argv[1] if len(sys.argv) > 1 else f"VYBE {version}"
    base = sys.argv[2] if len(sys.argv) > 2 else f"https://github.com/{REPO}/releases/download/v{version}"
    data = {
        "version": version,
        "notes": notes,
        "pub_date": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platforms": {
            "windows-x86_64": {
                "signature": sig_path.read_text(encoding="utf-8").strip(),
                "url": f"{base}/{setup}",
            }
        },
    }
    out = ROOT / "release" / "latest.json"
    out.parent.mkdir(exist_ok=True)
    out.write_text(json.dumps(data, indent=2), encoding="utf-8")
    print(f"wrote {out} for {version}")


if __name__ == "__main__":
    main()
