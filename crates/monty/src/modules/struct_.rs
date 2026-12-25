//! Implementation of Python's `struct` module: `pack`, `unpack`, `unpack_from`, `calcsize` and `error`.
//!
//! A format is parsed into `(code, count)` items, never expanded, so a large
//! repeat count costs nothing until its size is checked against the memory
//! limit. Native mode (`@`) always uses the 64-bit Linux sizes and alignment,
//! so results do not depend on the host. See `limitations/struct.md`.

use monty_types::ResourceTracker;
use num_traits::ToPrimitive;

use crate::{
    args::{ArgValues, FromArgs},
    bytecode::VM,
    defer_drop,
    exception_private::{ExcType, ExcTypeExt, RunError, RunResult, SimpleException},
    heap::HEAP_ENTRY_SIZE,
    intern::StaticStrings,
    modules::ModuleFunctions,
    py_value::PyValue,
    types::{Bytes, LongInt, Module, PyTrait, Tuple, TupleVec, Type},
    value::{VALUE_SIZE, Value},
};

/// `struct` module functions, one variant per Python-visible function.
#[monty_macros::explicit_discriminants(checksum = 0xd74e_8df8_d6bd_8ef6)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::Display, serde::Serialize, serde::Deserialize)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum StructFunctions {
    Calcsize = 0,
    Pack = 1,
    Unpack = 2,
    UnpackFrom = 3,
}

const STRUCT_FUNCTIONS: &[(StaticStrings, StructFunctions)] = &[
    (StaticStrings::Calcsize, StructFunctions::Calcsize),
    (StaticStrings::Pack, StructFunctions::Pack),
    (StaticStrings::Unpack, StructFunctions::Unpack),
    (StaticStrings::UnpackFrom, StructFunctions::UnpackFrom),
];

/// Creates the `struct` module.
pub fn create_module(vm: &mut VM<'_>) -> Module {
    let mut module = Module::new(StaticStrings::Struct, vm.interns);
    module.set_attr(StaticStrings::Error, Value::from(Type::StructError), vm);
    for (name, func) in STRUCT_FUNCTIONS {
        module.set_attr(*name, Value::ModuleFunction(ModuleFunctions::Struct(*func)), vm);
    }
    module
}

/// Dispatches a call to a `struct` module function.
pub(super) fn call(vm: &mut VM<'_>, function: StructFunctions, args: ArgValues) -> RunResult<Value> {
    match function {
        StructFunctions::Calcsize => calcsize(vm, args),
        StructFunctions::Pack => pack(vm, args),
        StructFunctions::Unpack => unpack(vm, args),
        StructFunctions::UnpackFrom => unpack_from(vm, args),
    }
}

/// `calcsize(format, /)`.
fn calcsize(vm: &mut VM<'_>, args: ArgValues) -> RunResult<Value> {
    let format = args.get_one_arg("_struct.calcsize", vm.heap)?;
    defer_drop!(format, vm);
    let size = Layout::parse(format, vm)?.size;
    Ok(Value::Int(
        i64::try_from(size).map_err(|_| ExcType::overflow_c_ssize_t())?,
    ))
}

/// `pack(format, /, *values)`.
fn pack(vm: &mut VM<'_>, args: ArgValues) -> RunResult<Value> {
    let values: Vec<Value> = args.into_pos_only("struct.pack", vm.heap)?.collect();
    defer_drop!(values, vm);
    let Some((format, values)) = values.split_first() else {
        return Err(ExcType::type_error("pack expected at least 1 argument, got 0"));
    };
    let layout = Layout::parse(format, vm)?;
    if values.len() != layout.values {
        return Err(struct_error(format!(
            "pack expected {} items for packing (got {})",
            layout.values,
            values.len()
        )));
    }
    vm.heap.tracker().check_allocation(layout.size)?;
    let mut out = Vec::with_capacity(layout.size);
    let mut values = values.iter();
    for item in &layout.items {
        out.resize(item.offset, 0);
        match item.code {
            b'x' => {}
            b's' | b'p' => {
                let value = values.next().expect("value count checked above");
                pack_bytes(&mut out, item, value, vm)?;
            }
            _ => {
                for value in values.by_ref().take(item.count) {
                    pack_scalar(&mut out, item, layout.big_endian, value, vm)?;
                }
            }
        }
    }
    out.resize(layout.size, 0);
    Ok(Bytes::allocate(out, vm.heap))
}

