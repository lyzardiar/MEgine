(native => {
    "use strict";
    // The public QuickJS interrupt hook injects an uncatchable exception on the first backedge.
    const abort = () => { for (;;) {} };
    return Object.freeze({
        control: native.control,
        bitmap: native.bitmap,
        enter: native.enter,
        leave: native.leave,
        site: native.site,
        caught: native.caught,
        eval,
        unavailable: () => { throw new TypeError("Original eval is unavailable"); },
        hit(token, site, read, hard) { if (native.hit(token, site, read, hard)) abort(); },
        exception(token, error, boundary) { if (native.exception(token, error, boundary)) abort(); },
        raise(token, read, value) {
            if (native.raise(token, read, value)) abort();
            return value;
        },
    });
})
