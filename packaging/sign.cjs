// Sign only a reviewed Windows installer. Never distribute the private key.
const fs = require('node:fs');
const crypto = require('node:crypto');
const path = require('node:path');
const [key, installer] = process.argv.slice(2);
const { version } = require('../src-tauri/tauri.conf.json');
const name = `DSH-Desktop-${version}-x64-Setup.exe`;
if (!key || !installer || path.basename(installer) !== name)
  throw Error(`Usage: node packaging/sign.cjs PRIVATE_KEY ${name}`);
const bytes = fs.readFileSync(installer);
if (bytes.toString('ascii', 0, 2) !== 'MZ') throw Error('Expected a Windows executable');
const payload = Buffer.concat([Buffer.from(name + '\n'), bytes]);
const signature = crypto.sign(null, payload, fs.readFileSync(key));
const pub = fs.readFileSync(path.join(__dirname, '../src-tauri/update-public.pem'));
if (!crypto.verify(null, payload, pub, signature)) throw Error('Wrong signing key');
fs.writeFileSync(installer + '.sig', signature);
