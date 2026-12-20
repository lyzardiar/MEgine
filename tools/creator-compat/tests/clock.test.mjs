import assert from "node:assert/strict";
import test from "node:test";
import { createClock } from "../runtime/clock.mjs";

test("bounded catch-up yields only at tick boundaries and leaves simulation time alone", () => {
  let wall = 5;
  const clock = createClock(assert.fail, () => wall);
  const work = [0, 1, 2, 3];
  const calls = [];
  clock.tick(0.125);
  const drain = () => clock.runSteps({ maxSteps: work.length, budgetMs: 6 }, i => {
    calls.push([i, work.shift(), clock.performance.now()]);
    wall += 3;
  });
  assert.equal(drain(), 2);
  assert.equal(drain(), 2);
  assert.equal(drain(), 0);
  assert.deepEqual(calls, [[0,0,125],[1,1,125],[0,2,125],[1,3,125]]);
});

test("fixed steps respect early exit, clock discontinuities, disposal, and invalid inputs", () => {
  let wall = 300;
  const clock = createClock(assert.fail, () => wall);
  const options = { maxSteps: 3, budgetMs: 6 };
  for (const maxSteps of [-1, 0.5, Infinity, 4097]) {
    assert.throws(() => clock.runSteps({ ...options, maxSteps }, assert.fail), RangeError);
  }
  for (const budgetMs of [0, -1, NaN, "8", 51]) {
    assert.throws(() => clock.runSteps({ ...options, budgetMs }, assert.fail), RangeError);
  }
  assert.throws(() => clock.runSteps(options, null), TypeError);
  assert.throws(() => clock.runSteps(options, () => clock.Promise.resolve(1)), TypeError);
  assert.equal(clock.runSteps(options, () => {}), 3);
  assert.equal(clock.runSteps(options, i => i < 1), 2);
  assert.equal(clock.runSteps(options, () => { wall -= 50; }), 1);
  assert.equal(clock.runSteps(options, () => { wall += 10; }), 1);
  assert.throws(() => clock.runSteps(options, () => { throw Error("tick failed"); }), /tick failed/);
  assert.equal(clock.runSteps(options, () => clock.dispose()), 1);
  assert.throws(() => clock.runSteps(options, assert.fail), /Disposed/);
});

function fixture() {
  const errors = [];
  return { clock: createClock((error) => errors.push(error)), errors };
}

test("the clock factory can be embedded without module dependencies", () => {
  const factory = new Function(`return (${createClock.toString()});`)();
  const clock = factory((error) => { throw error; });
  const values = [];
  clock.setTimeout(() => clock.Promise.resolve("ok").then((value) => values.push(value)), 100);
  clock.tick(0.1);
  assert.deepEqual(values, []);
  clock.flush();
  assert.deepEqual(values, ["ok"]);
});

test("Cocos component callbacks use seconds, owner, repeat and delay", () => {
  const { clock, errors } = fixture();
  const owner = {};
  const otherOwner = {};
  const calls = [];
  function callback(dt) {
    calls.push({ owner: this, dt });
  }

  clock.schedule(owner, callback, 2);
  clock.schedule(otherOwner, callback, 2);
  clock.tick(0.5);
  clock.tick(1.4);
  assert.deepEqual(calls, []);
  clock.tick(0.1);
  assert.deepEqual(calls.map((call) => call.owner), [owner, otherOwner]);
  assert.ok(calls.every((call) => Math.abs(call.dt - 2) < 1e-9));
  clock.unschedule(owner, callback);
  clock.tick(2);
  assert.deepEqual(calls.map((call) => call.owner), [owner, otherOwner, otherOwner]);
  clock.unscheduleAll(otherOwner);

  clock.schedule(owner, callback, 1, 2, 0.5);
  clock.tick(0.4);
  assert.equal(calls.length, 3);
  clock.tick(0.1);
  clock.tick(1);
  clock.tick(1);
  clock.tick(2);
  assert.equal(calls.length, 6);
  assert.deepEqual(calls.slice(3).map((call) => call.dt), [0.5, 1, 1]);
  assert.deepEqual(errors, []);
});

