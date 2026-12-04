// Native release tooling. This file runs during development/CI, never inside the app.
import * as fs from 'node:fs';
import * as path from 'node:path';
import * as os from 'node:os';
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { fileURLToPath, pathToFileURL } from 'node:url';

export const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const binaries = ['vgc-analyzer'];
const notices = ['README.md', 'LICENSE', 'THIRD_PARTY_NOTICES.md', 'crates/sprites/README.md', 'public/player/NOTICE.txt', 'public/player/licenses/GPL-2.0.txt', 'public/player/licenses/GPL-3.0.txt'];
const buildOutputParts = new Set(['target', 'node_modules', 'dist', 'artifacts', '__pycache__']);
const rootFiles = new Set(['.gitignore', '.gitattributes', 'Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml', 'package.json', 'pnpm-lock.yaml', 'README.md', 'LICENSE', 'THIRD_PARTY_NOTICES.md', 'PRIVACY.md']);
const sourceDirs = new Set(['crates', 'public', 'scripts', 'tests', '.github']);
const publicMarkdown = new Set(['README.md', 'THIRD_PARTY_NOTICES.md', 'PRIVACY.md', 'crates/sprites/README.md', 'crates/pokemon-data/REFERENCE.md']);
const installedMarkdown = new Set(['README.md', 'THIRD_PARTY_NOTICES.md']);
const fixtureData = /\.(?:log|json|txt)$/;
const redistributableRuntime = /^(?:vcruntime\d+(?:_\d+)?|msvcp\d+(?:_[a-z0-9]+)?|vccorlib\d+|concrt\d+)\.dll$/i;
const secrets = /-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----|github_pat_[A-Za-z0-9_]{30,}|gh[pousr]_[A-Za-z0-9]{30,}|AKIA[0-9A-Z]{16}|\/home\/[A-Za-z0-9_-]+\//;
export const hash = data => createHash('sha256').update(data).digest('hex');

export function safeRelative(name) {
  if (typeof name !== 'string' || !name || name.split('/').some(part => !/^[A-Za-z0-9_.+-]+$/.test(part) || part === '.' || part === '..')) throw Error('Unsafe package path');
  return name;
}

export function allowed(name) {
  const parts = name.split('/'), base = parts.at(-1);
  if (!name || name.startsWith('/') || /[\\\x00-\x1f]/.test(name) || parts.includes('..') || parts.some(part => buildOutputParts.has(part))) return false;
  if (!rootFiles.has(name) && parts.some((part, index) => part.startsWith('.') && !(index === 0 && part === '.github'))) return false;
  if (/\.md$/i.test(base) && !publicMarkdown.has(name)) return false;
  if (parts[0] === 'tests' && !fixtureData.test(base)) return false;
  if (/\.(?:db|sqlite3?|pem|key|py|pyc)$/i.test(base) || /\.(?:db|sqlite3?)-(?:shm|wal)$/.test(base) || name.startsWith('public/showdown/') || name.startsWith('crates/sprites/assets/')) return false;
  return rootFiles.has(name) || parts.length > 1 && sourceDirs.has(parts[0]);
}

export function readRegular(filename, maximum) {
  const stat = fs.lstatSync(filename);
  if (!stat.isFile() || stat.isSymbolicLink() || stat.size < 1 || stat.size > maximum) throw Error(`Unexpected input type/size: ${path.basename(filename)}`);
  return fs.readFileSync(filename);
}

export function sourceProblem(name, bytes) {
  if (bytes.length > 100 * 1024 ** 2) return 'file exceeds ordinary Git file limit';
  if (name.endsWith('.gif')) return bytes.length <= 5 * 1024 ** 2 && ['GIF87a', 'GIF89a'].includes(bytes.toString('ascii', 0, 6)) ? null : 'invalid GIF signature/size';
  if (bytes.length > 8 * 1024 ** 2) return 'unexpected source size';
  let text;
  try { text = new TextDecoder('utf-8', { fatal: true }).decode(bytes); } catch { return 'unexpected non-UTF-8 source'; }
  return secrets.test(text) ? 'possible credential or private path; inspect locally' : null;
}

function capture(command, args, options = {}) {
  const result = spawnSync(command, args, { cwd: root, maxBuffer: 768 * 1024 ** 2, ...options });
  if (result.error || result.status !== 0) throw Error(`${command} failed: ${result.error?.message || result.stderr?.toString().slice(0, 2000) || result.status}`);
  return result.stdout;
}

