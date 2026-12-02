#!/usr/bin/env python3
"""Compare each host with independent anim_truth, then compare original trace lines.

The adjacent animation_event_truth module supplies complete records in dispatch
order. The edit case uses EDIT_ROWS. Only record terminators are discarded from
logs. Diagnostics use zero-based protocol indices and one-based log lines.
"""

import argparse
import re
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from itertools import zip_longest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
ARTIFACTS = ROOT / "tmp/docs-artifacts/testing-batches/animation-clip-events"

EVENT = "AnimEvent2D"
SLOT = "AnimEventSlot2D"
WARN = "AnimEventWarn2D"
SUMMARY = "AnimEventSummary2D"
UINT = r"(?:0|[1-9][0-9]*)"
INT = rf"(?:{UINT}|-[1-9][0-9]*)"
QUOTED = r'"(?:[^"\\\x00-\x1f\x7f]|\\(?:["\\nrt0]|u\{[0-9a-f]{1,6}\}))*"'
OPTIONAL_TEXT = rf"(?:{QUOTED}|-)"
FAULT = r"(?:PlayerInactive|BindingMissing|TargetMissing|TargetInactive|NoEnabledScript|MissingEventHandler)"
PARAM = rf'(?:none|int\({INT}\)|float\(-?{UINT}\.[0-9]{{6}}\)|bool\((?:true|false)\)|str\({QUOTED}\))'
FIELD_TYPES = {"u64": UINT, "u32": UINT, "usize": UINT, "text": QUOTED, "state": OPTIONAL_TEXT,
               "target": rf"(?:{UINT}|-)", "fault": FAULT, "param": PARAM, "status": r"(?:COMMIT|ROLLBACK)"}
SCHEMAS = {
    SLOT: "seq:u64 sub:usize step:u64 target:text target_id:u64 script_slot_idx:usize script_slot_id:u32 fn:text status:status ops:usize error:text",
    EVENT: "seq:u64 step:u64 player:text player_id:u64 state:state clip:text tick:u32 idx:usize slot:u32 target:text target_id:u64 fn:text param:param slots_ok:u32 slots_err:u32",
    WARN: "warn_seq:u64 step:u64 kind:fault player:text player_id:u64 state:state clip:text tick:u32 idx:usize slot:u32 target_id:target fn:text",
    SUMMARY: "steps:u64 dispatched:u64 slot_commits:u64 slot_rollbacks:u64 skipped:u64 warnings:u64",
}
FIELD_LISTS = {kind: [tuple(field.split(":")) for field in schema.split()] for kind, schema in SCHEMAS.items()}
PATTERNS = {kind: re.compile(kind + "".join(f" {name}=(?P<{name}>{FIELD_TYPES[field_type]})" for name, field_type in fields))
            for kind, fields in FIELD_LISTS.items()}
PROTOCOL_START = re.compile(r"^(?:" + "|".join(SCHEMAS) + r")(?=\s|$)")
INTEGER_BITS = {"u64": 64, "u32": 32, "usize": 64, "target": 64}


class VerificationError(Exception):
    pass


class Difference(VerificationError):
    def __init__(self, index, reason):
        super().__init__(f"index={index}: {reason}")
        self.index = index


@dataclass(frozen=True)
class Line:
    text: str
    number: int


@dataclass(frozen=True)
class Record:
    line: Line
    kind: str
    fields: dict


def describe(text, limit=180):
    return repr(text if len(text) <= limit else text[:limit] + "...")


def malformed_record(kind, text):
    if not kind:
        return f"malformed §5.2 record {describe(text)}"
    position = len(kind)
    for name, field_type in FIELD_LISTS[kind]:
        token = re.compile(f" {name}={FIELD_TYPES[field_type]}").match(text, position)
        if token is None:
            return (f"malformed {kind} record: expected {name} ({field_type}) "
                    f"at column {position + 1}, got {describe(text[position:])}")
        position = token.end()
    return f"malformed {kind} record: unexpected text at column {position + 1}: {describe(text[position:])}"


def parse_record(line):
    prefix = PROTOCOL_START.match(line.text)
    kind = prefix.group() if prefix else ""
    match = PATTERNS[kind].fullmatch(line.text) if kind else None
    if not match:
        raise VerificationError(malformed_record(kind, line.text))
    fields = match.groupdict()
    for name, field_type in FIELD_LISTS[kind]:
        value = fields[name]
        bits = INTEGER_BITS.get(field_type)
        if bits and value != "-" and (len(value) > 20 or int(value) >= (1 << bits)):
            raise VerificationError(f"{kind}.{name} is outside {field_type}: {describe(value)}")
    param = fields.get("param", "")
    if param.startswith("int("):
        value = param[4:-1]
        if len(value) > 11 or not -(1 << 31) <= int(value) < (1 << 31):
            raise VerificationError(f"{kind}.param is outside i32: {describe(param)}")
    return Record(line, kind, fields)


