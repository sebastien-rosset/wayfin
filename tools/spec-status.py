#!/usr/bin/env python3
"""Which acceptance criteria of the specs have tests, and which do not.

A numbered item under "## Acceptance criteria" is one of:

- deferred: the spec has a line `Not implemented: #N` (the whole spec), or
  `Not implemented: #N, criteria 3 and 5 to 7`. This wins over a test, which may cover only a part.
- tested: a comment in test code names it: `SPEC-0103, criteria 6 to 10`, `criterion 6 of SPEC-0103`,
  or a bare `Criterion 6`. A bare one belongs to the spec of the section it is in (after a
  `// --- SPEC-0103 ---` line), else to the one spec the file's `//!` header names, else to the only
  spec the file names. Where it could be either of two specs, it counts for neither.
- listed: no comment names it, but a row of the spec's "## Tests" table does and everything in the
  row exists. That is the spec's word for it, so it does not satisfy `--check`.
- untracked: none of these.

A test claims to cover a criterion; nothing here says that the test is a good one.

`tools/spec-status-baseline.txt` lists the criteria that had neither a comment nor an issue when this
check came. `--check` fails on any other such criterion, on an entry that is no longer needed, and on
a comment or a line that names a criterion that does not exist. `--update` takes out the entries that
are no longer needed; it never adds one.

    python3 tools/spec-status.py              # one line per spec with a gap, and the totals
    python3 tools/spec-status.py 0103 0179    # every criterion of these specs
    python3 tools/spec-status.py --check
    python3 tools/spec-status.py --update
"""

import dataclasses
import fnmatch
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
BASELINE = "tools/spec-status-baseline.txt"

NUMBER = r"\d+[a-z]?"
LIST = rf"{NUMBER}(?:(?:\s*,\s*(?:and\s+)?|\s+and\s+|\s+to\s+|\s*-\s*){NUMBER})*"
MENTION = re.compile(
    rf"(?:SPEC-(\d{{4}})(?:'s|[,:])?\s+)?\(?\b[Cc]riteri(?:on|a)\s+({LIST})(?:\s+(?:of|in)\s+SPEC-(\d{{4}}))?"
)
SECTION = re.compile(r"([-=]{3,}\s*)?SPEC-(\d{4})")
COMMENT = re.compile(r"^\s*(?://[/!]?|#(?![\[!]))\s?(.*)$")
DEFERRED = re.compile(r"^(?:[-*]\s+)?Not implemented:(.*)$", re.MULTILINE)
DEFERRAL = re.compile(rf"\s*#(\d+)(?:,\s*criteri(?:on|a)\s+({LIST}))?\.?\s*")
TEST_FUNCTION = re.compile(r"#\[(?:\w+::)*test\b[^\]]*\]\s*(?:#\[[^\]]*\]\s*)*(?:async\s+)?fn\s+(\w+)")
PROPTEST_FUNCTION = re.compile(r"^\s*fn\s+(\w+)\s*\([^)]*\bin\b", re.MULTILINE)
PYTHON_TEST = re.compile(r"^\s*def\s+(test_\w+)", re.MULTILINE)


@dataclasses.dataclass
class Criterion:
    state: str = "untracked"
    issue: str = ""


@dataclasses.dataclass
class Report:
    specs: dict  # spec number -> criterion number -> Criterion
    titles: dict  # spec number -> heading
    errors: list


def order(number: str) -> tuple:
    return int(re.match(r"\d+", number)[0]), number


def expand(text: str) -> list:
    """`1, 3 to 5 and 7` as ["1", "3", "4", "5", "7"]."""
    numbers = []
    for part in re.split(r"\s*,\s*(?:and\s+)?|\s+and\s+", text):
        ends = re.split(r"\s+to\s+|\s*-\s*", part)
        if len(ends) == 2 and all(end.isdigit() for end in ends):
            numbers += [str(i) for i in range(int(ends[0]), int(ends[1]) + 1)]
        else:
            numbers += ends
    return numbers


def section(text: str, heading: str) -> str | None:
    start = re.search(rf"^## {heading}\b.*$", text, re.MULTILINE)
    if not start:
        return None
    body = text[start.end():]
    end = re.search(r"^## ", body, re.MULTILINE)
    return body[: end.start()] if end else body


def test_code(root: pathlib.Path) -> dict:
    """Path -> the test code in it. Of a source file, only what follows `#[cfg(test)]`."""
    code = {}
    for folder in ("crates", "tools", "garmin/source/tests"):
        for path in (root / folder).rglob("*"):
            if path.suffix not in (".rs", ".py", ".mc") or "target" in path.parts:
                continue
            name = path.relative_to(root).as_posix()
            text = path.read_text(encoding="utf-8", errors="replace")
            whole = (
                name.endswith("/tests.rs")
                or any(part in ("tests", "benches", "fuzz_targets") for part in path.relative_to(root).parts)
            )
            if not whole:
                start = text.find("#[cfg(test)]")
                if start < 0 or path.suffix != ".rs":
                    continue
                text = text[start:]
            code[name] = text
    return code