/// `unpack(format, buffer, /)`: the buffer must have exactly the format's size.
fn unpack(vm: &mut VM<'_>, args: ArgValues) -> RunResult<Value> {
    let (format, buffer) = args.get_two_args("unpack", vm.heap)?;
    defer_drop!(format, vm);
    defer_drop!(buffer, vm);
    let layout = Layout::parse(format, vm)?;
    let data = buffer.try_as_buffer(vm)?;
    if data.len() == layout.size {
        layout.unpack(data, vm)
    } else {
        Err(struct_error(format!(
            "unpack requires a buffer of {} bytes",
            layout.size
        )))
    }
}

/// Argument shape for `unpack_from(format, /, buffer, offset=0)`.
#[derive(FromArgs)]
#[from_args(name = "unpack_from", style = c_named)]
struct UnpackFromArgs {
    #[from_args(pos_only)]
    format: Value,
    buffer: Value,
    #[from_args(default = Value::Int(0))]
    offset: Value,
}

/// `unpack_from(format, /, buffer, offset=0)`: a negative offset counts from the end.
fn unpack_from(vm: &mut VM<'_>, args: ArgValues) -> RunResult<Value> {
    let UnpackFromArgs { format, buffer, offset } = UnpackFromArgs::from_args(args, vm)?;
    defer_drop!(format, vm);
    defer_drop!(buffer, vm);
    defer_drop!(offset, vm);
    let layout = Layout::parse(format, vm)?;
    let offset = offset.as_int(vm)?;
    let data = buffer.try_as_buffer(vm)?;
    let (size, len) = (layout.size, data.len());
    let start = if offset < 0 {
        let back = usize::try_from(offset.unsigned_abs()).unwrap_or(usize::MAX);
        if back < size {
            return Err(struct_error(format!(
                "not enough data to unpack {size} bytes at offset {offset}"
            )));
        }
        len.checked_sub(back)
            .ok_or_else(|| struct_error(format!("offset {offset} out of range for {len}-byte buffer")))?
    } else {
        usize::try_from(offset).unwrap_or(usize::MAX)
    };
    match start.checked_add(size).and_then(|end| data.get(start..end)) {
        Some(data) => layout.unpack(data, vm),
        None => Err(struct_error(format!(
            "unpack_from requires a buffer of at least {} bytes for unpacking {size} bytes at offset {start} \
             (actual buffer size is {len})",
            start.saturating_add(size)
        ))),
    }
}

/// One format item: `count` consecutive values of `code`, or one value of
/// `count` bytes for `s` and `p`, or `count` pad bytes for `x`.
struct Item {
    code: u8,
    count: usize,
    /// Bytes per value.
    width: usize,
    /// Where the item starts, after alignment.
    offset: usize,
}

/// A parsed format string.
struct Layout {
    items: Vec<Item>,
    big_endian: bool,
    size: usize,
    /// How many Python values the format packs or unpacks.
    values: usize,
}

impl Layout {
    /// Parses a `str` or `bytes` format, with CPython's errors.
    fn parse(format: &Value, vm: &VM<'_>) -> RunResult<Self> {
        let tracker = vm.heap.tracker();
        match format.py_value(vm) {
            PyValue::Str(text) => {
                let text = text.as_str(vm);
                if text.is_ascii() {
                    Self::parse_text(text.as_bytes(), tracker)
                } else {
                    Err(ExcType::value_error("non-ASCII character in struct format"))
                }
            }
            PyValue::Bytes(bytes) => Self::parse_text(bytes.as_slice(vm), tracker),
            _ => Err(ExcType::type_error(format!(
                "Struct() argument 1 must be a str or bytes object, not {}",
                format.py_type_name(vm)
            ))),
        }
    }

