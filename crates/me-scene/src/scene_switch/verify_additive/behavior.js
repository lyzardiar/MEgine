export default {
    onAwake(ctx) {
        this.name = ["Outpost", "Additive", "Sanctum"].find(name => {
            const entity = ctx.findEntityByName(name);
            return entity?.lo === ctx.entity.lo && entity?.hi === ctx.entity.hi;
        });
        this.clicks = 0;
        ctx.log.info("additive-probe:awake:" + this.name);
    },
    onEnable(ctx) { ctx.log.info("additive-probe:enable:" + this.name); },
    onStart(ctx) { ctx.log.info("additive-probe:start:" + this.name); },
    onUpdate(ctx) {
        if (!this.ticked) {
            this.ticked = true;
            ctx.log.info("additive-probe:firstTick:" + this.name);
        }
    },
    onCanvasClick(ctx) {
        ctx.setPosition([++this.clicks, 0, 0]);
        ctx.log.info("additive-probe:count:" + this.name + ":" + this.clicks);
    },
    onDisable(ctx) { ctx.log.info("additive-probe:disable:" + this.name); },
    onDestroy(ctx) {
        ctx.log.info("additive-probe:destroy:" + this.name);
        if (this.name === "Additive") {
            const results = [ctx.scene.load("Sanctum"), ctx.scene.loadAdditive("Additive"), ctx.scene.unloadAdditive()];
            ctx.log.info("additive-probe:reentry:" + results.join(","));
        }
    },
};
