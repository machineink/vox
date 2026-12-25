#!/usr/bin/env python3
"""Lays out what a release ships beside the client for NVIDIA DLSS, from a clone of the DLSS SDK.

Usage: dlss_stage.py <sdk folder> <out folder>

  <out>/<runtime library>                    libnvidia-ngx-dlss.so.<version> on Linux, nvngx_dlss.dll on Windows
  <out>/licenses/NVIDIA-DLSS-NOTICES.txt     the notices the SDK says to include (programming guide, 9.5.1 on)

Run on the OS the build is for (it picks the library by the platform). Nothing from the SDK is kept
in the repository: the notices are read out of the SDK's own programming guide when a build runs.
The program must not be signed over the library, and the library must not be modified or renamed
(the NVIDIA licence, and the guide's section 4.2).
Needs pypdf (pip install pypdf), or poppler's pdftotext on the path.
"""
import re
import shutil
import sys
from pathlib import Path

GUIDE = "doc/DLSS_Programming_Guide_Release.pdf"


def runtime_library(sdk: Path) -> Path:
    if sys.platform.startswith("win"):
        found = sdk / "lib" / "Windows_x86_64" / "rel" / "nvngx_dlss.dll"
        return found
    libs = sorted((sdk / "lib" / "Linux_x86_64" / "rel").glob("libnvidia-ngx-dlss.so.*"))
    # dlssd (ray reconstruction) and dlssg (frame generation) are other libraries: only super resolution
    libs = [p for p in libs if re.fullmatch(r"libnvidia-ngx-dlss\.so\.[0-9.]+", p.name)]
    if len(libs) != 1:
        sys.exit(f"dlss_stage: expected one libnvidia-ngx-dlss.so.<version> in the SDK, found {libs}")
    return libs[0]


def notices(sdk: Path) -> str:
    try:
        from pypdf import PdfReader

        text = "\n".join(p.extract_text() or "" for p in PdfReader(str(sdk / GUIDE)).pages)
    except ImportError:
        # no pypdf (a developer's machine): poppler's pdftotext reads it as well
        import subprocess

        text = subprocess.run(["pdftotext", "-layout", str(sdk / GUIDE), "-"], check=True, capture_output=True, text=True).stdout
    # from the trademark notice (9.5.1) to the end of the 3rd party list: NVIDIA's trademark and copyright
    # lines, then the third-party software the library includes (the guide's section 4.2.3 asks for the
    # full text of these)
    starts = [m.start() for m in re.finditer(r"9\.5\.1\s+Trademarks", text)]
    if not starts:
        sys.exit("dlss_stage: no '9.5.1 Trademarks' in the programming guide; the notices moved, fix this script")
    body = text[starts[-1]:]
    # and no further than the 3rd party software (9.6): the next heading (9.7) is something else
    end = re.search(r"^\x0c?9\.7\s", body, flags=re.M)
    if end:
        body = body[: end.start()]
    body = re.sub(r"^NVIDIA DLSS \|.*Page \| \d+\s*$", "", body, flags=re.M)
    if "9.6" not in body or "Vulkan-Headers" not in body:
        sys.exit("dlss_stage: the guide's third-party section (9.6) is missing; fix this script")
    head = (
        "NVIDIA DLSS notices\n"
        "====================\n"
        "Vox uses NVIDIA DLSS Super Resolution on supported NVIDIA RTX graphics cards.\n"
        "The text below is NVIDIA's, from the DLSS programming guide that comes with the SDK.\n\n"
    )
    return head + body.strip() + "\n"


def main() -> None:
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    sdk, out = Path(sys.argv[1]), Path(sys.argv[2])
    lib = runtime_library(sdk)
    if not lib.is_file():
        sys.exit(f"dlss_stage: no {lib}")
    shutil.rmtree(out, ignore_errors=True)
    (out / "licenses").mkdir(parents=True)
    shutil.copy2(lib, out / lib.name)
    (out / "licenses" / "NVIDIA-DLSS-NOTICES.txt").write_text(notices(sdk), encoding="utf-8")
    print(f"dlss_stage: {lib.name} and the notices into {out}")


if __name__ == "__main__":
    main()