    fn parse_text(text: &[u8], tracker: &ResourceTracker) -> RunResult<Self> {
        let (native, big_endian, codes) = match text.split_first() {
            Some((b'@', rest)) => (true, false, rest),
            Some((b'=' | b'<', rest)) => (false, false, rest),
            Some((b'>' | b'!', rest)) => (false, true, rest),
            _ => (true, false, text),
        };
        let mut layout = Self {
            items: Vec::new(),
            big_endian,
            size: 0,
            values: 0,
        };
        let mut count: Option<usize> = None;
        for &code in codes {
            if code.is_ascii_digit() {
                let digit = usize::from(code - b'0');
                let grown = count.unwrap_or(0).checked_mul(10).and_then(|n| n.checked_add(digit));
                count = Some(grown.ok_or_else(size_error)?);
            } else if !code.is_ascii_whitespace() {
                tracker.check_growth(layout.items.len(), layout.items.capacity(), size_of::<Item>())?;
                layout.push(code, count.take().unwrap_or(1), native)?;
            } else if count.is_some() {
                return Err(struct_error("bad char in struct format"));
            }
        }
        if count.is_some() {
            Err(struct_error("repeat count given without format specifier"))
        } else {
            Ok(layout)
        }
    }

    /// Appends one item, aligning it in native mode.
    fn push(&mut self, code: u8, count: usize, native: bool) -> RunResult<()> {
        let width = match code {
            b'x' | b'c' | b'b' | b'B' | b'?' | b's' | b'p' => 1,
            b'h' | b'H' => 2,
            b'i' | b'I' | b'f' => 4,
            b'l' | b'L' if !native => 4,
            b'l' | b'L' | b'q' | b'Q' | b'd' => 8,
            b'n' | b'N' | b'P' if native => 8,
            b'e' | b'F' | b'D' => {
                return Err(ExcType::not_implemented(format!(
                    "struct format '{}' is not yet supported",
                    char::from(code)
                ))
                .into());
            }
            _ => return Err(struct_error("bad char in struct format")),
        };
        let offset = if native {
            self.size.checked_next_multiple_of(width).ok_or_else(size_error)?
        } else {
            self.size
        };
        self.size = count
            .checked_mul(width)
            .and_then(|bytes| bytes.checked_add(offset))
            .filter(|size| isize::try_from(*size).is_ok())
            .ok_or_else(size_error)?;
        self.values += match code {
            b'x' => 0,
            b's' | b'p' => 1,
            _ => count,
        };
        self.items.push(Item {
            code,
            count,
            width,
            offset,
        });
        Ok(())
    }

    /// Preflights the whole result: a tuple slot for each value, plus the heap object
    /// behind each `bytes` and each integer above `i64::MAX`.
    fn check_unpack_cost(&self, data: &[u8], tracker: &ResourceTracker) -> RunResult<()> {
        let objects: usize = self
            .items
            .iter()
            .map(|item| match item.code {
                b's' | b'p' => 1,
                b'c' => item.count,
                b'Q' | b'L' | b'N' | b'P' if item.width == 8 => {
                    let top = if self.big_endian { 0 } else { 7 };
                    let bytes = &data[item.offset..item.offset + item.count * item.width];
                    bytes.as_chunks::<8>().0.iter().filter(|raw| raw[top] >= 0x80).count()
                }
                _ => 0,
            })
            .sum();
        let cost = objects
            .saturating_mul(HEAP_ENTRY_SIZE + VALUE_SIZE)
            .saturating_add(self.values.saturating_mul(VALUE_SIZE))
            .saturating_add(data.len());
        Ok(tracker.check_allocation(cost)?)
    }

    /// Reads every value from `data`, which holds exactly `self.size` bytes.
    fn unpack(&self, data: &[u8], vm: &VM<'_>) -> RunResult<Value> {
        self.check_unpack_cost(data, vm.heap.tracker())?;
        let mut values = TupleVec::with_capacity(self.values);
        for item in &self.items {
            let bytes = &data[item.offset..item.offset + item.count * item.width];
            match item.code {
                b'x' => {}
                b's' => values.push(Bytes::allocate(bytes.to_vec(), vm.heap)),
                b'p' => {
                    let text = bytes
                        .split_first()
                        .map_or(&[][..], |(&len, rest)| &rest[..usize::from(len).min(rest.len())]);
                    values.push(Bytes::allocate(text.to_vec(), vm.heap));
                }
                code => values.extend(
                    bytes
                        .chunks_exact(item.width)
                        .map(|raw| unpack_scalar(code, raw, self.big_endian, vm)),
                ),
            }
        }
        Ok(Tuple::allocate(values, vm.heap))
    }
}

