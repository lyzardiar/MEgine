function firstName(ctx) {
  if (!ctx || !ctx.selection || ctx.selection.length === 0) {
    return "None";
  }
  return String(ctx.selection[0].name || "Unnamed");
}

function run(ctx) {
  var count = ctx && typeof ctx.selectionCount === "number" ? ctx.selectionCount : 0;
  return "Scene Inspector v2: " + count + " selected (" + firstName(ctx) + ")";
}

function renderPanel(ctx) {
  var count = ctx && typeof ctx.selectionCount === "number" ? ctx.selectionCount : 0;
  var name = firstName(ctx);
  var widgets = [
    { type: "badge", text: "API v2 Active", tone: "ok" },
    { type: "kv", key: "Selected Count", value: String(count) },
    { type: "kv", key: "Primary Entity", value: name },
    { type: "separator" },
    { type: "label", text: "Scoped project actions:" },
    { type: "button", id: "check_settings", label: "Check Project File" },
    { type: "button", id: "log_selection", label: "Log Selection" }
  ];
  return JSON.stringify({ widgets: widgets });
}

function onPanelAction(ctx) {
  var actionId = ctx && ctx.actionId ? String(ctx.actionId) : "";
  if (actionId === "log_selection") {
    return "Selection: " + firstName(ctx);
  }
  if (actionId === "check_settings") {
    if (typeof MEExt === "object" && MEExt && typeof MEExt.readProjectFile === "function") {
      try {
        var text = MEExt.readProjectFile("ProjectSettings/project.ron");
        return "Read ProjectSettings/project.ron (" + text.length + " bytes)";
      } catch (err) {
        return "Project read skipped: " + String(err);
      }
    }
    return "MEExt.readProjectFile unavailable";
  }
  return "Unhandled action: " + actionId;
}

function renderInspector(ctx) {
  var name = firstName(ctx);
  var posText = "N/A";
  if (ctx && ctx.selection && ctx.selection.length > 0 && ctx.selection[0].local) {
    var p = ctx.selection[0].local.position;
    if (p && p.length === 3) {
      posText = p[0].toFixed(2) + ", " + p[1].toFixed(2) + ", " + p[2].toFixed(2);
    }
  }
  return JSON.stringify({
    widgets: [
      { type: "kv", key: "Entity", value: name },
      { type: "kv", key: "Local Pos", value: posText }
    ]
  });
}

function onAssetImported(ctx) {
  var paths = ctx && ctx.importedPaths ? ctx.importedPaths : [];
  return "Post-processed " + paths.length + " asset(s)";
}
