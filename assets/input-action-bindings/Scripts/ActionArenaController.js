const ACTIONS = ["Gameplay/MoveRight", "Gameplay/Jump", "Gameplay/SpecialInteract", "Gameplay/Interact", "Gameplay/PrimaryFire", "UI/Pause"];
const JUMP = "Gameplay/Jump";
const setText = (ctx, name, value) => ctx.setText(ctx.findEntityByName(name), value);

export default {
  onEnable(ctx) {
    this.counts = { Started: 0, Released: 0, Canceled: 0, HudPing: 0, PrimaryFire: 0 };
    this.lastRebind = "Idle";
    this.events = [];
    ctx.setCanvasInputEnabled(ctx.entity, true);
    ctx.setSpriteColor(ctx.findEntityByName("ActorIndicator"), [0, 0, 1, 1]);
  },
  onCanvasAction(ctx, action) {
    if (action === "hudPing") this.counts.HudPing++;
    else if (action === "rebindReject") ctx.startInteractiveRebind(JUMP, 0, "Reject");
    else if (action === "rebindSwap") ctx.startInteractiveRebind(JUMP, 0, "Swap");
    else if (action === "resetSlot") { ctx.resetActionBindings(JUMP, 0); ctx.saveInputOverrides(); }
    else if (action === "resetAction") { ctx.resetActionBindings(JUMP); ctx.saveInputOverrides(); }
    else if (action === "resetAll") { ctx.resetActionBindings(); ctx.saveInputOverrides(); }
    else if (action === "unbindInteract") { ctx.bindAction("Gameplay/Interact", 0, "Unbound", "Reject"); ctx.saveInputOverrides(); }
  },
  onUpdate(ctx) {
    this.events = [];
    for (const id of ACTIONS) {
      if (ctx.wasActionJustPressed(id)) { this.events.push([id, "Started"]); this.counts.Started++; if (id === "Gameplay/PrimaryFire") this.counts.PrimaryFire++; }
      if (ctx.wasActionJustReleased(id)) { this.events.push([id, "Released"]); this.counts.Released++; }
      if (ctx.wasActionJustCanceled(id)) { this.events.push([id, "Canceled"]); this.counts.Canceled++; }
    }
    const state = ctx.getRebindState();
    if (state.status === "Completed" && this.lastRebind !== "Completed") ctx.saveInputOverrides();
    this.lastRebind = state.status;
    const label = ctx.getActionBindingLabel(JUMP, 0);
    const custom = label !== "Space";
    setText(ctx, "Txt_JumpBinding", label);
    setText(ctx, "Txt_OverrideState", custom ? "Custom - Project default: Space" : "Project default: Space");
    setText(ctx, "Txt_RebindState", state.status + (state.conflictingAction ? " - " + state.conflictingAction : ""));
    setText(ctx, "Txt_EventCounters", JSON.stringify(this.counts) + " " + JSON.stringify(this.events));
    ctx.setSpriteColor(ctx.findEntityByName("ActorIndicator"), ctx.wasActionJustCanceled(JUMP) ? [1, 1, 0, 1] : ctx.isActionPressed(JUMP) ? [0, 1, 0, 1] : [0, 0, 1, 1]);
  },
  onDisable(ctx) { ctx.setCanvasInputEnabled(ctx.entity, false); },
};