function run(command, args, options = {}) {
  const result = spawnSync(command, args, { cwd: root, stdio: 'inherit', ...options });
  if (result.error || result.status !== 0) throw Error(`${command} failed: ${result.error?.message || result.status}`);
}

const git = (...args) => capture('git', args);
const json = filename => JSON.parse(readRegular(filename, 64 * 1024 ** 2));
function write(directory, name, data, executable = false) {
  const destination = path.join(directory, safeRelative(name));
  fs.mkdirSync(path.dirname(destination), { recursive: true });
  fs.writeFileSync(destination, data, { flag: 'wx', mode: executable ? 0o755 : 0o644 });
}

export function audit({ candidate = false, history = false } = {}) {
  let count = 0, total = 0;
  const inspect = (name, bytes) => {
    const problem = sourceProblem(name, bytes);
    if (problem) throw Error(`Publication rejected ${name}: ${problem}`);
    count++; total += bytes.length;
  };
  if (candidate) {
    const names = new Set(git('ls-files', '--cached', '--others', '--exclude-standard', '-z').toString().split('\0').filter(Boolean));
    for (const name of names) {
      if (allowed(name)) inspect(name, readRegular(path.join(root, name), 100 * 1024 ** 2));
    }
  } else {
    const rows = git('ls-files', '--stage', '-z').toString().split('\0').filter(Boolean).map(row => {
      const match = /^(100644|100755) ([0-9a-f]{40,64}) 0\t(.+)$/.exec(row);
      if (!match || !allowed(match[3])) throw Error('Private/unapproved file exists in Git index');
      return { oid: match[2], name: match[3] };
    });
    const objects = capture('git', ['cat-file', '--batch'], { input: rows.map(row => row.oid).join('\n') + '\n' });
    let offset = 0;
    for (const row of rows) {
      const newline = objects.indexOf(10, offset);
      if (newline < offset || newline - offset > 200) throw Error('Invalid Git object header');
      const [oid, kind, sizeText] = objects.toString('ascii', offset, newline).split(' '), size = Number(sizeText);
      offset = newline + 1;
      if (oid !== row.oid || kind !== 'blob' || !Number.isSafeInteger(size) || size < 0 || size > 100 * 1024 ** 2 || offset + size >= objects.length || objects[offset + size] !== 10) throw Error('Invalid Git object bounds');
      inspect(row.name, objects.subarray(offset, offset + size));
      offset += size + 1;
    }
    if (offset !== objects.length) throw Error('Trailing Git object output');
  }
  if (history) {
    for (const name of git('log', '--all', '--format=', '--name-only', '-z').toString().split('\0').map(name => name.replace(/^\n+/, '')).filter(Boolean)) {
      if (!allowed(name)) throw Error('Private path exists in reachable Git history');
    }
  }
  if (!count) throw Error('No public source files checked');
  console.log(`Publication audit passed: ${count} files, ${(total / 1024 ** 2).toFixed(1)} MiB; contents never printed.`);
}

export function releaseVersion(tag = process.env.RELEASE_TAG, directory = root) {
  const version = json(path.join(directory, 'package.json')).version;
  const cargo = readRegular(path.join(directory, 'Cargo.toml'), 1024 ** 2).toString();
  const workspace = cargo.split('[workspace.package]')[1]?.split(/\n\[/)[0];
  const cargoVersion = workspace?.match(/^version\s*=\s*"([^"]+)"\s*$/m)?.[1];
  if (!/^v\d+\.\d+\.\d+$/.test(tag || '') || tag !== `v${version}` || cargoVersion !== version) throw Error('Version tag must match package and Cargo workspace versions');
  return tag;
}

export function executableKind(data) {
  if (data.length < 64) throw Error('Truncated native executable');
  if (data.subarray(0, 6).equals(Buffer.from([127, 69, 76, 70, 2, 1])) && data.readUInt16LE(18) === 62) return 'linux';
  if (data.toString('ascii', 0, 2) === 'MZ') {
    const offset = data.readUInt32LE(60);
    if (offset >= 64 && offset <= data.length - 26 && data.toString('ascii', offset, offset + 4) === 'PE\0\0' && data.readUInt16LE(offset + 4) === 0x8664 && data.readUInt16LE(offset + 24) === 0x20b) return 'windows';
  }
  throw Error('Unexpected native executable format/architecture');
}