def truth_records(case):
    try:
        import animation_event_truth as anim_truth
    except ImportError as error:
        raise VerificationError(f"cannot load animation_event_truth.py: {error}") from error
    if case == "edit":
        rows = anim_truth.EDIT_ROWS
    elif case in anim_truth.CASES:
        rows = anim_truth.CASES[case]["rows"]
    else:
        available = ", ".join(["edit", *sorted(anim_truth.CASES)])
        raise VerificationError(f"unknown anim_truth case {case!r}, available: {available}")
    records = []
    for index, row in enumerate(rows):
        if not isinstance(row, (tuple, list)) or len(row) != 2:
            raise Difference(index, "anim_truth row must contain a record type and raw fields")
        kind, values = row
        if not isinstance(kind, str) or kind not in FIELD_LISTS:
            raise Difference(index, f"anim_truth has unknown record type {kind!r}")
        names = [name for name, _ in FIELD_LISTS[kind]]
        if not isinstance(values, dict) or values.keys() != set(names) or not all(isinstance(value, str) for value in values.values()):
            raise Difference(index, f"anim_truth {kind} needs exactly these raw text fields: {', '.join(names)}")
        text = kind + "".join(f" {name}={values[name]}" for name in names)
        try:
            records.append(parse_record(Line(text, index + 1)))
        except VerificationError as error:
            raise Difference(index, f"anim_truth: {error}") from error
    if case == "edit":
        if records:
            raise Difference(0, "anim_truth Edit case must be empty")
    else:
        summary_at = next((index for index, record in enumerate(records) if record.kind == SUMMARY), None)
        if summary_at != len(records) - 1:
            index = len(records) if summary_at is None else summary_at
            raise Difference(index, "anim_truth must have exactly one final summary")
    return records


def log_lines(path):
    with path.open("rb") as stream:
        for number, physical_line in enumerate(stream, 1):
            text = physical_line.removesuffix(b"\n").removesuffix(b"\r").decode("utf-8-sig" if number == 1 else "utf-8")
            if PROTOCOL_START.match(text):
                yield Line(text, number)


def record_difference(expected, actual):
    if expected.kind != actual.kind:
        return f"expected {expected.kind}, got {actual.kind}"
    for name, value in expected.fields.items():
        found = actual.fields[name]
        if value != found:
            return f"{expected.kind}.{name} expected {describe(value)}, got {describe(found)}"
    return f"original record differs: expected {describe(expected.line.text)}, got {describe(actual.line.text)}"


def verify_host(host, path, expected):
    actual = []
    try:
        for index, (want, line) in enumerate(zip_longest(expected, log_lines(path))):
            if line is None:
                raise Difference(index, f"{host}: missing {want.kind}, reached end of {path}")
            location = f"{host} log line {line.number}"
            try:
                record = parse_record(line)
            except VerificationError as error:
                raise Difference(index, f"{location}: {error}") from error
            if want is None:
                raise Difference(index, f"{location}: unexpected extra {record.kind} after {len(expected)} truth records")
            if want.line.text != line.text:
                raise Difference(index, f"{location}: {record_difference(want, record)}")
            actual.append(record)
    except (OSError, UnicodeError) as error:
        raise Difference(len(actual), f"{host} cannot read {path}: {error}") from error
    return actual


def verify(case, editor, player):
    expected = truth_records(case)
    if case == "edit" and player is None:
        verify_host("Editor", editor, expected)
        print("PASS case=edit records=0: Editor matches anim_truth")
        return
    hosts = {}
    failures = []
    for host, log in (("Editor", editor), ("Player", player)):
        try:
            hosts[host] = verify_host(host, log, expected)
        except Difference as error:
            failures.append(error)
    if failures:
        raise min(failures, key=lambda error: error.index)
    for index, (editor_record, player_record) in enumerate(zip(hosts["Editor"], hosts["Player"], strict=True)):
        if editor_record.line.text != player_record.line.text:
            raise Difference(index, f"Editor line {editor_record.line.number} vs Player line {player_record.line.number}: "
                                    f"{record_difference(editor_record, player_record)}")
    print(f"PASS case={case} records={len(expected)}: Editor and Player match anim_truth and each other")


F0_SAMPLE = (
    'AnimEventSlot2D seq=1 sub=0 step=0 target="PlayerHost" target_id=501 script_slot_idx=0 script_slot_id=1 fn="onClipStart" status=COMMIT ops=1 error="-"',
    'AnimEvent2D seq=1 step=0 player="PlayerHost" player_id=501 state=- clip="ForwardOnce" tick=0 idx=0 slot=0 target="PlayerHost" target_id=501 fn="onClipStart" param=str("boot") slots_ok=1 slots_err=0',
    'AnimEventSummary2D steps=0 dispatched=1 slot_commits=1 slot_rollbacks=0 skipped=0 warnings=0',
)
SAMPLE_WARNING = 'AnimEventWarn2D warn_seq=1 step=10 kind=BindingMissing player="PlayerHost" player_id=501 state=- clip="Probe" tick=10 idx=0 slot=8 target_id=- fn="onMissing"'


