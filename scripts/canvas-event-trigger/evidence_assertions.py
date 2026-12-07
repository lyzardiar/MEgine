"""Evidence assertions for EventTrigger traces; callers provide explicit expected identities."""

def require(condition, message):
    if not condition:
        raise ValueError(message)


def cancelled_press(events, case, cancel_step, reason, next_down_step):
    cancels = [r for r in events if r['case'] == case and r['kind'] == 'Cancel' and r['step'] == cancel_step]
    require(len(cancels) == 1 and cancels[0]['reason'] == reason, 'cancel count or reason mismatch')
    clicks = [r for r in events if r['case'] == case and r['kind'] == 'PointerClick' and
              r['result'] in ('attempt', 'success') and cancel_step <= r['step'] < next_down_step]
    require(not clicks, 'click dispatched after cancellation')


def diagnostic_once(host_rows, case, source, kind, row_index, reason):
    diagnostics = [d for row in host_rows if row['case'] == case for d in row['diagnostics']
                   if d['source'] == source and d['kind'] == kind and d['row'] == row_index and d['reason'] == reason]
    require(len(diagnostics) == 1, 'diagnostic missing or repeated')


def later_slot_after_throw(events, case, step, failed_slot, later_slot):
    rows = [r for r in events if r['case'] == case and r['step'] == step]
    failed = [i for i, r in enumerate(rows) if r['slotId'] == failed_slot and r['result'] == 'attempt' and r['reason'] == 'CallbackFailed']
    later = [i for i, r in enumerate(rows) if r['slotId'] == later_slot and r['result'] == 'success']
    require(len(failed) == 1 and len(later) == 1 and failed[0] < later[0], 'later slot did not succeed after throw')
    require(not any(r['slotId'] == failed_slot and r['result'] == 'success' for r in rows), 'throwing slot reported success')


def et08_sync(events, case, first_sync, later_syncs):
    rows = [r for r in events if r['case'] == case and r['step'] == first_sync and r['result'] == 'success']
    actual = [(r['source'], r['kind']) for r in rows]
    require(actual == [('A', 'PointerExit'), ('B', 'PointerEnter'), ('A', 'FocusLost')], 'ET-08 first sync mismatch')
    require(not any(r['case'] == case and r['step'] in later_syncs for r in events), 'ET-08 later sync dispatched events')
