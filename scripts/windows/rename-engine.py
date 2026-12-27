import re
import sys
from pathlib import Path

OLD, NEW = "Ardia", "Aurel"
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


def self_check():
    assert len(OLD) == len(NEW)
    kept = wide("ArdiaApp.dll\0MyArdia\0Ardia.build.json\0")
    after, names = rename(b"\0\0" + wide("Ardia\0ArdiaHTM\0Ardia WebUI\\Chromium\0") + kept)
    assert names == ["Ardia", "ArdiaHTM", "Ardia WebUI\\Chromium"], names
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


main()
