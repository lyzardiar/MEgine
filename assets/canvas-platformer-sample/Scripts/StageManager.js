const color = {
  cold: [240 / 255, 246 / 255, 252 / 255, 1],
  muted: [148 / 255, 163 / 255, 184 / 255, 1],
  gold: [251 / 255, 191 / 255, 36 / 255, 1],
  clear: [52 / 255, 211 / 255, 153 / 255, 1],
};

export const Modal = Object.freeze({
  Playing: "Playing", InventoryOpen: "InventoryOpen", SettingsPaused: "SettingsPaused", StageCleared: "StageCleared",
});

export const stage = { state: Modal.Playing, stage_cleared: false, gameplay_frozen: false, compact: false };

const sameEntity = (a, b) => a !== null && b !== null && a.lo === b.lo && a.hi === b.hi;
const find = (ctx, name) => ctx.findEntityByName(name);
const text = (ctx, name, value) => ctx.setText(find(ctx, name), value);
const textColor = (ctx, name, value) => ctx.setTextColor(find(ctx, name), value);
const active = (ctx, name, value) => ctx.setActive(find(ctx, name), value);

export function canInfuse() { return stage.crystals === 2 && !stage.lantern_charged; }

export function refreshBanner(ctx) {
  const banner = stage.stage_cleared ? "STAGE CLEAR \u00b7 2/2"
    : stage.lantern_charged ? (stage.compact ? "REACH THE ALTAR" : "REACH THE ALTAR PORTAL")
    : stage.crystals === 2 ? (stage.compact ? "INFUSE LANTERN" : "OPEN BAG TO INFUSE LANTERN")
    : (stage.compact ? "COLLECT 2 LUMITE" : "CAVERN LANTERN \u00b7 COLLECT 2 LUMITE");
  text(ctx, "Banner_Text", banner);
}

function refreshHud(ctx) {
  text(ctx, "Crystal_Text", "Crystals: " + stage.crystals + "/2");
  text(ctx, "Lantern_Text", stage.lantern_charged ? "Lantern: Charged" : "Lantern: Dim");
  textColor(ctx, "Lantern_Text", stage.lantern_charged ? color.gold : color.muted);
  refreshBanner(ctx);
  textColor(ctx, "Banner_Text", stage.stage_cleared ? color.clear : color.cold);
  text(ctx, "Pause_Label", stage.stage_cleared ? "Menu" : "Pause");
  active(ctx, "Bag_ReadyDot", canInfuse());
  ctx.setButtonInteractable(find(ctx, "Infuse_Btn"), canInfuse());
  text(ctx, "Inv_CountText", stage.crystals + "/2");
  text(ctx, "Inv_Slot_0_Count", stage.lantern_charged ? "Infused" : "Lumite x" + stage.crystals);
  text(ctx, "Inv_Slot_1_Label", stage.lantern_charged ? "Lantern R:6.5m" : "Lantern R:2.5m");
  selectSlot(ctx, stage.slot);
}

export function selectSlot(ctx, slot) {
  stage.slot = slot;
  const details = [
    stage.lantern_charged ? "Lumite infused into your lantern." : canInfuse() ? "Two Lumite are ready to infuse." : "Need 2/2 Lumite to infuse.",
    stage.lantern_charged ? "Lantern radius: 6.5 m." : "Infuse Lumite to extend the lantern radius from 2.5 m to 6.5 m.",
    "Empty ore slot.",
    "Empty rune slot.",
  ];
  text(ctx, "Inv_DetailText", details[slot]);
}

