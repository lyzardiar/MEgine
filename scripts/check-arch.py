#!/usr/bin/env python3
"""MEngine v2 Architecture Guardrail Checker.

Enforces hard structural invariants as a commit-integrity check:
1. Rust source file size: soft warn > 600 lines, hard fail > 1000 lines.
2. Acyclic crate dependency DAG across `crates/me-*`.
3. Strict ECS isolation: `me-gpu`, `me-ui`, `me-asset`, `me-platform` plus me-project and me-hub must NEVER
   depend (directly or transitively) on `me-ecs` or `me-app`.
4. Zero `serde_json` in hot-path crates (`me-base`, `me-jobs`, `me-ecs`, `me-app`,
   `me-gpu`, `me-render`, `me-ui`, `me-script`).
5. Core purity: no legacy domain symbols (`warcraft`, `effekseer`, `mengine_mpq`,
   `unity_import`) in `crates/me-*`.
6. Single GpuDevice discipline: `wgpu::Instance::new` allowed only in `me-gpu`.
"""

from __future__ import annotations

import pathlib
import re
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent
CRATES_DIR = ROOT / "crates"

SOFT_LINE_LIMIT = 600
HARD_LINE_LIMIT = 1000
FILE_LINE_LIMITS = {
    "crates/me-editor/src/controls.rs": 999,
    "crates/me-editor/src/inspector_particle_2d_flipbook.rs": 380,
    "crates/me-editor/src/inspector_particle_2d_flipbook_actions.rs": 320,
    "crates/me-editor/src/particle_preview_ui.rs": 268,
    "crates/me-editor/src/headless_particles_2d_flipbook.rs": 450,
}

ECS_FORBIDDEN_CRATES = {"me-base", "me-nav", "me-ai", "me-net", "me-jobs", "me-platform", "me-asset", "me-gpu", "me-ui", "me-project", "me-distribution", "me-hub"}
ECS_CRATES = {"me-ecs", "me-app"}
NAV_ALLOWED_DEPS = {"me-base", "serde", "rkyv", "blake3", "thiserror", "tracing"}

NO_SERDE_JSON_CRATES = {
    "me-base",
    "me-nav",
    "me-ai",
    "me-net",
    "me-jobs",
    "me-ecs",
    "me-app",
    "me-gpu",
    "me-render",
    "me-ui",
    "me-script",
    "me-hub",
    "me-project",
}

FORBIDDEN_CORE_TOKENS = [
    re.compile(r"\bwarcraft\b", re.IGNORECASE),
    re.compile(r"\beffekseer\b", re.IGNORECASE),
    re.compile(r"\bmengine_mpq\b", re.IGNORECASE),
    re.compile(r"\bunity_import\b", re.IGNORECASE),
]

WGPU_INSTANCE_RE = re.compile(r"\bwgpu::Instance::new\b")


def discover_crates() -> dict[str, pathlib.Path]:
    crates: dict[str, pathlib.Path] = {}
    if not CRATES_DIR.exists():
        return crates
    for child in sorted(CRATES_DIR.iterdir()):
        manifest = child / "Cargo.toml"
        if child.is_dir() and manifest.is_file():
            data = tomllib.loads(manifest.read_text(encoding="utf-8"))
            name = data.get("package", {}).get("name")
            if name:
                crates[name] = child
    return crates


def parse_crate_deps(crate_dir: pathlib.Path, include_dev: bool = False) -> set[str]:
    data = tomllib.loads((crate_dir / "Cargo.toml").read_text(encoding="utf-8"))
    deps: set[str] = set()
    sections = ("dependencies", "build-dependencies", "dev-dependencies") if include_dev else ("dependencies", "build-dependencies")
    for source in (data, *data.get("target", {}).values()):
        for section in sections:
            for alias, dep in source.get(section, {}).items():
                deps.add(dep.get("package", alias) if isinstance(dep, dict) else alias)
    return deps