export function importedLibraries(data) {
  if (executableKind(data) !== 'windows') throw Error('Expected a Windows executable');
  const within = (offset, length) => Number.isSafeInteger(offset) && offset >= 0 && offset + length <= data.length;
  const header = data.readUInt32LE(60) + 24, sectionCount = data.readUInt16LE(header - 18), optionalSize = data.readUInt16LE(header - 4);
  if (!within(header, 128) || optionalSize < 128 || data.readUInt32LE(header + 108) < 2 || sectionCount > 96) throw Error('Invalid PE optional header');
  const sections = header + optionalSize;
  if (!within(sections, sectionCount * 40)) throw Error('Invalid PE section table');
  const fileOffset = address => {
    for (let index = 0; index < sectionCount; index++) {
      const section = sections + index * 40, start = data.readUInt32LE(section + 12);
      if (address >= start && address - start < data.readUInt32LE(section + 16)) return data.readUInt32LE(section + 20) + address - start;
    }
    throw Error('PE address outside its sections');
  };
  const importTable = data.readUInt32LE(header + 120), names = [];
  if (!importTable) return names;
  for (let descriptor = fileOffset(importTable); ; descriptor += 20) {
    if (!within(descriptor, 20) || names.length >= 1024) throw Error('Invalid PE import table');
    if (data.subarray(descriptor, descriptor + 20).every(byte => byte === 0)) return names;
    const start = fileOffset(data.readUInt32LE(descriptor + 12)), end = data.indexOf(0, start);
    if (end < 0 || end - start > 255 || end === start) throw Error('Invalid PE import name');
    names.push(data.toString('latin1', start, end));
  }
}

export function redistributableRuntimeImports(data) {
  return importedLibraries(data).filter(name => redistributableRuntime.test(name));
}

export function privatePathFinding(data) {
  for (let offset = 0; offset < data.length; offset += 65536) {
    const text = data.toString('latin1', offset, Math.min(data.length, offset + 65536 + 512));
    const match = /\/home\/[A-Za-z0-9_-]+\/|[A-Za-z]:\\Users\\[A-Za-z0-9_-]+\\/.exec(text);
    if (match) {
      const suffix = text.slice(match.index + match[0].length, match.index + match[0].length + 256);
      const kind = /^\.cargo[\\/](?:registry|git)[\\/]/.test(suffix) ? 'Cargo source'
        : /^\.rustup[\\/]toolchains[\\/]/.test(suffix) ? 'Rust toolchain' : 'other home-directory path';
      return { offset: offset + match.index, kind };
    }
  }
  return null;
}

export function verifiedAsset(directory, entry) {
  const name = safeRelative(entry.path), filename = path.join(directory, name);
  const relative = path.relative(fs.realpathSync(directory), fs.realpathSync(filename));
  if (relative.startsWith('..') || path.isAbsolute(relative)) throw Error('Asset escapes root');
  const data = readRegular(filename, 5 * 1024 ** 2);
  if (data.length !== entry.bytes || hash(data) !== entry.sha256) throw Error(`Locked player asset changed: ${name}`);
  return { name, data };
}

