"""Independent, authored expectations for the four AnimEvent*2D log records.

The marker schedules come from animation-clip-events.md §5.2–5.3 and §5.6.
The receivers and write counts come from the task_3876ccdb fixture contract.
Helpers only spell out the protocol fields for these tables.
"""

from typing import NamedTuple


class _Marker(NamedTuple):
    tick: int
    function: str
    param: str = "none"
    slot: int = 0


class _Clip(NamedTuple):
    name: str
    markers: tuple[_Marker, ...]
    state: str = "-"


class _Receipt(NamedTuple):
    script_slot_idx: int = 0
    script_slot_id: int = 1
    ops: int = 1
    status: str = "COMMIT"
    error: str = '"-"'


_PLAYER = ('"PlayerHost"', "501")
_BANNER = ('"HudBanner"', "520")
_RECEIVERS = {0: _PLAYER, 2: _BANNER, 5: _BANNER}
_COMMIT = _Receipt()
_PAUSE_COMMIT = _Receipt(ops=2)
_FAULT_ROLLBACK = _Receipt(ops=2, status="ROLLBACK", error='"Slot0EventBoom"')
_HEALTHY_AFTER_FAULT = _Receipt(script_slot_idx=1, script_slot_id=2)

_FORWARD_MARKERS = (
    _Marker(0, "onClipStart", 'str("boot")'),
    _Marker(15, "onComboWindow", "int(2)"),
    _Marker(15, "onComboWeight", "float(0.750000)"),
    _Marker(30, "onBannerPulse", "bool(true)", slot=2),
    _Marker(60, "onClipTail"),
)
_ONCE = _Clip("ForwardOnce", _FORWARD_MARKERS)
_LOOP = _Clip("ForwardLoop", _FORWARD_MARKERS)
_MICRO = _Clip("MicroLoop", (
    _Marker(0, "onMicroHead", "int(1)"),
    _Marker(5, "onMicroMid", 'str("mid")'),
    _Marker(12, "onMicroTail", "bool(true)"),
))
_IDLE = _Clip("CombatIdle", (
    _Marker(0, "onIdleBegin"),
    _Marker(15, "onIdleBreath"),
    _Marker(30, "onIdleExitReady"),
    _Marker(45, "onIdleLate"),
), state='"Idle"')
_ATTACK = _Clip("CombatAttack", (
    _Marker(0, "onAttackStart"),
    _Marker(12, "onAttackHit", slot=2),
    _Marker(30, "onAttackEnd"),
), state='"Attack"')
_INVALID = _Clip("InvalidTargets", (
    _Marker(0, "onCycleHealthyStart"),
    _Marker(10, "onMissingEntityHit", slot=1),
    _Marker(15, "onInactivePanelHit", slot=2),
    _Marker(20, "onUndefinedHandlerX"),
    _Marker(25, "onUnboundSlotHit", slot=3),
    _Marker(25, "onScriptlessTargetHit", slot=4),
    _Marker(30, "onHealthyBannerEnd", slot=5),
))
_FAULT = _Clip("FaultIsolation", (
    _Marker(15, "onImpactCheck", 'str("impact")'),
    _Marker(20, "onBannerFollowUp", slot=2),
))


def _marker_fields(clip, index):
    marker = clip.markers[index]
    return {
        "player": _PLAYER[0], "player_id": _PLAYER[1], "state": clip.state,
        "clip": f'"{clip.name}"', "tick": str(marker.tick), "idx": str(index),
        "slot": str(marker.slot),
    }


def _event(seq, step, clip, index, receipts=(_COMMIT,)):
    marker = clip.markers[index]
    target, target_id = _RECEIVERS[marker.slot]
    function = f'"{marker.function}"'
    rows = [
        ("AnimEventSlot2D", {
            "seq": str(seq), "sub": str(sub), "step": str(step),
            "target": target, "target_id": target_id,
            "script_slot_idx": str(receipt.script_slot_idx),
            "script_slot_id": str(receipt.script_slot_id), "fn": function,
            "status": receipt.status, "ops": str(receipt.ops), "error": receipt.error,
        })
        for sub, receipt in enumerate(receipts)
    ]
    commits = sum(receipt.status == "COMMIT" for receipt in receipts)
    rows.append(("AnimEvent2D", {
        "seq": str(seq), "step": str(step), **_marker_fields(clip, index),
        "target": target, "target_id": target_id, "fn": function, "param": marker.param,
        "slots_ok": str(commits), "slots_err": str(len(receipts) - commits),
    }))
    return rows


def _warning(seq, step, clip, index, kind, target_id):
    return ("AnimEventWarn2D", {
        "warn_seq": str(seq), "step": str(step), "kind": kind, **_marker_fields(clip, index),
        "target_id": target_id, "fn": f'"{clip.markers[index].function}"',
    })


