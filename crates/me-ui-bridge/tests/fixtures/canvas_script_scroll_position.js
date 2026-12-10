({
    onCanvasClick(ctx, phase) {
        const target = ctx.findEntityByName("Scroll");
        const get = (entity = target) => ctx.getScrollRectNormalizedPosition(entity);
        const read = (x, y, value = get()) => {
            if (!value || Math.abs(value[0] - x) > 1e-6 || Math.abs(value[1] - y) > 1e-6) {
                throw Error(`CSPOS phase ${phase}: expected ${x},${y}, got ${value}`);
            }
        };
        const put = (x, y, entity = target) => {
            if (!ME.setScrollRectNormalizedPosition(entity, x, y)) throw Error("CSPOS write rejected");
        };
        const invalid = (entity) => {
            if (ctx.getScrollRectNormalizedPosition(entity) !== null || ctx.setScrollRectNormalizedPosition(entity, 0.5, 0.5)) throw Error("CSPOS invalid target accepted");
        };
        const refresh = () => {
            const state = ctx.forceUpdateCanvases();
            if (state !== "fresh" && state !== "unchanged") throw Error("CSPOS refresh: " + state);
        };
        switch (phase) {
            case 1: read(0, 1); put(0.25, 0.25); break;
            case 2: read(0.25, 0.25, ME.getScrollRectNormalizedPosition(target)); put(1, 0); break;
            case 3:
                put(0.25, 0.25);
                read(0, 1);
                refresh();
                read(0, 1);
                put(0.75, 0.5);
                break;
            case 4: read(0, 1); refresh(); read(0.75, 0.5); break;
            case 5: read(0.75, 0.5); break;
            case 6: put(0.25, 0.25); throw Error("CSPOS intentional rollback");
            case 7: refresh(); read(0, 1); break;
            case 8: put(1, 0); break;
            case 9: read(0, 1); break;
            case 10:
                for (const entity of [null, {}, ctx.entity, this.stale, this.foreign,
                    ctx.findEntityByName("Closed"), ctx.findEntityByName("Missing"), ctx.findEntityByName("Cross")]) invalid(entity);
                if (ctx.getScrollRectNormalizedPosition() !== null || ctx.setScrollRectNormalizedPosition()) throw Error("CSPOS implicit target");
                for (const pair of [[NaN, 0], [0, Infinity], ["0", 0], [0]]) {
                    if (ctx.setScrollRectNormalizedPosition(target, ...pair)) throw Error("CSPOS bad parameter accepted");
                }
                this.stale = ctx.findEntityByName("Stale");
                break;
            case 11:
                ctx.setActive(ctx.findEntityByName("ScrollContent"), false);
                put(0.25, 0.25);
                put(0.75, 0.5, ctx.findEntityByName("Second"));
                break;
            case 12: put(-Number.MAX_VALUE, Number.MAX_VALUE); break;
            case 13: put(Number.MAX_VALUE, -Number.MAX_VALUE); break;
            case 14: read(0.15, 1); put(0.9, 0.5); break;
            case 15: read(0.15, 0.5); put(1, 0); break;
            case 16: put(0.25, 0.25); put(0.25, 0.25); put(0.25, 0.25); break;
            case 17: put(0.25, 0.25); put(0, 1); break;
            case 18: read(0.25, 0.5); break;
            case 19: put(-0.25, 1.25); put(0.9, Number.MAX_VALUE); break;
            case 20: read(-0.25, 1.25); break;
            case 21: read(0.25, 0.25); break;
            case 22: read(0.125, 0.625); break;
            case 23: read(1, 0); break;
            case 24:
                ctx.setText(ctx.findEntityByName("ScrollContent"), "Tall");
                if (!ctx.setScrollRectNormalizedPosition(target, 0.5, 0.25)) throw Error("CSPOS ordered write rejected");
                refresh();
                read(0, 1);
                break;
            case 25: {
                const foreign = globalThis.csposForeign ?? Object.defineProperty({lo: target.lo, hi: target.hi}, "__meWorld", {
                    value: String(Number(target.__meWorld) + 1),
                });
                invalid(foreign);
                delete globalThis.csposForeign;
                break;
            }
            case 26: globalThis.csposForeign = target; break;
            default: throw Error("Unknown CSPOS replay phase");
        }
        ctx.setPosition(ctx.entity, [phase + 1, 0, 0]);
    },
})