test("millisecond timers, insertion order, cancellation and next-frame scheduling", () => {
  const { clock, errors } = fixture();
  const calls = [];
  const cancelled = clock.setTimeout(() => calls.push("cancelled"), 500);
  clock.clearInterval(cancelled);
  const interval = clock.setInterval(() => calls.push("interval"), 500);
  let later;
  clock.setTimeout((arg) => {
    calls.push(arg);
    clock.clearTimeout(later);
    clock.setTimeout(() => calls.push("next frame"), 0);
  }, 500, "timeout");
  later = clock.setTimeout(() => calls.push("cancelled later"), 500);
  clock.tick(0.4);
  assert.deepEqual(calls, []);
  clock.tick(0.1);
  assert.deepEqual(calls, ["interval", "timeout"]);
  clock.flush();
  assert.deepEqual(calls, ["interval", "timeout"]);
  clock.clearTimeout(interval);
  clock.tick(0);
  assert.deepEqual(calls, ["interval", "timeout", "next frame"]);
  clock.tick(1);
  assert.deepEqual(calls, ["interval", "timeout", "next frame"]);
  assert.deepEqual(errors, []);
});

test("rescheduling an existing component callback updates the interval without duplication", () => {
  const { clock } = fixture();
  const owner = {};
  let calls = 0;
  const callback = () => calls++;
  clock.schedule(owner, callback, 2);
  clock.tick(0.75);
  clock.schedule(owner, callback, 1);
  clock.tick(0.25);
  assert.equal(calls, 1);
  clock.tick(1);
  assert.equal(calls, 2);
  clock.unscheduleAll(owner);

  clock.schedule(owner, callback, 1, 1, 0.5);
  clock.tick(0.25);
  clock.schedule(owner, callback, 2);
  clock.tick(0.25);
  assert.equal(calls, 3);
  clock.tick(1);
  assert.equal(calls, 3);
  clock.tick(1);
  assert.equal(calls, 4);
  clock.tick(2);
  assert.equal(calls, 4);
});

test("zero intervals and missed periods produce at most one callback per tick", () => {
  const { clock } = fixture();
  let intervals = 0;
  let everyFrame = 0;
  clock.setInterval(() => intervals++, 1000);
  clock.schedule({}, () => everyFrame++);
  clock.tick(10.25);
  assert.deepEqual([intervals, everyFrame], [1, 1]);
  clock.tick(0.74);
  assert.deepEqual([intervals, everyFrame], [1, 2]);
  clock.tick(0.01);
  assert.deepEqual([intervals, everyFrame], [2, 3]);
  clock.tick(0);
  assert.deepEqual([intervals, everyFrame], [2, 4]);
});

test("callback errors are reported and remaining timers still run", () => {
  const { clock, errors } = fixture();
  const failure = new Error("timer failure");
  let called = false;
  clock.setTimeout(() => { throw failure; });
  clock.setTimeout(() => { called = true; });
  clock.tick(0);
  assert.equal(called, true);
  assert.deepEqual(errors, [failure]);
});

test("TypeScript ES2016 __awaiter and Promise.all continue during flush", () => {
  const { clock, errors } = fixture();
  const { Promise } = clock;
  const trace = [];

  // This is the helper emitted by TypeScript for ES2016 async/await.
  function __awaiter(thisArg, args, P, generator) {
    function adopt(value) {
      return value instanceof P ? value : new P((resolve) => resolve(value));
    }
    return new (P || (P = Promise))((resolve, reject) => {
      function fulfilled(value) {
        try { step(generator.next(value)); } catch (error) { reject(error); }
      }
      function rejected(value) {
        try { step(generator.throw(value)); } catch (error) { reject(error); }
      }
      function step(result) {
        if (result.done) resolve(result.value);
        else adopt(result.value).then(fulfilled, rejected);
      }
      step((generator = generator.apply(thisArg, args || [])).next());
    });
  }

  function cardAnimation(name, timeout) {
    return __awaiter(this, void 0, void 0, function* () {
      yield new Promise((resolve) => clock.setTimeout(resolve, timeout));
      trace.push(name);
      return name;
    });
  }

  let resolveTween;
  const completion = __awaiter(this, void 0, void 0, function* () {
    const values = yield Promise.all([cardAnimation("first", 2000), cardAnimation("second", 1000)]);
    trace.push(values.join(", "));
    yield new Promise((resolve) => { resolveTween = resolve; });
    trace.push("tween continuation");
  });
  completion.then(() => trace.push("done"));

  clock.tick(1);
  assert.deepEqual(trace, []);
  clock.flush();
  assert.deepEqual(trace, ["second"]);
  clock.tick(1);
  trace.push("timing finished");
  clock.flush();
  assert.deepEqual(trace, ["second", "timing finished", "first", "first, second"]);
  resolveTween();
  trace.push("tween finished");
  assert.equal(trace.at(-1), "tween finished");
  clock.flush();
  assert.deepEqual(trace.slice(-3), ["tween finished", "tween continuation", "done"]);
  assert.deepEqual(errors, []);
});

