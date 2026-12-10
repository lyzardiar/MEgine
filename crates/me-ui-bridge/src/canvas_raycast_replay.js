{
    onCanvasClick(ctx, phase) {
        const point = [84, 90];
        const find = name => ctx.findEntityByName(name);
        const handle = (actual, expected) => actual && expected &&
            actual.lo === expected.lo && actual.hi === expected.hi && Object.isFrozen(actual);
        const check = (expected, ...input) => {
            const local = ctx.raycastCanvasAll(...input);
            const global = ME.raycastCanvasAll(...input);
            for (const hits of [local, global]) {
                if (!Object.isFrozen(hits) || hits.length !== expected.length ||
                    hits.some((hit, i) => !Object.isFrozen(hit) ||
                        !handle(hit.entity, expected[i][0]) || !handle(hit.canvas, expected[i][1]) ||
                        hit.interactable !== expected[i][2])) {
                    throw new Error("CRA phase " + phase + ": " + JSON.stringify(hits));
                }
            }
            if (local === global || local.some((hit, i) => hit === global[i] || hit.entity === global[i].entity || hit.canvas === global[i].canvas)) {
                throw new Error("CRA phase " + phase + ": shared return values");
            }
            return local;
        };
        const hits = (names, roots = [], interactive = []) =>
            names.map((name, i) => [find(name), find(roots[i] || "R0"), interactive.includes(name)]);

        // Invalid queries must allow this staged write to commit.
        ctx.setPosition(ctx.entity, [phase + 1, 0, 0]);
        switch (phase) {
            case 1: check(hits(["H", "M", "L"], ["R1", "R1"]), point); break;
            case 2: check(hits(["B", "C", "A", "L"], ["R1", "R1", "R1"]), point); break;
            case 3:
                check(hits(["H", "M", "L"]), [79, 90]);
                check(hits(["M", "L"]), point);
                check(hits(["L"]), [110, 90]);
                break;
            case 4: check(hits(["B", "L"], [], ["L"]), point); break;
            case 51: check(hits(["A"]), point); break;
            case 50: case 52: case 53: case 54: case 55: check([], point); break;
            case 6: {
                check([]);
                for (const input of [[170,90], [344,90], [164,90], [84], [84,90,0], ["84",90],
                    [NaN,90], [Infinity,90], [1e100,90], [84,,], {0:84,1:90,length:2},
                    Object.defineProperty([84,90], 0, {get() { throw new Error("invalid point"); }})]) {
                    check([], input);
                }
                check(hits(["A"]), [64,90]);
                break;
            }
            case 70: {
                const expected = hits(["L"]);
                const text = find("T");
                check(expected, point);
                ctx.setText(text, "one\ntwo");
                check(expected, point);
                if (ctx.forceUpdateCanvases() !== "fresh" || ctx.getCanvasLayoutRect(text).local[3] !== 24) {
                    throw new Error("CRA-07 temporary geometry");
                }
                check(expected, point);
                break;
            }
            case 71: check(hits(["L"]), point); break;
            case 72: check(hits(["T", "L"]), point); break;
            case 8:
                check(hits(["L"]), point);
                check(hits(["A", "L"]), [144,90]);
                break;
            case 9: check(hits(["O", "W1", "S0", "W4", "W8"], ["R0", "R1", "S", "R4", "R8"]), [184,140]); break;
            case 100: {
                const expected = hits(["A", "L"]);
                this.old = expected[0];
                const first = check(expected, point);
                if (Reflect.set(first[0].entity, "lo", 0) || Reflect.set(first[0], "interactable", true) || Reflect.set(first, 0, null)) {
                    throw new Error("CRA-10 mutable output");
                }
                check(expected, point);
                break;
            }
            case 101: check([this.old, ...hits(["L"])], point); break;
            case 102: check(hits(["B", "L"]), point); break;
            default: throw new Error("unknown CRA phase " + phase);
        }
    }
}
