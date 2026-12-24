// Read and seed test profiles only in this checkout's isolated target directory.
import { DatabaseSync } from 'node:sqlite';
import { existsSync, lstatSync, readFileSync, realpathSync } from 'node:fs';
import { basename, dirname, join, relative, resolve } from 'node:path';
import { strict as assert } from 'node:assert';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process'

// Generate only when creating a profile. There is no copy of the settings schema here.
function preferences() {
  const test = 'storage::profile::tests::native_profile_fixture'
  const output = execFileSync('cargo', ['test', '--locked', '--quiet', '--bin', 'leafnote', test, '--', '--exact', '--nocapture'], {
    cwd: repo, windowsHide: true, encoding: 'utf8', stdio: ['ignore','pipe','inherit'],
    env: { ...process.env, LEAFNOTE_PRINT_TEST_PREFS: '1' }
  })
  const line = output.split(/\r?\n/).find(row => row.startsWith('TEST_PREFS='))
  if (!line) throw Error('Missing native profile fixture')
  return JSON.parse(line.slice('TEST_PREFS='.length))
}

const repo=resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const [action, path]=process.argv.slice(2);
const base=realpathSync(dirname(path));
const target=join(realpathSync(repo),'target');
assert.equal(basename(path),'leafnote.db');
assert.ok(!relative(target,base).startsWith('..') && base.startsWith(target));
assert.ok(['write','read'].includes(action));
const fresh=!existsSync(path);
if (!fresh) {
  assert.equal(lstatSync(path).nlink,1);
  assert.equal(realpathSync(path),resolve(path));
}
assert.ok(action==='write'||!fresh);
const defaults = fresh ? preferences() : null;
const db = new DatabaseSync(path,{readOnly:action==='read'});
try {
  if (!fresh) assert.equal(db.prepare('PRAGMA application_id').get().application_id,0x4c4e4f54);
  if (action==='write') {
    const options=JSON.parse(readFileSync(0,'utf8').replace(/^\uFEFF/,''));
    db.exec('BEGIN IMMEDIATE');
    if (fresh){
      db.exec(readFileSync(join(repo,'src/storage/schema.sql'),'utf8'));
      db.exec("INSERT INTO libraries VALUES(1,'','Modified',1)");
    }
    db.prepare('INSERT OR REPLACE INTO preferences VALUES(1,?)').run(JSON.stringify({ ...defaults, ...options }));
    db.exec('COMMIT');
  } else {
    assert.equal(db.prepare('PRAGMA integrity_check').get().integrity_check,'ok');
    process.stdout.write(db.prepare('SELECT options FROM preferences WHERE id=1').get().options);
  }
} finally {db.close();}