def blocks(text: str) -> list:
    """The comments of a file, each run of comment lines as one: (not indented, header, text)."""
    found, run = [], []
    for line in [*text.splitlines(), ""]:
        comment = COMMENT.match(line)
        if comment:
            if not run:
                top, header = not line[0].isspace(), line.startswith("//!")
            run.append(comment[1].strip())
        elif run:
            found.append((top, header, " ".join(run)))
            run = []
    return found


def tagged(code: dict) -> dict:
    """(spec, criterion) -> a file in which a comment of the test code names it."""
    pairs = {}
    for path, text in code.items():
        comments = blocks(text)
        header = " ".join(comment for _, is_header, comment in comments if is_header)
        own = set(re.findall(r"SPEC-(\d{4})", header)) or {
            spec for _, _, comment in comments for spec in re.findall(r"SPEC-(\d{4})", comment)
        }
        current = next(iter(own)) if len(own) == 1 else None
        for top, is_header, comment in comments:
            start = SECTION.match(comment) if top and not is_header else None
            if start:
                # A ruled line opens the section of its spec. A plain comment that starts with another
                # spec may or may not: bare criteria below it count for neither.
                current = start[2] if start[1] or start[2] == current else None
            for mention in MENTION.finditer(comment):
                spec = mention[1] or mention[3]
                if not spec and set(re.findall(r"SPEC-(\d{4})", comment[: mention.start()])) <= {current}:
                    spec = current
                if spec:
                    pairs.update({(spec, number): path for number in expand(mention[2])})
    return pairs


class Tests:
    """What a row of a "Tests" table can name."""

    def __init__(self, root: pathlib.Path, code: dict):
        self.root = root
        self.functions = {}
        for path, text in code.items():
            pattern = [PYTHON_TEST] if path.endswith(".py") else [TEST_FUNCTION]
            if "proptest!" in text:
                pattern.append(PROPTEST_FUNCTION)
            self.functions[path] = {name for p in pattern for name in p.findall(text)}
        self.names = set().union(*self.functions.values()) if code else set()
        self.targets = {pathlib.PurePath(p).stem for p in code if "/fuzz_targets/" in p}
        self.code = code

    def has(self, token: str) -> bool:
        path, _, name = token.partition("::")
        if "/" in path:
            path = path.rstrip("/")
            inside = [p for p in self.code if p == path or p.startswith(path + "/")]
            if not name:
                return bool(inside)
            return any(self._match(name.split("::")[-1], self.functions[p]) for p in inside)
        parts = token.split("::")
        crate = f"crates/{parts[0].replace('_', '-')}/"
        if len(parts) > 1 and any(p.startswith(crate) for p in self.code):
            if self._files(parts):
                return True
            files = self._files(parts[:-1])
            return any(self._match(parts[-1], self.functions[p]) for p in files)
        return self._match(parts[-1], self.names | self.targets)

    def _files(self, parts: list) -> list:
        """The test code of the module `crate::a::b`: its file, a folder of them, or an inline one."""
        module = "/".join([f"crates/{parts[0].replace('_', '-')}/src", *parts[1:]])
        files = [p for p in self.code if p == f"{module}.rs" or p.startswith(f"{module}/")]
        if parts[-1] == "tests":
            parent = f"{module.removesuffix('/tests')}.rs"
            if "#[cfg(test)]" in self.code.get(parent, ""):
                files.append(parent)
        return files

    @staticmethod
    def _match(pattern: str, names: set) -> bool:
        return any(fnmatch.fnmatchcase(name, pattern) for name in names)


def listed(table: str, tests: Tests) -> list:
    """Criteria of the table rows in which everything named exists."""
    numbers = []
    for row in re.findall(r"^\|(.*)\|\s*$", table, re.MULTILINE):
        cells = [cell.strip() for cell in row.split("|")]
        first = re.match(LIST, cells[0])
        if len(cells) < 2 or not first:
            continue
        named = re.findall(r"`([^`]+)`", cells[1])
        if named and all(tests.has(token) for token in named):
            numbers += expand(first[0])
    return numbers


