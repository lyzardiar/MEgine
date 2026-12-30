// Embedded with node -e. Drafts travel over stdin, never through argv or a project file.
const fs = require('node:fs');
const path = require('node:path');
const { createHash } = require('node:crypto');
const [compiler, project] = process.argv.slice(1);
const root = fs.realpathSync(project);
const ts = require(fs.realpathSync(compiler));
// TS compares config diagnostic paths to its slash-normalized source file names.
const tsPath = file => file.split(path.sep).join('/');
const key = file => ts.sys.useCaseSensitiveFileNames ? path.resolve(file) : path.resolve(file).toLowerCase();
const checksum = text => createHash('sha256').update(text).digest('hex');

function inside(base, file) {
    const rel = path.relative(base, file);
    return !path.isAbsolute(rel) && rel !== '..' && !rel.startsWith('..' + path.sep);
}

function plain(file) {
    try {
        const full = path.resolve(root, file);
        return inside(root, full) && key(fs.realpathSync(full)) === key(full);
    } catch {
        return false;
    }
}

function assetPath(relative) {
    if (typeof relative !== 'string' || relative.split('/').some(part => !part || part.startsWith('.') || /[:\\\0]/.test(part)
        || /^(node_modules|target|tmp|library|projectsettings)$/i.test(part))) throw Error('Invalid project asset path');
    const full = path.join(root, relative);
    if (!plain(full)) throw Error('Missing or linked project asset · ' + relative);
    return full;
}

function findConfig(source) {
    const names = /\.m?js$/i.test(source) ? ['jsconfig.json', 'tsconfig.json'] : ['tsconfig.json', 'jsconfig.json'];
    for (let current = path.dirname(source); inside(root, current); current = path.dirname(current)) {
        for (const name of names) {
            const candidate = path.join(current, name);
            if (ts.sys.fileExists(candidate)) {
                if (!plain(candidate)) throw Error('Linked project configuration');
                return tsPath(candidate);
            }
        }
        if (key(current) === key(root)) break;
    }
}

