const assert = require('node:assert/strict');
const fs = require('node:fs');
(async () => {
  const source = fs.readFileSync('assets/input-action-bindings/Scripts/ActionArenaController.js', 'utf8');
  const controller = (await import('data:text/javascript;base64,' + Buffer.from(source).toString('base64'))).default;
  const calls = []; let status = 'Idle';
  const input = {
    startInteractiveRebind: (...args) => calls.push(['rebind', ...args]),
    resetActionBindings: (...args) => calls.push(['reset', ...args]),
    saveInputOverrides: () => calls.push(['save']),
    bindAction: (...args) => calls.push(['bind', ...args]),
    wasActionJustPressed: id => id === 'Gameplay/Jump',
    wasActionJustReleased: () => false, wasActionJustCanceled: () => false,
    isActionPressed: id => id === 'Gameplay/Jump',
    getRebindState: () => ({ status }), getActionBindingLabel: () => 'K',
  };
  const text = {}, colors = [];
  const ctx = { input, entity: 1, setCanvasInputEnabled() {}, findEntityByName: name => name, setText: (name, value) => text[name] = value, setSpriteColor: (name, color) => colors.push(color) };
  controller.onEnable(ctx);
  controller.onCanvasAction(ctx, 'rebindReject');
  assert.deepEqual(calls.shift(), ['rebind', 'Gameplay/Jump', 0, 'Reject']);
  controller.onCanvasAction(ctx, 'rebindSwap');
  assert.deepEqual(calls.shift(), ['rebind', 'Gameplay/Jump', 0, 'Swap']);
  controller.onUpdate(ctx);
  assert.equal(text.Txt_JumpBinding, 'K');
  assert.deepEqual(colors.at(-1), [0, 1, 0, 1]);
  assert.deepEqual(controller.events, [['Gameplay/Jump', 'Started']]);
  status = 'Completed'; controller.onUpdate(ctx); controller.onUpdate(ctx);
  assert.deepEqual(calls.splice(0), [['save']]);
  for (const [action, expected] of [['resetSlot', ['Gameplay/Jump', 0]], ['resetAction', ['Gameplay/Jump']], ['resetAll', []]]) {
    controller.onCanvasAction(ctx, action); assert.deepEqual(calls.splice(0), [['reset', ...expected], ['save']]);
  }
  controller.onCanvasAction(ctx, 'unbindInteract');
  assert.deepEqual(calls.splice(0), [['bind', 'Gameplay/Interact', 0, 'Unbound', 'Reject'], ['save']]);
  console.log('PASS: ctx.input queries, rebind policies, Completed save, reset and unbind');
})().catch(error => { console.error(error); process.exitCode = 1; });
