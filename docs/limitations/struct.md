# `struct`

`struct` provides `pack()`, `unpack()`, `unpack_from()`, `calcsize()` and `error`.

## Missing names

- `Struct`, `iter_unpack()` and `pack_into()` raise `AttributeError`.

## Formats

- `e`, `F` and `D` raise `NotImplementedError: struct format 'e' is not yet supported`.
- Native mode (`@`, or no prefix) always uses the 64-bit Linux sizes and alignment in little-endian order.
    CPython uses the host platform's, so `calcsize('l')` is 8 in Monty and 4 in CPython on Windows.
- `=` is always little-endian; CPython uses the host's byte order.

## Buffers

- Only `bytes` and `bytearray` are accepted as buffers and as `s`, `p` and `c` values for `unpack*()`.
    CPython also accepts `memoryview` and `array.array` as buffers.
- `pack('c', bytearray(b'x'))` is accepted; CPython requires `bytes`.
