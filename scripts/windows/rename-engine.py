import gzip
import hashlib
import re
import struct
import sys
from pathlib import Path

OLD, NEW = "Ardia", "Aurel"
SHOWN_NAME = b"Aurelia"
PAK_HEADER = struct.Struct("<IBxxxHH")
PAK_ENTRY = struct.Struct("<HI")
WHOLE_NAMES = ["", "App.dll", ".build.json", "HTM", "PDF", " WebUI", " WebUI\\Chromium", " HTML Document", " PDF Document"]
FILES_THAT_PICK_THE_PROFILE_FOLDER = ["chrome.dll", "chrome_elf.dll", "chrome.exe"]
HELP = "https://github.com/limat3/aurelia-browser"
MESSAGES = {
    "Installing Ardia again from ardia.dev usually fixes this.": "Installing Aurelia again usually fixes this.",
    "Ardia's app library doesn't match its engine.": "Aurelia's library doesn't match its engine.",
    "Ardia couldn't start.": "Aurelia can't start.",
    "Installing Ardia again won't help. See https://ardia.dev/docs/windows-blocked for what you can do.":
        f"Installing Aurelia again won't help. See {HELP} for help.",
    "If installing Ardia again from ardia.dev doesn't help, see https://ardia.dev/docs/windows-blocked for what you can do.":
        f"If installing Aurelia again doesn't help, see {HELP} for what you can do.",
    "Windows blocked Ardia because of a security policy on this PC, such as Smart App Control or one set by your organization":
        "Windows blocked Aurelia because of a security policy on this PC, such as Smart App Control or your organization's",
    "Windows couldn't verify Ardia's app library. The file may be damaged, or a security policy on this PC may be blocking it":
        "Windows couldn't verify Aurelia's library. The file may be damaged, or a security policy on this PC may be blocking it",
    "A file Ardia needs is missing from its folder": "A file Aurelia needs isn't in its folder",
    "Ardia's app library could not be loaded": "Aurelia's library could not be loaded",
    "Ardia didn't finish starting the last few times": "Aurelia didn't finish opening a few times",
    "Installing Ardia again usually fixes this.": "Installing Aurelia again may fix this.",
    "Ardia couldn't start: the browser UI is missing from": "Aurelia can't start: the browser UI is missing from",
    "ardia_screenshot.png": "aurelia_snapshot.png",
}
ENGINE_TEXT = {
    "https://ardia.dev/otel/v1/logs": "https://x.invalid/otel/v1/logs",
    "Ardia keeps calls and picture in picture at full speed.": "Aurelia keeps calls and small videos at full speed.",
    "Ardia's anti-fingerprinting": "Aurelia anti-fingerprinting",
    "[Ardia Noise]": "[Extra Noise]",
    "Ardia Noise": "Extra Noise",
    " Ardia flag": " Extra flag",
    "Controls whether Ardia asks": "Controls whether to ask",
}
ICONS = {
    "9a2332f8bf252ae4e8087352f80208098471656481b92e2bc86a7031202fe283": 16,
    "a6aaa93e38c4bacbc5db45d83797f0f8226e524290c63d1185922d5eccfd8014": 22,
    "c9c7fc74e7d7803d11aaefdb7b1f39e96b3f84c63b6751a645e4bea6c45e0eec": 24,
    "123a844db62299fb7a301ea5a6053998ef17b2bb866b97a1f8e24e40c40855f1": 32,
    "ee506670824c022e3cde4f66ca8621e11b5d24ba55cb1829af36a6fc39f1b473": 44,
    "f129c976ca36ebb8ba8bc827c34efd9e02464eb8483bf54acdaf097034668252": 64,
    "7f0c5b7ffbfa26ce343419a2088638569d106585c05ba843160c0ea38d2823a4": 128,
    "f9b3a4197d0e2858d7787dad4f9900ddd7415fd66b9a24c1ae0fad6460d277fd": 256,
}
ICONS_IN = {"chrome_100_percent.pak": 3, "chrome_200_percent.pak": 3, "resources.pak": 4}
PAGE_TEXT = [
    (b"replace(CHROME_NAME_REGEX, 'Ardia')", b"replace(CHROME_NAME_REGEX, 'Aurelia')"),
    (b"github.com/mantrakp04/ardia/issues/new", b"github.com/limat3/aurelia-browser/issues/new"),
]


def wide(text):
    return text.encode("utf-16-le")


def whole_names(old):
    names = b"|".join(re.escape(wide(old + name)) for name in WHOLE_NAMES)
    return re.compile(rb"(?<![\x20-\x7e]\x00)(?:" + names + rb")(?=\x00\x00)")


def rename(data):
    found = whole_names(OLD)
    names = [match.group().decode("utf-16-le") for match in found.finditer(data)]
    size = len(wide(OLD))
    return found.sub(lambda match: wide(NEW) + match.group()[size:], data), names


