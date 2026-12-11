#!/usr/bin/env python3
"""Check declared production dependencies, including optional and target-specific edges.

Run with `just layers-check`; `selftest` uses only in-memory Cargo metadata.
"""

import json
from pathlib import Path
import subprocess
import sys


def violations(metadata):
    allowed = {
        "charter-primitives": set(),
        "charter-document": {"charter-primitives"},
        "charter-plugin": {"charter-document"},
        "charter-editor": {"charter-document", "charter-plugin"},
        "charter-audio": {"symphonia-wrap"},
        "charter-autotiming": {"charter-document", "charter-audio"},
        "charter-beatthis-burn": {"charter-audio"},
        "charter-mapperatorinator-burn": {"charter-audio"},
        "charter-session": {
            "charter-document", "charter-plugin", "charter-editor", "charter-audio",
        },
        "charter-style": {"charter-document"},
        "charter-timing": {
            "charter-document", "charter-editor", "charter-audio",
            "charter-session", "charter-style",
        },
        "charter-ui": {
            "charter-document", "charter-plugin", "charter-editor", "charter-audio",
            "charter-session", "charter-style", "charter-timing",
        },
        "symphonia-wrap": set(),
    }
    drawing = {"charter-style", "charter-timing", "charter-ui", "charter-app"}
    models = {"charter-beatthis-burn", "charter-mapperatorinator-burn"}
    members = set(metadata["workspace_members"])
    packages = [p for p in metadata["packages"] if p["id"] in members]
    names = {p["name"] for p in packages}
    root = Path(metadata["workspace_root"])
    errors = []
    for package in packages:
        name = package["name"]
        folder = Path(package["manifest_path"]).relative_to(root).parts[0]
        if folder == "plugins":
            workspace_dependencies = {"charter-document", "charter-plugin"}
        elif name == "charter-app":
            workspace_dependencies = names
        elif name in allowed:
            workspace_dependencies = allowed[name]
        else:
            errors.append(f"{name}: classify this workspace member in check-layers.py")
            continue
        for dependency in package["dependencies"]:
            if dependency["kind"] == "dev":
                continue
            target = dependency["name"]
            if target in names and target not in workspace_dependencies:
                errors.append(f"{name} -> {target}: forbidden workspace dependency")
            if (
                target in {"egui", "eframe"}
                or target.startswith(("egui-", "egui_"))
            ) and name not in drawing:
                errors.append(
                    f"{name} -> {target}: drawing belongs in style, timing, UI or app"
                )
            if (
                target == "burn"
                or target.startswith(("burn-", "cubecl"))
            ) and name not in models:
                errors.append(
                    f"{name} -> {target}: inference dependencies belong in model crates"
                )
    return errors


def selftest():
    def package(name, folder, dependencies=()):
        return {
            "id": name,
            "name": name,
            "manifest_path": f"/project/{folder}/Cargo.toml",
            "dependencies": list(dependencies),
        }

    def dependency(name, kind=None, **extra):
        return {"name": name, "kind": kind, **extra}

    def metadata(*packages):
        return {
            "workspace_root": "/project",
            "workspace_members": [package["id"] for package in packages],
            "packages": packages,
        }

    primitives = package("charter-primitives", "crates/charter-primitives")
    document = package(
        "charter-document", "crates/charter-document",
        [dependency("charter-primitives")],
    )
    contract = package(
        "charter-plugin", "crates/charter-plugin",
        [dependency("charter-document")],
    )
    assert violations(metadata(primitives, document, contract)) == []
    primitives["dependencies"].append(dependency("charter-document"))
    assert violations(metadata(primitives, document, contract)) == [
        "charter-primitives -> charter-document: forbidden workspace dependency"
    ]
    primitives["dependencies"].clear()
    document["dependencies"].append(dependency("charter-plugin"))
    assert violations(metadata(primitives, document, contract)) == [
        "charter-document -> charter-plugin: forbidden workspace dependency"
    ]
    document["dependencies"].pop()
    plugin = package(
        "charter-stepmania",
        "plugins/stepmania",
        [dependency("charter-document"), dependency("charter-plugin")],
    )
    assert violations(metadata(primitives, document, contract, plugin)) == []
    editor = package(
        "charter-editor",
        "crates/charter-editor",
        [
            dependency("charter-document"), dependency("charter-plugin"),
            dependency("charter-stepmania", "dev"),
        ],
    )
    assert violations(metadata(document, contract, plugin, editor)) == []
    contract["dependencies"].append(dependency("charter-editor"))
    assert violations(metadata(document, contract, plugin, editor)) == [
        "charter-plugin -> charter-editor: forbidden workspace dependency"
    ]
    contract["dependencies"].pop()

    editor["dependencies"].append(dependency("charter-stepmania", rename="game"))
    assert violations(metadata(document, contract, plugin, editor)) == [
        "charter-editor -> charter-stepmania: forbidden workspace dependency"
    ]
    editor["dependencies"].pop()
    editor["dependencies"].append(dependency("egui", optional=True))
    assert violations(metadata(document, contract, editor)) == [
        "charter-editor -> egui: drawing belongs in style, timing, UI or app"
    ]
    editor["dependencies"][-1] = dependency(
        "burn", "build", target='cfg(target_os = "windows")'
    )
    assert violations(metadata(document, contract, editor)) == [
        "charter-editor -> burn: inference dependencies belong in model crates"
    ]
    plugin["dependencies"].append(dependency("charter-editor"))
    assert violations(metadata(document, contract, plugin, editor)) == [
        "charter-stepmania -> charter-editor: forbidden workspace dependency",
        "charter-editor -> burn: inference dependencies belong in model crates",
    ]
    app = package(
        "charter-app",
        "crates/charter-app",
        [dependency("charter-stepmania"), dependency("eframe")],
    )
    model = package(
        "charter-beatthis-burn",
        "crates/charter-beatthis-burn",
        [dependency("burn")],
    )
    assert violations(metadata(document, contract, app, model)) == []
    assert violations(metadata(package("new-crate", "crates/new-crate"))) == [
        "new-crate: classify this workspace member in check-layers.py"
    ]
    print("ok")


if __name__ == "__main__":
    if sys.argv[1:] == ["selftest"]:
        selftest()
    else:
        result = subprocess.run(
            ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
            check=True,
            stdout=subprocess.PIPE,
            text=True,
            cwd=Path(__file__).resolve().parents[1],
        )
        errors = violations(json.loads(result.stdout))
        if errors:
            print("\n".join(errors), file=sys.stderr)
            sys.exit(1)
        print("Production dependency layers: ok")
