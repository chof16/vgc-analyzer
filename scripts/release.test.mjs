import test from 'node:test';
import assert from 'node:assert/strict';
import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import { allowed, sourceProblem, safeRelative, readRegular, verifiedAsset, executableKind, releaseVersion, verifiedDownloads, hash, privatePathFinding, sourcePathMappings, unexpectedPackageEntry, importedLibraries, redistributableRuntimeImports, releaseRustFlags, archiveFormats, archiveSuffix, archiveSignature, releaseNotes } from './release.mjs';

const zipHeader = Buffer.from([0x50, 0x4b, 0x03, 0x04]), gzipHeader = Buffer.from([0x1f, 0x8b, 0x08, 0x00]);

function temporary(t) {
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'vgc-release-test-'));
  t.after(() => fs.rmSync(directory, { recursive: true, force: true }));
  return directory;
}

function archiveBytes(suffix, fill = 42) {
  const data = Buffer.alloc(512, fill);
  (suffix === '.zip' ? zipHeader : gzipHeader).copy(data);
  return data;
}

test('releases ship one portable archive per platform, named for the updater', () => {
  assert.deepEqual(archiveFormats, { 'x86_64-unknown-linux-gnu': '.tar.gz', 'x86_64-pc-windows-msvc': '.zip' });
  assert.equal(archiveSuffix('vgc-analyzer-1.0.0-x86_64-unknown-linux-gnu.tar.gz'), '.tar.gz');
  assert.equal(archiveSuffix('vgc-analyzer-1.0.0-x86_64-pc-windows-msvc.zip'), '.zip');
  assert.equal(archiveSuffix('vgc-analyzer-1.0.0.gz'), '.gz');
});

test('archive signatures are checked against the declared format', () => {
  assert.ok(archiveSignature(zipHeader, '.zip'));
  assert.ok(archiveSignature(gzipHeader, '.tar.gz'));
  assert.ok(!archiveSignature(zipHeader, '.tar.gz'));
  assert.ok(!archiveSignature(gzipHeader, '.zip'));
  assert.ok(!archiveSignature(Buffer.from('MZ'), '.zip'));
  assert.ok(!archiveSignature(Buffer.from('<html>'), '.tar.gz'));
  assert.ok(!archiveSignature(gzipHeader, '.exe'));
});

test('release notes describe a full portable release and link only the reviewed store listing', () => {
  const store = 'https://chromewebstore.google.com/detail/vgc-analyzer-local-captur/nnmfahaonnmidmdfoaoaffjbhkmnopgj';
  const notes = releaseNotes('v1.0.0', store);
  assert.match(notes, /^VGC Analyzer v1\.0\.0 for Windows x64/);
  assert.match(notes, /updates itself from \*\*Settings\*\*/);
  assert.match(notes, /GTK 3, WebKitGTK 4\.1, libxkbcommon-x11, Vulkan and OpenSSL/);
  assert.ok(notes.includes(store));
  assert.ok(!/preview/i.test(notes));
  for (const unsafe of ['', `${store}?authuser=0`, 'https://example.com/detail/x/nnmfahaonnmidmdfoaoaffjbhkmnopgj', `http${store.slice(5)}`]) {
    assert.ok(!releaseNotes('v1.0.0', unsafe).includes('browser extension:'), unsafe);
  }
});

test('publication excludes unlisted Markdown, hidden folders, test scripts, Python and databases but retains synthetic fixtures', () => {
  for (const name of ['notes/PLAN.md', 'crates/desktop/INSTRUCTIONS.md', 'crates/desktop/src/Guide.MD', 'README.MD', '.local/history/config', 'crates/core/.tool/settings.json', 'board.json', '.env.example', 'crates/application/.env', 'PRIVACY.MD', 'docs/PRIVACY.md', 'tests/browser.test.mjs', 'tests/fixtures/helper.mjs', 'scripts/release.py', 'crates/library.sqlite3-wal', 'tests/library.db', 'public/showdown/data/moves.js', 'crates/sprites/assets/1.gif', 'crates/core/target/debug/out', '../README.md', '/etc/passwd', 'crates\\private.txt']) assert.equal(allowed(name), false, name);
  for (const name of ['tests/fixtures/complete.log', 'LICENSE', 'README.md', 'PRIVACY.md', 'crates/sprites/README.md', '.github/workflows/release.yml', '.gitignore', 'crates/sprites/catalog.json']) assert.equal(allowed(name), true, name);
});

