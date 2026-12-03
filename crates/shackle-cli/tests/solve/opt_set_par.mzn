% A set literal or comprehension given as an opt set occurs
opt set of int: t = {1, 2};
opt set of int: u = {i | i in 1..3 where i > 1};
opt set of int: v = <>;
output ["\(occurs(t)) \(occurs(u)) \(occurs(v)) \(card(deopt(t))) \(1 in deopt(u))\n"];