def _events(clip, schedule, *, first_seq=1, pause=False):
    # The pause fixture authors a second write in onComboWindow at F15.
    rows = []
    for seq, (step, index) in enumerate(schedule, first_seq):
        receipt = _PAUSE_COMMIT if pause and (step, index) == (15, 1) else _COMMIT
        rows.extend(_event(seq, step, clip, index, (receipt,)))
    return rows


def _case(scene, steps, rows, dispatched, slot_commits, *, rollbacks=0, skipped=0, warnings=0, g1=False):
    return {
        "scene": scene, "steps": steps, "g1": g1,
        "rows": [*rows, ("AnimEventSummary2D", {
            "steps": str(steps), "dispatched": str(dispatched), "slot_commits": str(slot_commits),
            "slot_rollbacks": str(rollbacks), "skipped": str(skipped), "warnings": str(warnings),
        })],
    }


# These pairs are (fixed step, marker declaration index). Their order is authored,
# including the tail before the head where records share an exact wrap step.
_FORWARD = ((0, 0), (15, 1), (15, 2), (30, 3), (60, 4))
_MULTI_CYCLE = (
    (0, 0), (15, 1), (15, 2), (30, 3), (60, 4), (60, 0),
    (75, 1), (75, 2), (90, 3), (120, 4), (120, 0),
)
_FOUR_TIMES = (
    (0, 0), (4, 1), (4, 2), (8, 3), (15, 4), (15, 0),
    (19, 1), (19, 2), (23, 3), (30, 4), (30, 0),
)
_MULTI_WRAP = (
    (0, 0),
    (1, 1), (1, 2), (1, 0),
    (2, 1), (2, 2), (2, 0), (2, 1),
    (3, 2), (3, 0), (3, 1), (3, 2), (3, 0),
)
_REPLAY = (*_FORWARD, (91, 0), (105, 1), (105, 2), (120, 3), (150, 4))
_PAUSE = ((0, 0), (15, 1), (15, 2), (45, 3), (75, 4))

# The Edit probe is executed separately. A zero-step Play still emits F0.
EDIT_ROWS = ()

CASES = {
    "forward-f0": _case("ForwardOnce", 0, _events(_ONCE, _FORWARD[:1]), 1, 1),
    "forward-f60": _case("ForwardOnce", 60, _events(_ONCE, _FORWARD), 5, 5),
    "loop-f125": _case("LoopMultiCycle", 125, _events(_LOOP, _MULTI_CYCLE), 11, 11),
    "speed4-f32": _case("LargeStepSpeed4", 32, _events(_LOOP, _FOUR_TIMES), 11, 11),
    "multiwrap-f3": _case("LargeStepMultiWrap", 3, _events(_MICRO, _MULTI_WRAP), 13, 13),
    "replay-f90": _case("OnceReplay", 90, _events(_ONCE, _FORWARD), 5, 5),
    "replay-f160": _case("OnceReplay", 160, _events(_ONCE, _REPLAY), 10, 10),
    "pause-f30": _case("PauseResume", 30, _events(_ONCE, _PAUSE[:3], pause=True), 3, 3),
    "pause-f80": _case("PauseResume", 80, _events(_ONCE, _PAUSE, pause=True), 5, 5),
    "animator-g1-f70": _case("AnimatorSwitch", 70, [
        *_events(_IDLE, ((0, 0), (15, 1))),
        *_events(_ATTACK, ((30, 0), (42, 1), (60, 2)), first_seq=3),
    ], 5, 5, g1=True),
    "animator-g2-f70": _case("AnimatorSwitch", 70, [
        *_events(_IDLE, ((0, 0), (15, 1), (30, 2))),
        *_events(_ATTACK, ((30, 0), (42, 1), (60, 2)), first_seq=4),
    ], 6, 6),
    "invalid-f95": _case("InvalidTargets", 95, [
        *_event(1, 0, _INVALID, 0),
        _warning(1, 10, _INVALID, 1, "TargetMissing", "9999"),
        _warning(2, 15, _INVALID, 2, "TargetInactive", "521"),
        _warning(3, 20, _INVALID, 3, "MissingEventHandler", "501"),
        _warning(4, 25, _INVALID, 4, "BindingMissing", "-"),
        _warning(5, 25, _INVALID, 5, "NoEnabledScript", "522"),
        *_events(_INVALID, ((30, 6), (30, 0), (60, 6), (60, 0), (90, 6), (90, 0)), first_seq=2),
    ], 7, 7, skipped=15, warnings=5),
    "fault-f60": _case("FaultIsolation", 60, [
        *_event(1, 15, _FAULT, 0, (_FAULT_ROLLBACK, _HEALTHY_AFTER_FAULT)),
        *_event(2, 20, _FAULT, 1),
        *_event(3, 45, _FAULT, 0, (_HEALTHY_AFTER_FAULT,)),
        *_event(4, 50, _FAULT, 1),
    ], 4, 4, rollbacks=1),
}
