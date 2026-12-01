// Fixed-update probe for the archived gym. The hosts own the native despawn and sample boundaries.
export default {
  onFixedUpdate(ctx) {
    const step = this.step = (this.step ?? 0) + 1;
    const find = name => ctx.findEntityByName(name);
    const actor = find("Actor_S5");
    const deck = find("Deck_Flat");
    const api = ctx.physics2d;
    if (step === 1) {
      this.removed = find("Dead_Reference");
      if (!this.removed) throw Error("S7 stale-ID setup");
    }
    if (step === 2) {
      if (find("Dead_Reference") !== null) throw Error("S7 target was not despawned");
      const inactive = find("Deck_Inactive");
      const empty = find("No_Collider");
      const sensor = find("Deck_Sensor");
      if (!empty || !sensor) throw Error("S7 invalid-target fixtures missing");
      const rejected = [
        api.allowOneWayPassThrough(actor, this.removed, 0),
        api.allowOneWayPassThrough(actor, inactive ?? {lo: -1, hi: 0}, 0),
        api.allowOneWayPassThrough(actor, empty, 0),
        api.allowOneWayPassThrough(actor, sensor, 0),
        api.allowOneWayPassThrough(actor, deck, -1),
        api.allowOneWayPassThrough(actor, deck, NaN),
      ];
      if (rejected.some(result => result !== false)) throw Error("S7 accepted an invalid request");
      ctx.setText("S7 rejected " + rejected.length);
    }
    if (step === 151) {
      if (!api.allowOneWayPassThrough(actor, deck, 0)) throw Error("S5 zero-duration request rejected");
      if (!api.allowOneWayPassThrough(find("Actor_Tmp"), find("Deck_Tmp"), 0)) throw Error("S7 removal setup rejected");
      ctx.setText("S5/S7 pulse accepted");
    }
    if (step === 185) {
      ctx.setBodyVelocity2D(actor, [0, 9]);
      ctx.setText("S6 velocity 9");
    }
  },
};
