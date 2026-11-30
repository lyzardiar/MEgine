export default {
  fields: {
    fault: { type: "bool" },
  },
  onUpdate(ctx) {
    if (this.ran) return;
    this.ran = true;
    if (this.fault) {
      ctx.setSortingGroupEnabled(false);
      throw new Error("SortingGroupFaultRollback");
    }
    ctx.setSortingGroupOrder(5);
  },
};
