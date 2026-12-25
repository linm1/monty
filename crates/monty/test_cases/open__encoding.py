# /// monty
# mount-fs = true
# skip-cpython-windows = true
# ///
import json
from pathlib import Path


def err(func, *args, **kwargs):
    try:
        func(*args, **kwargs)
    except Exception as exc:
        return f'{type(exc).__name__}: {exc}'
    assert False, 'expected an exception'


p = f'{root}/encoded.txt'
raw = b'caf\xe9\r\nx\xff\n'
Path(p).write_bytes(raw)

# === reading ===
with open(p, encoding='latin-1') as f:
    assert (f.read(), f.encoding) == ('café\nxÿ\n', 'latin-1')
assert open(p, encoding='iso-8859-1', newline='').read() == 'café\r\nxÿ\n'
assert [line for line in open(p, encoding='latin1')] == ['café\n', 'xÿ\n']
assert open(p, errors='replace').read() == 'caf\ufffd\nx\ufffd\n'
assert open(p, encoding='utf-8', errors='ignore').readlines() == ['caf\n', 'x\n']
assert open(p, 'r', encoding='ascii', errors='backslashreplace').readline() == 'caf\\xe9\n'
assert Path(p).open(encoding='latin-1').read(4) == 'café'
f = open(p, encoding='latin-1')
assert (f.readline(), f.seek(0), f.read(4), f.read()) == ('café\n', 0, 'café', '\nxÿ\n')

# === an undecodable byte raises, and the file can be used again ===
f = open(p, encoding='ascii')
message = "UnicodeDecodeError: 'ascii' codec can't decode byte 0xe9 in position 3: ordinal not in range(128)"
assert err(f.read) == message
assert err(open(p, errors='strict').read).startswith("UnicodeDecodeError: 'utf-8' codec can't decode"), 'strict'

# === writing ===
with open(p, 'w', encoding='latin-1') as f:
    assert (f.write('é\n'), f.write('ü')) == (2, 1)
assert Path(p).read_bytes() == b'\xe9\n\xfc'
with open(p, 'a', encoding='latin-1', newline='\r\n') as f:
    assert f.write('ß\n') == 2
assert Path(p).read_bytes() == b'\xe9\n\xfc\xdf\r\n'
with open(p, 'w', encoding='ascii', errors='replace') as f:
    f.write('aé')
assert Path(p).read_bytes() == b'a?'
with open(p, 'w', encoding='ascii') as f:
    assert err(f.write, 'é') == (
        "UnicodeEncodeError: 'ascii' codec can't encode character '\\xe9' in position 0: ordinal not in range(128)"
    )
    f.write('ok')
assert Path(p).read_bytes() == b'ok'
with open(p, 'w', encoding='latin-1') as f:
    json.dump({'k': 'é'}, f, ensure_ascii=False)
assert json.load(open(p, encoding='latin-1')) == {'k': 'é'}

# === utf-16 writes one byte order mark ===
with open(p, 'w', encoding='utf-16') as f:
    f.write('a')
    f.write('é')
assert Path(p).read_bytes() == b'\xff\xfea\x00\xe9\x00'
assert open(p, encoding='utf-16').read() == 'aé'
with open(p, 'a', encoding='utf-16-le') as f:
    f.write('b')
assert open(p, encoding='utf-16').read() == 'aéb'

# === argument errors ===
assert err(open, p, encoding='nope') == 'LookupError: unknown encoding: nope'
assert err(open, p, 'rb', encoding='utf-8') == "ValueError: binary mode doesn't take an encoding argument"
assert err(open, p, 'rb', errors='replace') == "ValueError: binary mode doesn't take an errors argument"
assert err(open, p, encoding=5) == "TypeError: open() argument 'encoding' must be str or None, not int"
assert err(open, p, errors=5) == "TypeError: open() argument 'errors' must be str or None, not int"

# === byte-order marks of bare utf-16 / utf-32 files ===
for encoding, mark, unit in (('utf-16', b'\xff\xfe', 2), ('utf-32', b'\xff\xfe\0\0', 4)):
    bom_path = root / 'bom.txt'
    with open(bom_path, 'w', encoding=encoding) as f:
        f.write('ab')
        f.write('cd')
    data = bom_path.read_bytes()
    assert (data.count(mark), open(bom_path, encoding=encoding).read()) == (1, 'abcd')
    # text files need the mark, unlike `bytes.decode()`, and `errors` cannot replace it
    bom_path.write_bytes(data[unit:])
    for errors in ('strict', 'replace'):
        f = open(bom_path, encoding=encoding, errors=errors)
        for _ in range(2):
            try:
                f.seek(0)
                f.read()
                assert False, 'expected UnicodeDecodeError'
            except UnicodeDecodeError as exc:
                reason = 'Stream does not start with BOM'
                assert str(exc) == f"'{encoding}' codec can't decode bytes in position 0-{unit - 1}: {reason}"

# === a failed decode leaves the handle usable ===
bad_path = root / 'bad.txt'
bad_path.write_bytes(b'\xff')
f = open(bad_path, encoding='ascii')
for _ in range(2):
    try:
        f.seek(0)
        f.read()
        assert False, 'expected UnicodeDecodeError'
    except UnicodeDecodeError as exc:
        assert str(exc) == "'ascii' codec can't decode byte 0xff in position 0: ordinal not in range(128)"
