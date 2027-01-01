"""Prints the licenses of all libraries in the given crates, to go with a built program.

Usage: python -I licenses.py <crate folder>...
"""
import json, pathlib, subprocess, sys

sys.stdout.reconfigure(encoding="utf-8", newline="\n")
packages, texts = {}, {}
for crate in sys.argv[1:]:
    command = ["cargo", "metadata", "--locked", "--format-version", "1"]
    found = subprocess.run(command, cwd=crate, stdout=subprocess.PIPE, check=True).stdout
    packages |= {package["id"]: package for package in json.loads(found)["packages"]}
for package in sorted(packages.values(), key=lambda package: (package["name"], package["version"])):
    folder = pathlib.Path(package["manifest_path"]).parent
    names = ("licen", "copying", "notice", "unlicense")
    files = [file for file in folder.iterdir() if file.is_file() and file.name.lower().startswith(names)]
    if package["license_file"]:
        files.append(folder / package["license_file"])
    print(f"{package['name']} {package['version']}: {package['license']} {package['repository'] or ''}")
    for file in sorted(set(files)):
        text = file.read_text(encoding="utf-8", errors="replace").strip()
        texts.setdefault(text, []).append(f"{package['name']} {package['version']}")
for text, users in texts.items():
    print(f"\n{'=' * 80}\n{', '.join(dict.fromkeys(users))}\n{'=' * 80}\n{text}")
