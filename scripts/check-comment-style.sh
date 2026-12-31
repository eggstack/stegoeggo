#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

python3 - "$ROOT_DIR" "$@" <<'PY'
import pathlib
import re
import sys
import tempfile

ROOT = pathlib.Path(sys.argv[1])
ARGS = sys.argv[2:]

EXCLUDED_DIRS = {".git", "target", "node_modules", "dist", "artifacts", "npm", "pkg"}
EXCLUDED_FILES = {
    "bindings/c/abi-v1-symbols.txt",
    "bindings/c/include/stegoeggo.h",
    "bindings/node/index.d.ts",
    "bindings/node/index.js",
}
DEFAULT_ROOTS = (
    "src",
    "stegoeggo-stego",
    "stegoeggo-cli",
    "bindings",
    "fuzz",
    "tests",
    "benches",
    "examples",
    "scripts",
    "packaging",
)
EXTENSIONS = {".rs", ".py", ".js", ".mjs", ".cjs", ".ts", ".sh", ".c", ".h"}
MAX_INLINE_BLOCK_LINES = 3
MAX_DOC_BLOCK_LINES = 16

PLANNING_PATTERNS = (
    (re.compile(r"\bplans/", re.IGNORECASE), "planning document path"),
    (re.compile(r"\bPlan\s+\d{2,4}\b"), "planning reference"),
    (re.compile(r"\bPhase\s+\d+(?:\.\d+)?\b"), "phase reference"),
    (re.compile(r"\bRelease\s+\d+(?:\.\d+)?\b"), "release reference"),
    (re.compile(r"\bM\d{3}\b"), "milestone reference"),
    (re.compile(r"\bADR-\d{4}\b"), "ADR reference"),
    (re.compile(r"\breview finding\b", re.IGNORECASE), "review finding reference"),
    (re.compile(r"\bwork package\b", re.IGNORECASE), "work package reference"),
    (re.compile(r"\bWP\d+\b"), "work package reference"),
)
TODO_PATTERN = re.compile(r"\b(TODO|FIXME|XXX)\b")
BANNER_PATTERN = re.compile(r"[=\-*#~_─━]{4,}")
BANNER_ONLY_PATTERN = re.compile(r"^[\s=\-*#~_─━]{3,}$")


def normalize_text(text: str, block: bool) -> str:
    if block:
        text = re.sub(r"^\s*\*+", "", text)
    return text.strip()


def is_banner(text: str, block: bool) -> bool:
    normalized = normalize_text(text, block)
    if not normalized:
        return False
    return bool(BANNER_ONLY_PATTERN.fullmatch(normalized)) or bool(
        BANNER_PATTERN.search(normalized)
    )


def skip_string(text: str, i: int, quote: str) -> int:
    n = len(text)
    j = i + 1
    while j < n:
        c = text[j]
        if c == "\\":
            j += 2
            continue
        if c == quote:
            return j + 1
        if c == "\n" and quote != "`":
            return j
        j += 1
    return n