test("thenables are assimilated once and reactions stay in FIFO order", () => {
  const { clock, errors } = fixture();
  const { Promise } = clock;
  const trace = [];
  const thenable = {
    then(resolve, reject) {
      trace.push("thenable");
      resolve(7);
      reject(new Error("ignored"));
      throw new Error("also ignored");
    },
  };
  Promise.resolve(thenable).then((value) => trace.push(value));
  Promise.resolve(1).then((value) => trace.push(value)).then(() => trace.push(2));
  Promise.all([]).then((value) => trace.push(value));
  assert.deepEqual(trace, []);
  clock.flush();
  assert.deepEqual(trace, ["thenable", 1, [], 7, 2]);
  assert.deepEqual(errors, []);
});

test("rejections propagate, finally waits, and only unhandled rejections are reported", () => {
  const { clock, errors } = fixture();
  const { Promise } = clock;
  const failure = new Error("failure");
  const unhandled = new Error("unhandled");
  const lateHandled = new Error("late handler");
  const trace = [];

  Promise.reject(failure).then().finally(
    () => new Promise((resolve) => clock.setTimeout(() => {
      trace.push("cleanup");
      resolve();
    }, 100)),
  ).catch((error) => trace.push(error));
  Promise.resolve("value").finally(() => "ignored").then((value) => trace.push(value));
  Promise.all([Promise.resolve(1), Promise.reject(failure)]).catch((error) => trace.push(error));
  const pendingHandler = Promise.reject(lateHandled);
  Promise.resolve().then(() => pendingHandler.catch(() => trace.push("handled")));
  Promise.reject(unhandled);
  clock.flush();
  assert.ok(trace.includes("value"));
  assert.ok(trace.includes(failure));
  assert.ok(trace.includes("handled"));
  assert.ok(!trace.includes("cleanup"));
  assert.deepEqual(errors, [unhandled]);

  clock.tick(0.1);
  clock.flush();
  assert.deepEqual(trace.slice(-2), ["cleanup", failure]);
  assert.deepEqual(errors, [unhandled]);
});

test("promise cycles and throwing then getters reject", () => {
  const { clock, errors } = fixture();
  const { Promise } = clock;
  const failures = [];
  let resolve;
  const cycle = new Promise((settle) => { resolve = settle; });
  cycle.catch((error) => failures.push(error));
  resolve(cycle);

  const getterError = new Error("getter failed");
  Promise.resolve({
    get then() { throw getterError; },
  }).catch((error) => failures.push(error));
  clock.flush();
  assert.equal(failures.length, 2);
  assert.ok(failures[0] instanceof TypeError);
  assert.equal(failures[1], getterError);
  assert.deepEqual(errors, []);
});

test("runaway promise jobs stop at a bounded limit and later flushes remain usable", () => {
  const { clock, errors } = fixture();
  const { Promise } = clock;
  let count = 0;
  function loop() {
    count++;
    Promise.resolve().then(loop);
  }
  Promise.resolve().then(loop);
  clock.flush();
  assert.ok(count > 0 && count <= 10000);
  assert.equal(errors.length, 1);
  assert.match(errors[0].message, /job limit/);
  let value;
  Promise.resolve("ok").then((result) => { value = result; });
  clock.flush();
  assert.equal(value, "ok");
  assert.equal(errors.length, 1);
});

