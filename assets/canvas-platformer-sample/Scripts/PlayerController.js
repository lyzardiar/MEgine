import { stage, restartStage, triggerEnter } from "./StageManager.js";
import { performAction } from "./UiPanels.js";

const REPLAY_ACTIONS = {
  126: "toggleInventory", 135: "infuseLantern",
  140: "openSettings", 145: "toggleCaveVisibility", 150: "resume",
  240: "toggleInventory", 361: "closeInventory",
};

function replayInput(ctx, step) {
  const action = REPLAY_ACTIONS[step];
  if (action !== undefined) {
    const frozen = stage.gameplay_frozen;
    performAction(ctx, action);
    if (frozen && !stage.gameplay_frozen) {
      // This fixed step already runs with the restored velocity.
      stage.just_resumed = false;
      return null;
    }
  }
  return {
    move: step <= 124 || (step >= 151 && step <= 210) ? 1 : 0,
    jump: step === 56 || step === 167,
  };
}

function gameInput(ctx) {
  const input = ctx.getInput();
  const key = name => input.keysDown.includes(name);
  const pad = (name, sign) => input.gamepads.some(gamepad => gamepad.buttonsDown.includes(name) || sign * gamepad.leftStick[0] >= 0.45);
  const left = key("A") || key("ArrowLeft") || pad("DPadLeft", -1);
  const right = key("D") || key("ArrowRight") || pad("DPadRight", 1);
  const jump = input.keysPressed.includes("Space") || input.keysPressed.includes("W") ||
    input.gamepads.some(gamepad => gamepad.buttonsPressed.includes("South"));
  return { move: Number(right) - Number(left), jump };
}

export default {
  fields: {
    auto_replay: { type: "bool", default: false },
    move_speed: { type: "f32", default: 4.5 },
    jump_speed: { type: "f32", default: 8.5 },
  },
  onStart() { this.step = 0; },
  onFixedUpdate(ctx) {
    const controls = this.auto_replay ? replayInput(ctx, ++this.step) : gameInput(ctx);
    if (controls === null || stage.gameplay_frozen) return;
    const velocity = ctx.getBodyVelocity2D();
    if (velocity === null) return;
    if (ctx.getTransform().position[1] < -6) { restartStage(ctx); return; }
    const grounded = ctx.isGrounded2D() && velocity[1] <= 0.05;
    const jump = !stage.stage_cleared && controls.jump && grounded;
    const move = stage.stage_cleared ? 0 : stage.just_resumed ? velocity[0] : controls.move * this.move_speed;
    stage.just_resumed = false;
    ctx.setBodyVelocity2D([move, jump ? this.jump_speed : velocity[1]]);
    ctx.setAnimatorFloat(ctx.entity, "speed", Math.abs(move));
    ctx.setAnimatorBool(ctx.entity, "grounded", grounded && !jump);
  },
  onTriggerEnter2D(ctx, sensor, other) { triggerEnter(ctx, sensor, other); },
};