def extract_c_like(text: str, suffix: str):
    comments = []
    blocks = []
    i = 0
    n = len(text)
    line = 1
    line_has_code = False
    while i < n:
        c = text[i]
        if c == "\n":
            line += 1
            line_has_code = False
            i += 1
            continue
        if c in " \t\r":
            i += 1
            continue
        if suffix == ".rs" and c == "r":
            j = i + 1
            hashes = 0
            while j < n and text[j] == "#":
                hashes += 1
                j += 1
            if j < n and text[j] == '"':
                end = '"' + "#" * hashes
                k = text.find(end, j + 1)
                if k == -1:
                    k = n
                else:
                    k += len(end)
                line += text[i:k].count("\n")
                line_has_code = True
                i = k
                continue
        if c == "/" and i + 1 < n and text[i + 1] == "/":
            doc = text.startswith("///", i) or text.startswith("//!", i)
            content_start = i + (3 if doc else 2)
            end = text.find("\n", content_start)
            if end == -1:
                end = n
            comments.append(
                {
                    "line": line,
                    "text": text[content_start:end],
                    "doc": doc,
                    "trailing": line_has_code,
                    "block": None,
                    "is_block_body": False,
                    "doc_kind": "line",
                }
            )
            i = end
            continue
        if c == "/" and i + 1 < n and text[i + 1] == "*":
            start_line = line
            doc = text.startswith("/**", i) and not text.startswith("/**/", i)
            trailing = line_has_code
            j = i + 2
            depth = 1
            while j < n and depth > 0:
                if suffix == ".rs" and text.startswith("/*", j):
                    depth += 1
                    j += 2
                    continue
                if text.startswith("*/", j):
                    depth -= 1
                    if depth == 0:
                        break
                    j += 2
                    continue
                j += 1
            end = j if j < n else n
            body = text[i + 2 : end]
            block_id = len(blocks)
            body_lines = body.split("\n")
            blocks.append(block_id)
            for offset, body_line in enumerate(body_lines):
                comments.append(
                    {
                        "line": start_line + offset,
                        "text": body_line,
                        "doc": doc,
                        "trailing": trailing if offset == 0 else False,
                        "block": block_id,
                        "is_block_body": True,
                        "doc_kind": "block-doc" if doc else "block",
                    }
                )
            line += body.count("\n")
            line_has_code = False
            i = end + (2 if end + 2 <= n and text.startswith("*/", end) else 0)
            continue
        if c in ('"', "`") or (c == "'" and suffix != ".rs"):
            line_has_code = True
            i = skip_string(text, i, c)
            continue
        if c == "'" and suffix == ".rs":
            match = re.match(r"'(?:\\.|[^\\'\n])'", text[i:])
            line_has_code = True
            if match:
                i += len(match.group(0))
                continue
            i += 1
            continue
        line_has_code = True
        i += 1
    return comments


def find_hash_comment(line: str):
    quote = None
    escaped = False
    for idx, ch in enumerate(line):
        if quote:
            if escaped:
                escaped = False
                continue
            if ch == "\\" and quote == '"':
                escaped = True
                continue
            if ch == quote:
                quote = None
            continue
        if ch in ("'", '"'):
            quote = ch
            continue
        if ch == "#" and (idx == 0 or line[idx - 1] in " \t"):
            return idx
    return None


def extract_hash_comments(text: str):
    comments = []
    for idx, raw in enumerate(text.splitlines(), 1):
        if idx == 1 and raw.startswith("#!"):
            continue
        start = find_hash_comment(raw)
        if start is None:
            continue
        trailing = bool(raw[:start].strip())
        comments.append(
            {
                "line": idx,
                "text": raw[start + 1 :],
                "doc": False,
                "trailing": trailing,
                "block": None,
                "is_block_body": False,
                "doc_kind": "line",
            }
        )
    return comments


def extract_comments(path: pathlib.Path, text: str):
    suffix = path.suffix
    if suffix in {".py", ".sh"}:
        return extract_hash_comments(text)
    return extract_c_like(text, suffix)