test("disposal cancels timers, queued reactions and pending promises from the old clock", () => {
  const { clock, errors } = fixture();
  const { Promise } = clock;
  const calls = [];
  let resolve;
  clock.setTimeout(() => calls.push("timer"), 100);
  new Promise((settle) => { resolve = settle; }).then(() => calls.push("pending"));
  const alreadySettled = Promise.resolve();
  alreadySettled.then(() => clock.dispose());
  alreadySettled.then(() => calls.push("queued"));
  clock.flush();
  resolve();
  alreadySettled.then(() => calls.push("old settled"));
  Promise.reject("old error");
  clock.tick(1);
  clock.flush();
  assert.deepEqual(calls, []);
  assert.deepEqual(errors, []);
  assert.equal(clock.setTimeout(() => calls.push("new timer")), 0);
});

test("performance.now follows only simulation time, including scaled steps", () => {
  const { clock } = fixture();
  const values = [];
  clock.setTimeout(() => values.push(clock.performance.now()), 100);
  clock.tick(0.05);
  for (const step of [0, -1, NaN, Infinity]) clock.tick(step);
  assert.equal(clock.performance.now(), 50);
  clock.tick(0.075);
  assert.deepEqual(values, [125]);
  assert.equal(fixture().clock.performance.now(), 0);
  clock.dispose();
  clock.tick(3);
  assert.equal(clock.performance.now(), 125);
});

test("limited frame jobs keep FIFO order and share the frame Promise clock", () => {
  const { clock, errors } = fixture();
  const started = [], completed = [];
  let free = 0;
  const queue = clock.frameQueue({ capacity: 4, perFrame: count => Math.min(free, count) });
  for (let i = 0; i < 4; ++i) {
    queue.enqueue(() => {
      started.push(i);
      if (i === 1) throw new Error("failed");
      return i === 2 ? clock.Promise.resolve(i) : i;
    }).then(value => completed.push(value), error => completed.push(error.message));
  }
  queue.enqueue(() => assert.fail()).catch(error => completed.push(error.message));
  clock.startQueued();
  clock.flush();
  assert.equal(queue.pending, 4);
  assert.deepEqual(completed, ["Frame queue full"]);
  free = 2;
  clock.startQueued();
  assert.equal(queue.pending, 2);
  assert.deepEqual(started, [0, 1]);
  clock.flush();
  clock.tick(.5);
  clock.flush();
  assert.deepEqual(completed, ["Frame queue full", 0, "failed"]);
  clock.startQueued();
  clock.flush();
  assert.deepEqual(started, [0, 1, 2, 3]);
  assert.deepEqual(completed, ["Frame queue full", 0, "failed", 3, 2]);
  assert.deepEqual(errors, []);
});

test("new work never steals a second frame in a callback or another queue", () => {
  const { clock } = fixture();
  const a = clock.frameQueue({ capacity: 3, perFrame: 3 });
  const b = clock.frameQueue({ capacity: 3, perFrame: 3 });
  const values = [];
  a.enqueue(() => {
    values.push(1);
    a.enqueue(() => values.push(3));
    b.enqueue(() => values.push(4));
    clock.startQueued();
  });
  b.enqueue(() => values.push(2));
  clock.startQueued();
  assert.deepEqual(values, [1, 2]);
  clock.startQueued();
  assert.deepEqual(values, [1, 2, 3, 4]);
  a.enqueue(() => clock.dispose());
  a.enqueue(() => values.push(5));
  b.enqueue(() => values.push(6));
  clock.startQueued();
  assert.deepEqual(values, [1, 2, 3, 4]);
  assert.equal(b.pending, 0);
  assert.throws(() => a.enqueue(() => {}), /Disposed/);
  assert.throws(() => clock.frameQueue({ capacity: 1, perFrame: 1 }), /Disposed/);
});

test("frame queues reject invalid bounds before starting any work", () => {
  const { clock } = fixture();
  for (const [capacity, perFrame] of [[0, 1], [4097, 1], [2, 0], [3, 4], [3, NaN], [3, 2.1]]) {
    assert.throws(() => clock.frameQueue({ capacity, perFrame }), RangeError);
  }
  const q = clock.frameQueue({ capacity: 1, perFrame: () => Infinity });
  assert.throws(() => q.enqueue(5), TypeError);
  q.enqueue(() => assert.fail());
  assert.throws(() => clock.startQueued(), /Invalid frame queue budget/);
  assert.equal(q.pending, 1);
  clock.dispose();
  assert.equal(q.pending, 0);
});