def find_cycles(graph: dict[str, set[str]]) -> list[list[str]]:
    visited: set[str] = set()
    stack: list[str] = []
    on_stack: set[str] = set()
    cycles: list[list[str]] = []

    def dfs(node: str) -> None:
        visited.add(node)
        stack.append(node)
        on_stack.add(node)
        for nxt in sorted(graph.get(node, ())):
            if nxt not in graph:
                continue
            if nxt not in visited:
                dfs(nxt)
            elif nxt in on_stack:
                idx = stack.index(nxt)
                cycles.append(stack[idx:] + [nxt])
        stack.pop()
        on_stack.remove(node)

    for node in sorted(graph):
        if node not in visited:
            dfs(node)
    return cycles


def transitive_deps(graph: dict[str, set[str]], start: str) -> set[str]:
    seen: set[str] = set()
    work = list(graph.get(start, ()))
    while work:
        cur = work.pop()
        if cur in seen:
            continue
        seen.add(cur)
        work.extend(graph.get(cur, ()))
    return seen


def main() -> int:
    crates = discover_crates()
    errors: list[str] = []
    warnings: list[str] = []

    dep_graph: dict[str, set[str]] = {}
    for name, path in crates.items():
        deps = parse_crate_deps(path, include_dev=name == "me-nav")
        dep_graph[name] = deps
        if name == "me-nav" and (extra := deps - NAV_ALLOWED_DEPS):
            errors.append(f"[nav-purity] `{name}` has dependencies outside the pure algorithm layer: {', '.join(sorted(extra))}")
        if name in NO_SERDE_JSON_CRATES and "serde_json" in deps:
            errors.append(f"[no-serde-json] `{name}` must not depend on `serde_json`")

    for cycle in find_cycles(dep_graph):
        errors.append(f"[acyclic-dag] dependency cycle detected: {' -> '.join(cycle)}")

    for name in sorted(ECS_FORBIDDEN_CRATES & set(dep_graph)):
        tdeps = transitive_deps(dep_graph, name)
        leaked = sorted(tdeps & ECS_CRATES)
        if leaked:
            errors.append(
                f"[ecs-isolation] `{name}` must remain physically free of ECS, "
                f"but transitively depends on: {', '.join(leaked)}"
            )

    for name, path in crates.items():
        src_dir = path / "src"
        if not src_dir.exists():
            continue
        rust_files = list(src_dir.rglob("*.rs"))
        if name == "me-nav":
            rust_files.extend((path / "tests").rglob("*.rs"))
        for rs_file in sorted(rust_files):
            rel = rs_file.relative_to(ROOT).as_posix()
            text = rs_file.read_text(encoding="utf-8", errors="replace")
            line_count = text.count("\n") + (1 if text and not text.endswith("\n") else 0)
            hard_limit = 280 if name == "me-nav" else FILE_LINE_LIMITS.get(rel, HARD_LINE_LIMIT)
            if line_count > hard_limit:
                errors.append(f"[file-size] `{rel}` has {line_count} lines (hard limit {hard_limit})")
            elif line_count > SOFT_LINE_LIMIT:
                warnings.append(f"[file-size] `{rel}` has {line_count} lines (soft limit {SOFT_LINE_LIMIT})")

            code_only = "\n".join(
                line for line in text.splitlines() if not line.lstrip().startswith("//")
            )
            if name in NO_SERDE_JSON_CRATES and "serde_json" in code_only:
                errors.append(f"[no-serde-json] `{rel}` references `serde_json` in hot-path crate `{name}`")

            if name.startswith("me-"):
                for pattern in FORBIDDEN_CORE_TOKENS:
                    if pattern.search(code_only):
                        errors.append(f"[core-purity] `{rel}` contains forbidden legacy domain token `{pattern.pattern}`")

            if name != "me-gpu" and WGPU_INSTANCE_RE.search(code_only):
                errors.append(f"[single-gpu-device] `{rel}` constructs `wgpu::Instance::new` outside `me-gpu`")

    for warn in warnings:
        print(f"WARN: {warn}")
    for err in errors:
        print(f"ERROR: {err}", file=sys.stderr)

    if errors:
        print(f"check-arch: FAILED ({len(errors)} error(s), {len(warnings)} warning(s))", file=sys.stderr)
        return 1

    print(f"check-arch: OK ({len(crates)} crate(s) checked, {len(warnings)} warning(s))")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