def validate_file(path: pathlib.Path):
    display = path.relative_to(ROOT) if path.is_relative_to(ROOT) else path
    try:
        text = path.read_text(encoding="utf-8")
    except UnicodeDecodeError:
        return []
    comments = extract_comments(path, text)
    violations = []
    for comment in comments:
        body = comment["text"]
        for pattern, label in PLANNING_PATTERNS:
            if pattern.search(body):
                violations.append(
                    (str(display), comment["line"], f"forbidden {label}: {normalize_text(body, comment['is_block_body'])}")
                )
                break
        if TODO_PATTERN.search(body):
            violations.append(
                (str(display), comment["line"], f"forbidden TODO/FIXME marker: {normalize_text(body, comment['is_block_body'])}")
            )
        if is_banner(body, comment["is_block_body"]):
            violations.append((str(display), comment["line"], "section banner comment"))

    doc_groups = []
    inline_groups = []
    for comment in comments:
        if comment["trailing"]:
            continue
        if comment["doc"]:
            doc_groups.append(comment)
        elif not comment["is_block_body"]:
            inline_groups.append(comment)

    def group_ranges(items, key=lambda c: c["line"]):
        groups = []
        current = []
        for item in items:
            if current and key(item) != key(current[-1]) + 1:
                groups.append(current)
                current = []
            current.append(item)
        if current:
            groups.append(current)
        return groups

    for group in group_ranges(doc_groups):
        if len(group) > MAX_DOC_BLOCK_LINES:
            violations.append(
                (
                    str(display),
                    group[0]["line"],
                    f"doc comment block has {len(group)} lines (max {MAX_DOC_BLOCK_LINES})",
                )
            )
    for group in group_ranges(inline_groups):
        if len(group) > MAX_INLINE_BLOCK_LINES:
            violations.append(
                (
                    str(display),
                    group[0]["line"],
                    f"inline comment block has {len(group)} lines (max {MAX_INLINE_BLOCK_LINES})",
                )
            )
    block_groups = {}
    for comment in comments:
        if comment["block"] is not None and comment["is_block_body"]:
            block_groups.setdefault(comment["block"], []).append(comment)
    for block in block_groups.values():
        if block[0]["doc"]:
            if len(block) > MAX_DOC_BLOCK_LINES:
                violations.append(
                    (
                        str(display),
                        block[0]["line"],
                        f"doc block comment has {len(block)} lines (max {MAX_DOC_BLOCK_LINES})",
                    )
                )
        elif len(block) > MAX_INLINE_BLOCK_LINES:
            violations.append(
                (
                    str(display),
                    block[0]["line"],
                    f"block comment has {len(block)} lines (max {MAX_INLINE_BLOCK_LINES})",
                )
            )
    return violations


def collect_files(arguments):
    paths = []
    if arguments:
        for arg in arguments:
            candidate = pathlib.Path(arg)
            if not candidate.is_absolute():
                candidate = ROOT / candidate
            paths.append(candidate)
    else:
        paths = [ROOT / name for name in DEFAULT_ROOTS]
    files = set()
    for path in paths:
        if not path.exists():
            raise SystemExit(f"path does not exist: {path}")
        if path.is_file():
            candidates = [path]
        else:
            candidates = []
            for child in path.rglob("*"):
                if not child.is_file():
                    continue
                rel_parts = child.relative_to(ROOT).parts if child.is_relative_to(ROOT) else child.parts
                if any(part in EXCLUDED_DIRS for part in rel_parts):
                    continue
                candidates.append(child)
        for child in candidates:
            if child.suffix not in EXTENSIONS:
                continue
            if child.is_relative_to(ROOT):
                rel = child.relative_to(ROOT).as_posix()
                if rel in EXCLUDED_FILES:
                    continue
            files.add(child)
    return sorted(files)


def run_self_test():
    root = pathlib.Path(tempfile.mkdtemp())
    clean = root / "clean.rs"
    clean.write_text("/// Short docs.\nfn clean() -> bool { true }\n", encoding="utf-8")
    fixtures = {
        "planning.rs": "// Plan 026 artifact\nfn f() {}\n",
        "banner.rs": "// ====================\nfn f() {}\n",
        "todo.rs": "// TODO: later\nfn f() {}\n",
        "inline.rs": "// one\n// two\n// three\n// four\nfn f() {}\n",
        "doc.rs": "/// " + "\n/// line".join(["doc"] * 17) + "\nfn f() {}\n",
    }
    for name, content in fixtures.items():
        (root / name).write_text(content, encoding="utf-8")
    global ROOT
    original_root = ROOT
    ROOT = root
    try:
        if validate_file(clean):
            raise SystemExit("self-test: clean fixture was flagged")
        for name in fixtures:
            if not validate_file(root / name):
                raise SystemExit(f"self-test: {name} was not flagged")
    finally:
        ROOT = original_root
    print("Comment style guard self-test passed")


if ARGS and ARGS == ["--self-test"]:
    run_self_test()
    raise SystemExit(0)

files = collect_files(ARGS)
all_violations = []
for path in files:
    all_violations.extend(validate_file(path))

if all_violations:
    for display, line, message in all_violations:
        print(f"{display}:{line}: {message}", file=sys.stderr)
    print(
        f"Comment style violations: {len(all_violations)} across {len(files)} files",
        file=sys.stderr,
    )
    raise SystemExit(1)

print(f"Comment style guard passed across {len(files)} files")
PY
