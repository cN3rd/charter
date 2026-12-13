#!/usr/bin/env python3
"""mdbook preprocessor stripping OKF frontmatter, which mdbook would otherwise
render as a stray horizontal rule and heading. Also checks the book's expected
SUMMARY.md non-concept warning without allowing other warnings or errors.

Self-check: python3 okf-frontmatter.py selftest
"""

import json
import re
import subprocess
import sys

FRONTMATTER = re.compile(r"\A---\r?\n.*?\r?\n---[ \t]*\r?\n", re.DOTALL)


def okf_errors_ok(output, status):
    report = json.loads(output)
    findings = [
        (finding["level"], finding["code"], finding["path"], finding["message"])
        for finding in report["findings"]
        if finding["level"] != "info"
    ]
    # W120 also covers a block without type; only the sidebar's absent block is expected.
    return (
        status == 1
        and report["okf_version"] == "0.3"
        and findings == [(
            "warning", "W120", "SUMMARY.md",
            "not a concept: the file has no frontmatter (section 3.2)",
        )]
    )


def strip(items):
    for item in items:
        # Separators arrive as the bare string "Separator", not an object.
        if not isinstance(item, dict) or "Chapter" not in item:
            continue
        chapter = item["Chapter"]
        chapter["content"] = FRONTMATTER.sub("", chapter["content"], count=1)
        strip(chapter["sub_items"])


def selftest():
    def chapter(content, subs=()):
        return {"Chapter": {"content": content, "sub_items": list(subs)}}

    nested = chapter("---\ntype: Metric\n---\nnested")
    book = {
        "items": [
            chapter("---\ntype: Concept\nstatus: active\n---\n# Title\n", [nested]),
            chapter("# No frontmatter\n\n---\n\nrule above stays\n"),
            chapter("---\ntype: A\n---\nfirst only\n---\ntype: B\n---\n"),
            "Separator",
            {"PartTitle": "Part"},
        ]
    }
    strip(book["items"])
    got = [s["Chapter"]["content"] for s in book["items"] if "Chapter" in s]
    assert got[0] == "# Title\n", got[0]
    assert got[1] == "# No frontmatter\n\n---\n\nrule above stays\n", got[1]
    assert got[2] == "first only\n---\ntype: B\n---\n", got[2]
    assert nested["Chapter"]["content"] == "nested", nested
    summary = {
        "path": "SUMMARY.md", "line": 1, "level": "warning", "code": "W120",
        "message": "not a concept: the file has no frontmatter (section 3.2)",
    }
    report = {
        "bundle": "docs/src", "okf_version": "0.3", "files_checked": 2,
        "errors": 0, "warnings": 1, "info": 0, "findings": [summary],
    }
    assert okf_errors_ok(json.dumps(report), 1)
    info = {**summary, "path": "other.md", "level": "info", "code": "I204"}
    assert okf_errors_ok(json.dumps({**report, "info": 1, "findings": [summary, info]}), 1)
    for extra in (
        {**summary, "path": "other.md"},
        {**summary, "code": "W125"},
        {**summary, "level": "error", "code": "E002"},
    ):
        assert not okf_errors_ok(json.dumps({**report, "findings": [summary, extra]}), 1)
    assert not okf_errors_ok(json.dumps(report), 0)
    assert not okf_errors_ok(json.dumps(report), 2)
    assert not okf_errors_ok(json.dumps({**report, "okf_version": "0.2"}), 1)
    assert not okf_errors_ok(json.dumps({**report, "findings": []}), 1)
    assert not okf_errors_ok(json.dumps({
        **report, "findings": [{
            **summary,
            "message": "not a concept: the frontmatter has no non-empty type (section 3.2)",
        }],
    }), 1)
    print("ok")


if __name__ == "__main__":
    if sys.argv[1:2] == ["selftest"]:
        selftest()
    elif sys.argv[1:2] == ["check"]:
        bundle = sys.argv[2] if len(sys.argv) > 2 else "docs/src"
        result = subprocess.run(
            [
                sys.executable, ".agents/skills/okf-generate/scripts/validate.py",
                bundle, "--json", "--strict",
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        print(result.stdout, end="")
        print(result.stderr, end="", file=sys.stderr)
        sys.exit(
            0 if result.returncode == 1 and not result.stderr
            and okf_errors_ok(result.stdout, result.returncode) else 1
        )
    elif sys.argv[1:2] == ["supports"]:
        sys.exit(0)
    else:
        _context, book = json.load(sys.stdin)
        strip(book["items"])
        json.dump(book, sys.stdout)
