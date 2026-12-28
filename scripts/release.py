"""What release.yml and internal.yml need to know about versions. Needs the whole history and all tags.

release.py next [mini|big] [--anyway]   the version that comes next, or nothing if the program is still the same
release.py internal <n>                 the nth internal one: the last version, and n
release.py notes <version>              what is new in it, for the releases page
"""
import re
import subprocess
import sys

# What the program is made of. A change to the page or to the guides alone is no new version.
PROGRAM = ["src", "assets", "build.rs", "Cargo.toml", "Cargo.lock"]


def git(*a):
    return subprocess.run(["git", *a], capture_output=True, text=True, encoding="utf-8", check=True).stdout


def number(t):
    return tuple(map(int, t.split(".")))


def published(below=None):
    """The last version. A tag is only set once a version is out."""
    all_of_them = [t[1:] for t in git("tag", "--list", "v*").split() if re.fullmatch(r"v\d+\.\d+\.\d+", t)]
    return max((t for t in all_of_them if below is None or number(t) < number(below)), key=number)


def next_version(kind, anyway):
    last = published()
    if not anyway and not git("diff", "--name-only", f"v{last}", "HEAD", "--", *PROGRAM).strip():
        return ""
    a, b, c = number(last)
    ours = (a, b + 1, 0) if kind == "big" else (a, b, c + 1)
    # Whoever has written a higher one into Cargo.toml meant it.
    written = re.search(r'^version = "(.+?)"', open("Cargo.toml", encoding="utf-8").read(), re.M).group(1)
    return ".".join(map(str, max(ours, number(written))))


def section(changelog, name):
    m = re.search(rf"^## {re.escape(name)}\b.*?\n(.*?)(?=^## |\Z)", changelog, re.M | re.S)
    return m.group(1).strip() if m else ""


def notes(version):
    now = open("CHANGELOG.md", encoding="utf-8").read()
    if text := section(now, version):
        return text
    last = "v" + published(below=version)
    # The small versions share "Unreleased", so each one has the lines that the one before did not have.
    before = set(git("show", f"{last}:CHANGELOG.md").splitlines())
    if new := [l for l in section(now, "Unreleased").splitlines() if l.startswith("- ") and l not in before]:
        return "\n".join(new)
    titles = []
    for c in git("log", "--first-parent", "--format=%s%x00%b%x01", f"{last}..HEAD").split("\x01"):
        subject, _, body = c.strip().partition("\0")
        # A merged pull request has its title in the body.
        title = body.strip().splitlines()[0] if subject.startswith("Merge pull request") and body.strip() else subject
        if title and not title.startswith("Merge "):
            titles.append(f"- {title}")
    return "\n".join(titles)


def main(what, *rest):
    if what == "next":
        print(next_version("big" if "big" in rest else "mini", "--anyway" in rest))
    elif what == "internal":
        print(f"{published()}.{int(rest[0])}")
    elif what == "notes":
        print(notes(rest[0]))
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(*(sys.argv[1:] or [""]))
