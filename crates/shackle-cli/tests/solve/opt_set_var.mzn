% A `var opt set` keeps its domain, also in an array, and an absent one has one
% value: `s` is absent, {2} or {1, 2}, and `a` is fixed, so 3 solutions
var opt set of 1..2: s;
constraint occurs(s) -> 2 in deopt(s);
array [1..2] of var opt set of 1..3: a;
constraint absent(a[1]) /\ occurs(a[2]) /\ deopt(a[2]) = {3};