test('archive inspection rejects hidden folders and unexpected Markdown but keeps notices', () => {
  for (const [parts, directory] of [[['.local'], true], [['.local', 'config'], false], [['NOTES.md'], false], [['crates', 'core', 'Plan.md'], false], [['AGENTS.md'], false]]) assert.equal(unexpectedPackageEntry(parts, directory), true, parts.join('/'));
  for (const [parts, directory] of [[['README.md'], false], [['THIRD_PARTY_NOTICES.md'], false], [['crates', 'sprites', 'README.md'], false], [['licenses', 'rust', 'crate-1.0.0', 'LICENSE.md'], false], [['vgc-analyzer'], false]]) assert.equal(unexpectedPackageEntry(parts, directory), false, parts.join('/'));
});

test('source audit detects credentials, private paths, binary disguises and bad GIF headers', () => {
  for (const data of [Buffer.from('/home/' + 'example/project/'), Buffer.from('ghp_' + 'a'.repeat(40)), Buffer.from([0, 255])]) assert.ok(sourceProblem('sample.rs', data));
  assert.ok(sourceProblem('sample.gif', Buffer.from('not a GIF')));
  assert.equal(sourceProblem('sample.rs', Buffer.from('fn main() {}')), null);
});

test('resource paths reject traversal and Windows/absolute paths', () => {
  for (const name of ['../secret', '/secret', 'a/../../secret', 'a\\secret', 'a space/file', '.', 'a//b']) assert.throws(() => safeRelative(name));
  assert.equal(safeRelative('player-assets/style/battle.css'), 'player-assets/style/battle.css');
});

test('resources require original bytes and bounded regular files', t => {
  const directory = temporary(t), data = Buffer.from('synthetic source CSS'), filename = path.join(directory, 'battle.css');
  fs.writeFileSync(filename, data);
  const entry = { path: 'battle.css', bytes: data.length, sha256: hash(data) };
  assert.deepEqual(verifiedAsset(directory, entry).data, data);
  for (const changed of [{ ...entry, bytes: 1 }, { ...entry, sha256: '0'.repeat(64) }, { ...entry, path: '../secret' }]) assert.throws(() => verifiedAsset(directory, changed));
  assert.throws(() => readRegular(filename, 1));
});

test('resources reject symlink aliases and escapes', t => {
  const directory = temporary(t), data = Buffer.from('source'); fs.writeFileSync(path.join(directory, 'real.css'), data);
  try { fs.symlinkSync(path.join(directory, 'real.css'), path.join(directory, 'alias.css')); }
  catch (error) { if (process.platform === 'win32' && error.code === 'EPERM') { t.skip('Windows user cannot create symbolic links'); return; } throw error; }
  assert.throws(() => verifiedAsset(directory, { path: 'alias.css', bytes: data.length, sha256: hash(data) }));
});

test('native executable validation accepts ELF and PE, rejects Mach-O and truncated PE offsets', () => {
  const elf = Buffer.alloc(64); Buffer.from([127, 69, 76, 70, 2, 1]).copy(elf); elf.writeUInt16LE(62, 18);
  assert.equal(executableKind(elf), 'linux');
  const macho = Buffer.alloc(64); macho.writeUInt32LE(0xfeedfacf); macho.writeUInt32LE(0x0100000c, 4);
  assert.throws(() => executableKind(macho));
  const pe = Buffer.alloc(256); pe.write('MZ'); pe.writeUInt32LE(128, 60); pe.write('PE\0\0', 128); pe.writeUInt16LE(0x8664, 132); pe.writeUInt16LE(0x20b, 152);
  assert.equal(executableKind(pe), 'windows');
  pe.writeUInt32LE(255, 60); assert.throws(() => executableKind(pe));
  assert.throws(() => executableKind(Buffer.alloc(12)));
});

