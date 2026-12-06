const assert = require('node:assert/strict');
const fs = require('node:fs');
(async () => {
  const source = fs.readFileSync('assets/input-action-bindings/Scripts/ActionArenaController.js', 'utf8');
  const controller = (await import('data:text/javascript;base64,' + Buffer.from(source).toString('base64'))).default;
  const calls = [];
  let state = { status: 'Idle' };
  let custom = false, corrupt = false;
  const input = {
    startInteractiveRebind: (...args) => calls.push(['rebind', ...args]),
    resetActionBindings: (...args) => calls.push(['reset', ...args]),
    resetActionMapBindings: (...args) => calls.push(['resetMap', ...args]),
    saveInputOverrides: () => calls.push(['save']),
    bindAction: (...args) => calls.push(['bind', ...args]),
    resolveRebindConflict: policy => calls.push(['resolve', policy]),
    cancelInteractiveRebind: () => calls.push(['cancel']),
    wasActionJustPressed: id => id === 'Gameplay/Jump',
    wasActionJustReleased: () => false, wasActionJustCanceled: () => false,
    isActionPressed: id => id === 'Gameplay/Jump',
    getRebindState: () => state,
    hasCorruptInputOverrides: () => corrupt,
    getActionBindingState(id, slot) {
      if (id === 'Gameplay/Jump' && slot === 0) return { label: custom ? 'K' : 'Space', defaultLabel: 'Space', custom };
      if (id === 'Gameplay/Interact' && slot === 0) return { label: 'E', defaultLabel: 'E', custom: false };
      return { label: 'Unbound', defaultLabel: 'Unbound', custom: false };
    },
  };
  const text = {}, colors = [], active = {}, textColors = {}, fill = {};
  const ctx = {
    input, entity: 1, setCanvasInputEnabled() {}, findEntityByName: name => name,
    setText: (name, value) => text[name] = value, setSpriteColor: (name, color) => colors.push(color),
    setTextColor: (name, color) => textColors[name] = color, setImageFillAmount: (name, amount) => fill[name] = amount,
    setCanvasGroupAlpha() {},
    isActive: name => !!active[name], setActive: (name, value) => active[name] = value,
  };
  controller.onEnable(ctx);
  controller.onCanvasAction(ctx, 'rebindReject');
  assert.deepEqual(calls.shift(), ['rebind', 'Gameplay/Jump', 0, 'Reject']);
  controller.onCanvasAction(ctx, 'rebindSwap');
  assert.deepEqual(calls.shift(), ['rebind', 'Gameplay/Jump', 0, 'Swap']);
  const primary = 'Btn_RebindJump_Reject';
  const reset = 'Btn_ResetSlot_Gameplay_Jump_0';
  state = { status: 'Listening', slot: 0, remainingFraction: 0.25, modifierLabel: 'Shift' };
  controller.onUpdate(ctx);
  assert.equal(text.Txt_JumpBinding, 'Shift + …');
  assert.equal(active[primary + '::listening'], true);
  assert.equal(active[primary + '::cancel'], true);
  assert.equal(fill[primary + '::countdown'], 0.25);
  state = { ...state, unsupportedPhysicalKey: true };
  controller.onUpdate(ctx);
  assert.match(text.Txt_RebindFeedback, /System \/ unknown key is not supported/);
  state = { status: 'Canceled', reason: 'Escape' };
  controller.onUpdate(ctx);
  assert.match(text.Txt_RebindFeedback, /Rebind canceled.*Space/);
  assert.equal(active[primary + '::countdown'], false);
  assert.equal(active[primary + '::cancel'], false);
  const cancelColor = textColors.Txt_RebindFeedback;
  state = { status: 'Listening', slot: 0, remainingFraction: 1 };
  controller.onUpdate(ctx);
  state = { status: 'Canceled', reason: 'Timeout' };
  controller.onUpdate(ctx);
  assert.match(text.Txt_RebindFeedback, /Listening timed out \(10s\).*Space/);
  assert.notDeepEqual(textColors.Txt_RebindFeedback, cancelColor);
  assert.equal(active[primary + '::timeout'], true);
  state = { status: 'Conflict', candidateLabel: 'E', conflictingAction: 'Gameplay/Interact', conflictingSlot: 0 };
  controller.onUpdate(ctx);
  assert.equal(active.InputConflictCard, true);
  assert.match(text['InputConflictCard::title'], /'E'.*Gameplay\/Interact \(Primary\)/);
  for (const [id, expected] of [['conflictSwap', ['resolve', 'Swap']], ['conflictReplace', ['resolve', 'UnbindExisting']], ['conflictCancel', ['cancel']]]) {
    controller.onCanvasAction(ctx, id);
    assert.deepEqual(calls.shift(), expected);
  }
  state = { status: 'Completed', slot: 0 };
  custom = true;
  controller.onUpdate(ctx);
  assert.equal(text.Txt_JumpBinding, 'K');
  assert.equal(active.InputConflictCard, false);
  assert.equal(active[primary + '::override'], true);
  assert.equal(active[primary + '::completed'], true);
  assert.equal(active[reset], true);
  assert.match(text.Txt_OverrideState, /Custom.*Space/);
  assert.deepEqual(colors.at(-1), [0, 1, 0, 1]);
  assert.deepEqual(controller.events, [['Gameplay/Jump', 'Started']]);
  controller.onUpdate(ctx, 0.31);
  assert.equal(active[primary + '::completed'], false);
  assert.deepEqual(calls.splice(0), [['save']]);
  state = { status: 'Idle' };
  controller.onEnable(ctx);
  controller.onUpdate(ctx);
  assert.equal(active[reset], true);
  assert.deepEqual(calls, []);
  for (const [action, expected] of [['resetSlot', ['Gameplay/Jump', 0]], ['resetAction', ['Gameplay/Jump']], ['resetAll', []]]) {
    controller.onCanvasAction(ctx, action); assert.deepEqual(calls.splice(0), [['reset', ...expected], ['save']]);
  }
  controller.onCanvasAction(ctx, 'resetMap');
  assert.deepEqual(calls.splice(0), [['resetMap', 'Gameplay'], ['save']]);
  custom = false;
  corrupt = true;
  controller.onUpdate(ctx);
  assert.equal(text.Txt_JumpBinding, 'Space');
  assert.equal(active[reset], false);
  assert.equal(active[primary + '::override'], false);
  assert.equal(active.Btn_ResetAction_Gameplay_Jump, false);
  assert.equal(active.Btn_ResetMap_Gameplay, false);
  assert.equal(active.InputCorruptOverridesBanner, true);
  controller.onCanvasAction(ctx, 'unbindInteract');
  assert.deepEqual(calls.splice(0), [['bind', 'Gameplay/Interact', 0, 'Unbound', 'Reject'], ['save']]);
  console.log('PASS: listening, Escape/timeout, conflict controls, completion, reopen, reset and corrupt override feedback');
})().catch(error => { console.error(error); process.exitCode = 1; });
