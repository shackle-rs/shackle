opt int: missing = <>;
opt int: first = 1;
opt int: second = 2;
array [1..2] of opt int: xs = [<>, 3];

opt int: a = [1, 2][<>];
opt int: b = [1, 2][second];
opt int: c = xs[missing];
opt int: d = xs[first];
opt int: e = xs[second];

output ["\(a), \(b), \(c), \(d), \(e)\n"];
