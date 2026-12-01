const prefix = "PSL-PROBE";

function report(ctx, kind, value) {
  ctx.log.info(prefix + " " + kind + " " + value);
}

export default {
  fields: { action: { type: "string", default: "" } },
  onAwake() {
    this.clicks = 0;
    this.pendingFailure = null;
  },
  onStart(ctx) {
    if (this.action === "increment") report(ctx, "clicks", this.clicks);
    if (this.action === "increment" || this.action === "return") {
      const current = ctx.scene?.current();
      if (current) report(ctx, "active", current.name + " " + current.buildIndex + " " + current.path);
    }
  },
  onCanvasClick(ctx) {
    const api = ctx.scene;
    if (this.action === "increment") {
      this.clicks += 1;
      ctx.setText(ctx.findEntityByName("PortalClicks"), "Clicks: " + this.clicks);
      const body = ctx.findEntityByName("PortalPhysicsProbe");
      if (this.clicks === 1) ctx.setBodyVelocity2D(body, [0.75, 0]);
      report(ctx, "clicks", this.clicks);
      return;
    }
    if (this.action === "sanctum") {
      api.loadByIndex(1);
    } else if (this.action === "return") {
      api.load("Outpost");
    } else {
      const destination = {
        missing: "NonExistentVault", disabled: "DraftSandbox",
        corrupt: "BrokenCorrupt", ambiguous: "Boss",
      }[this.action];
      this.previousError = api.lastError()?.code;
      this.pendingFailure = destination;
      api.load(destination);
    }
  },
  onUpdate(ctx) {
    if (this.pendingFailure === null) return;
    const api = ctx.scene;
    const failure = api.lastError();
    // Requests raised during Canvas dispatch can be committed after this update.
    if (!failure || failure.code === this.previousError) return;
    this.previousError = failure.code;
    report(ctx, "rejected", this.pendingFailure + " " + failure.code + " " + api.current()?.name);
    const body = ctx.findEntityByName("PortalPhysicsProbe");
    const [vx, vy] = ctx.getBodyVelocity2D(body);
    report(ctx, "velocity", vx.toFixed(3) + " " + vy.toFixed(3));
    this.pendingFailure = null;
  },
  onDestroy(ctx) {
    if (this.action === "increment" || this.action === "return") {
      report(ctx, "destroy", this.action === "increment" ? "Outpost" : "Sanctum");
    }
  },
};
