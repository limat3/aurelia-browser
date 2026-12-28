import re
import struct
import sys
from pathlib import Path

OLD, NEW = "Ardia", "Aurel"
SHOWN_NAME = b"Aurelia"
PAK_HEADER = struct.Struct("<IBxxxHH")
PAK_ENTRY = struct.Struct("<HI")
WHOLE_NAMES = ["", "HTM", "PDF", " WebUI", " WebUI\\Chromium", " HTML Document", " PDF Document"]
FILES_THAT_PICK_THE_PROFILE_FOLDER = ["chrome.dll", "chrome_elf.dll", "chrome.exe"]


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


def rename_shown_text(pak):
    version, encoding, count, _ = PAK_HEADER.unpack_from(pak)
    if version != 5 or encoding != 1:
        sys.exit(f"a language file has format {version} and encoding {encoding}: check rename-engine by hand")
    entries = [PAK_ENTRY.unpack_from(pak, PAK_HEADER.size + PAK_ENTRY.size * at) for at in range(count + 1)]
    table_end = PAK_HEADER.size + PAK_ENTRY.size * (count + 1)
    aliases = pak[table_end:entries[0][1]]
    texts = [pak[start:end] for (_, start), (_, end) in zip(entries, entries[1:])]
    renamed = [re.sub(rb"(?<![A-Za-z])Ardia(?![A-Za-z])", SHOWN_NAME, text) for text in texts]
    table, at = b"", entries[0][1]
    for (name, _), text in zip(entries, renamed + [b""]):
        table += PAK_ENTRY.pack(name, at)
        at += len(text)
    changed = sum(old != new for old, new in zip(texts, renamed))
    return pak[:PAK_HEADER.size] + table + aliases + b"".join(renamed), changed


def self_check():
    assert len(OLD) == len(NEW)
    kept = wide("ArdiaApp.dll\0MyArdia\0Ardia.build.json\0")
    after, names = rename(b"\0\0" + wide("Ardia\0ArdiaHTM\0Ardia WebUI\\Chromium\0") + kept)
    assert names == ["Ardia", "ArdiaHTM", "Ardia WebUI\\Chromium"], names
    pak = PAK_HEADER.pack(5, 1, 2, 1) + b"".join(PAK_ENTRY.pack(*entry) for entry in [(1, 34), (2, 44), (0, 53)])
    pak += b"\3\0\0\0" + b"$1 - Ardia" + b"ardia://x"
    shown, changed = rename_shown_text(pak)
    assert changed == 1 and shown[34:] == b"$1 - Aureliaardia://x", shown
    assert [PAK_ENTRY.unpack_from(shown, 12 + 6 * at) for at in range(3)] == [(1, 34), (2, 46), (0, 55)]
    assert after == b"\0\0" + wide("Aurel\0AurelHTM\0Aurel WebUI\\Chromium\0") + kept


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
        if names:
            assert len(renamed) == len(data)
            path.write_bytes(renamed)
            print(f"rename-engine: {path.name}: {len(names)} names ({', '.join(sorted(set(names)))})")
    languages = sorted((root / "locales").glob("*.pak"))
    if not languages:
        sys.exit("the engine has no language files")
    total = 0
    for path in languages:
        renamed, changed = rename_shown_text(path.read_bytes())
        path.write_bytes(renamed)
        total += changed
    print(f"rename-engine: {total} texts in {len(languages)} language files name {SHOWN_NAME.decode()}")


main()
