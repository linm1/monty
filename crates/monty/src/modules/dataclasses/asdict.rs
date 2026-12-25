//! `dataclasses.asdict()`, run as frozen Python so `dict_factory` and
//! descriptors can suspend to the host.

use super::{DataclassesFunctions, is_dataclass_class};
use crate::{
    args::{ArgValues, FromArgs},
    builtins::{Builtins, BuiltinsFunctions},
    bytecode::{CallResult, VM},
    exception_private::{ExcType, ExcTypeExt, RunResult},
    frozen::FrozenFunction,
    heap::{DropWithContext, HeapData},
    modules::{ModuleFunctions, copy::CopyFunctions},
    types::Type,
    value::Value,
};

/// CPython's `_asdict_inner`. `inner` re-enters this function through
/// [`asdict_inner`], which charges one recursion level for each nested value.
pub(crate) const ASDICT_SOURCE: &str = r"
def __monty_asdict(obj, dict_factory, inner, deepcopy, getattr, hasattr, issubclass, type, dict, list, tuple):
    cls = type(obj)
    if hasattr(cls, '__dataclass_fields__'):
        pairs = []
        for name in list(cls.__dataclass_fields__):
            pairs.append((name, inner(getattr(obj, name), dict_factory)))
        return dict_factory(pairs)
    if issubclass(cls, dict):
        pairs = []
        for key, value in list(obj.items()):
            pairs.append((inner(key, dict_factory), inner(value, dict_factory)))
        if hasattr(obj, 'default_factory'):
            return cls(obj.default_factory, pairs)
        return cls(pairs)
    if issubclass(cls, list) or issubclass(cls, tuple):
        items = []
        for value in list(obj):
            items.append(inner(value, dict_factory))
        if cls is list:
            return items
        if hasattr(obj, '_fields'):
            return cls(*items)
        return cls(items)
    return deepcopy(obj)
";

/// Argument shape for `asdict(obj, *, dict_factory=dict)`.
#[derive(FromArgs)]
#[from_args(name = "asdict", style = def)]
struct AsdictArgs {
    obj: Value,
    #[from_args(kw_only, default)]
    dict_factory: Option<Value>,
}

/// `asdict(obj, *, dict_factory=dict)` for an instance of a sandbox dataclass.
pub(super) fn asdict(vm: &mut VM<'_>, args: ArgValues) -> RunResult<CallResult> {
    let AsdictArgs { obj, dict_factory } = AsdictArgs::from_args(args, vm)?;
    let is_instance = match &obj {
        Value::Ref(id) => match vm.heap.get(*id) {
            HeapData::Instance(instance) => is_dataclass_class(instance.class(), vm),
            _ => false,
        },
        _ => false,
    };
    let dict_factory = dict_factory.unwrap_or_else(|| Value::from(Type::Dict));
    if is_instance {
        convert(obj, dict_factory, vm)
    } else {
        [obj, dict_factory].drop_with(vm);
        Err(ExcType::type_error("asdict() should be called on dataclass instances"))
    }
}

/// The frozen implementation's call back into itself: `_asdict_inner(obj, dict_factory)`.
pub(super) fn asdict_inner(vm: &mut VM<'_>, args: ArgValues) -> RunResult<CallResult> {
    let (obj, dict_factory) = args.get_two_args("_asdict_inner", vm.heap)?;
    if matches!(obj, Value::Ref(_)) {
        convert(obj, dict_factory, vm)
    } else {
        // Immediate values are immutable scalars, which `deepcopy` returns unchanged.
        dict_factory.drop_with(vm);
        Ok(CallResult::Value(obj))
    }
}

fn convert(obj: Value, dict_factory: Value, vm: &mut VM<'_>) -> RunResult<CallResult> {
    if let Err(err) = vm.check_frozen_recursion() {
        [obj, dict_factory].drop_with(vm);
        return Err(err.into());
    }
    let builtin = |function| Value::Builtin(Builtins::Function(function));
    vm.call_frozen_exact(
        FrozenFunction::Asdict,
        [
            obj,
            dict_factory,
            Value::ModuleFunction(ModuleFunctions::Dataclasses(DataclassesFunctions::AsdictInner)),
            Value::ModuleFunction(ModuleFunctions::Copy(CopyFunctions::Deepcopy)),
            builtin(BuiltinsFunctions::Getattr),
            builtin(BuiltinsFunctions::Hasattr),
            builtin(BuiltinsFunctions::Issubclass),
            Value::from(Type::Type),
            Value::from(Type::Dict),
            Value::from(Type::List),
            Value::from(Type::Tuple),
        ],
    )
}
