% `++` on types: two tuple types concatenate, two record types merge, and
% `tuple()` is the identity of merging, also through type aliases. The
% operands' domains bound the fields.
type R = record(int: a);
R ++ tuple(): s = (a: 3);
tuple() ++ record(int: a): t = (a: 4);
record(1..3: b) ++ R: u = (a: 5, b: 2);
type T = tuple(int) ++ tuple(bool);
T: v = (1, false);
var tuple(1..2) ++ var tuple(3..4): q;
var record(1..2: x) ++ var R: w;
constraint w.a = q.2 + 5;
output ["\(s) \(t) \(u) \(v) \(q) \(w)\n"];