function dependencyNotices(stage, target) {
  const metadata = JSON.parse(capture('cargo', ['metadata', '--locked', '--offline', '--filter-platform', target, '--format-version', '1'], { maxBuffer: 64 * 1024 ** 2 }));
  const supplementsRoot = path.join(root, 'public/licenses/rust');
  const supplemental = new Map(json(path.join(supplementsRoot, 'index.json')).map(entry => [entry.package, entry.files]));
  // Cargo itself validates this lock first. Extract only its generated package checksums.
  const checksums = new Map(readRegular(path.join(root, 'Cargo.lock'), 8 * 1024 ** 2).toString().split('[[package]]').slice(1).map(block => {
    const value = name => block.match(new RegExp(`^${name} = "([^"\\n]+)"$`, 'm'))?.[1];
    return [`${value('name')}-${value('version')}`, value('checksum')];
  }));
  const packages = [];
  for (const pkg of metadata.packages.sort((a, b) => `${a.name}-${a.version}`.localeCompare(`${b.name}-${b.version}`))) {
    if (metadata.workspace_members.includes(pkg.id)) continue;
    const identifier = safeRelative(`${pkg.name}-${pkg.version}`), source = path.dirname(pkg.manifest_path), prefix = `licenses/rust/${identifier}`;
    const candidates = fs.readdirSync(source).map(name => path.join(source, name));
    for (const name of ['LICENSES', 'licenses']) {
      const directory = path.join(source, name);
      if (fs.existsSync(directory) && fs.lstatSync(directory).isDirectory() && !fs.lstatSync(directory).isSymbolicLink()) candidates.push(...fs.readdirSync(directory).map(file => path.join(directory, file)));
    }
    const collected = [];
    for (const filename of candidates.sort()) {
      const stat = fs.lstatSync(filename);
      if (!stat.isFile() || stat.isSymbolicLink() || !/^(?:LICENSE|LICENCE|COPYING|NOTICE|UNLICENSE|MIT|APACHE)/i.test(path.basename(filename))) continue;
      const name = `${prefix}/${path.relative(source, filename).split(path.sep).join('/')}`;
      write(stage, name, readRegular(filename, 2 * 1024 ** 2)); collected.push(name);
    }
    if (!collected.length) {
      for (const notice of supplemental.get(identifier) || []) {
        const name = `${prefix}/supplemental-${safeRelative(notice.path)}`;
        if (!collected.includes(name)) { write(stage, name, readRegular(path.join(supplementsRoot, notice.path), 2 * 1024 ** 2)); collected.push(name); }
      }
      if (!collected.length) throw Error(`Missing dependency notice: ${identifier}`);
      write(stage, `${prefix}/original-manifest.toml`, readRegular(pkg.manifest_path, 2 * 1024 ** 2));
      const archive = path.join(source, '../../..', 'cache', path.basename(path.dirname(source)), `${identifier}.crate`);
      const data = readRegular(archive, 32 * 1024 ** 2);
      if (!data.subarray(0, 3).equals(Buffer.from([31, 139, 8])) || hash(data) !== checksums.get(identifier)) throw Error('Dependency source differs from Cargo.lock');
      write(stage, `${prefix}/original-source.crate`, data);
    }
    packages.push({ name: pkg.name, version: pkg.version, license: pkg.license, authors: pkg.authors, repository: pkg.repository, notices: collected });
  }
  write(stage, 'licenses/rust/index.json', JSON.stringify(packages, null, 2) + '\n');
  write(stage, 'licenses/rust/supplemental-provenance.json', readRegular(path.join(supplementsRoot, 'index.json'), 2 * 1024 ** 2));
  console.log(`Collected dependency notices for ${packages.length} packages.`);
}

function checkDependencyNotices() {
  const temporary = fs.mkdtempSync(path.join(os.tmpdir(), 'vgc-notices-'));
  try {
    for (const target of ['x86_64-unknown-linux-gnu', 'x86_64-pc-windows-msvc']) {
      const destination = path.join(temporary, target); fs.mkdirSync(destination);
      dependencyNotices(destination, target);
      console.log(`Dependency notice collection passed: ${target}`);
    }
  } finally { fs.rmSync(temporary, { recursive: true, force: true }); }
}

export const archiveFormats = { 'x86_64-unknown-linux-gnu': '.tar.gz', 'x86_64-pc-windows-msvc': '.zip' };
const archiveSystems = { '.tar.gz': 'linux', '.zip': 'windows' };

export function archiveSuffix(name) {
  return name.endsWith('.tar.gz') ? '.tar.gz' : path.extname(name);
}

export function archiveSignature(header, suffix) {
  if (suffix === '.zip') return header.length >= 4 && header.subarray(0, 4).equals(Buffer.from([0x50, 0x4b, 0x03, 0x04]));
  if (suffix === '.tar.gz') return header.length >= 3 && header.subarray(0, 3).equals(Buffer.from([0x1f, 0x8b, 0x08]));
  return false;
}

function nativeSystem() {
  const system = { linux: 'linux', win32: 'windows' }[process.platform];
  if (!system) throw Error('Unsupported packaging host');
  return system;
}

function hostRelease() {
  const system = nativeSystem(), version = json(path.join(root, 'package.json')).version;
  if (!/^\d+\.\d+\.\d+$/.test(version)) throw Error('Invalid package version');
  const target = capture('rustc', ['-vV']).toString().match(/^host: (.+)$/m)?.[1];
  if (!/^[A-Za-z0-9_-]+$/.test(target || '') || !archiveFormats[target] || archiveSystems[archiveFormats[target]] !== system) throw Error('Unsupported native Rust target');
  return { system, version, target, stage: path.join(root, 'dist', `vgc-analyzer-${version}-${target}`) };
}

