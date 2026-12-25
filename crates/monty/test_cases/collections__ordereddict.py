import copy
import json
from collections import Counter, OrderedDict, defaultdict


def err(func, *args, **kwargs):
    try:
        func(*args, **kwargs)
    except Exception as exc:
        return f'{type(exc).__name__}: {exc}'
    assert False, 'expected an exception'


# === construction, type and repr ===
d = OrderedDict([('b', 1), ('a', 2)], c=3)
assert list(d.items()) == [('b', 1), ('a', 2), ('c', 3)]
assert repr(d) == "OrderedDict({'b': 1, 'a': 2, 'c': 3})"
assert repr(OrderedDict()) == 'OrderedDict()'
assert repr(OrderedDict) == "<class 'collections.OrderedDict'>"
assert (OrderedDict.__name__, type(d) is OrderedDict, isinstance(d, dict)) == ('OrderedDict', True, True)
assert OrderedDict({'x': 1}) == {'x': 1}
assert OrderedDict((k, k * 2) for k in 'ab') == OrderedDict(a='aa', b='bb')
assert OrderedDict.fromkeys('ab', 0) == OrderedDict(a=0, b=0)
assert type(OrderedDict.fromkeys('ab')) is OrderedDict

# === equality is order-sensitive only between two OrderedDicts ===
ab, ba = OrderedDict(a=1, b=2), OrderedDict(b=2, a=1)
assert (ab == ba, ab != ba, ab == dict(ba), dict(ba) == ab) == (False, True, True, True)
assert (ab == OrderedDict(a=1, b=3), ab == OrderedDict(a=1)) == (False, False)
assert (ab == Counter(b=2, a=1), ab == defaultdict(int, b=2, a=1)) == (True, True)

# === move_to_end ===
d.move_to_end('b')
assert list(d) == ['a', 'c', 'b']
d.move_to_end('b', last=False)
assert list(d.items()) == [('b', 1), ('a', 2), ('c', 3)]
d.move_to_end('c', False)
d.move_to_end('c', False)
assert (list(d), d['a'], d['b'], d['c'], len(d)) == (['c', 'b', 'a'], 2, 1, 3, 3)

# === popitem ===
assert (d.popitem(), d.popitem(last=False), d) == (('a', 2), ('c', 3), OrderedDict(b=1))
queue = OrderedDict.fromkeys(range(500))
drained = []
while queue:
    drained.append(queue.popitem(False)[0])
    if len(drained) == 100:
        queue['late'] = None
        queue.move_to_end(150, last=False)
assert drained == [*range(100), 150, *range(100, 150), *range(151, 500), 'late']

# === dict operations keep the type ===
assert type(ab.copy()) is type(copy.copy(ab)) is type(copy.deepcopy(ab)) is OrderedDict
assert type(ab | {'z': 1}) is type({'z': 1} | ab) is OrderedDict
ab |= {'z': 0}
ab['b'] = 9
del ab['a']
ab['a'] = 1
assert repr(ab) == "OrderedDict({'b': 9, 'z': 0, 'a': 1})"
assert (list(reversed(ab)), ab.pop('z'), ab.get('q'), 'b' in ab) == (['a', 'z', 'b'], 0, None, True)
assert json.dumps(ab) == '{"b": 9, "a": 1}'
match ab:
    case {'b': value}:
        assert value == 9

# === errors ===
assert err(OrderedDict().popitem) == "KeyError: 'dictionary is empty'"
assert err(ab.move_to_end, 'z') == "KeyError: 'z'"
assert err(ab.move_to_end) == "TypeError: move_to_end() missing required argument 'key' (pos 1)"
assert err(ab.move_to_end, 'a', 1, 2) == 'TypeError: move_to_end() takes at most 2 arguments (3 given)'
assert err(ab.popitem, 1, 2) == 'TypeError: popitem() takes at most 1 argument (2 given)'
assert err(ab.copy, 1) == 'TypeError: OrderedDict.copy() takes no arguments (1 given)'
assert err(OrderedDict, 5) == "TypeError: 'int' object is not iterable"
assert err(hash, ab) == "TypeError: unhashable type: 'collections.OrderedDict'"
assert err(lambda: ab.foo) == "AttributeError: 'collections.OrderedDict' object has no attribute 'foo'"

# === reordering during iteration ===
for view in (OrderedDict.keys, OrderedDict.values, OrderedDict.items, iter):
    for last in (True, False):
        moved = OrderedDict(a=1, b=2, c=3)
        iterator = iter(view(moved))
        next(iterator)
        moved.move_to_end('b', last=last)
        assert err(next, iterator) == 'RuntimeError: OrderedDict mutated during iteration'
        assert list(iterator) == []
# an iterator started after the move is unaffected
assert list(moved) == ['b', 'a', 'c']
# and a move that changes nothing does not count as one
for key, last in (('c', True), ('a', False)):
    unmoved = OrderedDict(a=1, b=2, c=3)
    iterator = iter(unmoved)
    next(iterator)
    unmoved.move_to_end(key, last=last)
    assert list(iterator) == ['b', 'c']