def report(root: pathlib.Path = ROOT) -> Report:
    code = test_code(root)
    tags, tests = tagged(code), Tests(root, code)
    result = Report({}, {}, [])
    for path in sorted((root / "specs").glob("[0-9]*.md")):
        spec, text = path.name[:4], path.read_text(encoding="utf-8")
        body = section(text, "Acceptance criteria") or ""
        numbers = re.findall(rf"^({NUMBER})\. ", body, re.MULTILINE)
        if not numbers:
            result.errors.append(f"SPEC-{spec}: no numbered items under '## Acceptance criteria'")
        heading = re.search(r"^# (.*)$", text, re.MULTILINE)
        result.titles[spec] = heading[1] if heading else path.name
        if len(numbers) != len(set(numbers)) or spec in result.specs:
            result.errors.append(f"SPEC-{spec}: a spec number or a criterion number is used twice")
        criteria = result.specs[spec] = {number: Criterion() for number in numbers}
        for number in listed(section(text, "Tests") or "", tests):
            if number in criteria:
                criteria[number].state = "listed"
        for (named, number), file in sorted(tags.items()):
            if named != spec:
                continue
            if number in criteria:
                criteria[number].state = "tested"
            else:
                result.errors.append(f"{file}: names SPEC-{spec} criterion {number}, which does not exist")
        for line in DEFERRED.findall(text):
            deferral = DEFERRAL.fullmatch(line)
            if not deferral:
                result.errors.append(
                    f"SPEC-{spec}: write 'Not implemented: #N' or 'Not implemented: #N, criteria 2 to 4'"
                )
                continue
            for number in expand(deferral[2]) if deferral[2] else numbers:
                if number in criteria:
                    criteria[number] = Criterion("deferred", deferral[1])
                else:
                    result.errors.append(f"SPEC-{spec}: deferred criterion {number} does not exist")
    return result


def read_baseline(root: pathlib.Path) -> tuple:
    """The comment lines, and the (spec, criterion) pairs."""
    comments, pairs = [], set()
    path = root / BASELINE
    for line in path.read_text(encoding="utf-8").splitlines() if path.exists() else []:
        if line.startswith("#") or not line.strip():
            comments.append(line)
        else:
            spec, *numbers = line.split()
            pairs.update((spec, number) for number in numbers)
    return comments, pairs


def pairs_in(result: Report, *states: str) -> set:
    return {
        (spec, number)
        for spec, criteria in result.specs.items()
        for number, criterion in criteria.items()
        if criterion.state in states
    }


def untagged(result: Report) -> set:
    """Criteria with neither a comment in a test nor an issue: what the baseline is about."""
    return pairs_in(result, "listed", "untracked")


def check(root: pathlib.Path = ROOT) -> list:
    """Untagged criteria that the baseline does not list."""
    new = untagged(report(root)) - read_baseline(root)[1]
    return [f"SPEC-{s} criterion {n}" for s, n in sorted(new, key=lambda p: (p[0], order(p[1])))]


def numbers_of(criteria: dict, state: str) -> list:
    return sorted((n for n, c in criteria.items() if c.state == state), key=order)


def print_summary(result: Report, baseline: set) -> None:
    totals = {"tested": 0, "listed": 0, "deferred": 0, "untracked": 0}
    for spec, criteria in result.specs.items():
        counts = {state: len(numbers_of(criteria, state)) for state in totals}
        totals = {state: totals[state] + counts[state] for state in totals}
        if counts["deferred"] or counts["untracked"]:
            gaps = []
            if counts["untracked"]:
                gaps.append(f"no test: {', '.join(numbers_of(criteria, 'untracked'))}")
            for issue in sorted({c.issue for c in criteria.values() if c.issue}, key=int):
                its = sorted((n for n, c in criteria.items() if c.issue == issue), key=order)
                gaps.append(f"not implemented (#{issue}): {', '.join(its)}")
            print(f"{counts['tested'] + counts['listed']:3}/{len(criteria):<3} {result.titles[spec]}\n        {'; '.join(gaps)}")
    total = sum(totals.values())
    print(
        f"\n{total} criteria in {len(result.specs)} specs: {totals['tested']} tested, "
        f"{totals['listed']} only listed in a spec's table, {totals['deferred']} deferred to an issue, "
        f"{totals['untracked']} with no test found. {len(untagged(result) & baseline)} are older than "
        "this check and no test names them."
    )
    print("'No test found' does not mean 'not implemented': older tests often name no criterion.")


def main(args: list, root: pathlib.Path = ROOT) -> int:
    result = report(root)
    comments, baseline = read_baseline(root)
    if args == ["--check"]:
        errors = result.errors + [
            f"{item} is named by no test: name it in a test's comment, or defer it with "
            "'Not implemented: #N' in the spec" for item in check(root)
        ]
        stale = len(baseline - untagged(result))
        if stale:
            errors.append(f"{stale} baseline entries are no longer needed: python3 tools/spec-status.py --update")
        for error in errors:
            print(error)
        if not errors:
            print("Every new acceptance criterion has a test or an issue.")
        return 1 if errors else 0
    if args == ["--update"]:
        kept = {}
        for spec, number in baseline & untagged(result):
            kept.setdefault(spec, []).append(number)
        lines = comments + [f"{s} {' '.join(sorted(n, key=order))}" for s, n in sorted(kept.items())]
        (root / BASELINE).write_text("".join(f"{line}\n" for line in lines), encoding="utf-8")
        return 0
    if args:
        for arg in args:
            spec = arg.removeprefix("SPEC-")
            if spec not in result.specs:
                print(f"no spec {arg}")
                return 2
            print(result.titles[spec])
            for number, criterion in result.specs[spec].items():
                issue = f" (#{criterion.issue})" if criterion.issue else ""
                print(f"  {number:>3}  {criterion.state}{issue}")
        return 0
    print_summary(result, baseline)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
