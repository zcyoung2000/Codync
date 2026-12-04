#!/usr/bin/env python3
"""Run NSH validation without accessing the user's Host, account or HOME.

Usage: python3 tools/isolated-nsh.py <command> [args...]
Evidence and HOME are retained under .nsh/validation-native/.
"""
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / '.nsh' / 'validation-native'
EVIDENCE.mkdir(parents=True, exist_ok=True)
home = Path(tempfile.mkdtemp(prefix='home-', dir=EVIDENCE))
(home / '.codync').mkdir()
env = os.environ.copy()
real_home = Path.home()
env['RUSTUP_HOME'] = env.get('RUSTUP_HOME', str(real_home / '.rustup'))
env['CARGO_HOME'] = env.get('CARGO_HOME', str(real_home / '.cargo'))
for key in list(env):
    if key.startswith(('CODYNC_', 'CLERK_', 'ANTHROPIC_', 'OPENAI_', 'CLAUDE_', 'AWS_', 'GOOGLE_')):
        env.pop(key)
with socket.socket() as sock:
    sock.bind(('127.0.0.1', 0))
    port = sock.getsockname()[1]
env.update(NSH_REAL_HOME=str(real_home), HOME=str(home), CODYNC_HOME=str(home / '.codync'),
           CODYNC_PORT=str(port), CODYNC_URL=f'http://127.0.0.1:{port}',
           CODYNC_DISABLE_ACCOUNT_BOOTSTRAP='1', CODYNC_CLOUD='off',
           XDG_CONFIG_HOME=str(home / '.config'), XDG_DATA_HOME=str(home / '.local/share'),
           XDG_CACHE_HOME=str(home / '.cache'))
# NSH's downloaded compilers/runtimes are immutable build inputs, not user state.
cache = real_home / '.nsh'
if cache.is_dir():
    (home / '.nsh').mkdir()
    for child in cache.iterdir():
        if child.name in ('bin', 'runtime', 'runtimes', 'components', 'cache', 'tools'):
            (home / '.nsh' / child.name).symlink_to(child)
print(f'isolated HOME={home}; CODYNC_HOME={home / ".codync"}; port={port}', flush=True)
command = sys.argv[1:]
if not command:
    raise SystemExit('command required')
if command[0] == 'nsh':
    command[0] = str(real_home / '.local/bin/nsh')
raise SystemExit(subprocess.run(command, cwd=ROOT, env=env).returncode)
