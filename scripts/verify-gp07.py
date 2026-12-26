#!/usr/bin/env python3
"""Run the three GP-07 confirmations on one frozen hardware Release Player."""

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import subprocess


ROOT = Path(__file__).resolve().parents[1]
ARTIFACTS = ROOT / "tmp" / "docs-artifacts"
SCENE = "assets/lighting-2d-mvp/scenes/Main.mscene.ron"
SAMPLES = 1500
WARMUP = 60
MAX_DROPS = 3
SCHEDULE = ["A", "B", "C", "C", "B", "A"]
DIAGNOSTICS = ("ME_GP07_SLOT_TRACE", "ME_GP07_READBACK_TRACE", "ME_GP07_QUEUE_TRACE")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def timestamp_integrity(report):
    # Overhead and timestamp integrity remain separate results.
    ready = "completed_gpu_frames"
    anomaly = "anomalous_counter_frames"
    aborted = "aborted_readback_frames"
    late = "late_discarded_frames"
    exhausted = "dropped_slot_exhausted_frames"
    truncated = "truncated_pass_frames"
    pending = "in_flight_frames"
    settled = (ready, anomaly, aborted, late)
    cumulative = (*settled, exhausted, truncated)
    try:
        def counts(raw):
            result = {field: raw[field] for field in (*cumulative, pending)}
            require(all(type(value) is int and value >= 0 for value in result.values()),
                    "Invalid timestamp outcome count")
            return result

        final = counts(report["final_mode_counters"][2])
        if "timestamp_outcome_checkpoints" not in report:
            return {"status": "legacy_unattributed", "final_cumulative": final}

        checkpoints = report["timestamp_outcome_checkpoints"]
        warmup = counts(checkpoints["warmup_end"])
        measured = counts(checkpoints["measured_end"])
        slots = report["live_ring_slots"]
        require(type(slots) is int and slots > 0 and all(count[pending] <= slots for count in (warmup, measured, final)),
                "Timestamp in-flight count exceeds the live ring")
        mode = checkpoints["after_drain_mode"]
        timing_modes = ("Hardware", "DisabledByFlag", "AdapterFeatureMissing", "Uninitialized")
        require(report["gpu_timing_mode"] in timing_modes and mode in timing_modes, "Unknown timestamp timing mode")
        if report["gpu_timing_mode"] != "Hardware":
            return {"status": "hardware_unavailable", "after_drain_mode": mode, "final_cumulative": final}
        steady_delta = {field: measured[field] - warmup[field] for field in cumulative}
        drain_delta = {field: final[field] - measured[field] for field in cumulative}
        require(all(value >= 0 for phase in (steady_delta, drain_delta) for value in phase.values()),
                "Timestamp outcome counters regressed")
        require(all(phase[truncated] <= sum(phase[field] for field in (ready, anomaly, aborted))
                    for phase in (warmup, steady_delta, drain_delta)),
                "Timestamp truncation count exceeds eligible settlements")
        require(warmup[exhausted] == report["initialization_and_warmup"][2][exhausted]
                and steady_delta[exhausted] == report["live_mode_c"][exhausted]
                and drain_delta[exhausted] == 0, "Slot exhaustion does not match benchmark phase traffic")

        measured_captures = SAMPLES - steady_delta[exhausted]
        require(0 <= warmup[exhausted] <= WARMUP and measured_captures >= 0, "Invalid slot exhaustion count")
        require(sum(warmup[field] for field in settled) + warmup[pending] == WARMUP - warmup[exhausted],
                "Warmup timestamp outcomes do not reconcile")
        require(sum(steady_delta[field] for field in settled) + measured[pending] == warmup[pending] + measured_captures,
                "Measured timestamp outcomes do not reconcile")
        require(sum(drain_delta[field] for field in settled) + final[pending] == measured[pending],
                "Drain timestamp outcomes do not reconcile")

        # Readbacks harvested after warmup can belong to any outstanding warmup reservation.
        post_warmup_losses = sum(final[field] - warmup[field] for field in (anomaly, aborted, late)) + final[pending]
        loss_bounds = [max(0, post_warmup_losses - warmup[pending]), min(measured_captures, post_warmup_losses)]
        post_warmup_truncated = final[truncated] - warmup[truncated]
        truncated_bounds = [max(0, post_warmup_truncated - warmup[pending]), min(measured_captures, post_warmup_truncated)]
        require(loss_bounds[0] <= loss_bounds[1] and truncated_bounds[0] <= truncated_bounds[1],
                "Timestamp outcome bounds do not reconcile")
        if mode != "Hardware":
            status = "hardware_unavailable"
        elif loss_bounds[0] or truncated_bounds[0]:
            status = "measured_integrity_loss"
        elif loss_bounds[1] or truncated_bounds[1]:
            status = "boundary_unattributed"
        else:
            status = "measured_counts_reconciled"
        return {
            "status": status, "after_drain_mode": mode,
            "warmup_observed": warmup, "measured_observed_delta": steady_delta,
            "drain_observed_delta": drain_delta, "final_cumulative": final,
            "pending_at_measured_end": measured[pending],
            "expected_measured_captures": measured_captures,
            "measured_missing_or_bad_bounds": loss_bounds,
            "measured_truncated_bounds": truncated_bounds,
        }
    except (KeyError, ValueError, TypeError, IndexError) as error:
        return {"status": "invalid_evidence", "error": str(error)}


