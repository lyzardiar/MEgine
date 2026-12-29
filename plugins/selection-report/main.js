function run(context) {
    if (!context.selectionCount) return "Select a scene object first.";
    const items = context.selection.slice(0, 4).map(({ name, local }) => {
        const label = Array.from(name).slice(0, 48).join("");
        if (!local) return label;
        const position = local.position.map(value => Number(value).toFixed(2)).join(", ");
        return label + " (" + position + ")";
    });
    const remaining = context.selectionCount - items.length;
    if (remaining) items.push("+" + remaining + " more");
    return context.selectionCount + " selected · " + items.join(" · ");
}