/// Decodes one fixed-width value.
fn unpack_scalar(code: u8, raw: &[u8], big_endian: bool, vm: &VM<'_>) -> Value {
    let bits = raw.iter().enumerate().fold(0u64, |bits, (index, &byte)| {
        let place = if big_endian { raw.len() - 1 - index } else { index };
        bits | u64::from(byte) << (8 * place)
    });
    match code {
        b'c' => Bytes::allocate(raw.to_vec(), vm.heap),
        b'?' => Value::Bool(bits != 0),
        b'f' => Value::Float(f64::from(f32::from_bits(
            u32::try_from(bits).expect("four bytes fit in u32"),
        ))),
        b'd' => Value::Float(f64::from_bits(bits)),
        _ if is_signed(code) => {
            let shift = 64 - 8 * raw.len();
            Value::Int((bits << shift).cast_signed() >> shift)
        }
        _ => LongInt::value_from_u128(u128::from(bits), vm.heap),
    }
}

/// Encodes an `s` or `p` item, truncating or zero-padding to its size.
fn pack_bytes(out: &mut Vec<u8>, item: &Item, value: &Value, vm: &VM<'_>) -> RunResult<()> {
    let Some(data) = value.as_buffer(vm) else {
        return Err(struct_error(format!(
            "argument for '{}' must be a bytes object",
            char::from(item.code)
        )));
    };
    if item.code == b's' {
        out.extend_from_slice(&data[..data.len().min(item.count)]);
    } else if item.count > 0 {
        let len = data.len().min(item.count - 1);
        out.push(u8::try_from(len).unwrap_or(u8::MAX));
        out.extend_from_slice(&data[..len]);
    }
    out.resize(item.offset + item.count, 0);
    Ok(())
}

/// Encodes one fixed-width value.
fn pack_scalar(out: &mut Vec<u8>, item: &Item, big_endian: bool, value: &Value, vm: &mut VM<'_>) -> RunResult<()> {
    let bits = match item.code {
        b'c' => match value.as_buffer(vm) {
            Some(&[byte]) => u64::from(byte),
            _ => return Err(struct_error("char format requires a bytes object of length 1")),
        },
        b'?' => u64::from(value.py_bool_sync(vm)?),
        b'f' => {
            let number = pack_float(value, vm)?;
            #[expect(clippy::cast_possible_truncation, reason = "rounding to f32 is the format's meaning")]
            let single = number as f32;
            if single.is_infinite() && number.is_finite() {
                return Err(
                    SimpleException::new_msg(ExcType::OverflowError, "float too large to pack with f format").into(),
                );
            }
            u64::from(single.to_bits())
        }
        b'd' => pack_float(value, vm)?.to_bits(),
        code => pack_int(code, item.width, value, vm)?,
    };
    let bytes = bits.to_le_bytes();
    let bytes = &bytes[..item.width];
    if big_endian {
        out.extend(bytes.iter().rev());
    } else {
        out.extend_from_slice(bytes);
    }
    Ok(())
}

fn pack_float(value: &Value, vm: &mut VM<'_>) -> RunResult<f64> {
    value
        .py_float(vm)?
        .ok_or_else(|| struct_error("required argument is not a float"))
}

/// Range-checks an integer and returns its two's complement bits.
fn pack_int(code: u8, width: usize, value: &Value, vm: &mut VM<'_>) -> RunResult<u64> {
    let bits = 8 * u32::try_from(width).expect("a scalar has at most eight bytes");
    let (min, max) = if is_signed(code) {
        (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1)
    } else {
        (0, (1i128 << bits) - 1)
    };
    let index = value
        .py_index_impl_sync(vm)?
        .ok_or_else(|| struct_error("required argument is not an integer"))?;
    defer_drop!(index, vm);
    let number = match index {
        Value::Int(number) => Some(i128::from(*number)),
        Value::Bool(flag) => Some(i128::from(*flag)),
        other => other.as_long_int(vm).and_then(ToPrimitive::to_i128),
    };
    match number {
        Some(number) if (min..=max).contains(&number) => {
            let masked = number & ((1i128 << bits) - 1);
            Ok(u64::try_from(masked).expect("masked to at most 64 bits"))
        }
        _ => Err(struct_error(format!(
            "'{}' format requires {min} <= number <= {max}",
            char::from(code)
        ))),
    }
}

fn is_signed(code: u8) -> bool {
    matches!(code, b'b' | b'h' | b'i' | b'l' | b'q' | b'n')
}

fn size_error() -> RunError {
    struct_error("total struct size too long")
}

fn struct_error(message: impl Into<String>) -> RunError {
    SimpleException::new_msg(ExcType::StructError, message.into()).into()
}
