import { createRequire } from 'node:module';
import { auditProject, compileProject } from './compiler/project.mjs';

try {
  const [, , command, folder, ...rest] = process.argv;
  if (!['--project', '--audit'].includes(command) || !folder || rest.length) {
    throw new Error('Usage: node tools/creator-compat/cli.mjs (--project | --audit) <MEngine project directory>');
  }
  const compiler = () => createRequire(import.meta.url)('typescript');
  const result = command === '--audit' ? auditProject(compiler(), folder) : compileProject(compiler, folder);
  console.log(JSON.stringify(result));
} catch (error) {
  console.error('Creator TypeScript compilation failed: ' + (error?.message || error));
  process.exitCode = 1;
}
