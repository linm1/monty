# /// monty
# skip-cpython-windows = true
# ///
import struct


def err(func, *args, **kwargs):
    try:
        func(*args, **kwargs)
    except Exception as exc:
        return f'{type(exc).__name__}: {exc}'
    assert False, 'expected an exception'


# === calcsize: native alignment and standard sizes ===
sizes = [
    struct.calcsize(fmt) for fmt in ('', 'bq', 'qb', '=bq', '<bq', 'lL', '<lL', 'nNP', '3s2x', '10p', 'bi0q', 'h 2h')
]
assert sizes == [0, 16, 9, 9, 9, 16, 8, 24, 5, 10, 8, 6]

# === pack and unpack round trips ===
assert struct.pack('<hiq', -2, 3, -4) == b'\xfe\xff\x03\x00\x00\x00\xfc\xff\xff\xff\xff\xff\xff\xff'
assert struct.pack('>HIQ', 1, 2, 2**64 - 1) == b'\x00\x01\x00\x00\x00\x02' + b'\xff' * 8
assert struct.pack('bi', 1, 2) == b'\x01\x00\x00\x00\x02\x00\x00\x00'
assert struct.pack(b'!h', 1) == b'\x00\x01'
assert struct.pack('5s3s', b'ab', bytearray(b'abcdef')) == b'ab\x00\x00\x00abc'
assert struct.pack('3p', b'abcd') == b'\x02ab'
assert struct.pack('p0p0s', b'abc', b'x', b'y') == b'\x00'
assert struct.pack('300p', b'a' * 299)[:2] == b'\xffa'
assert struct.pack('c?b2x', b'x', [1], True) == b'x\x01\x01\x00\x00'
assert struct.pack('<fd', 1.5, -2) == b'\x00\x00\xc0?\x00\x00\x00\x00\x00\x00\x00\xc0'
assert struct.unpack('<Qq', b'\xff' * 16) == (18446744073709551615, -1)
assert struct.unpack('>bBhHiI', b'\x80\x80\x80\x00\x80\x00\x80\x00\x00\x00\x80\x00\x00\x00') == (
    -128,
    128,
    -32768,
    32768,
    -2147483648,
    2147483648,
)
assert struct.unpack('cc3s?x', b'abcde\x02\x09') == (b'a', b'b', b'cde', True)
assert struct.unpack('3p', b'\x09ab') == (b'ab',)
assert struct.unpack('<fd', struct.pack('<fd', 0.5, 0.1)) == (0.5, 0.1)
assert struct.unpack('', b'') == ()
assert str(struct.unpack('<d', b'\x00' * 6 + b'\xf8\x7f')[0]) == 'nan'

# === unpack_from ===
data = b'abcdefgh'
assert struct.unpack_from('<h', data) == (25185,)
assert struct.unpack_from('<h', data, 2) == struct.unpack_from('<h', buffer=data, offset=2) == (25699,)
assert struct.unpack_from('<i', data, -4) == (1751606885,)

# === errors ===
assert issubclass(struct.error, Exception) and not issubclass(struct.error, ValueError), 'direct Exception subclass'
assert [err(struct.pack, *args) for args in (('b', 200), ('B', -1), ('<h', 99999), ('q', 2**70), ('Q', 2**64))] == [
    "error: 'b' format requires -128 <= number <= 127",
    "error: 'B' format requires 0 <= number <= 255",
    "error: 'h' format requires -32768 <= number <= 32767",
    "error: 'q' format requires -9223372036854775808 <= number <= 9223372036854775807",
    "error: 'Q' format requires 0 <= number <= 18446744073709551615",
]
assert err(struct.pack, 'i', 'x') == 'error: required argument is not an integer'
assert err(struct.pack, 'i', 1.5) == 'error: required argument is not an integer'
assert err(struct.pack, 'd', 'x') == 'error: required argument is not a float'
assert err(struct.pack, 'f', 1e300) == 'OverflowError: float too large to pack with f format'
assert err(struct.pack, 'c', b'ab') == 'error: char format requires a bytes object of length 1'
assert err(struct.pack, 's', 'a') == "error: argument for 's' must be a bytes object"
assert err(struct.pack, 'ii', 1) == 'error: pack expected 2 items for packing (got 1)'
assert err(struct.pack) == 'TypeError: pack expected at least 1 argument, got 0'
assert err(struct.calcsize, 'y') == 'error: bad char in struct format'
assert err(struct.calcsize, '<n') == 'error: bad char in struct format'
assert err(struct.calcsize, '3') == 'error: repeat count given without format specifier'
assert err(struct.calcsize, '3 i') == 'error: bad char in struct format'
assert err(struct.calcsize, '99999999999999999999i') == 'error: total struct size too long'
assert err(struct.calcsize, 'é') == 'ValueError: non-ASCII character in struct format'
assert err(struct.calcsize, 5) == 'TypeError: Struct() argument 1 must be a str or bytes object, not int'
assert err(struct.unpack, '<i', b'abc') == 'error: unpack requires a buffer of 4 bytes'
assert err(struct.unpack, '<h', 'ab') == "TypeError: a bytes-like object is required, not 'str'"
assert err(struct.unpack_from, '<i', b'abcde', 3) == (
    'error: unpack_from requires a buffer of at least 7 bytes for unpacking 4 bytes at offset 3 '
    '(actual buffer size is 5)'
)
assert err(struct.unpack_from, '<i', data, -20) == 'error: offset -20 out of range for 8-byte buffer'
assert err(struct.unpack_from, '<i', data, -2) == 'error: not enough data to unpack 4 bytes at offset -2'


# === user conversions ===
class Num:
    def __index__(self):
        return 7

    def __float__(self):
        return 2.5


assert struct.pack('<hd', Num(), Num()) == struct.pack('<hd', 7, 2.5)
