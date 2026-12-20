import { createRequire } from 'node:module';
import { auditProject, compileProject } from './compiler/project.mjs';

try {
  const [, , command, folder, ...rest] = process.argv;
  const compare = command === '--audit' && rest.length === 2 && rest[0] === '--source' && rest[1];
  if (!['--project', '--audit'].includes(command) || !folder || (rest.length && !compare)) {
    throw new Error('Usage: node tools/creator-compat/cli.mjs --project <directory> | --audit <directory> [--source <Creator project>]');
  }
  const compiler = () => createRequire(import.meta.url)('typescript');
  const result = command === '--audit' ? auditProject(compiler(), folder, { source: rest[1] }) : compileProject(compiler, folder);
  console.log(JSON.stringify(result));
} catch (error) {
  console.error('Creator TypeScript compilation failed: ' + (error?.message || error));
  process.exitCode = 1;
}
