import json
import re
import sys

RUST_COMMENT = re.compile(r"^\s*(//|/\*|\*/|\*\s)|\s//|/\*")
TOML_COMMENT = re.compile(r"^\s*#|\s#\s")


def comment_lines(text, pattern):
    return [line for line in text.splitlines() if pattern.search(line)]


def added_text(tool_input):
    if "content" in tool_input:
        return tool_input["content"], ""
    if "new_string" in tool_input:
        return tool_input["new_string"], tool_input.get("old_string", "")
    return "", ""


def main():
    payload = json.load(sys.stdin)
    tool_input = payload.get("tool_input", {})
    path = tool_input.get("file_path", "")
    if path.endswith(".rs"):
        pattern = RUST_COMMENT
    elif path.endswith(".toml"):
        pattern = TOML_COMMENT
    else:
        return 0

    new, old = added_text(tool_input)
    existing = set(comment_lines(old, pattern))
    offending = [l for l in comment_lines(new, pattern) if l not in existing]
    if not offending:
        return 0

    shown = "\n".join(offending[:10])
    sys.stderr.write(
        f"Comments are banned in this project (see CLAUDE.md). {path} now contains comment lines you added:\n"
        f"{shown}\n"
        "Remove them now. If the code needs explaining, rename, retype or split it instead.\n"
    )
    return 2


sys.exit(main())
