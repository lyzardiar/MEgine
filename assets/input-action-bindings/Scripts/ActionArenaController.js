const ACTIONS = ["Gameplay/MoveRight", "Gameplay/Jump", "Gameplay/SpecialInteract", "Gameplay/Interact", "Gameplay/PrimaryFire", "UI/Pause"];
const JUMP = "Gameplay/Jump";
const INTERACT = "Gameplay/Interact";
const SLOTS = [
  ["Btn_RebindJump_Reject", "Txt_JumpBinding", "Txt_OverrideState", "Btn_ResetSlot_Gameplay_Jump_0"],
  ["Btn_RebindJump_Secondary", "Btn_RebindJump_Secondary::label", "Txt_SecondaryDefault", "Btn_ResetSlot_Gameplay_Jump_1"],
];
const INFO = [0.353, 0.663, 1, 1];
const WARN = [0.961, 0.647, 0.141, 1];
const MUTED = [0.65, 0.65, 0.65, 1];
const setText = (ctx, name, value) => ctx.setText(ctx.findEntityByName(name), value);
const setActive = (ctx, name, active) => {
  const entity = ctx.findEntityByName(name);
  if (ctx.isActive(entity) !== active) ctx.setActive(entity, active);
};

function renderSlot(ctx, [node, label, detail, reset], slot, value, state, targetSlot, feedbackTime) {
  const listening = state.status === "Listening" && state.slot === slot;
  const flashing = targetSlot === slot && feedbackTime > 0;
  const timeout = state.status === "Canceled" && state.reason === "Timeout";
  const cleared = value.custom && value.label === "Unbound";
  const display = cleared ? `Unbound (was ${value.defaultLabel})` : value.label === "Unbound" ? "— Unbound" : value.label;
  const prompt = state.modifierLabel ? state.modifierLabel + " + …" : "Press key/mouse…";
  setText(ctx, label, listening ? prompt : display);
  ctx.setTextColor(ctx.findEntityByName(label), value.label === "Unbound" && !value.custom && !listening ? [0.369, 0.369, 0.369, 1] : [0.906, 0.906, 0.906, 1]);
  const shared = value.sharedWith ? " · Shared with " + value.sharedWith : "";
  setText(ctx, detail, (cleared ? "Cleared locally · " : value.custom ? "● Custom · " : "") + "Project default: " + value.defaultLabel + shared);
  ctx.setTextColor(ctx.findEntityByName(detail), value.custom ? INFO : MUTED);
  setActive(ctx, node + "::listening", listening);
  setActive(ctx, node + "::countdown", listening);
  setActive(ctx, node + "::cancel", listening);
  setActive(ctx, node + "::completed", flashing && state.status === "Completed");
  setActive(ctx, node + "::timeout", flashing && timeout);
  setActive(ctx, node + "::override", value.custom && !listening);
  setActive(ctx, reset, value.custom && state.status !== "Listening");
  if (listening) {
    ctx.setImageFillAmount(ctx.findEntityByName(node + "::countdown"), state.remainingFraction);
    ctx.setCanvasGroupAlpha(ctx.findEntityByName(node + "::listening"), 0.8 + 0.2 * Math.cos(state.remainingFraction * 20 * Math.PI));
  }
}