function archiveTool() {
  return process.platform === 'win32' ? path.join(process.env.SystemRoot || 'C:\\Windows', 'System32', 'tar.exe') : 'tar';
}

export function stageRuntime() {
  const { system, version, target, stage } = hostRelease();
  fs.mkdirSync(path.dirname(stage), { recursive: true }); fs.mkdirSync(stage);
  const digests = {};
  for (const binary of binaries) {
    const filename = binary + (system === 'windows' ? '.exe' : ''), data = readRegular(path.join(root, 'target/release', filename), 1536 * 1024 ** 2);
    if (executableKind(data) !== system) throw Error('Executable differs from packaging host');
    const finding = privatePathFinding(data);
    if (finding) throw Error(`${filename} contains an unremapped home path (${finding.kind}, byte ${finding.offset}); private path contents withheld`);
    digests[binary] = hash(data); write(stage, filename, data, true);
  }
  for (const name of notices) write(stage, name, readRegular(path.join(root, name), 2 * 1024 ** 2));
  const lock = json(path.join(root, 'scripts/showdown-assets.lock.json'));
  if (lock.version !== 1 || !Array.isArray(lock.files) || !lock.files.length || lock.files.length > 8000) throw Error('Invalid player lock structure');
  let total = 0;
  for (const entry of lock.files) {
    const { name, data } = verifiedAsset(path.join(root, 'public/showdown'), entry); total += data.length;
    if (total > 64 * 1024 ** 2) throw Error('Player resources exceed package limit');
    write(stage, `player-assets/${name}`, data);
  }
  dependencyNotices(stage, target);
  const info = { version, target, source_commit: git('rev-parse', 'HEAD').toString().trim(), binary_sha256: digests,
    glibc: system === 'linux' ? process.report.getReport().header.glibcVersionRuntime : null,
    gtk: system === 'linux' ? capture('pkg-config', ['--modversion', 'gtk+-3.0']).toString().trim() : null,
    webkitgtk: system === 'linux' ? capture('pkg-config', ['--modversion', 'webkit2gtk-4.1']).toString().trim() : null,
    verification: 'Native build; archive inspection and interactive coverage are recorded separately' };
  write(stage, 'BUILD-INFO.json', JSON.stringify(info, null, 2) + '\n');
  console.log(`Staged ${target} in ${path.relative(root, stage)}`);
}

function walk(directory) {
  const entries = [], pending = [directory];
  while (pending.length) {
    for (const entry of fs.readdirSync(pending.pop(), { withFileTypes: true })) {
      const filename = path.join(entry.parentPath, entry.name);
      entries.push(filename);
      if (entries.length > 50000) throw Error('Unexpected archive entry count');
      if (entry.isDirectory() && !entry.isSymbolicLink()) pending.push(filename);
    }
  }
  return entries;
}

function inspectTree(directory, system) {
  const suffix = system === 'windows' ? '.exe' : '', entries = walk(directory);
  const apps = entries.filter(filename => path.basename(filename) === `vgc-analyzer${suffix}`);
  if (apps.length !== 1 || apps[0] !== path.join(directory, `vgc-analyzer${suffix}`)) throw Error('Archive must hold one main executable at its root');
  for (const binary of binaries) {
    const filename = path.join(directory, binary + suffix), data = readRegular(filename, 1536 * 1024 ** 2);
    if (executableKind(data) !== system) throw Error(`${binary} is not a ${system} executable`);
    if (system === 'linux' && (fs.statSync(filename).mode & 0o111) === 0) throw Error(`${binary} lost its executable permission`);
    if (system !== 'windows') continue;
    const runtime = redistributableRuntimeImports(data);
    if (runtime.length) throw Error(`${binary} needs the Visual C++ Redistributable (${runtime.join(', ')}); link the C runtime statically`);
  }
  if (!fs.existsSync(path.join(directory, 'licenses/rust/index.json'))) throw Error('Archive lost dependency notices');
  for (const filename of entries) {
    const stat = fs.lstatSync(filename);
    if (stat.isSymbolicLink()) throw Error('Archive contains a symbolic link');
    if (unexpectedPackageEntry(path.relative(directory, filename).split(path.sep), stat.isDirectory())) throw Error('Private development material entered the archive');
  }
}

