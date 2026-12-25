//! `collections.OrderedDict`: a `dict` tagged with the ordered `DictKind`.
//!
//! `dict` already keeps insertion order, so this module only adds the
//! constructor, `popitem(last=...)` and `move_to_end()`. Order-sensitive
//! equality and `repr` live with the other kinds in `types/dict.rs`.

use crate::{
    args::{ArgValues, FromArgs, KwargsValues},
    bytecode::{CallResult, VM},
    defer_drop,
    exception_private::{ExcType, ExcTypeExt, RunResult},
    heap::HeapObjectRead,
    types::{Dict, PyTrait, Tuple, dict::DictKind},
    value::Value,
};

/// Argument shape for `OrderedDict(source=(), /, **kwargs)`.
#[derive(FromArgs)]
#[from_args(name = "OrderedDict")]
struct OrderedDictArgs {
    #[from_args(pos_only, default)]
    source: Option<Value>,
    #[from_args(varkwargs)]
    extras: KwargsValues,
}

/// The `collections.OrderedDict` constructor. The source is consumed
/// synchronously, so an iterator that suspends to the host is refused.
pub(crate) fn ordered_dict_init(vm: &mut VM<'_>, args: ArgValues) -> RunResult<CallResult> {
    let OrderedDictArgs { source, extras } = OrderedDictArgs::from_args(args, vm)?;
    let mut dict = Dict::build_sync(vm, source, extras)?;
    dict.set_kind(DictKind::ordered());
    Ok(CallResult::Value(Value::allocate(dict, vm.heap)))
}

/// Argument shape for `OrderedDict.popitem(last=True)`.
#[derive(FromArgs)]
#[from_args(name = "popitem", style = c_named, at_most_total)]
struct PopitemArgs {
    #[from_args(default = Value::Bool(true))]
    last: Value,
}

/// `OrderedDict.popitem(last=True)`: removes a pair from either end.
pub(crate) fn ordered_dict_popitem<'h>(
    this: &HeapObjectRead<'h, Dict>,
    args: ArgValues,
    vm: &mut VM<'h>,
) -> RunResult<Value> {
    let PopitemArgs { last } = PopitemArgs::from_args(args, vm)?;
    defer_drop!(last, vm);
    let last = last.py_bool_sync(vm)?;
    match this.get_mut(vm.heap).pop_end(last) {
        Some((key, value)) => Ok(Tuple::two([key, value], vm.heap)),
        None => Err(ExcType::key_error_popitem_empty_ordered_dict()),
    }
}

/// Argument shape for `OrderedDict.move_to_end(key, last=True)`.
#[derive(FromArgs)]
#[from_args(name = "move_to_end", style = c_named, at_most_total)]
struct MoveToEndArgs {
    key: Value,
    #[from_args(default = Value::Bool(true))]
    last: Value,
}

/// `OrderedDict.move_to_end(key, last=True)`: raises `KeyError` for a missing key.
pub(crate) fn ordered_dict_move_to_end<'h>(
    this: &HeapObjectRead<'h, Dict>,
    args: ArgValues,
    vm: &mut VM<'h>,
) -> RunResult<Value> {
    let MoveToEndArgs { key, last } = MoveToEndArgs::from_args(args, vm)?;
    defer_drop!(key, vm);
    defer_drop!(last, vm);
    let last = last.py_bool_sync(vm)?;
    if let (Some(slot), _) = this.find_index_hash(key, vm)? {
        if last {
            this.get(vm.heap).check_growth(vm.heap.tracker())?;
        }
        this.get_mut(vm.heap).move_slot_to_end(slot, last);
        Ok(Value::None)
    } else {
        Err(ExcType::key_error(key, vm))
    }
}
