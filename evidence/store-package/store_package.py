"""What a Microsoft Store package says about itself. It opens the .msix as the ZIP it is, runs nothing and changes nothing.

    store_package.py facts <package.msix> <out.json>
    store_package.py check <folder with the .msix and its sums> <facts of the accepted package.json> <repository>
"""
import base64, hashlib, json, re, struct, subprocess, sys, zipfile
import xml.etree.ElementTree as ET
from collections import Counter
from pathlib import Path

local = lambda element: element.tag.rsplit("}", 1)[-1]
sha = lambda data: hashlib.sha256(data).hexdigest()


def program(data):
    """The facts of a Windows program: its machine, its kind, its safety switches, what it loads, its own version text."""
    u16 = lambda at: struct.unpack_from("<H", data, at)[0]
    u32 = lambda at: struct.unpack_from("<I", data, at)[0]
    head = u32(0x3C)
    if data[:2] != b"MZ" or data[head:head + 4] != b"PE\0\0":
        return None
    count, optional, size = u16(head + 6), head + 24, u16(head + 20)
    folders = [struct.unpack_from("<II", data, optional + 112 + 8 * i) for i in range(u32(optional + 108))]
    parts = [struct.unpack_from("<8sIIII", data, optional + size + 40 * i) for i in range(count)]

    def at(address):
        for _, virtual, start, raw, offset in parts:
            if start <= address < start + max(virtual, raw):
                return offset + address - start
        raise ValueError(hex(address))

    def text(address):
        start = at(address)
        return data[start:data.index(b"\0", start)].decode("latin-1")

    def loads(folder, step, name):
        found, entry = [], at(folder[0]) if folder[1] else None
        while entry is not None and u32(entry + name):
            found.append(text(u32(entry + name)))
            entry += step
        return sorted(found, key=str.lower)

    resources = {}
    if folders[2][1]:
        base = at(folders[2][0])

        def walk(offset, path):
            named, numbered = u16(base + offset + 12), u16(base + offset + 14)
            for i in range(named + numbered):
                key, target = struct.unpack_from("<II", data, base + offset + 16 + 8 * i)
                if target & 0x80000000:
                    walk(target & 0x7FFFFFFF, path + [key])
                else:
                    address, length = struct.unpack_from("<II", data, base + target)
                    start = at(address)
                    resources.setdefault(path[0], []).append(data[start:start + length])
        walk(0, [])
    words = {}

    def version(blob, pos, end, depth):
        while pos + 6 < end:
            length, value, _ = struct.unpack_from("<HHH", blob, pos)
            if not length:
                return
            stop, cursor = pos + length, pos + 6
            while blob[cursor:cursor + 2] != b"\0\0":
                cursor += 2
            key = blob[pos + 6:cursor].decode("utf-16-le")
            cursor = (cursor + 5) & ~3
            if depth == 3:
                words[key] = blob[cursor:stop].decode("utf-16-le", "replace").split("\0")[0]
            elif key != "VarFileInfo":
                version(blob, (cursor + (value if depth == 0 else 0) + 3) & ~3, stop, depth + 1)
            pos = (stop + 3) & ~3
    for blob in resources.get(16, []):
        version(blob, 0, len(blob), 0)
    note = b"".join(resources.get(24, [])).decode("utf-8", "replace")
    flags = u16(optional + 70)
    return {
        "machine": hex(u16(head + 4)), "subsystem": u16(optional + 68),
        "switches": [name for bit, name in ((0x20, "high entropy"), (0x40, "random address"), (0x100, "no execute"), (0x4000, "control flow guard")) if flags & bit],
        "loads": loads(folders[1], 20, 12), "loads_late": loads(folders[13], 32, 4) if len(folders) > 13 else [],
        "signature_bytes": folders[4][1], "version_text": words, "icons": len(resources.get(14, [])),
        "asks_for": re.findall(r'requestedExecutionLevel[^>]*level="([^"]+)"', note), "note": re.sub(r"\s+", " ", note)[:900],
    }


def png(data):
    return list(struct.unpack_from(">II", data, 16)) if data[:8] == b"\x89PNG\r\n\x1a\n" else None