export function unexpectedPackageEntry(parts, isDirectory) {
  const base = parts.at(-1);
  if (parts.some((part, index) => part.startsWith('.') && (isDirectory || index < parts.length - 1))) return true;
  return /\.md$/i.test(base) && !installedMarkdown.has(base) && !parts.includes('licenses');
}

function inspectArchive(archive, suffix) {
  const stat = fs.lstatSync(archive);
  if (!stat.isFile() || stat.isSymbolicLink() || stat.size < 512 || stat.size >= 2 * 1024 ** 3) throw Error('Invalid archive type/size');
  const handle = fs.openSync(archive, 'r'), header = Buffer.alloc(8);
  try { fs.readSync(handle, header, 0, header.length, 0); } finally { fs.closeSync(handle); }
  if (!archiveSignature(header, suffix)) throw Error(`Invalid ${suffix} signature`);
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'vgc-archive-check-'));
  try {
    run(archiveTool(), ['-x', '-f', archive, '-C', directory]);
    inspectTree(directory, archiveSystems[suffix]);
  } finally { fs.rmSync(directory, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 }); }
}

export function packageArchive() {
  const { version, target, stage } = hostRelease(), suffix = archiveFormats[target];
  const entries = fs.readdirSync(stage).sort();
  if (!entries.length) throw Error('Nothing staged; run stage first');
  for (const entry of entries) safeRelative(entry);
  const upload = path.join(root, 'dist/upload'); fs.mkdirSync(upload, { recursive: true });
  const name = `vgc-analyzer-${version}-${target}${suffix}`, archive = path.join(upload, name);
  if (fs.existsSync(archive)) throw Error(`${name} already exists`);
  const options = suffix === '.zip' ? ['-a', '-c', '-f'] : ['--sort=name', '--owner=0', '--group=0', '--numeric-owner', '-c', '-z', '-f'];
  run(archiveTool(), [...options, archive, '-C', stage, ...entries]);
  inspectArchive(archive, suffix);
  const data = readRegular(archive, 2 * 1024 ** 3 - 1);
  write(upload, `SHA256SUMS-${target}.txt`, `${hash(data)}  ${name}\n`);
  console.log(`Verified archive: ${name}`);
}

export function verifiedDownloads(directory, tag) {
  const entries = fs.readdirSync(directory);
  if (entries.length > 32) throw Error('Unexpected release artifact count');
  const files = [], sums = [];
  for (const [target, suffix] of Object.entries(archiveFormats)) {
    const lines = readRegular(path.join(directory, `SHA256SUMS-${target}.txt`), 4096).toString().trim().split('\n');
    if (lines.length !== 1) throw Error('Incomplete native release matrix');
    const match = /^([0-9a-f]{64})  (vgc-analyzer-[A-Za-z0-9_.-]+)$/.exec(lines[0]);
    if (!match) throw Error('Invalid checksum entry');
    const [line, digest, name] = match;
    if (name !== `vgc-analyzer-${tag.slice(1)}-${target}${suffix}`) throw Error('Unexpected release artifact');
    const filename = path.join(directory, name), data = readRegular(filename, 2 * 1024 ** 3 - 1);
    if (data.length < 512 || hash(data) !== digest || !archiveSignature(data.subarray(0, 8), suffix)) throw Error('Release checksum mismatch');
    files.push(filename); sums.push(line);
  }
  return { files, sums };
}

export function releaseNotes(tag, storeUrl = '') {
  const extension = /^https:\/\/chromewebstore\.google\.com\/detail\/[A-Za-z0-9._-]+\/[a-p]{32}$/.test(storeUrl)
    ? `\n\nAutomatic Showdown capture needs the VGC Analyzer browser extension: ${storeUrl}` : '';
  return `VGC Analyzer ${tag} for Windows x64 (\`.zip\`) and Linux x64 (\`.tar.gz\`). Both are portable: extract the archive and run \`vgc-analyzer\`. From this version on, the app updates itself from **Settings**, and updating keeps your library. Verify the download against \`SHA256SUMS\` first.

Windows replay playback needs Microsoft Edge WebView2. Windows builds are unsigned, so SmartScreen may show "Windows protected your PC". Linux needs GTK 3, WebKitGTK 4.1, libxkbcommon-x11, Vulkan and OpenSSL from your distribution. See the README for details.${extension}
`;
}