export function setModal(ctx, next) {
  const inventory = next === Modal.InventoryOpen;
  const settings = next === Modal.SettingsPaused;
  const frozen = inventory || settings;
  if (frozen !== stage.gameplay_frozen) {
    ctx.setBodyFrozen2D(stage.hero, frozen);
    ctx.setAnimationPaused(stage.hero, frozen);
    stage.just_resumed = !frozen;
  }
  stage.state = frozen ? next : stage.stage_cleared ? Modal.StageCleared : Modal.Playing;
  stage.gameplay_frozen = frozen;
  const panel = inventory ? stage.inventory : settings ? stage.settings : null;
  ctx.setActive(stage.inventory, inventory);
  ctx.setActive(stage.settings, settings);
  active(ctx, "Modal_Backdrop", frozen);
  const focus = inventory ? find(ctx, canInfuse() ? "Infuse_Btn" : "Inv_Slot_0")
    : settings ? find(ctx, "Toggle_CaveVis_Btn") : null;
  ctx.setCanvasModal(stage.canvas, panel);
  ctx.setCanvasFocus(stage.canvas, focus);
  if (inventory) selectSlot(ctx, 0);
  if (settings) text(ctx, "Set_Title", "Paused");
}

export function infuseLantern(ctx) {
  if (stage.state !== Modal.InventoryOpen || !canInfuse()) return;
  stage.lantern_charged = true;
  ctx.setLightOuterRadius2D(stage.lantern, 6.5);
  ctx.setActive(stage.goal, true);
  refreshHud(ctx);
  setModal(ctx, Modal.Playing);
}

export function setCaveVisibility(ctx, high) {
  stage.highVisibility = high;
  ctx.setLightIntensity2D(stage.ambient, high ? 0.28 : 0.12);
  text(ctx, "Toggle_CaveVis_Label", high ? "High Cave Visibility: ON (0.28)" : "High Cave Visibility: OFF (0.12)");
}

export function setTorchShadows(ctx, enabled) {
  stage.torchShadows = enabled;
  ctx.setLightShadows2D(stage.torch, enabled);
  text(ctx, "Toggle_Shadows_Label", enabled ? "Torch Hard Shadows: ON" : "Torch Hard Shadows: OFF");
}

export function restartStage(ctx) {
  stage.stage_cleared = false;
  stage.crystals = 0;
  stage.picked = [false, false];
  stage.lantern_charged = false;
  stage.slot = 0;
  setModal(ctx, Modal.Playing);
  stage.just_resumed = false;
  ctx.setPosition(stage.hero, stage.spawn);
  ctx.setBodyVelocity2D(stage.hero, [0, 0]);
  ctx.setAnimatorFloat(stage.hero, "speed", 0);
  ctx.setAnimatorBool(stage.hero, "grounded", true);
  for (const crystal of stage.pickups) ctx.setActive(crystal, true);
  ctx.setActive(stage.goal, false);
  ctx.setLightOuterRadius2D(stage.lantern, 2.5);
  setCaveVisibility(ctx, false);
  setTorchShadows(ctx, true);
  refreshHud(ctx);
}

export function triggerEnter(ctx, sensor, other) {
  if (!sameEntity(other, stage.hero) || stage.gameplay_frozen || stage.stage_cleared) return;
  const index = stage.pickups.findIndex(crystal => sameEntity(sensor, crystal));
  if (index !== -1 && !stage.picked[index]) {
    stage.picked[index] = true;
    stage.crystals += 1;
    ctx.setActive(sensor, false);
    refreshHud(ctx);
  } else if (sameEntity(sensor, stage.goal) && stage.lantern_charged) {
    stage.stage_cleared = true;
    stage.state = Modal.StageCleared;
    const velocity = ctx.getBodyVelocity2D(stage.hero);
    if (velocity !== null) ctx.setBodyVelocity2D(stage.hero, [0, velocity[1]]);
    ctx.setAnimatorFloat(stage.hero, "speed", 0);
    refreshHud(ctx);
  }
}

export default {
  onAwake(ctx) {
    stage.hero = find(ctx, "Hero");
    stage.spawn = ctx.getTransform(stage.hero).position;
    stage.lantern = find(ctx, "Hero_Lantern");
    stage.ambient = find(ctx, "GlobalLight2D");
    stage.torch = find(ctx, "Cave_Torch");
    stage.goal = find(ctx, "Goal_Portal");
    stage.pickups = [find(ctx, "Crystal_1"), find(ctx, "Crystal_2")];
    stage.canvas = find(ctx, "HUD_Canvas");
    stage.inventory = find(ctx, "Inventory_Panel");
    stage.settings = find(ctx, "Settings_Panel");
    restartStage(ctx);
  },
};
