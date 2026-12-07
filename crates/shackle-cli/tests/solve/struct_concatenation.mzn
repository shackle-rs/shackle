% `++` on structures: two tuples concatenate, two records merge, and the
% empty tuple `()` is the identity of merging. No int to float coercion of a
% field: MiniZinc doesn't coerce a tuple or record that isn't a literal, so the
% MiniZinc target would show `2` for a float field given `2`.
any: r = (b: 1) ++ (a: 2.5);
any: t = (1, 2) ++ (true,);
any: e = (a: 1) ++ ();
any: f = () ++ (a: 1) ++ (b: 2);
any: g = () ++ ();
record(int: a, bool: b): declared = (a: 1) ++ (b: true);
function tuple(int, int, int): extend(tuple(int, int): p) = p ++ (0,);
var 1..3: x;
any: v = (x: x) ++ (y: 3);
any: w = (x, 1) ++ (x + 1,);
constraint v.x + w.3 = 5;
output ["\(r) \(t) \(e) \(f) \(g) \(declared) \(extend((4, 5))) \(v) \(w)\n"];
