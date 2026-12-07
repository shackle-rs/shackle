% Access to 3-D, 4-D and 6-D arrays with three or more var indices: on the
% MicroZinc target, MiniZinc typed the comprehension of var index pairs with
% every tuple field var and couldn't find the function it was passed to.
% `p` and `s1` may be out of range; 1 solution, with
% `(p, q, r) = (2, 1, 2)`, `(a, b, c) = (2, 2, 1)` and `s = [2, 1, 1, 2, 1, 1]`
array [1..2, 1..2, 1..2] of var 1..8: x3 = array3d(1..2, 1..2, 1..2, [v | v in 1..8]);
array [1..2, 1..2, 1..2, 1..2] of var 1..16: x4 =
	array4d(1..2, 1..2, 1..2, 1..2, [v | v in 1..16]);
array [1..2, 1..2, 1..2, 1..2, 1..2, 1..2] of var 1..64: x6 =
	array6d(1..2, 1..2, 1..2, 1..2, 1..2, 1..2, [v | v in 1..64]);
var 0..2: p;
var 1..2: q;
var 1..2: r;
var 1..2: a;
var 1..2: b;
var 1..2: c;
array [1..6] of var 1..2: s;
var 0..2: s1;
constraint s1 = s[1];
constraint x3[p, q, r] = 6;
constraint x4[a, 2, b, c] = 15;
constraint x6[s1, s[2], s[3], s[4], s[5], s[6]] = 37;
output [
	"p = \(p); q = \(q); r = \(r); a = \(a); b = \(b); c = \(c); s = \(s);\n",
];
