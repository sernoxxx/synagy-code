"""Collects the licences of everything that is inside the program: licences.py <target> > LICENCES.txt"""
import json, os, subprocess, sys

meta = json.loads(subprocess.run(["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", sys.argv[1]], stdout=subprocess.PIPE, check=True).stdout)
sys.stdout.reconfigure(encoding="utf-8")
for folder, names in [("assets/fonts", ["Archivo-OFL.txt", "JetBrainsMono-OFL.txt"])]:
    for n in names:
        print(f"{'=' * 70}\n{n[:-8]} (font)\n{'=' * 70}\n{open(os.path.join(folder, n), encoding='utf-8').read().strip()}\n")
print(f"{'=' * 70}\nRules for the agents, from herdr (https://herdr.dev), Apache-2.0\n{'=' * 70}\n{open('assets/agents/LICENSE', encoding='utf-8').read().strip()}\n")
for p in sorted(meta["packages"], key=lambda p: p["name"]):
    if p["source"] is None and p["name"] == "synagy-code":
        continue
    d = os.path.dirname(p["manifest_path"])
    files = sorted(f for f in os.listdir(d) if f.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")) and os.path.isfile(os.path.join(d, f)))
    print(f"{'=' * 70}\n{p['name']} {p['version']}, {p['license']}, {p['repository'] or ''}\n{'=' * 70}")
    for f in files:
        print(open(os.path.join(d, f), encoding="utf-8", errors="replace").read().strip() + "\n")
