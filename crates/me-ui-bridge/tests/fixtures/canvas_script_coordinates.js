{
    onCanvasClick(ctx, phase) {
        const tier = Math.floor(phase / 100);
        const step = phase % 100;
        const samples = [
            [[184.546875,434.921875], [229.078125,434.921875], [-6.859375,417.34375], [159.546875,283.671875], [204.078125,283.671875], [399.657894737,274.934210526], [500.136363636,287.045454545], [250.483980419,317.477791309], [277.000484714,285.437015286]],
            [[292.65625,541.90625], [346.09375,541.90625], [62.96875,520.8125], [78.65625,344.40625], [132.09375,344.40625], [390.210526316,314.578947368], [524.181818182,330.727272727], [371.780776503,400.973349571], [403.600581656,362.524418344]],
        ][tier];
        const center = [[374,270], [356,308]][tier];
        const [overlay, camera, world, nested, clipped, zero] =
            ["overlay", "camera", "world", "nested", "clipped", "zero"].map(name => ctx.findEntityByName(name));
        function check(id, target, point, expected, inside = false) {
            const call = host => [host.screenPointToLocalPointInRectangle(target, point), host.rectangleContainsScreenPoint(target, point)];
            const [globalPoint, globalInside] = call(ME);
            const [local, localInside] = call(ctx);
            const coords = actual => expected === null ? actual === null :
                Array.isArray(actual) && Object.isFrozen(actual) && actual.length === 2 &&
                actual.every((coordinate, i) => Math.abs(coordinate - expected[i]) <= 0.0002);
            if (!coords(local) || !coords(globalPoint) || localInside !== inside || globalInside !== inside ||
                (expected !== null && local === globalPoint)) {
                throw new Error(`${id} phase ${phase}: ${JSON.stringify([local, localInside, globalPoint, globalInside])}`);
            }
        }
        // The Rust harness checks that this staged write commits even after invalid queries.
        ctx.setPosition(ctx.entity, [phase + 1, 0, 0]);
        switch (step) {
            case 0: check("CSC-15", overlay, samples[0], null); break;
            case 1:
                this.stale = ctx.findEntityByName("stale");
                check("CSC-11 original", this.stale, samples[0], [2.5,-3.25], true);
                check("CSC-01/15", overlay, samples[0], [2.5,-3.25], true);
                check("CSC-02", overlay, samples[1], [31,-3.25]);
                check("CSC-03", overlay, samples[2], [-120,8]);
                check("CSC-06", world, samples[5], [5,2.5], true);
                check("CSC-07", world, samples[6], [45,0]);
                check("CSC-08", nested, samples[7], [4.5,-2.5], true);
                check("CSC-09", nested, samples[8], [31,0]);
                if (tier === 0) {
                    check("CSC-10 left", overlay, [165.015625,429.84375], [-10,0], true);
                    check("CSC-10 right", overlay, [227.515625,429.84375], [30,0]);
                    check("CSC-10 top", overlay, [180.640625,422.03125], [0,5], true);
                    check("CSC-10 bottom", overlay, [180.640625,453.28125], [0,-15]);
                }
                break;
            case 2: check("CSC-01 pixel_perfect off", overlay, samples[0], [2.5,-3.25], true); break;
            case 3: {
                check("CSC-11 replacement", ctx.findEntityByName("replacement"), samples[0], [2.5,-3.25], true);
                check("CSC-11 stale", this.stale, samples[0], null);
                for (const target of [null, undefined, 42, {}, { lo: "1", hi: 0 }, ctx.entity, ctx.findEntityByName("orphan")]) {
                    check("CSC-11 target", target, samples[0], null);
                }
                for (const point of [undefined, null, [1], [1,2,3], [,2], [1,"2"], [NaN,1], [Infinity,0], [1e300,1], {0:1,1:2,length:2}]) {
                    check("CSC-11 point", overlay, point, null);
                }
                check("CSC-11 throwing handle", { get lo() { throw new Error("bad handle"); } }, samples[0], null);
                const throwingPoint = [1,2];
                Object.defineProperty(throwingPoint, 0, { get() { throw new Error("bad coordinate"); } });
                check("CSC-11 throwing coordinate", overlay, throwingPoint, null);
                if (ctx.screenPointToLocalPointInRectangle() !== null || ME.rectangleContainsScreenPoint() !== false) {
                    throw new Error("CSC-11 omitted argument");
                }
                break;
            }
            case 4:
            case 6:
            case 7:
            case 9:
            case 21:
                check("CSC-11 Camera failure", camera, samples[3], null);
                check("CSC-11 World failure", world, samples[5], null);
                break;
            case 5:
                check("CSC-11 Camera unassigned", camera, samples[3], null);
                check("CSC-11 World fallback", world, samples[5], [5,2.5], true);
                break;
            case 8: check("CSC-11 invalid viewport", overlay, samples[0], null); break;
            case 10:
            case 11: check("CSC-12 parallel", world, center, null); break;
            case 12: check("CSC-12 forward", world, center, [0,0], true); break;
            case 13: check("CSC-13 before near", world, center, null); break;
            case 14:
            case 15: check("CSC-13 near or beyond far", world, center, [0,0], true); break;
            case 16:
                check("CSC-14 masked without Graphic", clipped, samples[0], [2.5,-3.25], true);
                check("CSC-14 zero width", zero, samples[0], [2.5,-3.25]);
                break;
            case 17:
                check("CSC-15 before staged write", world, center, [0,0], true);
                ctx.setPosition(world, [0.5, 0, -4]);
                check("CSC-15 after staged write", world, center, [0,0], true);
                break;
            case 18: check("CSC-15 before next publication", world, center, [0,0], true); break;
            case 19: check("CSC-15 after publication", world, center, [-10,0], true); break;
            case 20:
                check("CSC-04", camera, samples[3], [2.5,-3.25], true);
                check("CSC-05", camera, samples[4], [31,-3.25]);
                break;
            default: throw new Error(`Unexpected replay phase ${phase}`);
        }
    }
}
