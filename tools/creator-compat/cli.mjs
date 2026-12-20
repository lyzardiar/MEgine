import { createRequire } from 'node:module';
import { compileProject } from './compiler/project.mjs';

try {
  const [, , command, folder, ...rest] = process.argv;
  if (command !== '--project' || !folder || rest.length) {
    throw new Error('Usage: node tools/creator-compat/cli.mjs --project <MEngine project directory>');
  }
  console.log(JSON.stringify(compileProject(() => createRequire(import.meta.url)('typescript'), folder)));
} catch (error) {
  console.error('Creator TypeScript compilation failed: ' + (error?.message || error));
  process.exitCode = 1;
}
