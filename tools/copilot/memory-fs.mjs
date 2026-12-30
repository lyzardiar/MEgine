import path from 'node:path';

const maxEntries = 256;
const maxBytes = 16 * 1024 * 1024;

function fsError(code) {
    return Object.assign(new Error(code), { code });
}

export function createMemoryFs(root, conventions) {
    const windows = conventions === 'windows';
    const paths = windows ? path.win32 : path.posix;
    const normalize = value => windows ? paths.normalize(value).toLowerCase() : paths.normalize(value);
    const base = normalize(root);
    const entries = new Map([[base, { name: paths.basename(root) }]]);
    let total = 0;

    function key(file) {
        if (!paths.isAbsolute(file) || file.length > 4096 || file.includes('\0')) throw fsError('ENOENT');
        const resolved = normalize(file);
        const relative = paths.relative(base, resolved);
        if (relative === '..' || relative.startsWith('..' + paths.sep) || paths.isAbsolute(relative)) throw fsError('ENOENT');
        return resolved;
    }

    function get(file) {
        const entry = entries.get(file);
        if (!entry) throw fsError('ENOENT');
        return entry;
    }

    function size(entry) {
        return entry?.content === undefined ? 0 : Buffer.byteLength(entry.content);
    }

    function directory(file, recursive) {
        if (entries.has(file)) {
            if (get(file).content !== undefined) throw fsError('ENOTDIR');
            return;
        }
        const parent = paths.dirname(file);
        if (recursive) directory(parent, true);
        if (get(parent).content !== undefined) throw fsError('ENOTDIR');
        if (entries.size >= maxEntries) throw fsError('ENOSPC');
        entries.set(file, { name: paths.basename(file) });
    }

    function write(file, name, content) {
        const existing = entries.get(file);
        if (existing && existing.content === undefined) throw fsError('EISDIR');
        const bytes = total - size(existing) + Buffer.byteLength(content);
        if (bytes > maxBytes) throw fsError('ENOSPC');
        directory(paths.dirname(file), true);
        if (!existing && entries.size >= maxEntries) throw fsError('ENOSPC');
        entries.set(file, { name, content });
        total = bytes;
    }

    const children = file => [...entries.keys()].filter(entry => entry !== file && entry.startsWith(file + paths.sep));

    function list(file) {
        if (get(file).content !== undefined) throw fsError('ENOTDIR');
        return children(file).filter(child => paths.dirname(child) === file).map(child => {
            const entry = get(child);
            return { name: entry.name, type: entry.content === undefined ? 'directory' : 'file' };
        });
    }

    return {
        async readFile(file) {
            const entry = get(key(file));
            if (entry.content === undefined) throw fsError('EISDIR');
            return entry.content;
        },
        async writeFile(file, content) {
            write(key(file), paths.basename(file), content);
        },
        async appendFile(file, content) {
            const target = key(file);
            write(target, paths.basename(file), (entries.get(target)?.content ?? '') + content);
        },
        async exists(file) {
            try {
                return entries.has(key(file));
            } catch (error) {
                if (error.code !== 'ENOENT') throw error;
                return false;
            }
        },
        async stat(file) {
            const entry = get(key(file));
            const time = '1970-01-01T00:00:00.000Z';
            return { isFile: entry.content !== undefined, isDirectory: entry.content === undefined, size: size(entry), mtime: time, birthtime: time };
        },
        async mkdir(file, recursive) {
            directory(key(file), recursive);
        },
        async readdir(file) {
            return list(key(file)).map(entry => entry.name);
        },
        async readdirWithTypes(file) {
            return list(key(file));
        },
        async rm(file, recursive, force) {
            const target = key(file);
            if (!entries.has(target) && force) return;
            get(target);
            if (target === base) throw fsError('EPERM');
            const nested = children(target);
            if (nested.length && !recursive) throw fsError('ENOTEMPTY');
            for (const entry of [target, ...nested]) {
                total -= size(get(entry));
                entries.delete(entry);
            }
        },
        async rename(src, dest) {
            const source = key(src);
            const target = key(dest);
            const entry = get(source);
            if (source === base || target === base || target.startsWith(source + paths.sep)) throw fsError('EPERM');
            if (source === target) {
                entry.name = paths.basename(dest);
                return;
            }
            if (get(paths.dirname(target)).content !== undefined) throw fsError('ENOTDIR');
            const previous = entries.get(target);
            if (previous) {
                if ((entry.content === undefined) !== (previous.content === undefined)) throw fsError('EINVAL');
                if (children(target).length) throw fsError('ENOTEMPTY');
                total -= size(previous);
            }
            for (const from of [source, ...children(source)]) {
                const value = get(from);
                entries.delete(from);
                entries.set(target + from.slice(source.length), value);
            }
            entry.name = paths.basename(dest);
        },
    };
}
