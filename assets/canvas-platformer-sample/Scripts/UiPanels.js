import { Modal, stage, setModal, selectSlot, infuseLantern, setCaveVisibility, setTorchShadows, restartStage, refreshBanner } from "./StageManager.js";

const SLOT_ACTIONS = ["selectLumite", "selectLantern", "selectOre", "selectRune"];

export function performAction(ctx, action) {
  const inventory = stage.state === Modal.InventoryOpen;
  const settings = stage.state === Modal.SettingsPaused;
  if (action === "toggleInventory") { setModal(ctx, inventory ? Modal.Playing : Modal.InventoryOpen); return; }
  if (action === "openSettings") { setModal(ctx, Modal.SettingsPaused); return; }
  if (action === "togglePause") { setModal(ctx, settings ? Modal.Playing : Modal.SettingsPaused); return; }
  if (inventory) {
    switch (action) {
      case "closeInventory": setModal(ctx, Modal.Playing); break;
      case "infuseLantern": infuseLantern(ctx); break;
    }
  } else if (settings) {
    switch (action) {
      case "closeSettings":
      case "resume": setModal(ctx, Modal.Playing); break;
      case "toggleCaveVisibility": setCaveVisibility(ctx, !stage.highVisibility); break;
      case "toggleShadows": setTorchShadows(ctx, !stage.torchShadows); break;
      case "restartStage": restartStage(ctx); break;
    }
  }
}

export default {
  onEnable(ctx) { ctx.setCanvasInputEnabled(ctx.entity, true); },
  onUpdate(ctx) {
    const size = ctx.getCanvasSize();
    if (size === null) return;
    const compact = size[0] < 960;
    if (compact === stage.compact) return;
    stage.compact = compact;
    ctx.setText(ctx.findEntityByName("Bag_Label"), compact ? "Bag" : "Bag [I]");
    ctx.setText(ctx.findEntityByName("Settings_Label"), compact ? "Set" : "Settings");
    const grid = ctx.findEntityByName("Inv_GridContent");
    ctx.setGridColumns(grid, compact ? 2 : 0);
    ctx.setGridSpacing(grid, [10, compact ? 24 : 10]);
    refreshBanner(ctx);
  },
  onDisable(ctx) {
    if (stage.gameplay_frozen) setModal(ctx, Modal.Playing);
    ctx.setCanvasInputEnabled(ctx.entity, false);
  },
  onCanvasAction(ctx, action) {
    const slot = SLOT_ACTIONS.indexOf(action);
    if (slot < 0) performAction(ctx, action);
    else if (stage.state === Modal.InventoryOpen) selectSlot(ctx, slot);
  },
  onCanvasInput(ctx, input, mode, focused) {
    const key = name => input.keysPressed.includes(name);
    const pad = name => input.gamepads.some(gamepad => gamepad.buttonsPressed.includes(name));
    if (key("Escape") || pad("East")) {
      if (stage.gameplay_frozen) setModal(ctx, Modal.Playing);
      else if (focused !== null) ctx.setCanvasFocus(ctx.entity, null);
      else if (mode === "player") performAction(ctx, "openSettings");
      else return;
    } else if (key("P") || pad("Start")) performAction(ctx, "togglePause");
    else if (key("I") || key("B") || pad("North")) performAction(ctx, "toggleInventory");
    else return;
    ctx.consumeCanvasInput();
  },
};