def rename_messages(data):
    missing = []
    for old, new in MESSAGES.items():
        assert len(new) <= len(old), new
        if wide(old) not in data:
            missing.append(old)
        data = data.replace(wide(old), wide(new.ljust(len(old))))
    for old, new in ENGINE_TEXT.items():
        assert len(new) <= len(old), new
        if old.encode() not in data:
            missing.append(old)
        data = data.replace(old.encode(), new.ljust(len(old)).encode())
    return data, missing


def repack(pak, change):
    version, _, count, _ = PAK_HEADER.unpack_from(pak)
    if version != 5:
        sys.exit(f"a resource file has format {version}: check rename-engine by hand")
    entries = [PAK_ENTRY.unpack_from(pak, PAK_HEADER.size + PAK_ENTRY.size * at) for at in range(count + 1)]
    table_end = PAK_HEADER.size + PAK_ENTRY.size * (count + 1)
    aliases = pak[table_end:entries[0][1]]
    parts = [pak[start:end] for (_, start), (_, end) in zip(entries, entries[1:])]
    renamed = [change(part) for part in parts]
    table, at = b"", entries[0][1]
    for (name, _), part in zip(entries, renamed + [b""]):
        table += PAK_ENTRY.pack(name, at)
        at += len(part)
    changed = sum(old != new for old, new in zip(parts, renamed))
    return pak[:PAK_HEADER.size] + table + aliases + b"".join(renamed), changed


def rename_shown_text(text):
    return re.sub(rb"(?<![A-Za-z])Ardia(?![A-Za-z])", SHOWN_NAME, text)


def new_picture_or_page(part):
    side = ICONS.get(hashlib.sha256(part).hexdigest())
    if side:
        return (Path(__file__).parent / "icons" / f"{side}.png").read_bytes()
    if part[:2] != b"\x1f\x8b":
        return part
    page = renamed = gzip.decompress(part)
    for old, new in PAGE_TEXT:
        renamed = renamed.replace(old, new)
    return part if renamed == page else gzip.compress(renamed, mtime=0)


def self_check():
    assert len(OLD) == len(NEW)
    kept = wide("MyArdia\0Ardia.test-build\0")
    after, names = rename(b"\0\0" + wide("Ardia\0ArdiaApp.dll\0Ardia.build.json\0Ardia WebUI\\Chromium\0") + kept)
    assert names == ["Ardia", "ArdiaApp.dll", "Ardia.build.json", "Ardia WebUI\\Chromium"], names
    whole = wide("".join(MESSAGES)) + "|".join(ENGINE_TEXT).encode()
    assert rename_messages(whole)[1] == [] and len(rename_messages(whole)[0]) == len(whole)
    pak = PAK_HEADER.pack(5, 1, 2, 1) + b"".join(PAK_ENTRY.pack(*entry) for entry in [(1, 34), (2, 44), (0, 53)])
    pak += b"\3\0\0\0" + b"$1 - Ardia" + b"ardia://x"
    shown, changed = repack(pak, rename_shown_text)
    assert changed == 1 and shown[34:] == b"$1 - Aureliaardia://x", shown
    assert [PAK_ENTRY.unpack_from(shown, 12 + 6 * at) for at in range(3)] == [(1, 34), (2, 46), (0, 55)]
    assert after == b"\0\0" + wide("Aurel\0AurelApp.dll\0Aurel.build.json\0Aurel WebUI\\Chromium\0") + kept


def main():
    self_check()
    root = Path(sys.argv[1])
    missing = [name for name in FILES_THAT_PICK_THE_PROFILE_FOLDER if not (root / name).is_file()]
    if missing:
        sys.exit(f"the engine has no {', '.join(missing)}")
    for path in sorted(root.iterdir()):
        if path.suffix.lower() not in (".dll", ".exe"):
            continue
        data = path.read_bytes()
        renamed, names = rename(data)
        if path.name in FILES_THAT_PICK_THE_PROFILE_FOLDER and OLD not in names:
            sys.exit(f"{path.name} doesn't hold the folder name {OLD}: the engine changed, so check it by hand")
        missing = []
        if path.name == "chrome.dll":
            renamed, missing = rename_messages(renamed)
        for message in missing:
            print(f"::warning::the engine no longer says {message!r}: check rename-engine's MESSAGES")
        if names:
            assert len(renamed) == len(data)
            path.write_bytes(renamed)
            print(f"rename-engine: {path.name}: {len(names)} names ({', '.join(sorted(set(names)))})")
    languages = sorted((root / "locales").glob("*.pak"))
    if not languages:
        sys.exit("the engine has no language files")
    total = 0
    for path in languages:
        renamed, changed = repack(path.read_bytes(), rename_shown_text)
        path.write_bytes(renamed)
        total += changed
    print(f"rename-engine: {total} texts in {len(languages)} language files name {SHOWN_NAME.decode()}")
    for name, expected in ICONS_IN.items():
        path = root / name
        renamed, changed = repack(path.read_bytes(), new_picture_or_page)
        path.write_bytes(renamed)
        print(f"rename-engine: {name}: {changed} pictures and pages changed")
        if changed < expected:
            print(f"::warning::{name} should hold {expected} old icons: check rename-engine's ICONS")


main()