def self_test():
    ARTIFACTS.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="comparator-", dir=ARTIFACTS) as temporary:
        folder = Path(temporary)
        editor, player = (folder / f"{host}.log" for host in ("editor", "player"))

        def check(name, case, left, right, exit_code, evidence):
            for log, records, ending in ((editor, left, "\n"), (player, right, "\r\n")):
                if records is None:
                    continue
                lines = ["engine telemetry", "engine example says: AnimEvent2D ignored", *records]
                log.write_bytes((ending.join(lines) + ending).encode("utf-8"))
            command = [sys.executable, "-X", "utf8", str(Path(__file__).resolve()), "--case", case,
                       "--editor-log", str(editor)]
            if right is not None:
                command.extend(["--player-log", str(player)])
            result = subprocess.run(command, capture_output=True, text=True, encoding="utf-8", check=False)
            text = (result.stdout + result.stderr).strip()
            if result.returncode != exit_code or evidence not in text:
                raise VerificationError(f"self-test {name}: expected exit={exit_code} and {evidence!r}, got exit={result.returncode}: {text}")
            print(f"{name}: exit={result.returncode} {text}")

        case = "forward-f0"
        sample = F0_SAMPLE
        check("fixed-positive", case, sample, sample, 0, "records=3")
        check("edit-positive", "edit", (), None, 0, "records=0")
        check("edit-malformed-record", "edit", ("AnimEventSummary2D",), None, 1,
              "index=0: Editor log line 3: malformed AnimEventSummary2D")
        invalid = tuple(record.line.text for record in truth_records("invalid-f95"))
        check("four-protocol-positive", "invalid-f95", invalid, invalid, 0, f"records={len(invalid)}")
        check("missing", case, sample, (sample[0], sample[2]), 1, "index=1: Player log line 4: expected AnimEvent2D, got AnimEventSummary2D")
        check("missing-final", case, sample, sample[:-1], 1, "index=2: Player: missing AnimEventSummary2D")
        check("extra", case, sample, (*sample, SAMPLE_WARNING), 1, "index=3: Player log line 6: unexpected extra AnimEventWarn2D")
        check("reordered", case, sample, (sample[1], sample[0], sample[2]), 1, "index=0: Player log line 3: expected AnimEventSlot2D, got AnimEvent2D")
        check("duplicate", case, sample, (sample[0], *sample), 1, "index=1: Player log line 4: expected AnimEvent2D, got AnimEventSlot2D")
        bad_count = (*sample[:-1], sample[-1].replace("slot_commits=1", "slot_commits=9"))
        check("count", case, sample, bad_count, 1, "AnimEventSummary2D.slot_commits expected '1', got '9'")
        check("both-wrong", case, bad_count, bad_count, 1, "index=2: Editor")
        malformed = (sample[0], sample[1] + " unexpected=1", sample[2])
        check("malformed", case, sample, malformed, 1, "unexpected text at column")
        embedded_cr = (sample[0], sample[1] + "\rtelemetry", sample[2])
        check("embedded-carriage-return", case, sample, embedded_cr, 1, "unexpected text at column")
        overflow = (sample[0].replace("seq=1", "seq=18446744073709551616"), *sample[1:])
        check("overflow", case, sample, overflow, 1, "AnimEventSlot2D.seq is outside u64")
        differently_escaped = (sample[0], sample[1].replace("boot", r"\u{62}oot"), sample[2])
        check("field-spelling", case, sample, differently_escaped, 1, "AnimEvent2D.param expected")
        check("first-host-difference", case, bad_count, sample[1:], 1, "index=0: Player")
    print("SELF-TEST PASS")


def main():
    sys.dont_write_bytecode = True
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--case", help="case ID in anim_truth")
    parser.add_argument("--editor-log", type=Path)
    parser.add_argument("--player-log", type=Path)
    parser.add_argument("--self-test", action="store_true", help="run fixed accepted and rejected CLI samples")
    args = parser.parse_args()
    if args.self_test:
        if any((args.case, args.editor_log, args.player_log)):
            parser.error("--self-test is standalone")
    elif not args.case or not args.editor_log or (args.case != "edit" and not args.player_log):
        parser.error("--case and --editor-log are required, plus --player-log for replay cases")
    try:
        if args.self_test:
            self_test()
        else:
            verify(args.case, args.editor_log, args.player_log)
    except (VerificationError, OSError, UnicodeError) as error:
        print(f"FAIL case={args.case or 'self-test'} {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
