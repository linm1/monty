from collections import OrderedDict, defaultdict, deque, namedtuple
from dataclasses import asdict, dataclass, field


@dataclass
class Var:
    name: str
    label: str = ''


@dataclass(frozen=True)
class Spec:
    main: Var
    vars: list[Var] = field(default_factory=list)
    extra: object = None


Pair = namedtuple('Pair', 'a b')

# === flat and nested ===
v = Var('AGE', 'Age')
assert asdict(v) == {'name': 'AGE', 'label': 'Age'}
spec = Spec(v, [Var('SEX')], {'k': (Var('A'), Pair(1, Var('B')))})
out = asdict(spec)
assert out == {
    'main': {'name': 'AGE', 'label': 'Age'},
    'vars': [{'name': 'SEX', 'label': ''}],
    'extra': {'k': ({'name': 'A', 'label': ''}, Pair(1, {'name': 'B', 'label': ''}))},
}
assert type(out['extra']['k'][1]) is Pair
assert repr(asdict(obj=v)) == "{'name': 'AGE', 'label': 'Age'}"

# === the result shares nothing mutable with the instance ===
source = Spec(v, [], [{1}, deque([2])])
copied = asdict(source)
source.extra[0].add(9)
source.vars.append(1)
assert (copied['extra'], copied['vars']) == ([{1}, deque([2])], [])

# === dict subclasses ===
dd = defaultdict(list, a=[Var('X')])
result = asdict(Spec(v, [], dd))['extra']
assert (result, type(result), result['new']) == ({'a': [{'name': 'X', 'label': ''}], 'new': []}, defaultdict, [])
assert type(asdict(Spec(v, [], OrderedDict(a=1)))['extra']) is OrderedDict

# === dict_factory reaches every level ===
assert asdict(Spec(v), dict_factory=lambda pairs: [k for k, _ in pairs]) == ['main', 'vars', 'extra']
nested = asdict(Spec(v), dict_factory=OrderedDict)
assert (type(nested), type(nested['main'])) == (OrderedDict, OrderedDict)
assert list(map(asdict, [v])) == [{'name': 'AGE', 'label': 'Age'}]

# === errors ===
for bad in (Var, 5, None, {'a': 1}):
    try:
        asdict(bad)
        assert False, 'expected TypeError'
    except TypeError as exc:
        assert str(exc) == 'asdict() should be called on dataclass instances'

loop = Spec(v, [])
loop.vars.append(loop)
try:
    asdict(loop)
    assert False, 'expected RecursionError'
except RecursionError:
    pass


def boom(pairs):
    raise ValueError(len(pairs))


try:
    asdict(v, dict_factory=boom)
    assert False, 'expected ValueError'
except ValueError as exc:
    assert exc.args == (2,)