export default {
  onEnable(ctx) {
    this.counts = { Started: 0, Released: 0, Canceled: 0, HudPing: 0, PrimaryFire: 0 };
    this.lastRebind = "Idle";
    this.targetSlot = 0;
    this.feedbackTime = 0;
    this.events = [];
    ctx.setCanvasInputEnabled(ctx.entity, true);
    ctx.setSpriteColor(ctx.findEntityByName("ActorIndicator"), [0, 0, 1, 1]);
  },
  onCanvasAction(ctx, action) {
    if (action === "hudPing") this.counts.HudPing++;
    else if (action === "rebindReject" || action === "rebindSwap" || action === "rebindSecondary") {
      this.targetSlot = action === "rebindSecondary" ? 1 : 0;
      this.lastRebind = "Listening";
      this.feedbackTime = 0;
      ctx.input.startInteractiveRebind(JUMP, this.targetSlot, action === "rebindSwap" ? "Swap" : "Reject");
    }
    else if (action === "conflictCancel") ctx.input.cancelInteractiveRebind();
    else if (action === "conflictSwap" || action === "conflictReplace") {
      ctx.input.resolveRebindConflict(action === "conflictSwap" ? "Swap" : "UnbindExisting");
    }
    else if (action === "resetSlot" || action === "resetSecondary") { ctx.input.resetActionBindings(JUMP, action === "resetSlot" ? 0 : 1); ctx.input.saveInputOverrides(); this.feedbackTime = 0; }
    else if (action === "resetAction") { ctx.input.resetActionBindings(JUMP); ctx.input.saveInputOverrides(); this.feedbackTime = 0; }
    else if (action === "resetMap") { ctx.input.resetActionMapBindings("Gameplay"); ctx.input.saveInputOverrides(); this.feedbackTime = 0; }
    else if (action === "resetAll") { ctx.input.resetActionBindings(); ctx.input.saveInputOverrides(); this.feedbackTime = 0; }
    else if (action === "unbindInteract") { ctx.input.bindAction(INTERACT, 0, "Unbound", "Reject"); ctx.input.saveInputOverrides(); }
  },
  onUpdate(ctx, dt = 0) {
    this.events = [];
    for (const id of ACTIONS) {
      if (ctx.input.wasActionJustPressed(id)) { this.events.push([id, "Started"]); this.counts.Started++; if (id === "Gameplay/PrimaryFire") this.counts.PrimaryFire++; }
      if (ctx.input.wasActionJustReleased(id)) { this.events.push([id, "Released"]); this.counts.Released++; }
      if (ctx.input.wasActionJustCanceled(id)) { this.events.push([id, "Canceled"]); this.counts.Canceled++; }
    }
    const state = ctx.input.getRebindState();
    setActive(ctx, "InputCorruptOverridesBanner", ctx.input.hasCorruptInputOverrides());
    this.feedbackTime = Math.max(0, this.feedbackTime - dt);
    if (state.status !== this.lastRebind) {
      if (state.status === "Completed") { ctx.input.saveInputOverrides(); this.feedbackTime = 0.3; }
      else if (state.status === "Canceled") this.feedbackTime = state.reason === "Timeout" ? 2.5 : 1.5;
    }
    this.lastRebind = state.status;
    const slots = SLOTS.map((_, index) => ctx.input.getActionBindingState(JUMP, index));
    const interact = ctx.input.getActionBindingState(INTERACT, 0);
    if (slots.some(slot => !slot) || !interact) return;
    SLOTS.forEach((names, index) => renderSlot(ctx, names, index, slots[index], state, this.targetSlot, this.feedbackTime));
    const interactLabel = interact.custom ? `${interact.label === "Unbound" ? "Unbound (was " + interact.defaultLabel + ")" : interact.label} · ● Custom · Project default: ${interact.defaultLabel}` : interact.label;
    setText(ctx, "Txt_InteractBinding", "Interact: " + interactLabel);
    ctx.setTextColor(ctx.findEntityByName("Txt_InteractBinding"), interact.custom ? INFO : MUTED);
    setActive(ctx, "Btn_ResetAction_Gameplay_Jump", slots.some(slot => slot.custom) && state.status !== "Listening");
    setActive(ctx, "Btn_ResetMap_Gameplay", state.status !== "Listening" && ACTIONS.filter(id => id.startsWith("Gameplay/")).some(id =>
      [0, 1].some(slot => ctx.input.getActionBindingState(id, slot)?.custom)));
    const conflict = state.status === "Conflict";
    setActive(ctx, "InputConflictCard", conflict);
    if (conflict) setText(ctx, "InputConflictCard::title", `'${state.candidateLabel}' is already used by ${state.conflictingAction} (${state.conflictingSlot === 0 ? "Primary" : "Secondary"})`);
    const timeout = state.reason === "Timeout";
    const kept = slots[this.targetSlot].label;
    const unsupported = state.status === "Listening" && state.unsupportedPhysicalKey;
    const feedback = state.status === "Listening" ? (unsupported ? "System / unknown key is not supported — Press another key" : "Esc or ✕ cancels") : state.status === "Canceled" && this.feedbackTime > 0
      ? `${timeout ? "Listening timed out (10s)" : "Rebind canceled"} — Kept '${kept}'` : "";
    setText(ctx, "Txt_RebindFeedback", feedback);
    ctx.setTextColor(ctx.findEntityByName("Txt_RebindFeedback"), timeout || unsupported ? WARN : MUTED);
    setText(ctx, "Txt_RebindState", state.status + (state.conflictingAction ? " - " + state.conflictingAction : ""));
    setText(ctx, "Txt_EventCounters", JSON.stringify(this.counts) + " " + JSON.stringify(this.events));
    ctx.setSpriteColor(ctx.findEntityByName("ActorIndicator"), ctx.input.wasActionJustCanceled(JUMP) ? [1, 1, 0, 1] : ctx.input.isActionPressed(JUMP) ? [0, 1, 0, 1] : [0, 0, 1, 1]);
  },
  onDisable(ctx) { ctx.setCanvasInputEnabled(ctx.entity, false); },
};
