#!/usr/bin/env bash
# Allow HotSpot Attach in Lunar Client.
#
# Lunar 3.7/3.8 launches the game JVM with -XX:+DisableAttachMechanism (and
# _JAVA_OPTIONS / JAVA_TOOL_OPTIONS / JDK_JAVA_OPTIONS set to the same value)
# whenever its own settings.enableAttach store entry is false. Lunar 3.8
# rewrites launcher.json during the settings migration and the entry is absent
# in a migrated profile, so attach-based injection stops working after the
# update.
#
# Usage:
#   tools/lunar-attach.sh            enable settings.enableAttach
#   tools/lunar-attach.sh --check    print the current state only
#   tools/lunar-attach.sh --off      restore the pre-update (disabled) state
#
# The edit is byte-exact outside the one JSON member, an untouched copy is kept
# next to the file as launcher.json.openvape-backup, and the launcher must be
# quit before the change survives.
set -euo pipefail

settings=${LUNAR_SETTINGS:-$HOME/.lunarclient/settings/launcher.json}
mode=enabled

case ${1:-} in
    "") ;;
    --check | -c) mode=check ;;
    --off | --disable) mode=disabled ;;
    -h | --help)
        sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'
        exit 0
        ;;
    *)
        echo "Unknown argument: $1" >&2
        echo "Usage: $0 [--check|--off]" >&2
        exit 2
        ;;
esac

if [[ ! -r $settings ]]; then
    echo "Lunar Client settings were not found at $settings" >&2
    echo "Start the Lunar Client launcher once, then retry." >&2
    exit 1
fi

python3 - "$settings" "$mode" <<'PY'
import json
import os
import shutil
import sys

path, mode = sys.argv[1], sys.argv[2]
KEY = "enableAttach"

with open(path, "r", encoding="utf-8") as handle:
    source = handle.read()

try:
    parsed = json.loads(source)
except json.JSONDecodeError as error:
    sys.exit(f"{path} is not valid JSON: {error}")
if not isinstance(parsed, dict):
    sys.exit(f"{path} does not contain a JSON object")

current = parsed.get("settings", {}).get(KEY) if isinstance(parsed.get("settings"), dict) else None
state = "true" if current is True else "false" if current is False else "missing"
print(f"Lunar Client settings: {path}")
print(f"settings.{KEY}: {state}")

if mode == "check":
    sys.exit(0)

wanted = mode == "enabled"
if current is wanted:
    print(f"Nothing to do; settings.{KEY} is already {str(wanted).lower()}")
    sys.exit(0)


def skip_space(text, index):
    while index < len(text) and text[index].isspace():
        index += 1
    return index


def string_end(text, index):
    index += 1
    while index < len(text):
        if text[index] == "\\":
            index += 2
        elif text[index] == '"':
            return index + 1
        else:
            index += 1
    raise ValueError("unterminated string")


def object_after_key(text, key):
    needle = f'"{key}"'
    start = text.find(needle)
    if start < 0:
        return None
    index = skip_space(text, start + len(needle))
    if index >= len(text) or text[index] != ":":
        return None
    index = skip_space(text, index + 1)
    if index >= len(text) or text[index] != "{":
        return None
    depth = 0
    scan = index
    while scan < len(text):
        character = text[scan]
        if character == '"':
            scan = string_end(text, scan)
            continue
        if character == "{":
            depth += 1
        elif character == "}":
            depth -= 1
            if depth == 0:
                return index, scan
        scan += 1
    raise ValueError("unbalanced settings object")


span = object_after_key(source, "settings")
if span is None:
    sys.exit(f"{path} has no settings object")
open_index, close_index = span
body = source[open_index + 1:close_index]
literal = "true" if wanted else "false"

needle = f'"{KEY}"'
offset = body.find(needle)
if offset >= 0:
    value_start = skip_space(source, open_index + 1 + offset + len(needle))
    if value_start >= len(source) or source[value_start] != ":":
        sys.exit(f"cannot parse settings.{KEY}")
    value_start = skip_space(source, value_start + 1)
    for token in ("true", "false"):
        if source.startswith(token, value_start):
            value_end = value_start + len(token)
            break
    else:
        sys.exit(f"settings.{KEY} is not a boolean")
    edited = source[:value_start] + literal + source[value_end:]
else:
    line_start = body.find("\n")
    indent = "\t\t"
    if line_start >= 0:
        candidate = body[line_start + 1:]
        stripped = candidate.lstrip()
        if stripped and len(candidate) > len(stripped):
            indent = candidate[: len(candidate) - len(stripped)]
    insertion = (
        f'"{KEY}": {literal}'
        if body.strip() == ""
        else f'\n{indent}"{KEY}": {literal},'
    )
    edited = source[: open_index + 1] + insertion + source[open_index + 1:]

check = json.loads(edited)
if check.get("settings", {}).get(KEY) is not wanted:
    sys.exit("the edited launcher.json did not store the attach setting")

backup = path + ".openvape-backup"
if not os.path.exists(backup):
    shutil.copy2(path, backup)
    print(f"Kept an untouched copy at {backup}")

temporary = path + ".openvape-tmp"
with open(temporary, "w", encoding="utf-8") as handle:
    handle.write(edited)
    handle.flush()
    os.fsync(handle.fileno())
shutil.copymode(path, temporary)
os.replace(temporary, path)
print(f"Wrote settings.{KEY} = {literal}")
PY

if pgrep -f 'lunarclient' >/dev/null 2>&1; then
    echo
    echo "The Lunar Client launcher is running."
    echo "Quit the launcher and the game completely, then relaunch, so the flag is not applied again."
    echo "Its own save on exit can drop this entry: run '$0 --check' afterwards and re-run"
    echo "without arguments if settings.enableAttach is missing again."
fi

if [[ $mode == enabled ]]; then
    cat <<EOF

Next: start Lunar Client and inject without --force:
  ./tools/inject.sh <pid>            # or: openvape --inject <pid>
EOF
fi
