'use strict';

const fs = require('node:fs');
const path = require('node:path');
const { spawn, spawnSync } = require('node:child_process');

const payload = ['main.js', 'package.json', 'server.cjs', 'document.cjs', 'play.cjs', 'script-changes.cjs', 'preview-record.cjs'];
const usage = 'start-creator.bat "project" "Creator 3.8.5 installation" "assets/start.scene" ["assets/initial.prefab or .scene"] [--play] [--keep-player-data] | --install-only | --check';

function parse(args) {
    let mode = 'launch';
    let keepPlayerData = false;
    const positional = [];
    for (const arg of args) {
        if (arg === '--keep-player-data') {
            if (keepPlayerData) throw Error(usage);
            keepPlayerData = true;
        } else if (arg.startsWith('--')) {
            if (mode !== 'launch' || !['--play', '--install-only', '--check'].includes(arg)) throw Error(usage);
            mode = arg.slice(2);
        } else {
            if (!arg.trim()) throw Error(usage);
            positional.push(arg);
        }
    }
    if (positional.length < 3 || positional.length > 4) throw Error(usage);
    const [project, engine, scene, initial = scene] = positional;
    if (keepPlayerData && !['play', 'launch'].includes(mode)) throw Error(usage);
    return { project, engine, scene, initial, keepPlayerData, play:mode === 'play', mode:mode === 'play' ? 'launch' : mode };
}

// Check each ancestor with lstat so a junction or dangling symlink cannot stand in for a missing path.
function inspect(file, type, optional = false) {
    const full = path.resolve(file);
    const parent = path.dirname(full);
    if (parent !== full) inspect(parent, 'directory');
    const info = fs.lstatSync(full, { throwIfNoEntry: false });
    if (!info && optional) return false;
    if (!info) throw Error('Missing ' + type + ': ' + full);
    if (info.isSymbolicLink()) throw Error('Refusing linked path: ' + full);
    if (type === 'file' ? !info.isFile() : !info.isDirectory()) throw Error('Expected ' + type + ': ' + full);
    return true;
}

function manifest(file) {
    inspect(file, 'file');
    try {
        return JSON.parse(fs.readFileSync(file, 'utf8'));
    } catch (error) {
        throw Error('Cannot read ' + file + ': ' + error.message);
    }
}

