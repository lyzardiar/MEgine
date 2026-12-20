// The factory is embedded verbatim in the QuickJS compatibility runtime.
// Keep every dependency inside its body so the embedded version is identical.
export function createClock(reportError, readWallMs = () => Date.now()) {
  const epsilon = 1e-9;
  const maxPromiseJobsPerFlush = 10000;
  const timers = new Map();
  const jobs = [];
  const unhandled = new Set();
  let nextId = 1;
  let elapsedSeconds = 0;
  // A component's monotonic time follows Play. No wall clock can advance it
  // while paused, between callbacks, or after the instance was destroyed.
  const performance = Object.freeze({ now: () => elapsedSeconds * 1000 });
  let disposed = false;
  let ticking = false;
  let flushing = false;

  function seconds(value) {
    const number = Number(value);
    return Number.isFinite(number) && number > 0 ? number : 0;
  }

  function addTimer(kind, owner, callback, interval, delay, count, args, waitingDelay = false) {
    if (typeof callback !== "function") {
      throw new TypeError("Timer callback must be a function");
    }
    if (disposed) return 0;

    const id = nextId++;
    timers.set(id, {
      id, kind, owner, callback, interval, remaining: delay, count, args, waitingDelay,
      elapsed: 0,
    });
    return id;
  }

  function setTimeout(callback, milliseconds = 0, ...args) {
    return addTimer("timer", undefined, callback, 0, seconds(milliseconds) / 1000, 1, args);
  }

  function setInterval(callback, milliseconds = 0, ...args) {
    const interval = seconds(milliseconds) / 1000;
    return addTimer("timer", undefined, callback, interval, interval, Infinity, args);
  }

  function clearTimeout(id) {
    if (timers.get(id)?.kind === "timer") timers.delete(id);
  }

  const clearInterval = clearTimeout;

  function schedule(owner, callback, interval = 0, repeat = Infinity, delay = 0) {
    const intervalSeconds = seconds(interval);
    for (const timer of timers.values()) {
      if (timer.kind === "schedule" && timer.owner === owner && timer.callback === callback) {
        // Cocos updates the interval for an already scheduled callback.
        if (!timer.waitingDelay) timer.remaining += intervalSeconds - timer.interval;
        timer.interval = intervalSeconds;
        return timer.id;
      }
    }
    const repeatCount = repeat === Infinity ? Infinity : Math.floor(seconds(repeat));
    const initialDelay = seconds(delay);
    return addTimer(
      "schedule", owner, callback, intervalSeconds, initialDelay || intervalSeconds,
      repeatCount + 1, [], initialDelay > 0,
    );
  }

  function unschedule(owner, callback) {
    for (const timer of timers.values()) {
      if (timer.kind === "schedule" && timer.owner === owner && timer.callback === callback) {
        timers.delete(timer.id);
      }
    }
  }

  function unscheduleAll(owner) {
    for (const timer of timers.values()) {
      if (timer.kind === "schedule" && timer.owner === owner) timers.delete(timer.id);
    }
  }

  function tick(dt) {
    if (disposed || ticking || flushing) return;
    ticking = true;
    try {
      const delta = seconds(dt);
      elapsedSeconds += delta;
      // A snapshot prevents new timers created inside callbacks from firing
      // during this tick. The Map still provides live cancellation.
      for (const timer of Array.from(timers.values())) {
        if (!timers.has(timer.id)) continue;
        timer.elapsed += delta;
        timer.remaining -= delta;
        if (timer.remaining > epsilon) continue;

        const elapsed = timer.elapsed;
        timer.elapsed = 0;
        timer.waitingDelay = false;
        timer.count -= 1;
        if (timer.count <= 0) {
          timers.delete(timer.id);
        } else if (timer.interval > 0) {
          // Keep the interval phase across frames, coalescing missed periods
          // so a long frame cannot cause a burst of repeated callbacks.
          const overdue = Math.max(0, -timer.remaining);
          const nextPeriod = timer.interval - overdue % timer.interval;
          timer.remaining = nextPeriod > epsilon ? nextPeriod : timer.interval;
        } else {
          timer.remaining = 0;
        }

        try {
          if (timer.kind === "schedule") {
            timer.callback.call(timer.owner, elapsed);
          } else {
            timer.callback.apply(undefined, timer.args);
          }
        } catch (error) {
          reportError(error);
        }
      }
    } finally {
      ticking = false;
    }
  }

  function enqueue(job) {
    if (!disposed) jobs.push(job);
  }

  function settle(promise, state, value) {
    if (disposed || promise.state !== "pending") return;
    promise.state = state;
    promise.value = value;
    if (state === "rejected" && !promise.handled) unhandled.add(promise);
    for (const reaction of promise.reactions) enqueueReaction(promise, reaction);
    promise.reactions = [];
  }

  function resolvePromise(promise, value) {
    if (disposed || promise.state !== "pending") return;
    if (value === promise) {
      settle(promise, "rejected", new TypeError("A promise cannot resolve to itself"));
      return;
    }

    if (value !== null && (typeof value === "object" || typeof value === "function")) {
      let then;
      try {
        then = value.then;
      } catch (error) {
        settle(promise, "rejected", error);
        return;
      }
      if (typeof then === "function") {
        enqueue(() => {
          let called = false;
          try {
            then.call(value, (result) => {
              if (called) return;
              called = true;
              resolvePromise(promise, result);
            }, (error) => {
              if (called) return;
              called = true;
              settle(promise, "rejected", error);
            });
          } catch (error) {
            if (!called) {
              called = true;
              settle(promise, "rejected", error);
            }
          }
        });
        return;
      }
    }
    settle(promise, "fulfilled", value);
  }

  function enqueueReaction(promise, reaction) {
    enqueue(() => {
      const rejected = promise.state === "rejected";
      const callback = rejected ? reaction.onRejected : reaction.onFulfilled;
      if (typeof callback !== "function") {
        if (rejected) reaction.reject(promise.value);
        else reaction.resolve(promise.value);
        return;
      }
      try {
        reaction.resolve(callback(promise.value));
      } catch (error) {
        reaction.reject(error);
      }
    });
  }

  class FramePromise {
    constructor(executor) {
      if (typeof executor !== "function") throw new TypeError("Promise executor must be a function");
      this.state = "pending";
      this.value = undefined;
      this.reactions = [];
      this.handled = false;
      if (disposed) return;

      let called = false;
      const resolve = (value) => {
        if (called) return;
        called = true;
        resolvePromise(this, value);
      };
      const reject = (error) => {
        if (called) return;
        called = true;
        settle(this, "rejected", error);
      };
      try {
        executor(resolve, reject);
      } catch (error) {
        reject(error);
      }
    }

    then(onFulfilled, onRejected) {
      return new FramePromise((resolve, reject) => {
        this.handled = true;
        unhandled.delete(this);
        const reaction = { onFulfilled, onRejected, resolve, reject };
        if (this.state === "pending") this.reactions.push(reaction);
        else enqueueReaction(this, reaction);
      });
    }

    catch(onRejected) {
      return this.then(undefined, onRejected);
    }

    finally(callback) {
      if (typeof callback !== "function") return this.then();
      return this.then(
        (value) => FramePromise.resolve(callback()).then(() => value),
        (error) => FramePromise.resolve(callback()).then(() => { throw error; }),
      );
    }

    static resolve(value) {
      if (value instanceof FramePromise) return value;
      return new FramePromise((resolve) => resolve(value));
    }

    static reject(error) {
      return new FramePromise((_, reject) => reject(error));
    }

    static all(iterable) {
      return new FramePromise((resolve, reject) => {
        const values = [];
        let remaining = 1;
        for (const value of iterable) {
          const index = values.length;
          values.push(undefined);
          remaining++;
          FramePromise.resolve(value).then((result) => {
            values[index] = result;
            remaining--;
            if (remaining === 0) resolve(values);
          }, reject);
        }
        remaining--;
        if (remaining === 0) resolve(values);
      });
    }

    static race(iterable) {
      return new FramePromise((resolve, reject) => {
        for (const value of iterable) FramePromise.resolve(value).then(resolve, reject);
      });
    }
  }

  // Callers own the simulation credit. Only yield between whole ticks, so
  // a slow host can spread catch-up over multiple updates without shortening
  // a logical step or advancing timers. At least one requested step runs.
  function runSteps({ maxSteps, budgetMs } = {}, advance) {
    if (disposed) throw new Error("Disposed frame clock");
    if (!Number.isInteger(maxSteps) || maxSteps < 0 || maxSteps > 4096 ||
        !Number.isFinite(budgetMs) || budgetMs <= 0 || budgetMs > 50) {
      throw new RangeError("Invalid fixed-step budget");
    }
    if (typeof advance !== "function") throw new TypeError("Expected a synchronous step");
    if (!maxSteps) return 0;
    const start = readWallMs();
    let taken = 0;
    while (taken < maxSteps && !disposed) {
      if (taken) {
        const elapsed = readWallMs() - start;
        // A clock reset should defer work, not extend the time slice.
        if (!(elapsed >= 0 && elapsed < budgetMs)) break;
      }
      const result = advance(taken++);
      if (result === false) break;
      if (typeof result?.then === "function") throw new TypeError("Expected a synchronous step");
    }
    return taken;
  }

  // Budget starts, not completions. A job may return a frame Promise or an
  // immediate value. Timer and Promise flushes must never grant extra starts.
  const readyQueues = new Set();
  let starting = false;
  function frameQueue({ capacity, perFrame } = {}) {
    if (disposed) throw new Error("Disposed frame clock");
    if (!Number.isInteger(capacity) || capacity < 1 || capacity > 4096 ||
        (typeof perFrame !== "function" &&
          (!Number.isInteger(perFrame) || perFrame < 1 || perFrame > capacity))) {
      throw new RangeError("Expected a bounded queue capacity and perFrame limit");
    }
    const queue = { tasks: [], perFrame };
    return Object.freeze({
      get pending() { return queue.tasks.length; },
      enqueue(start) {
        if (disposed) throw new Error("Disposed frame clock");
        if (typeof start !== "function") throw new TypeError("Expected a frame job");
        if (queue.tasks.length >= capacity) return FramePromise.reject(new RangeError("Frame queue full"));
        return new FramePromise((resolve, reject) => {
          queue.tasks.push({ start, resolve, reject });
          readyQueues.add(queue);
        });
      },
    });
  }

  function startQueued() {
    if (disposed || starting || !readyQueues.size) return;
    starting = true;
    try {
      // Take all lengths before dispatch: jobs enqueued by another queue
      // also wait until the next update, regardless of registration order.
      const ready = Array.from(readyQueues, queue => [queue, queue.tasks.length]);
      for (const [queue, count] of ready) {
        if (disposed) return;
        const { tasks, perFrame } = queue;
        const limit = typeof perFrame === "function" ? perFrame(count) : perFrame;
        if (!Number.isInteger(limit) || limit < 0 || limit > 4096) {
          throw new RangeError("Invalid frame queue budget");
        }
        const batch = tasks.splice(0, Math.min(limit, count));
        for (const { start, resolve, reject } of batch) {
          if (disposed) return;
          try { resolve(start()); }
          catch (error) { reject(error); }
        }
        if (!tasks.length) readyQueues.delete(queue);
      }
    } finally {
      starting = false;
    }
  }

  function flush() {
    if (disposed || flushing || ticking) return;
    flushing = true;
    try {
      let index = 0;
      while (!disposed && index < jobs.length && index < maxPromiseJobsPerFlush) {
        const job = jobs[index];
        jobs[index++] = null;
        try {
          job();
        } catch (error) {
          reportError(error);
        }
      }
      const runaway = index < jobs.length;
      jobs.length = 0;
      if (runaway) reportError(new Error("Creator compatibility Promise job limit exceeded"));

      // Report after the queue drains so a handler attached by a later
      // reaction in this frame counts as handled.
      for (const promise of Array.from(unhandled)) {
        if (disposed) break;
        if (unhandled.delete(promise)) reportError(promise.value);
      }
    } finally {
      flushing = false;
    }
  }

  function dispose() {
    disposed = true;
    timers.clear();
    for (const queue of readyQueues) queue.tasks.length = 0;
    readyQueues.clear();
    jobs.length = 0;
    unhandled.clear();
  }

  return {
    performance, Promise: FramePromise,
    setTimeout, clearTimeout, setInterval, clearInterval,
    schedule, unschedule, unscheduleAll,
    tick, flush, dispose, frameQueue, startQueued, runSteps,
  };
}
