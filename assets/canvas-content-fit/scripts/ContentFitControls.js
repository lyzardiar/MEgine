const SHORT = "Short note";
const LONG = "Waterfront Moonflowers Riverbanks Windflowers";

export default {
  fields: {
    action: { type: "string" },
    story: { type: "entity" },
    item1: { type: "entity" },
    item2: { type: "entity" },
    item3: { type: "entity" },
  },

  onCanvasClick(ctx) {
    switch (this.action) {
      case "text":
        ctx.setText(this.story, ctx.getText(this.story) === SHORT ? LONG : SHORT);
        break;
      case "append":
        ctx.setActive(this.item3, !ctx.isActive(this.item3));
        break;
      case "partial":
        ctx.setActive(this.item2, false);
        break;
      case "under":
        ctx.setText(this.story, SHORT);
        ctx.setActive(this.item1, false);
        ctx.setActive(this.item2, false);
        break;
    }
  },
};
