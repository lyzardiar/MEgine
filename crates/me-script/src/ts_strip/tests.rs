use super::strip;
use rquickjs::{Context, Function, Module, Promise, Runtime};

#[test]
fn typescript_not_and_non_null_assertions_execute_in_context() {
    let source = r#"
        const locked: boolean = false;
        function canOpen(): boolean { return !locked; }
        function hasKey(value: unknown): boolean { return !!value; }
        function* gates() { yield !locked; }
        function itemId(config?: { return?: { id: number } }): number | undefined {
            return config?.return!!.id;
        }
        class Inventory {
            #await: { available: boolean } | undefined = { available: true };
            ready(): boolean { return this.#await!.available; }
        }
        export default !locked;
        export async function verify() {
            let thrown: unknown;
            try { throw !locked; } catch (error) { thrown = error; }
            if (thrown !== true || canOpen() !== true || hasKey(1) !== true || hasKey(0) !== false
                || (await !locked) !== true || gates().next().value !== true) throw Error("prefix operators");

            const of: { id: number } | undefined = { id: 7 };
            const store = { if: () => [7] };
            if (itemId({ return: of }) !== 7 || itemId() !== undefined || store.if()![0] !== 7
                || of!.id !== 7 || new Inventory().ready() !== true) throw Error("postfix assertions");

            let checks = 0;
            if (true) !locked && ++checks;
            if (false) {} else !locked && ++checks;
            if (false) {} !locked && ++checks;
            try {} catch {} !locked && ++checks;
            for (const count of !locked ? [1] : [0]) checks += count;
            for await (const count of !locked ? [1] : [0]) !locked && (checks += count);
            checks += 1
            !/missing/.test("ready") && ++checks;
            if (checks !== 8) throw Error("statement boundaries");
        }
    "#;
    let (js, _) = strip(source, "inventory.ts", "inventory.mjs").unwrap();
    let runtime = Runtime::new().unwrap();
    let context = Context::full(&runtime).unwrap();
    context.with(|ctx| {
        let (module, promise) = Module::declare(ctx.clone(), "inventory.mjs", js).and_then(Module::eval)
            .unwrap_or_else(|error| panic!("{error}: {:?}", ctx.catch()));
        promise.finish::<()>().unwrap_or_else(|error| panic!("{error}: {:?}", ctx.catch()));
        assert!(module.get::<_, bool>("default").unwrap());
        let verify: Function = module.get("verify").unwrap();
        let checks: Promise = verify.call(()).unwrap();
        checks.finish::<()>().unwrap_or_else(|error| panic!("{error}: {:?}", ctx.catch()));
    });
}
