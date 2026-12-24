#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""Looks into finished packages for traces of the machine that built them: its home folder and the name of its account (both are found when this runs, or given with --home and --account).
Every layer is opened: .tar.gz (with the owners written in it), .zip, .deb, the AppImage, and what lies packed inside of them (the models, 3MF files, .gz documents). The text is looked for as UTF-8 and as
UTF-16. The end is 1 and the files are named when something is found. Paths of other machines (the prebuilt Open CASCADE holds the folder it was compiled in) are only listed.

Usage: scripts/check-packages.py [--home DIR] [--account NAME] <package> ..."""
import argparse, bz2, collections, concurrent.futures, gzip, io, lzma, os, pwd, re, stat, subprocess, sys, tarfile, tempfile, zipfile

SOURCE = re.compile(rb"(?<![\w./\\-])(?:/(?:home|root|tmp|build|work|opt|srv|mnt|var|Users)/|[A-Za-z]:[\\/](?:[\w.+-]+[\\/]){2})(?:[\w.+-]+[\\/])*[\w.+-]+\.(?:cxx|cpp|cc|c|hxx|hpp|lxx|gxx|h|rs)\b")


ENTRY = "(its entry in the archive)"


def patterns(home, account):
    """(what it is, the pattern) of everything that must not be there."""
    out = []
    end = r"(?![\w.-])"
    for what, text in (("the home folder", home), ("the name of the account", account)):
        # an account that every machine has says nothing about this one, and its name stands in ordinary texts
        if not text or text in ("/", "root", "/root"):
            continue
        front = "" if what == "the home folder" else r"(?<![\w])"
        tail = end if what == "the home folder" else r"(?![\w])"
        out.append((what, re.compile((front + re.escape(text) + tail).encode())))
        wide = text.encode("utf-16-le")
        out.append((what + " (UTF-16)", re.compile(re.escape(wide))))
        if what == "the home folder" and "/" in text:
            out.append((what + " (with \\)", re.compile(re.escape(text.replace("/", "\\")).encode())))
    return out


class Look:
    def __init__(self, wanted):
        self.wanted, self.found, self.foreign, self.files = wanted, [], collections.Counter(), 0

    def text(self, name, data):
        for what, pat in self.wanted:
            hits = pat.findall(data)
            if hits:
                m = pat.search(data)
                a, b = m.start(), m.end()
                while a > 0 and m.start() - a < 60 and 32 <= data[a - 1] < 127:
                    a -= 1
                while b < len(data) and b - m.end() < 100 and 32 <= data[b] < 127:
                    b += 1
                self.found.append(f"{name}: {what}, {len(hits)} times, for example: {data[a:b].decode('utf-8', 'replace')}")
        for m in SOURCE.finditer(data):
            if any(pat.search(m.group()) for _, pat in self.wanted):
                continue
            p = m.group().decode("ascii", "replace").replace("\\", "/")
            self.foreign[(name.split(" > ")[0], "/".join(p.split("/")[:4]))] += 1

    def data(self, name, data, depth=0):
        """One file: its own bytes, and what is packed in it."""
        self.files += 1
        if depth > 6:
            raise SystemExit(f"{name}: packed too many times")
        inner = None
        if data[:2] == b"\x1f\x8b":
            inner = gzip.decompress(data)
        elif data[:6] == b"\xfd7zXZ\x00":
            inner = lzma.decompress(data)
        elif data[:3] == b"BZh" and data[4:10] == b"1AY&SY":
            inner = bz2.decompress(data)
        elif data[:4] == b"\x28\xb5\x2f\xfd":
            inner = subprocess.run(["zstd", "-dc"], input=data, stdout=subprocess.PIPE, check=True).stdout
        if inner is not None:
            return self.data(name, inner, depth + 1)
        if data[257:262] == b"ustar":
            with tarfile.open(fileobj=io.BytesIO(data)) as t:
                for m in t:
                    self.text(f"{name} > {m.name} {ENTRY}", f"{m.uname}\n{m.gname}\n{m.name}\n{m.linkname}".encode())
                    if m.isfile():
                        self.data(f"{name} > {m.name}", t.extractfile(m).read(), depth + 1)
            return
        if data[:4] == b"PK\x03\x04" and zipfile.is_zipfile(io.BytesIO(data)):
            with zipfile.ZipFile(io.BytesIO(data)) as z:
                for i in z.infolist():
                    self.text(f"{name} > {i.filename} {ENTRY}", i.filename.encode() + b"\n" + i.comment + b"\n" + i.extra)
                    if not i.is_dir():
                        self.data(f"{name} > {i.filename}", z.read(i), depth + 1)
            return
        if data[:8] == b"!<arch>\n":
            at = 8
            while at + 60 <= len(data):
                head = data[at : at + 60]
                size = int(head[48:58])
                member = head[:16].decode("ascii", "replace").strip().rstrip("/")
                self.data(f"{name} > {member}", data[at + 60 : at + 60 + size], depth + 1)
                at += 60 + size + size % 2
            return
        self.text(name, data)

    def appimage(self, path):
        """The AppImage unpacks itself (a program with a squashfs behind it)."""
        with tempfile.TemporaryDirectory() as d:
            copy = os.path.join(d, "image")
            with open(path, "rb") as f, open(copy, "wb") as g:
                g.write(f.read())
            os.chmod(copy, 0o700)
            subprocess.run([copy, "--appimage-extract"], cwd=d, stdout=subprocess.DEVNULL, check=True, timeout=300)
            root = os.path.join(d, "squashfs-root")
            for at, _, names in os.walk(root):
                for n in names:
                    p = os.path.join(at, n)
                    shown = f"{os.path.basename(path)} > {os.path.relpath(p, root)}"
                    if stat.S_ISLNK(os.lstat(p).st_mode):
                        self.text(shown, os.readlink(p).encode())
                    else:
                        with open(p, "rb") as f:
                            self.data(shown, f.read())


def open_package(path, wanted):
    look = Look(wanted)
    if path.endswith(".AppImage"):
        look.appimage(path)
    else:
        with open(path, "rb") as f:
            look.data(os.path.basename(path), f.read())
    return look


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    me = pwd.getpwuid(os.getuid())
    a.add_argument("--home", default=os.environ.get("HOME") or me.pw_dir)
    a.add_argument("--account", default=me.pw_name)
    a.add_argument("packages", nargs="+")
    o = a.parse_args()
    look = Look(patterns(o.home.rstrip("/"), o.account))
    # the packages beside each other, each in a process of its own
    with concurrent.futures.ProcessPoolExecutor(max_workers=min(len(o.packages), 4)) as pool:
        for p, one in zip(o.packages, pool.map(open_package, o.packages, [look.wanted] * len(o.packages))):
            print(f"{os.path.basename(p)}: {one.files} files looked at")
            if one.files < 3:
                print("  too few: the package was not opened", file=sys.stderr)
                return 1
            look.found += one.found
            look.foreign.update(one.foreign)
    for (p, where), n in sorted(look.foreign.items()):
        print(f"  a path of another machine or of a build in {p}: {where}/... ({n} times)")
    if look.found:
        print(f"THE MACHINE THAT BUILT THE PACKAGES IS IN THEM ({len(look.found)} places):", file=sys.stderr)
        # (the owner stands at every entry of an archive: one line for all of them)
        entries = [f for f in look.found if ENTRY in f]
        for f in [f for f in look.found if ENTRY not in f] + entries[:1]:
            print("  " + f, file=sys.stderr)
        if len(entries) > 1:
            print(f"  and {len(entries) - 1} more entries of archives", file=sys.stderr)
        return 1
    print("no trace of the home folder or of the account of this machine")
    return 0


if __name__ == "__main__":
    sys.exit(main())
