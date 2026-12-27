#!/usr/bin/env python3
"""The version of Desk Buddy, which is written in several places that must not drift apart.

    version.py show          the one there is
    version.py next          the one that the next release gets
    version.py set X.Y.Z     writes it in all the places, or in none
    version.py check         fails unless all of them agree
"""
import argparse
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
NUMBER = r"\d+\.\d+\.\d+"
# A TOML file, cut before each of its headers.
TABLES = re.compile(r"(?m)^(?=\[)")

# Each place: the file, the table of it where the line is, and the line, with the number in the middle.
PLACES = (
    ("app/Cargo.toml", lambda table: table.startswith("[package]"), r'(version\s*=\s*")'),
    ("app/Cargo.lock", lambda table: 'name = "desk-buddy"' in table, r'(version\s*=\s*")'),
    ("desk-buddy/plugin.toml", lambda table: not table.startswith("["), r'(version\s*=\s*")'),
    (
        "desk-buddy/plugin.toml",
        lambda table: re.search(r'(?m)^key\s*=\s*"release"', table) is not None,
        r'(default\s*=\s*")',
    ),
    ("desk-buddy/lib/version.luau", lambda table: True, r'(return\s+")'),
    ("catalog.toml", lambda table: True, r'(version\s*=\s*")'),
)


class Wrong(Exception):
    """Something that whoever runs this has to put right."""


def parse(text):
    if not re.fullmatch(NUMBER, text, re.ASCII):
        raise Wrong(f"not a version of three numbers: {text!r}")
    return tuple(int(part) for part in text.split("."))


def tables_of(name, text):
    return TABLES.split(text) if name.endswith((".toml", ".lock")) else [text]


def find(name, text, is_it, start):
    """The tables of a file, and where in which one of them the number is. Exactly one, or it is wrong."""
    line = re.compile(rf'(?m)^[ \t]*{start}({NUMBER})"', re.ASCII)
    tables = tables_of(name, text)
    found = [(i, m) for i, table in enumerate(tables) if is_it(table) for m in line.finditer(table)]
    if len(found) != 1:
        raise Wrong(f"{name}: {len(found)} lines with the version, and there has to be one")
    return tables, found[0]


def read(root, name):
    try:
        return (root / name).read_bytes().decode("utf-8")
    except (OSError, UnicodeDecodeError) as error:
        raise Wrong(f"{name}: {error}") from error


def versions(root):
    """What each place says, in the order of PLACES."""
    said = []
    for name, is_it, start in PLACES:
        _, (_, match) = find(name, read(root, name), is_it, start)
        said.append((name, match.group(2)))
    return said


def show(root):
    return versions(root)[0][1]


def check(root):
    said = versions(root)
    if len({version for _, version in said}) != 1:
        raise Wrong("they do not agree: " + ", ".join(f"{name} {version}" for name, version in said))
    return said[0][1]


def write(root, version):
    """Every file is worked out before any is written, so that a missing line leaves all as they were."""
    parse(version)
    texts = {}
    for name, is_it, start in PLACES:
        text = texts[name] if name in texts else read(root, name)
        tables, (i, match) = find(name, text, is_it, start)
        table = tables[i]
        tables[i] = table[: match.start(2)] + version + table[match.end(2) :]
        texts[name] = "".join(tables)
    for name, text in texts.items():
        (root / name).write_bytes(text.encode("utf-8"))


def git(root, *words):
    done = subprocess.run(["git", "-C", str(root), *words], capture_output=True, text=True, check=False)
    if done.returncode:
        raise Wrong(f"git {words[0]}: {done.stderr.strip()}")
    return done.stdout


def last_release(root):
    """The highest version that has a tag, or nothing."""
    tags = git(root, "tag", "--list", "v*").split()
    released = [tag[1:] for tag in tags if re.fullmatch(f"v{NUMBER}", tag, re.ASCII)]
    return max(released, key=parse, default=None)


def following(own, last):
    """Its own number if nobody has had it yet: otherwise, the last release with one more patch."""
    if last is None or parse(own) > parse(last):
        return own
    major, minor, patch = parse(last)
    return f"{major}.{minor}.{patch + 1}"


def main(words):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=pathlib.Path, default=ROOT)
    parser.add_argument("what", choices=("show", "next", "set", "check"))
    parser.add_argument("version", nargs="?")
    asked = parser.parse_args(words)
    if (asked.what == "set") != (asked.version is not None):
        parser.error("set, and only set, takes a version")
    try:
        if asked.what == "set":
            write(asked.root, asked.version)
        elif asked.what == "next":
            print(following(show(asked.root), last_release(asked.root)))
        else:
            print({"show": show, "check": check}[asked.what](asked.root))
    except Wrong as error:
        sys.exit(f"version.py: {error}")


if __name__ == "__main__":
    main(sys.argv[1:])