function query({ action, entry, assets, caret, rename, overlays }) {
    const mount = assets === '' ? root : assetPath(assets);
    const source = tsPath(assetPath(entry));
    const editable = file => inside(mount, file) && !path.relative(root, file).split(path.sep)
        .some(part => part.startsWith('.') || /^(node_modules|target|tmp|library|projectsettings)$/i.test(part));
    if (!editable(source) || !/\.(ts|m?js)$/i.test(entry)) throw Error('Select a JS or TS project asset');
    const drafts = new Map();
    for (const { path: relative, text } of overlays) {
        const file = assetPath(relative);
        if (!editable(file) || !/\.(ts|m?js|json)$/i.test(file) || typeof text !== 'string' || drafts.has(key(file))) throw Error('Invalid or duplicate editor draft');
        drafts.set(key(file), text);
    }
    const readFile = file => drafts.get(key(file)) ?? (plain(file) ? ts.sys.readFile(file) : undefined);
    const sys = {
        ...ts.sys,
        getCurrentDirectory: () => tsPath(root),
        readFile,
        fileExists: file => ts.sys.fileExists(file) && plain(file),
        directoryExists: dir => ts.sys.directoryExists(dir) && plain(dir),
        getDirectories: dir => plain(dir) ? ts.sys.getDirectories(dir).filter(name => plain(path.join(dir, name))) : [],
        readDirectory: (dir, ...args) => plain(dir) ? ts.sys.readDirectory(dir, ...args).filter(plain) : [],
    };
    const config = findConfig(source);
    let files, references, issues = [];
    let options = { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext, moduleResolution: ts.ModuleResolutionKind.Bundler, skipLibCheck: true };
    if (config) {
        const parsed = ts.readConfigFile(config, readFile);
        if (parsed.error) issues.push(parsed.error);
        else {
            const result = ts.parseJsonConfigFileContent(parsed.config, sys, tsPath(path.dirname(config)), { allowJs: true, noEmit: true }, config);
            files = result.fileNames.filter(plain);
            references = result.projectReferences;
            options = result.options;
            issues = result.errors;
        }
        if (action !== 'diagnostics' && issues.length) throw Error(ts.flattenDiagnosticMessageText(issues[0].messageText, ' '));
    }
    files ??= sys.readDirectory(mount, ['.ts', '.js', '.mjs'], ['**/node_modules', '**/target', '**/tmp', '**/Library', '**/.*'], ['**/*']).filter(editable);
    if (!files.some(file => key(file) === key(source))) files.push(source);
    options = { checkJs: !config || /\.m?js$/i.test(entry), ...options, allowJs: true, noEmit: true };
    const service = ts.createLanguageService({
        ...sys, useCaseSensitiveFileNames: () => ts.sys.useCaseSensitiveFileNames,
        getCompilationSettings: () => options, getScriptFileNames: () => files, getProjectReferences: () => references,
        getDefaultLibFileName: ts.getDefaultLibFilePath, getScriptVersion: () => '1',
        getScriptSnapshot(file) {
            const text = readFile(file);
            if (text !== undefined) return ts.ScriptSnapshot.fromString(text);
        },
    });
    const program = service.getProgram();
    const current = program.getSourceFile(source);
    if (!current) throw Error('Source is not in the TypeScript project');
    const versions = Object.create(null);
    function location(file, start) {
        if (!file || start == null || !plain(file.fileName)) return {};
        const relative = tsPath(path.relative(root, file.fileName));
        const { line, character } = file.getLineAndCharacterOfPosition(start);
        if (editable(file.fileName)) versions[relative] ??= checksum(file.text);
        return { path: relative, line: line + 1, column: character + 1, offset: start };
    }
    if (action === 'diagnostics') {
        const errors = ts.sortAndDeduplicateDiagnostics([...issues, ...ts.getPreEmitDiagnostics(program)]).filter(issue => issue.category === ts.DiagnosticCategory.Error);
        const diagnostics = errors.slice(0, 200).map(issue => ({
            code: issue.code, message: ts.flattenDiagnosticMessageText(issue.messageText, ' ').slice(0, 2048), ...location(issue.file, issue.start),
        }));
        return { total: errors.length, diagnostics, versions };
    }
    if (!Number.isInteger(caret) || caret < 0 || caret > current.text.length) throw Error('Invalid editor position');
    let matches;
    if (action === 'definition') {
        // Shorthand properties can resolve to the import specifier. Ask TS for its target once.
        matches = service.getDefinitionAtPosition(source, caret)?.flatMap(match =>
            match.kind === ts.ScriptElementKind.alias ? service.getDefinitionAtPosition(match.fileName, match.textSpan.start) ?? [match] : [match]);
    }
    else if (action === 'references') matches = service.getReferencesAtPosition(source, caret);
    else if (action === 'rename') {
        const info = service.getRenameInfo(source, caret, { allowRenameOfImportPath: false });
        if (!info.canRename) throw Error(info.localizedErrorMessage);
        const old = current.text.slice(info.triggerSpan.start, info.triggerSpan.start + info.triggerSpan.length);
        if (info.fileToRename || !ts.isIdentifierText(old, ts.ScriptTarget.Latest)) throw Error('Select an identifier to rename');
        if (!rename || rename.length > 256 || !ts.isIdentifierText(rename, ts.ScriptTarget.Latest)
            || ts.stringToToken(rename) <= ts.SyntaxKind.LastReservedWord || /^(await|yield|let|enum|implements|interface|package|private|protected|public|static)$/.test(rename)) throw Error('Enter a valid JS/TS identifier');
        if (rename === old) throw Error('Choose a different name');
        matches = service.findRenameLocations(source, caret, false, false, { providePrefixAndSuffixTextForRename: true });
        if (!matches?.length) throw Error('No rename locations');
        if (matches.length > 2000) throw Error('Rename exceeds 2,000 edits. No changes made.');
    } else throw Error('Unknown TypeScript action');

    const diagnostics = [];
    for (const match of matches ?? []) {
        const file = program.getSourceFile(match.fileName);
        const { start, length } = match.textSpan;
        const at = location(file, start);
        if (action === 'rename') {
            if (!at.path || !versions[at.path] || !/\.(ts|m?js)$/i.test(at.path)) throw Error('Rename includes files outside editable project assets');
            const old = file.text.slice(start, start + length);
            const replacement = (match.prefixText ?? '') + rename + (match.suffixText ?? '');
            diagnostics.push({ ...at, old, replacement, message: old + ' → ' + replacement });
        } else if (at.path && !at.path.split('/').includes('node_modules')) {
            const line = file.getLineStarts()[at.line - 1];
            const message = file.text.slice(line, line + 240).split(/[\r\n]/, 1)[0].trim();
            diagnostics.push({ ...at, message });
            if (diagnostics.length === 500) break;
        }
    }
    if (action === 'rename' && Object.keys(versions).length > 128) throw Error('Rename exceeds 128 files. No changes made.');
    return { total: matches?.length ?? 0, diagnostics, versions };
}

try {
    const result = JSON.stringify(query(JSON.parse(fs.readFileSync(0, 'utf8'))));
    if (Buffer.byteLength(result) > 2 * 1024 * 1024) throw Error('TypeScript result exceeds 2 MiB. No changes made.');
    process.stdout.write(result);
} catch (error) {
    process.stdout.write(JSON.stringify({ total: 0, diagnostics: [], limited: String(error.message).slice(0, 1024) }));
}