def blocks(archive):
    """Every file against the package's own block list: 64 KiB pieces, each with its SHA-256. Returns what does not fit."""
    root, wrong, seen = ET.fromstring(archive.read("AppxBlockMap.xml")), [], set()
    names = {name.replace("%25", "%").lower(): name for name in archive.namelist()}
    unquote = lambda name: re.sub(r"%([0-9A-Fa-f]{2})", lambda m: chr(int(m.group(1), 16)), name)
    plain = {unquote(name).lower(): name for name in archive.namelist()}
    for entry in (e for e in root if local(e) == "File"):
        wanted = entry.attrib["Name"].replace("\\", "/").lower()
        real = plain.get(wanted) or names.get(wanted)
        if real is None:
            wrong.append(entry.attrib["Name"] + " (not in the package)")
            continue
        seen.add(real)
        data = archive.read(real)
        listed = [b.attrib["Hash"] for b in entry if local(b) == "Block"]
        real_hashes = [base64.b64encode(hashlib.sha256(data[i:i + 65536]).digest()).decode() for i in range(0, len(data), 65536)]
        if len(data) != int(entry.attrib["Size"]) or listed != real_hashes:
            wrong.append(entry.attrib["Name"])
    return wrong, sorted(set(archive.namelist()) - seen), len(seen)


BLOCKED = "bash bitsadmin cdb certutil cmd cscript csi dnx fsi hh infdefaultinstall kd lxrun msbuild mshta ntkd ntsd powershell pwsh rcsi reg regedit regedt32 rundll32 schtasks windbg wmic wscript wsl".split()


def facts(package):
    raw = Path(package).read_bytes()
    archive = zipfile.ZipFile(package)
    manifest = archive.read("AppxManifest.xml").decode("utf-8-sig")
    root = ET.fromstring(manifest)
    every = lambda name: [e for e in root.iter() if local(e) == name]
    entries = {i.filename: [i.file_size, sha(archive.read(i))] for i in archive.infolist() if not i.is_dir()}
    applications = every("Application")
    start = applications[0].attrib["Executable"].replace("\\", "/")
    code, pages = archive.read(start), archive.read("nsh/bundle.nshc")
    lower = code.lower()
    wrong, unlisted, listed = blocks(archive)
    return {
        "file": Path(package).name, "bytes": len(raw), "sha256": sha(raw), "whole": archive.testzip() is None,
        "blocks_wrong": wrong, "blocks_unlisted": unlisted, "blocks_listed": listed,
        "manifest": manifest, "identity": dict(every("Identity")[0].attrib),
        "display": [e.text for e in every("DisplayName")], "publisher": [e.text for e in every("PublisherDisplayName")],
        "description": [e.text for e in every("Description")], "tile": [dict(e.attrib) for e in every("VisualElements")],
        "wide": [dict(e.attrib) for e in every("DefaultTile")], "logo": [e.text for e in every("Logo")],
        "windows": [dict(e.attrib) for e in every("TargetDeviceFamily")], "languages": [dict(e.attrib) for e in every("Resource")],
        "capabilities": [[local(e), e.attrib.get("Name")] for c in every("Capabilities") for e in c],
        "starts": [{k: v for k, v in a.attrib.items()} for a in applications],
        "extensions": [[e.attrib.get("Category")] + [dict(x.attrib) for x in e.iter() if x is not e] for e in every("Extension")],
        "entries": entries, "unpacked": sum(v[0] for v in entries.values()),
        "app": json.loads(archive.read("nsh/app.json")), "program": program(code),
        "hosts": sorted({m.decode() for m in re.findall(rb"https?://[A-Za-z0-9.-]+(?::[0-9]+)?", code + b"\0" + pages)}),
        "blocked": [n for n in BLOCKED if re.search(rb"(?<![a-z0-9_])" + n.encode() + rb"\.exe", lower) or (n + ".exe").encode("utf-16-le") in lower],
        "pictures": {n: [png(archive.read(n)), entries[n][0]] for n in entries if n.startswith("assets/") and n.endswith(".png")},
    }