function portableExecutable(libraries) {
  const data = Buffer.alloc(1024), header = 88, section = header + 240, imports = 512;
  data.write('MZ'); data.writeUInt32LE(64, 60); data.write('PE\0\0', 64);
  data.writeUInt16LE(0x8664, 68); data.writeUInt16LE(1, 70); data.writeUInt16LE(240, 84); data.writeUInt16LE(0x20b, header);
  data.writeUInt32LE(16, header + 108); data.writeUInt32LE(0x1000, header + 120);
  data.writeUInt32LE(0x1000, section + 8); data.writeUInt32LE(0x1000, section + 12); data.writeUInt32LE(512, section + 16); data.writeUInt32LE(imports, section + 20);
  let name = imports + (libraries.length + 1) * 20;
  libraries.forEach((library, index) => {
    data.writeUInt32LE(0x1000 + name - imports, imports + index * 20 + 12);
    data.write(`${library}\0`, name, 'latin1'); name += library.length + 1;
  });
  return data;
}

test('Windows executables must not depend on the Visual C++ Redistributable', () => {
  const dynamic = portableExecutable(['KERNEL32.dll', 'VCRUNTIME140.dll', 'VCRUNTIME140_1.dll', 'api-ms-win-crt-runtime-l1-1-0.dll']);
  assert.deepEqual(importedLibraries(dynamic), ['KERNEL32.dll', 'VCRUNTIME140.dll', 'VCRUNTIME140_1.dll', 'api-ms-win-crt-runtime-l1-1-0.dll']);
  assert.deepEqual(redistributableRuntimeImports(dynamic), ['VCRUNTIME140.dll', 'VCRUNTIME140_1.dll']);
  assert.deepEqual(redistributableRuntimeImports(portableExecutable(['msvcp140.dll', 'USER32.dll'])), ['msvcp140.dll']);
  assert.deepEqual(redistributableRuntimeImports(portableExecutable(['KERNEL32.dll', 'USER32.dll', 'WebView2Loader.dll'])), []);
  assert.deepEqual(importedLibraries(portableExecutable([])), []);
});

test('PE import parsing rejects malformed tables', () => {
  const outside = portableExecutable(['KERNEL32.dll']); outside.writeUInt32LE(0x9000, 88 + 120);
  assert.throws(() => importedLibraries(outside), /outside its sections/);
  const unterminated = portableExecutable(['KERNEL32.dll']); unterminated.fill(0x41, 512 + 40);
  assert.throws(() => importedLibraries(unterminated), /import name/);
  const endless = portableExecutable([]); endless.fill(0x01, 512, 1024);
  assert.throws(() => importedLibraries(endless));
  const sections = portableExecutable(['KERNEL32.dll']); sections.writeUInt16LE(97, 70);
  assert.throws(() => importedLibraries(sections), /optional header/);
  const elf = Buffer.alloc(64); Buffer.from([127, 69, 76, 70, 2, 1]).copy(elf); elf.writeUInt16LE(62, 18);
  assert.throws(() => importedLibraries(elf), /Windows executable/);
});

test('Windows release builds link the C runtime statically', () => {
  const mappings = [['/home/builder', '/build-home']];
  assert.deepEqual(releaseRustFlags(mappings, 'win32').split('\x1f'), ['--remap-path-prefix=/home/builder=/build-home', '-Ctarget-feature=+crt-static']);
  assert.deepEqual(releaseRustFlags(mappings, 'linux').split('\x1f'), ['--remap-path-prefix=/home/builder=/build-home']);
});

test('release tags require matching Rust and JavaScript versions', t => {
  const directory = temporary(t);
  fs.writeFileSync(path.join(directory, 'package.json'), JSON.stringify({ version: '1.2.3' }));
  fs.writeFileSync(path.join(directory, 'Cargo.toml'), '[workspace.package]\nversion = "1.2.3"\n');
  assert.equal(releaseVersion('v1.2.3', directory), 'v1.2.3');
  for (const tag of ['main', 'v9.9.9', 'v1.2.3 extra']) assert.throws(() => releaseVersion(tag, directory));
  fs.writeFileSync(path.join(directory, 'Cargo.toml'), '[workspace.package]\nversion = "1.2.4"\n');
  assert.throws(() => releaseVersion('v1.2.3', directory));
});