def verify_report(report):
    require(report["status"] == "passed" and report["gpu_timing_mode"] == "Hardware",
            "Player must pass on hardware timestamps")
    require(report["slot_exhaustion_budget"] == MAX_DROPS, "Unexpected slot exhaustion budget")
    slots = report["live_ring_slots"]
    require(type(slots) is int and slots > 0, "Invalid live timestamp ring size")
    warmup = report["initialization_and_warmup"][2]
    # Each slot has one query set and readback buffer. The ring shares one resolve buffer.
    require(warmup["query_set_creations"] == slots and warmup["buffer_creations"] == slots + 1,
            "Live timestamp ring size does not match warmup allocations")
    require(report["samples_per_mode"] == [SAMPLES] * 3 and report["schedule"] == SCHEDULE
            and report["warmup_frames_per_mode"] == WARMUP and report["rounds"] == 5
            and report["frames_per_segment"] == 150, "Unexpected frame count or schedule")
    require(report["runtime_buffer_creations"] == 0, "Steady-state buffer creation")
    require("slot_trace" not in report and "queue_trace" not in report, "Diagnostics are enabled")
    checks = report["checks"]
    require(checks.get("complete_slot_exhaustion_records") is True and
            all(value is True for value in checks.values()), "Player reported a failed check")
    active = report["live_mode_c"]
    dropped = active["dropped_slot_exhausted_frames"]
    require(type(dropped) is int and 0 <= dropped <= MAX_DROPS, f"Slot exhaustion count {dropped}")
    captured = SAMPLES - dropped
    require(all(active[field] == captured for field in ("resolves", "copies", "buffer_maps_requested")),
            "Resolve, copy and map counts must each equal measured frames minus slot exhaustions")
    require(active["waits"] == 0 and 0 <= active["polls"] <= SAMPLES
            and active["query_set_creations"] == 0 and active["buffer_creations"] == 0,
            "Steady-state polling, waiting or resource creation out of bounds")
    for field in ("hard_disabled_mode_a", "inactive_mode_b"):
        require(all(value == 0 for value in report[field].values()), f"Unexpected {field} traffic")
    exhausted = report["slot_exhausted_frames"]
    require(len(exhausted) == dropped, "Missing per-frame slot-exhaustion records")
    previous = WARMUP
    for sample in exhausted:
        frame = sample["frame_no"]
        require(type(frame) is int and previous < frame <= WARMUP + SAMPLES
                and sample["reason"] == "SlotExhausted", "Invalid dropped frame identity or reason")
        previous = frame
    cpu = report["direct_profiler_cpu_us"]
    for value, limit in ((cpu["p50"], 50), (cpu["p95"], 150), (report["inactive_delta_us"], 15),
                         (report["active_vs_inactive_cpu_delta_us"], 100)):
        require(math.isfinite(value) and value <= limit, f"CPU budget exceeded ({value} > {limit} µs)")
    devices = report["device_modes"]
    adapter = {field: devices[2][field] for field in ("adapter", "backend", "driver_info", "software")}
    require(adapter["software"] is False and all(devices[i]["adapter"] == adapter["adapter"]
            and devices[i]["backend"] == adapter["backend"] and devices[i]["driver_info"] == adapter["driver_info"]
            for i in range(2)), "The three modes must use the same hardware and backend")
    return adapter


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--player", type=Path, required=True, help="Frozen Release Player executable")
    parser.add_argument("--out", type=Path, default=ARTIFACTS / "gp07" / f"run-{os.getpid()}")
    args = parser.parse_args()
    player = args.player.resolve(strict=True)
    output = args.out.resolve()
    if not output.is_relative_to(ARTIFACTS.resolve()) or output == ARTIFACTS.resolve():
        parser.error("--out must be below tmp/docs-artifacts")
    output.mkdir(parents=True, exist_ok=False)
    expected_sha = sha256(player)
    env = {key: value for key, value in os.environ.items() if key not in DIAGNOSTICS}
    results = []
    expected_adapter = None
    for run in range(1, 4):
        report_path = output / f"run-{run}.json"
        log_path = output / f"run-{run}.log"
        argv = [str(player), "--project", str(ROOT), "--scene", SCENE, "--width", "1280", "--height", "720",
                "--nographics", "--gpu-profile-report", str(report_path), "--benchmark-overhead"]
        row = {"run": run, "argv": argv, "log": str(log_path), "report": str(report_path), "passed": False}
        try:
            with log_path.open("wb") as log:
                row["exit"] = subprocess.run(argv, cwd=ROOT, env=env, stdout=log,
                                             stderr=subprocess.STDOUT, check=False).returncode
            row["sha256"] = sha256(report_path)
            report = json.loads(report_path.read_bytes())
            row["timestamp_integrity"] = timestamp_integrity(report)
            for field in ("samples_per_mode", "live_ring_slots", "live_mode_c", "slot_exhausted_frames", "direct_profiler_cpu_us",
                          "inactive_delta_us", "active_vs_inactive_cpu_delta_us", "checks", "final_mode_counters"):
                row[field] = report.get(field)
            require(row["exit"] == 0, f"Player exited {row['exit']}")
            row["adapter"] = verify_report(report)
            if expected_adapter is None:
                expected_adapter = row["adapter"]
            require(row["adapter"] == expected_adapter, "Adapter or driver changed between runs")
            require(sha256(player) == expected_sha, "Frozen Player changed between runs")
            row["passed"] = True
        except (OSError, ValueError, KeyError, TypeError, IndexError) as error:
            row["error"] = str(error)
        results.append(row)
        traffic = row.get("live_mode_c") or {}
        print(f"GP-07 run {run}, exit {row.get('exit')}, exhausted {traffic.get('dropped_slot_exhausted_frames')}, "
              f"{'passed' if row['passed'] else row.get('error', 'failed')}", flush=True)
    exit_code = int(not all(row["passed"] for row in results))
    receipt = {"schema_version": 1, "player_sha256": expected_sha, "cwd": str(ROOT),
               "diagnostics": False, "exit": exit_code, "runs": results}
    receipt_path = output / "receipt.json"
    receipt_path.write_text(json.dumps(receipt, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(receipt_path)
    return exit_code


if __name__ == "__main__":
    raise SystemExit(main())
