{
    onCanvasClick(ctx, phase) {
        this.clickCount = (this.clickCount ?? 0) + 1;
        const fixture = Math.floor(phase / 10);
        const step = phase % 10;
        const [p, r, t, f, s] = ["P", "R", "T", "F", "S"].map(name => ctx.findEntityByName(name));
        function equal(actual, expected, name) {
            if (actual !== expected) throw new Error(`CLF phase ${phase} ${name}: expected ${expected}, got ${actual}`);
        }
        function tuple(actual, expected, name) {
            if (!Array.isArray(actual) || !Object.isFrozen(actual) || actual.length !== expected.length ||
                !expected.every((value, i) => Math.abs(actual[i] - value) <= 0.0001)) {
                throw new Error(`CLF phase ${phase} ${name}: expected ${expected}, got ${JSON.stringify(actual)}`);
            }
        }
        function parent(target, expected, name) {
            const fromCtx = ctx.getCanvasLayoutRect(target);
            const fromMe = ME.getCanvasLayoutRect(target);
            if (!fromCtx || !Object.isFrozen(fromCtx) || !fromMe || !Object.isFrozen(fromMe) || fromMe === fromCtx) {
                throw new Error(`CLF phase ${phase} ${name}: expected independent frozen rectangles from both SDK entries`);
            }
            tuple(fromCtx.parent, expected, name);
            tuple(fromMe.parent, expected, name);
            return fromCtx;
        }
        function absent(target, name) {
            equal(ctx.getCanvasLayoutRect(target), null, name);
            equal(ME.getCanvasLayoutRect(target), null, name);
        }
        function layout(lines, otherLines = 1) {
            const height = 20 * lines;
            const row = 8 + Math.max(12, height);
            parent(p, [10, 220 - row - 34, 120, row + 34], "P parent");
            parent(r, [10, -row - 8, 100, row], "R parent");
            const text = parent(t, [20, -height - 4, 76, height], "T parent");
            tuple(text.local, [-19, -0.75 * height, 76, height], "T local");
            parent(f, [10, -row - 26, 100, 12], "F parent");
            sibling(otherLines);
            return text;
        }
        function sibling(lines) {
            parent(s, [200, 100 - 20 * lines, 60, 20 * lines], "S parent");
        }
        function screen(y, inside) {
            for (const host of [ME, ctx]) {
                tuple(host.screenPointToLocalPointInRectangle(t, [64, 62]), [5, y], "point");
                equal(host.rectangleContainsScreenPoint(t, [64, 62]), inside, "contains");
            }
        }
        function flush(host, state) {
            equal(host.forceUpdateCanvases(), state, "refresh");
        }
        const one = "A";
        const two = "A\nA";
        const three = "A\nA\nA";
        switch (fixture) {
            case 1:
                absent(t, "before first normal publication");
                flush(ctx, "fresh");
                layout(1);
                break;
            case 2:
            case 9:
                if (step === 0) {
                    ctx.setText(t, fixture === 9 ? "AA AA" : two);
                    layout(1);
                    screen(-25, false);
                    flush(ME, "fresh");
                    layout(2);
                    screen(-20, true);
                } else {
                    layout(2);
                    screen(-20, true);
                }
                break;
            case 3: {
                ctx.setText(t, two);
                flush(ME, "fresh");
                const previous = layout(2);
                flush(ctx, "unchanged");
                layout(2);
                ME.setText(t, three);
                layout(2);
                flush(ME, "fresh");
                layout(3);
                tuple(previous.parent, [20,-44,76,40], "returned rectangle after refresh");
                ctx.setText(t, one);
                ctx.setText(t, three);
                flush(ctx, "unchanged");
                layout(3);
                break;
            }
            case 4: {
                if (step === 0) {
                    this.stale = ctx.findEntityByName("stale");
                    break;
                }
                const invalid = [undefined, this.stale, ctx.entity, ctx.findEntityByName("disabled"), ctx.findEntityByName("orphan")];
                ctx.setText(t, two);
                invalid.forEach(target => absent(target, "invalid before refresh"));
                flush(ctx, "fresh");
                layout(2);
                invalid.forEach(target => absent(target, "invalid after refresh"));
                parent(ctx.findEntityByName("N"), [260,10,16,10], "new generation");
                break;
            }
            case 5: {
                let nested = 0;
                ctx.setText(t, three);
                globalThis.__meCanvasLayoutReplayProbe = () => {
                    delete globalThis.__meCanvasLayoutReplayProbe;
                    ++nested;
                    flush(ctx, "reentrant");
                    layout(1);
                };
                try {
                    flush(ctx, "fresh");
                } finally {
                    delete globalThis.__meCanvasLayoutReplayProbe;
                }
                equal(nested, 1, "nested refreshes during the outer solve");
                layout(3);
                flush(ME, "unchanged");
                layout(3);
                equal(this.clickCount, 1, "input-dispatched script callbacks");
                break;
            }
            case 6:
                if (step === 0 || step === 3) {
                    ctx.setText(t, two);
                    ctx.setText(s, three);
                    flush(ctx, "fresh");
                    layout(2, 3);
                    if (step === 3) throw new Error("CLF-06 intentional rollback");
                } else if (step === 1) {
                    layout(1);
                    flush(ctx, "fresh");
                    layout(2, 3);
                } else {
                    if (step === 2) layout(2, 3);
                    else layout(1);
                }
                break;
            case 7:
                if (step === 0) {
                    ctx.setText(t, two);
                    ctx.setText(s, three);
                    flush(ctx, "failed");
                    layout(1);
                    flush(ME, "fresh");
                    layout(2, 3);
                } else if (step === 1) {
                    flush(ctx, "unavailable");
                    absent(t, "invalid view A");
                    absent(s, "invalid view B");
                } else {
                    flush(ctx, "fresh");
                    layout(2, 3);
                }
                break;
            case 8:
                if (step === 0) {
                    ctx.setActive(p, false);
                    flush(ctx, "unchanged");
                    layout(1);
                } else {
                    flush(ctx, "fresh");
                    [p, r, t, f].forEach(target => absent(target, "disabled subtree"));
                    sibling(1);
                }
                break;
            default:
                throw new Error(`Unknown CLF phase ${phase}`);
        }
        ctx.setPosition(ctx.entity, [phase + 1, 0, 0]);
    },
}