test('Windows compiler remapping covers native, slash, drive-case and extended paths with specific roots last', () => {
  const home = String.raw`C:\Users\Synthetic User`, workspace = String.raw`C:\Users\Synthetic User\project`;
  const mappings = sourcePathMappings(home, workspace, 'win32');
  for (const prefix of [home, 'C:/Users/Synthetic User', String.raw`c:\Users\Synthetic User`, String.raw`\\?\C:\Users\Synthetic User`]) {
    assert.ok(mappings.some(([source, target]) => source === prefix && target === '/build-home'), prefix);
  }
  const apply = value => mappings.findLast(([source]) => value.startsWith(source))?.[1];
  assert.equal(apply(workspace + '\\src\\main.rs'), '/src');
  assert.equal(apply('c:/Users/Synthetic User/project/src/main.rs'), '/src');
  assert.deepEqual(sourcePathMappings('/home/synthetic', '/work/project', 'linux'), [['/home/synthetic', '/build-home'], ['/work/project', '/src']]);
  assert.throws(() => sourcePathMappings('C:\\Users\\synthetic\x1f--cfg=extra', workspace, 'win32'));
  assert.throws(() => sourcePathMappings('relative', workspace, 'win32'));
});

test('executable privacy diagnostics locate cross-chunk paths without disclosing their contents', () => {
  const prefix = Buffer.alloc(65530);
  const data = Buffer.concat([prefix, Buffer.from(String.raw`C:\Users\synthetic\.cargo\registry\source.rs`)]);
  const finding = privatePathFinding(data);
  assert.deepEqual(finding, { offset: prefix.length, kind: 'Cargo source' });
  assert.ok(!JSON.stringify(finding).includes('synthetic'));
  assert.equal(privatePathFinding(Buffer.from(String.raw`C:\Users\synthetic\.rustup\toolchains\source.rs`)).kind, 'Rust toolchain');
  assert.equal(privatePathFinding(Buffer.from('/home/' + 'synthetic/project.rs')).kind, 'other home-directory path');
  assert.equal(privatePathFinding(Buffer.from(String.raw`D:\a\project\.cache\cargo\registry\source.rs`)), null);
});

function writeArchive(directory, target, suffix, data = archiveBytes(suffix), name = `vgc-analyzer-1.2.3-${target}${suffix}`) {
  fs.writeFileSync(path.join(directory, name), data);
  fs.writeFileSync(path.join(directory, `SHA256SUMS-${target}.txt`), `${hash(data)}  ${name}\n`);
}

test('publication requires both portable archives and rejects partial, renamed or tampered artifacts', t => {
  const directory = temporary(t);
  assert.throws(() => verifiedDownloads(directory, 'v1.2.3'));
  for (const [target, suffix] of Object.entries(archiveFormats)) writeArchive(directory, target, suffix);
  const { files, sums } = verifiedDownloads(directory, 'v1.2.3');
  assert.deepEqual(files.map(file => path.basename(file)).sort(), ['vgc-analyzer-1.2.3-x86_64-pc-windows-msvc.zip', 'vgc-analyzer-1.2.3-x86_64-unknown-linux-gnu.tar.gz']);
  assert.equal(sums.length, 2);
  assert.ok(sums.every(line => /^[0-9a-f]{64}  vgc-analyzer-1\.2\.3-/.test(line)));
  assert.throws(() => verifiedDownloads(directory, 'v1.2.4'), /Unexpected release artifact/);

  const windows = path.join(directory, 'SHA256SUMS-x86_64-pc-windows-msvc.txt');
  const original = fs.readFileSync(windows); fs.rmSync(windows);
  assert.throws(() => verifiedDownloads(directory, 'v1.2.3'));
  fs.writeFileSync(windows, original);
  fs.writeFileSync(path.join(directory, 'vgc-analyzer-1.2.3-x86_64-pc-windows-msvc.zip'), archiveBytes('.zip', 43));
  assert.throws(() => verifiedDownloads(directory, 'v1.2.3'), /checksum/);

  writeArchive(directory, 'x86_64-pc-windows-msvc', '.zip', archiveBytes('.tar.gz'));
  assert.throws(() => verifiedDownloads(directory, 'v1.2.3'), /checksum/);
  writeArchive(directory, 'x86_64-pc-windows-msvc', '.exe', archiveBytes('.zip'));
  assert.throws(() => verifiedDownloads(directory, 'v1.2.3'), /Unexpected release artifact/);
  writeArchive(directory, 'x86_64-pc-windows-msvc', '.zip');
  fs.appendFileSync(windows, `${'0'.repeat(64)}  vgc-analyzer-1.2.3-x86_64-pc-windows-msvc.msi\n`);
  assert.throws(() => verifiedDownloads(directory, 'v1.2.3'), /Incomplete/);
});