function asset(project, relative, initial) {
    const parts = relative.replaceAll('\\', '/').split('/');
    const suffix = initial ? /\.(scene|prefab)$/ : /\.scene$/;
    if (parts[0] !== 'assets' || !suffix.test(parts.at(-1)) ||
        parts.some(p => !p || /[. ]$|[:<>"|?*\x00-\x1f]/.test(p))) {
        throw Error('Expected a relative assets/ path to an existing ' + (initial ? '.scene or .prefab: ' : '.scene: ') + relative);
    }
    inspect(path.join(project, ...parts), 'file');
    return parts.join('/');
}

function prepare(args, repo = path.resolve(__dirname, '../..')) {
    const options = parse(args);
    const project = path.resolve(options.project);
    const engine = path.resolve(options.engine);
    if (manifest(path.join(project, 'package.json'))?.creator?.version !== '3.8.5') {
        throw Error('Expected a Creator 3.8.5 project at ' + project);
    }
    const declaration = manifest(path.join(engine, 'resources/resources/3d/engine/package.json'));
    if (declaration?.name !== 'cocos-creator' || declaration.version !== '3.8.5') {
        throw Error('Expected the cocos-creator 3.8.5 engine at ' + engine);
    }
    inspect(path.join(engine, 'CocosCreator.exe'), 'file');
    const scene = asset(project, options.scene, false);
    const initial = asset(project, options.initial, true);
    const argsForEditor = ['--creator-link', '--external-project', project, '--creator-engine', engine,
        '--creator-start-scene', scene, '--external-scene', initial];
    if (options.play) argsForEditor.unshift('--creator-play');
    const editor = path.join(repo, 'target/editor-quick/me-editor.exe');
    const debugEditor = path.join(repo, 'target/debug/me-editor.exe');
    if (options.mode !== 'install-only') inspect(debugEditor, 'file');
    const files = new Map(payload.map(name => {
        const source = path.join(repo, 'tools/creator-link', name);
        inspect(source, 'file');
        return [name, fs.readFileSync(source)];
    }));
    const savedPlayerProject = options.keepPlayerData ? project : '';
    return { mode: options.mode, project, repo, editor, debugEditor, argsForEditor, files, savedPlayerProject };
}

function inspectExtension(extensions, target, files) {
    if (!inspect(extensions, 'directory', true) || !inspect(target, 'directory', true)) return 'absent';
    const names = fs.readdirSync(target);
    for (const name of names) {
        if (!files.has(name)) throw Error('Unrecognized extension file: ' + path.join(target, name));
    }
    for (const [name, source] of files) {
        const file = path.join(target, name);
        inspect(file, 'file');
        if (!source.equals(fs.readFileSync(file))) throw Error('Installed extension differs from this release: ' + file);
    }
    return 'current';
}

function extension(plan) {
    const extensions = path.join(plan.project, 'extensions');
    const target = path.join(extensions, 'mengine-link');
    const status = inspectExtension(extensions, target, plan.files);
    if (status === 'current' || plan.mode === 'check') return status;
    fs.mkdirSync(extensions, { recursive: true });
    inspect(extensions, 'directory');
    const stage = fs.mkdtempSync(path.join(extensions, '.mengine-link-'));
    try {
        for (const [name, bytes] of plan.files) fs.writeFileSync(path.join(stage, name), bytes, { flag: 'wx' });
        if (inspectExtension(extensions, target, plan.files) === 'current') return 'current';
        try {
            fs.renameSync(stage, target);
        } catch (error) {
            if (inspectExtension(extensions, target, plan.files) === 'current') return 'current';
            throw error;
        }
        return 'installed';
    } finally {
        if (inspect(stage, 'directory', true)) {
            for (const name of plan.files.keys()) {
                const staged = path.join(stage, name);
                if (inspect(staged, 'file', true)) fs.unlinkSync(staged);
            }
            fs.rmdirSync(stage);
        }
    }
}

function refreshEditor(plan) {
    const quick = path.dirname(plan.editor);
    if (inspect(quick, 'directory', true)) inspect(plan.editor, 'file', true);
    const robocopy = path.join(process.env.SystemRoot, 'System32/robocopy.exe');
    const copy = spawnSync(robocopy, [path.dirname(plan.debugEditor), quick, 'me-editor.exe',
        '/R:0', '/W:0', '/NP', '/NJH', '/NJS', '/NDL', '/NFL'], { windowsHide: true });
    if (copy.error || copy.status === null || copy.status >= 8) {
        throw Error('Cannot refresh ' + plan.editor + ': ' + (copy.error?.message || 'robocopy exit ' + copy.status));
    }
    inspect(plan.editor, 'file');
}

async function run(args) {
    if (Number(process.versions.node.split('.')[0]) < 22) throw Error('Node.js 22+ is required.');
    const plan = prepare(args);
    if (plan.mode === 'launch' && process.platform !== 'win32') throw Error('Launching MEngine requires Windows.');
    const state = extension(plan);
    console.log('Creator link extension ' + state + ' in ' + plan.project);
    if (plan.mode !== 'launch') return;
    refreshEditor(plan);
    // Limit opt-in to this child and this project. No browser path is accepted.
    const env = { ...process.env, MENGINE_CREATOR_SAVED_PROJECT: plan.savedPlayerProject };
    const child = spawn(plan.editor, plan.argsForEditor, { cwd: plan.repo, detached: true, stdio: 'ignore', env });
    await new Promise((resolve, reject) => {
        child.once('error', reject);
        child.once('spawn', resolve);
    });
    child.unref();
    console.log('Started MEngine (PID ' + child.pid + ') with ' + plan.argsForEditor.at(-1));
}

if (require.main === module) run(process.argv.slice(2)).catch(error => {
    console.error(error.message);
    process.exitCode = 1;
});

module.exports = { prepare, extension };