def check(folder, accepted, repository):
    old, bad = json.loads(Path(accepted).read_text()), []

    def want(what, got, wanted):
        good = got == wanted
        print(("ok   " if good else "BAD  ") + f"{what}: {got}" + ("" if good else f"   (wanted {wanted})"))
        if not good:
            bad.append(what)

    def tell(what, value):
        print(f"     {what}: {value}")
    files = sorted(p for p in Path(folder).rglob("*") if p.is_file())
    print("== The file")
    want("files in the artifact", [p.name for p in files], ["SHA256SUMS-windows-store-x64.txt", "eBIRForms-Windows-x64-1.0.5.msix"])
    package = next(p for p in files if p.suffix == ".msix")
    new = facts(package)
    sums = dict(reversed(line.split(None, 1)) for line in next(p for p in files if p.name.startswith("SHA256SUMS")).read_text(encoding="utf-8-sig").splitlines() if line.strip())
    want("its sum in the list", sums.get(package.name), new["sha256"])
    tell("size", f"{new['bytes']:,} bytes = {new['bytes'] / 1e6:.1f} MB, {new['unpacked'] / 1e6:.1f} MB unpacked, {len(new['entries'])} files (1.0.0: {old['bytes'] / 1e6:.1f} MB, {old['unpacked'] / 1e6:.1f} MB, {len(old['entries'])} files)")
    want("the ZIP is whole", new["whole"], True)
    want("files that differ from the package's own block list", new["blocks_wrong"], [])
    want("files outside the block list", new["blocks_unlisted"], old["blocks_unlisted"])
    want("not signed (the Store signs it)", ["AppxSignature.p7x" in new["entries"], new["program"]["signature_bytes"]], [False, 0])

    print("== What Partner Center compares")
    identity = {"Name": "GOLDCODERSCORP.ebirforms", "Publisher": "CN=04F86D81-D5D3-4477-A363-0CAE79356A84", "Version": "1.0.5.0", "ProcessorArchitecture": "x64"}
    for key, value in identity.items():
        want(key, new["identity"].get(key), value)
    want("same identity as the accepted 1.0.0", {k: v for k, v in new["identity"].items() if k != "Version"}, {k: v for k, v in old["identity"].items() if k != "Version"})
    want("publisher's name, as in 1.0.0", new["publisher"], old["publisher"])
    template = (Path(repository) / "assets/windows/AppxManifest.xml").read_text(encoding="utf-8-sig")
    made = template.replace("MSIX_VERSION_PLACEHOLDER", "1.0.5.0").replace('Executable="bir.exe"', 'Executable="eBIRForms.exe"')
    lines = lambda text: [line.rstrip() for line in text.strip().splitlines()]
    want("the manifest is the repository's, word for word", lines(new["manifest"]) == lines(made), True)

    print("== Text that the Store and Windows show")
    want("name", new["display"], ["Buwiz Forms"])
    want("name of the tile", [t["DisplayName"] for t in new["tile"]], ["Buwiz Forms"])
    tell("description", new["description"][0])
    tell("description of the tile", new["tile"][0]["Description"])
    shown = new["display"] + new["publisher"] + new["description"] + [t[k] for t in new["tile"] for k in ("DisplayName", "Description")]
    want("shown texts with the old name", [t for t in shown if re.search(r"(?i)e-?bir\s*forms", t)], [])
    want("name and window title in the app's own file", [new["app"]["name"], new["app"]["window"]["title"]], ["Buwiz Forms", "Buwiz Forms"])
    want("version in the app's own file", new["app"]["version"], "1.0.5")
    tell("version text inside the program", new["program"]["version_text"] or "none")
    tell("the old name where nobody reads it", {"Application Id": new["starts"][0].get("Id"), "program file": new["starts"][0].get("Executable"), "identity": new["identity"]["Name"]})

    print("== Languages, Windows, rights")
    want("languages", new["languages"], [{"Language": "en-us"}])
    want("Windows versions, as in 1.0.0", new["windows"], old["windows"])
    want("rights", new["capabilities"], [["Capability", "internetClient"], ["Capability", "runFullTrust"]])
    want("the same rights as in 1.0.0", new["capabilities"], old["capabilities"])

    print("== What it starts")
    want("programs", new["starts"], [{"Id": "eBIRForms", "Executable": "eBIRForms.exe", "EntryPoint": "Windows.FullTrustApplication"}])
    want("nothing that starts by itself, no service, no link handler", new["extensions"], [])
    want("the only program in the package", [n for n in new["entries"] if re.search(r"(?i)\.(exe|dll|com|scr|bat|cmd|ps1|vbs|js|msi)$", n)], ["eBIRForms.exe"])
    facts_ = new["program"]
    want("made for 64-bit Windows, with a window and no black box", [facts_["machine"], facts_["subsystem"]], ["0x8664", 2])
    want("asks for administrator rights", [level for level in facts_["asks_for"] if level != "asInvoker"], [])
    want("safety switches", facts_["switches"], old["program"]["switches"])
    want("extra C++ files it would need", [d for d in facts_["loads"] + facts_["loads_late"] if re.match(r"(?i)(vcruntime|msvcp|concrt|ucrtbased|vcomp)", d)], [])
    tell("Windows files it loads that 1.0.0 did not", sorted(set(map(str.lower, facts_["loads"] + facts_["loads_late"])) - set(map(str.lower, old["program"]["loads"] + old["program"]["loads_late"]))))
    tell("Windows tools it names", {"now": new["blocked"], "in 1.0.0": old["blocked"]})
    want("the app leaves updates to the Store", [n in new["entries"] for n in ("ebirforms-store-package", "ebirforms-no-self-update")], [True, True])

    print("== Pictures")
    base = {"icon-app": (44, 44), "icon-store": (50, 50), "icon-tile": (150, 150), "icon-wide": (310, 150)}
    wrong, heavy, other = [], [], []
    for name, (size, weight) in new["pictures"].items():
        short = name.split("/")[-1]
        kind, scale, target = short.split(".")[0], re.search(r"scale-(\d+)", short), re.search(r"targetsize-(\d+)", short)
        expected = [int(target.group(1))] * 2 if target else [round(side * int(scale.group(1)) / 100) for side in base[kind]] if scale else size
        if [round(s) for s in size] != expected and not (scale and all(abs(a - b) <= 1 for a, b in zip(size, expected))):
            wrong.append([short, size, expected])
        if (target or scale) and weight > 204800:
            heavy.append([short, weight])
        source = Path(repository) / "assets" / short
        if not source.is_file() or sha(source.read_bytes()) != new["entries"][name][1]:
            other.append(short)
    want("pictures of a wrong size", wrong, [])
    want("pictures over Windows' 200 KB", heavy, [])
    want("pictures that are not the repository's", other, [])
    wanted = {f"{k}.scale-{s}.png" for k in base for s in (100, 125, 150, 200, 400)}
    want("missing sizes", sorted(wanted - {n.split("/")[-1] for n in new["pictures"]}), [])
    want("the list of pictures (resources.pri)", sorted(n for n in new["entries"] if n.endswith(".pri")), sorted(n for n in old["entries"] if n.endswith(".pri")))

    print("== The newest pages are inside")
    pages = zipfile.ZipFile(package).read("nsh/bundle.nshc")
    for text in ("Saves a credential-free archive of this profile and the returns made in this app", "These dates are for a tax year that ends in December.",
                 "No email yet? Check your spam or junk folder.", "Your code has expired. Continue to get a new one.",
                 "Mark as paid", " is not added yet", "to my calendar", "Keep your returns on your account?"):
        want(text, text.encode() in pages, True)

    print("== What else is inside")
    tell("kinds", Counter(Path(n).suffix.lower() or n for n in new["entries"]).most_common())
    odd = [n for n in new["entries"] if re.search(r"(?i)\.(pdb|map|env|pfx|pem|key|log|sqlite|db|psd|ts|tsx|rs|md|html?|css|csv|xlsx?|pdf)$|(^|/)(\.git|tests?|fixtures|node_modules|samples?)(/|$)", n)]
    want("files that do not belong into a package", odd, [])
    gone, more = sorted(set(old["entries"]) - set(new["entries"])), sorted(set(new["entries"]) - set(old["entries"]))
    tell("no longer inside", dict(Counter(n.rsplit("/", 1)[0] if "/" in n else n for n in gone)))
    tell("new since 1.0.0", more)
    known = lambda text: subprocess.run(["git", "-C", repository, "grep", "-qF", text, "HEAD", "--", ".", ":!evidence"]).returncode == 0
    mask = lambda text: text if known(text) else f"(not in the repository, {len(text)} letters)"
    tell("web addresses new since 1.0.0", [mask(h) for h in new["hosts"] if h not in old["hosts"]])
    tell("web addresses no longer named", [mask(h) for h in old["hosts"] if h not in new["hosts"]])
    print("RESULT:", "all right" if not bad else f"{len(bad)} WRONG: " + "; ".join(bad))
    return bool(bad)


if __name__ == "__main__":
    if sys.argv[1] == "facts":
        Path(sys.argv[3]).write_text(json.dumps(facts(sys.argv[2]), indent=1, sort_keys=True) + "\n")
    else:
        sys.exit(check(*sys.argv[2:5]))
