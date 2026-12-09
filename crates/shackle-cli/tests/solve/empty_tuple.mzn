% The empty tuple type `tuple()` and literal `()`. There are no empty records:
% `()` is the empty tuple, also as a record's field.
tuple(): x = ();
any: y = (foo: (), bar: 1);
array [1..2] of tuple(): ts = [(), ()];
tuple(int, tuple()): z = (3, ());
var 1..2: i;
constraint ts[i] = () /\ i = 2;
output ["\(x) \(y) \(ts) \(z) \(i)\n"];
