const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const crypto = require('node:crypto');

const PASSWORD_FILE = path.join(os.homedir(), '.arunaki', 'dev-server-password');
const ENGINE_INFO_FILE = path.join(os.homedir(), '.arunaki', 'engine-info.json');

function create() {
  const username = process.env.ARUNAKI_SERVER_USERNAME || 'arunaki'
  const password = crypto.randomBytes(24).toString('base64url')

  let written = false
  try {
    fs.mkdirSync(path.dirname(PASSWORD_FILE), { recursive: true })
    fs.writeFileSync(PASSWORD_FILE, `${username}:${password}`, { encoding: 'utf8', mode: 0o600 })
    written = true
  } catch (e) {
    console.warn('[server-auth] could not write password file:', e.message)
  }

  return {
    username,
    password,
    written,
    file: PASSWORD_FILE,
    engineEnv: { Arunaki_SERVER_USERNAME: username, Arunaki_SERVER_PASSWORD: password },
    clientEnv: {
      VITE_ARUNAKI_SERVER_USER: username,
      VITE_ARUNAKI_SERVER_PASSWORD: password,
    },
    authorization: `Basic ${Buffer.from(`${username}:${password}`).toString('base64')}`,
  }
}

function read() {
  const [user, password] = fs.readFileSync(PASSWORD_FILE, 'utf8').trim().split(':')
  if (!user || !password) throw new Error('malformed password file')
  return { username: user, password }
}

module.exports = { PASSWORD_FILE, ENGINE_INFO_FILE, create, read }