function publish() {
  const tag = releaseVersion(), directory = path.join(root, 'dist/upload'), { files, sums } = verifiedDownloads(directory, tag);
  const checksum = path.join(directory, 'SHA256SUMS'), notes = path.join(directory, 'release-notes.md');
  fs.writeFileSync(checksum, sums.sort().join('\n') + '\n');
  fs.writeFileSync(notes, releaseNotes(tag, process.env.VGC_COMPANION_STORE_URL));
  const existing = spawnSync('gh', ['release', 'view', tag, '--json', 'isDraft'], { cwd: root, encoding: 'utf8' });
  if (existing.error) throw existing.error;
  if (existing.status !== 0) run('gh', ['release', 'create', tag, '--verify-tag', '--draft', '--title', `VGC Analyzer ${tag}`, '--notes-file', notes]);
  else if (!JSON.parse(existing.stdout).isDraft) throw Error('Version already published; use a new version tag');
  run('gh', ['release', 'upload', tag, ...files, checksum, '--clobber']);
  run('gh', ['release', 'edit', tag, '--draft=false', '--prerelease=false', '--latest', '--title', `VGC Analyzer ${tag}`, '--notes-file', notes]);
}

export function sourcePathMappings(home, workspace, platform = process.platform) {
  const mappings = [];
  for (const [source, destination] of [[home, '/build-home'], [workspace, '/src']]) {
    if (typeof source !== 'string' || /[\x00-\x1f]/.test(source)) throw Error('Invalid compiler path');
    const variants = new Set([source]);
    if (platform === 'win32') {
      // rustc remaps text, so native, forward-slash and extended paths differ.
      const native = path.win32.normalize(source).replace(/^\\\\\?\\/, '');
      if (!/^[A-Za-z]:\\/.test(native)) throw Error('Expected an absolute Windows build path');
      for (const drive of [native[0].toUpperCase(), native[0].toLowerCase()]) {
        const value = drive + native.slice(1);
        variants.add(value); variants.add(value.replaceAll('\\', '/'));
        variants.add('\\\\?\\' + value);
      }
    }
    for (const variant of variants) mappings.push([variant, destination]);
  }
  return mappings;
}

export function releaseRustFlags(mappings, platform = process.platform) {
  const flags = mappings.map(([source, destination]) => `--remap-path-prefix=${source}=${destination}`);
  if (platform === 'win32') flags.push('-Ctarget-feature=+crt-static');
  return flags.join('\x1f');
}

function releaseEnvironment() {
  const env = { ...process.env }, mappings = sourcePathMappings(os.homedir(), root);
  env.CARGO_ENCODED_RUSTFLAGS = releaseRustFlags(mappings); delete env.RUSTFLAGS;
  env.CC_SHELL_ESCAPED_FLAGS = '1';
  const compilerQuote = value => '"' + value.replaceAll('\\', '\\\\').replaceAll('"', '\\"') + '"';
  for (const key of ['CFLAGS', 'CXXFLAGS']) env[key] = mappings.map(([source, destination]) => compilerQuote(process.platform === 'win32' ? `/pathmap:${source}=${destination}` : `-ffile-prefix-map=${source}=${destination}`)).join(' ');
  env.CARGO_PROFILE_RELEASE_DEBUG = '0'; env.CARGO_PROFILE_RELEASE_STRIP = 'symbols';
  return env;
}

function build(args) {
  audit({ candidate: true }); run(process.execPath, ['scripts/prepare-player.mjs']);
  const env = releaseEnvironment();
  run('cargo', ['build', '--locked', '--release', '-p', 'vgc-desktop', ...binaries.flatMap(binary => ['--bin', binary]), ...(args.includes('--offline') ? ['--offline'] : [])], { env });
  if (!args.includes('--build-only')) { stageRuntime(); packageArchive(); }
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  const [command, ...args] = process.argv.slice(2);
  try {
    if (command === 'audit') audit({ candidate: args.includes('--candidate'), history: args.includes('--history') });
    else if (command === 'version') console.log(releaseVersion());
    else if (command === 'build') build(args);
    else if (command === 'test') run('cargo', ['test', '--locked', '--release', '--workspace', ...(args.includes('--offline') ? ['--offline'] : [])], { env: releaseEnvironment() });
    else if (command === 'stage') stageRuntime();
    else if (command === 'notices') checkDependencyNotices();
    else if (command === 'package') packageArchive();
    else if (command === 'publish') publish();
    else throw Error('Usage: node scripts/release.mjs audit|version|test|build|stage|notices|package|publish');
  } catch (error) { console.error(error.message); process.exitCode = 1; }
}
