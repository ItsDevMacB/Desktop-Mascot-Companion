#!/usr/bin/env python3
"""What goes with a release besides the programs: what is new, latest.json and SHA256SUMS.

    release.py pack VERSION FOLDER     writes latest.json, SHA256SUMS and notes.md beside the files of FOLDER
    release.py file-notes VERSION DATE moves what NEWS.md has under "Next" below the version

What is new is what NEWS.md says under "## Next", in lines "- es: ..." and "- en: ...". Without any, it is
the subjects of the commits "feat:" and "fix:" since the last release.
"""
import argparse
import hashlib
import json
import pathlib
import re
import sys

import version as versions

LANGUAGES = ("es", "en")
HEADING = "## Next"
ENTRY = re.compile(r"^- (es|en):\s*(.*\S)\s*$")
SUBJECT = re.compile(r"^(?:feat|fix)(?:\([^)]*\))?!?:\s*(.*\S)")
# As many commits as are worth telling, and as much of one line as the program shows.
MOST_COMMITS = 8
LONGEST_LINE = 120
# What the program that runs on each system calls its file in latest.json.
KINDS = {
    "windows-x64": "DeskBuddy-Setup.exe",
    "linux-x86_64": "desk-buddy-linux-x86_64",
    "linux-aarch64": "desk-buddy-linux-aarch64",
}
# Written here, so never part of what is summed.
WRITTEN = ("latest.json", "SHA256SUMS", "notes.md")


def split_news(text):
    """NEWS.md in three: up to the heading "Next", what is under it, and the versions before."""
    lines = text.splitlines(keepends=True)
    heads = [i for i, line in enumerate(lines) if line.rstrip() == HEADING]
    if len(heads) != 1:
        raise versions.Wrong(f'NEWS.md: there has to be one "{HEADING}"')
    start = heads[0] + 1
    later = (i for i in range(start, len(lines)) if lines[i].startswith("## "))
    end = next(later, len(lines))
    return "".join(lines[:start]), "".join(lines[start:end]), "".join(lines[end:])


def written_notes(text):
    found = [ENTRY.match(line) for line in split_news(text)[1].splitlines()]
    return {tongue: [m[2] for m in found if m and m[1] == tongue] for tongue in LANGUAGES}


def commit_notes(subjects):
    told = (SUBJECT.match(subject) for subject in subjects)
    lines = [m[1][:1].upper() + m[1][1:] for m in told if m]
    return list(dict.fromkeys(lines))[:MOST_COMMITS]


def notes(root):
    """Lines for each language. One that nothing was written in gets those of the other."""
    news = root / "NEWS.md"
    written = written_notes(news.read_text("utf-8")) if news.exists() else {}
    if not any(written.values()):
        last = versions.last_release(root)
        since = [f"v{last}..HEAD"] if last else ["HEAD"]
        subjects = versions.git(root, "log", "--no-merges", "--format=%s", *since).splitlines()
        written = dict.fromkeys(LANGUAGES, commit_notes(subjects))
    spare = next((lines for lines in written.values() if lines), [])
    return {tongue: [line[:LONGEST_LINE] for line in written[tongue] or spare] for tongue in LANGUAGES}


def digest(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def pack(root, version, folder):
    versions.parse(version)
    missing = [name for name in KINDS.values() if not (folder / name).is_file()]
    if missing:
        raise versions.Wrong(f"missing from {folder}: {', '.join(missing)}")
    files = sorted(it for it in folder.iterdir() if it.is_file() and it.name not in WRITTEN)
    sums = {it.name: digest(it) for it in files}
    parcels = {
        kind: {"name": name, "size": (folder / name).stat().st_size, "sha256": sums[name]}
        for kind, name in KINDS.items()
    }
    new = notes(root)
    latest = {"version": version, "notes": new, "files": parcels}
    text = json.dumps(latest, ensure_ascii=False, indent=2) + "\n"
    (folder / "latest.json").write_bytes(text.encode("utf-8"))
    sums["latest.json"] = digest(folder / "latest.json")
    lines = "".join(f"{sha}  {name}\n" for name, sha in sorted(sums.items()))
    (folder / "SHA256SUMS").write_bytes(lines.encode("ascii"))
    (folder / "notes.md").write_bytes(page(new).encode("utf-8"))


def page(new):
    """The text of the page of the release."""
    titles = {"es": "Novedades", "en": "What is new"}
    parts = (
        f"## {titles[tongue]}\n\n" + "".join(f"- {line}\n" for line in new[tongue])
        for tongue in LANGUAGES
        if new[tongue]
    )
    return "\n".join(parts)


def file_notes(text, version, date):
    """NEWS.md with what was coming put under its version. The same text if nothing was."""
    versions.parse(version)
    before, coming, after = split_news(text)
    if not any(ENTRY.match(line) for line in coming.splitlines()):
        return text
    filed = f"## {version} ({date})\n\n{coming.strip()}\n"
    return f"{before}\n{filed}" + (f"\n{after}" if after else "")


def main(words):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=pathlib.Path, default=versions.ROOT)
    commands = parser.add_subparsers(dest="what", required=True)
    packing = commands.add_parser("pack")
    packing.add_argument("version")
    packing.add_argument("folder", type=pathlib.Path)
    filing = commands.add_parser("file-notes")
    filing.add_argument("version")
    filing.add_argument("date")
    asked = parser.parse_args(words)
    try:
        if asked.what == "pack":
            pack(asked.root, asked.version, asked.folder)
        elif (news := asked.root / "NEWS.md").exists():
            news.write_bytes(file_notes(news.read_text("utf-8"), asked.version, asked.date).encode("utf-8"))
    except versions.Wrong as error:
        sys.exit(f"release.py: {error}")


if __name__ == "__main__":
    main(sys.argv[1:])
