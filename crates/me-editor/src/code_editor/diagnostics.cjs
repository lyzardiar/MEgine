const fs = require('node:fs');
const path = require('node:path');
const [compiler, project, entry] = process.argv.slice(1);
const root = fs.realpathSync(project);
const source = fs.realpathSync(entry);
const ts = require(fs.realpathSync(compiler));

function relative(filename) {
    try {
        const file = path.relative(root, fs.realpathSync(filename));
        return file && file !== '..' && !file.startsWith('..' + path.sep) && !path.isAbsolute(file) ? file.split(path.sep).join('/') : undefined;
    } catch {
        return undefined;
    }
}

function findConfig() {
    for (let current = path.dirname(source); ; current = path.dirname(current)) {
        const candidate = path.join(current, 'tsconfig.json');
        if (relative(candidate) && ts.sys.fileExists(candidate)) return candidate;
        if (current === root || current === path.dirname(current)) return undefined;
    }
}

const config = findConfig();
let files = [source];
let options = { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext, moduleResolution: ts.ModuleResolutionKind.Bundler, skipLibCheck: true };
let references;
let issues = [];
if (config) {
    const parsed = ts.readConfigFile(config, ts.sys.readFile);
    if (parsed.error) issues.push(parsed.error);
    else {
        const project = ts.parseJsonConfigFileContent(parsed.config, ts.sys, path.dirname(config), {}, config);
        files = project.fileNames.some(file => relative(file) === relative(source)) ? project.fileNames : [...project.fileNames, source];
        options = project.options;
        references = project.projectReferences;
        issues = project.errors;
    }
}
const program = ts.createProgram({ rootNames: files, options: { ...options, noEmit: true }, projectReferences: references });
const errors = ts.sortAndDeduplicateDiagnostics([...issues, ...ts.getPreEmitDiagnostics(program)]).filter(issue => issue.category === ts.DiagnosticCategory.Error);
const diagnostics = errors.slice(0, 200).map(issue => {
    const message = ts.flattenDiagnosticMessageText(issue.messageText, ' ').slice(0, 2048);
    const filename = issue.file && relative(issue.file.fileName);
    if (!filename || issue.start === undefined) return { code: issue.code, message };
    const { line, character } = issue.file.getLineAndCharacterOfPosition(issue.start);
    return { code: issue.code, message, path: filename, line: line + 1, column: character + 1 };
});
process.stdout.write(JSON.stringify({ total: errors.length, diagnostics }));
