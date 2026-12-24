"""Smoke test a `monty` binary with the exact command line the `sp_read` tool runs.

Usage: `python3 scripts/smoke_linux_binary.py <command prefix...>`, where the prefix is the binary path.
"""

import json
import subprocess
import sys
import tempfile
import time
from pathlib import Path

FLAGS = ['--max-memory', '1GB', '--max-turn-duration', '60', '-m']
# so a broken limit fails the run instead of hanging it
TIMEOUT = 120
SECRET = 'smoke-secret-7f3a'
DOC = {'name': 'héllo 中文 🎉', 'items': [1, 2, 3]}
READ_DOC = """\
import collections
import datetime
import json
import math
import re

doc = json.loads(open('/data/doc.json').read())
result = {
    'doc': doc,
    're': re.findall('[0-9]+', 'a1b22'),
    'date': (datetime.date(2024, 2, 28) + datetime.timedelta(days=1)).isoformat(),
    'sqrt': math.sqrt(144),
    'counts': dict(collections.Counter('abca')),
}
print(json.dumps(result, ensure_ascii=False))
"""
EXPECTED = {
    'doc': DOC,
    're': ['1', '22'],
    'date': '2024-02-29',
    'sqrt': 12.0,
    'counts': {'a': 2, 'b': 1, 'c': 1},
}


def run(prefix: list[str], root: Path, code: str) -> 'subprocess.CompletedProcess[bytes]':
    script = root / 'script.py'
    script.write_text(code, encoding='utf-8', newline='\n')
    command = [*prefix, *FLAGS, f'{root / "data"}::/data::ro', str(script)]
    return subprocess.run(command, check=False, capture_output=True, timeout=TIMEOUT)


def fails(prefix: list[str], root: Path, code: str, errors: dict[int, str]) -> None:
    """Run `code` and require a listed exit status, its error text on stderr and an empty stdout."""
    result = run(prefix, root, code)
    stderr = result.stderr.decode('utf-8', errors='replace')
    error = errors.get(result.returncode)
    report = f'{code!r}: exit {result.returncode}, stdout {result.stdout[:500]!r}, stderr {stderr[-2000:]!r}'
    assert error is not None and error in stderr, report
    assert result.stdout == b'' and SECRET not in stderr, report


def check(prefix: list[str], root: Path) -> None:
    data = root / 'data'
    data.mkdir()
    doc = data / 'doc.json'
    doc.write_text(json.dumps(DOC, ensure_ascii=False), encoding='utf-8', newline='\n')
    (root / 'secret.txt').write_text(SECRET, encoding='utf-8')

    result = run(prefix, root, READ_DOC)
    assert result.returncode == 0, f'exit {result.returncode}: {result.stderr!r}'
    assert json.loads(result.stdout.decode('utf-8')) == EXPECTED, result.stdout
    print('ok: reads doc.json and prints one JSON value')

    original = doc.read_bytes()
    for name in ('new.txt', 'doc.json'):
        error = f"PermissionError: [Errno 30] Read-only file system: '/data/{name}'"
        fails(prefix, root, f"open('/data/{name}', 'w').write('x')", {1: error})
    assert [p.name for p in data.iterdir()] == ['doc.json'] and doc.read_bytes() == original
    print('ok: the mount is read-only')

    for path, seen in (('/etc/passwd', '/etc/passwd'), ('/data/../secret.txt', '/secret.txt')):
        fails(prefix, root, f"print(open('{path}').read())", {1: f"PermissionError: Permission denied: '{seen}'"})
    print('ok: paths outside the mount are refused')

    link = data / 'link'
    # the relative target matters: absolute symlinks are refused even when they stay inside the mount
    for target in (root / 'secret.txt', Path('..', 'secret.txt')):
        try:
            link.symlink_to(target)
        except OSError:
            if sys.platform != 'win32':
                raise
            print('skipped: creating symlinks is not permitted')
            break
        try:
            error = "PermissionError: [Errno 13] Permission denied: '/data/link'"
            fails(prefix, root, "print(open('/data/link').read())", {1: error})
        finally:
            link.unlink()
    else:
        print('ok: symlinks cannot leave the mount')

    for code, error in (
        ("import os\nprint(os.getenv('PATH'))", "RuntimeError: 'os.getenv' is not supported in this environment"),
        ('import os\nprint(os.environ)', "RuntimeError: 'os.environ' is not supported in this environment"),
        ('import socket', "ModuleNotFoundError: No module named 'socket'"),
        ('import subprocess', "ModuleNotFoundError: No module named 'subprocess'"),
        ("import os\nos.system('id')", "AttributeError: module 'os' has no attribute 'system'"),
    ):
        fails(prefix, root, code, {1: error})
    print('ok: no environment, network or process access')

    start = time.monotonic()
    fails(prefix, root, 'while True:\n    pass', {1: 's > 60s'})
    elapsed = time.monotonic() - start
    assert 59 <= elapsed < 90, elapsed
    print(f'ok: an endless loop is stopped after {elapsed:.1f}s')

    # the soft limit raises `MemoryError`; the allocator's hard ceiling exits 65
    errors = {1: 'bytes > 1073741824 bytes', 65: 'exceeds the memory limit'}
    for code in (
        'x = []\ni = 0\nwhile True:\n    x.append(str(i) * 100_000)\n    i += 1',
        "x = 'a' * 10**10",
    ):
        fails(prefix, root, code, errors)
    print('ok: memory is limited')


def main() -> None:
    prefix = sys.argv[1:]
    if not prefix:
        sys.exit('usage: python3 scripts/smoke_linux_binary.py <command prefix...>')
    # Windows cannot launch a relative path written with forward slashes
    if Path(prefix[0]).is_file():
        prefix[0] = str(Path(prefix[0]).resolve())
    with tempfile.TemporaryDirectory() as root:
        check(prefix, Path(root))


if __name__ == '__main__':
    main()
