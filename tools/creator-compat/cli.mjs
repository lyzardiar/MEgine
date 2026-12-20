import { createRequire } from 'node:module';
import { auditProject, compileProject, verifyProject } from './compiler/project.mjs';

try {
  const [, , command, folder, ...rest] = process.argv;
  const compare = (command === '--audit' && rest[0] === '--source') ||
    (command === '--verify' && rest[0] === '--player');
  if (!['--project', '--audit', '--verify'].includes(command) || !folder ||
      (rest.length && (!compare || rest.length !== 2 || !rest[1]))) {
    throw new Error('Usage: node tools/creator-compat/cli.mjs --project <directory> | ' +
      '--audit <directory> [--source <Creator project>] | --verify <directory> [--player <Player directory>]');
  }
  const compiler = () => createRequire(import.meta.url)('typescript');
  let result;
  if (command === '--audit') result = auditProject(compiler(), folder, { source: rest[1] });
  else if (command === '--verify') {
    result = verifyProject(compiler(), folder, { player: rest[1] });
    if (result.mismatches) process.exitCode = 2;
  } else result = compileProject(compiler, folder);
  console.log(JSON.stringify(result));
} catch (error) {
  console.error('Creator TypeScript compilation failed: ' + (error?.message || error));
  process.exitCode = 1;
}
