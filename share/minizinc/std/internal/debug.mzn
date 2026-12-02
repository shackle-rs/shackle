% Return true, and report `message` as a compiler warning of the given kind
function bool: trace_warn(string: kind, string: message);
% Whether `b` holds, and if it doesn't, report `msg` as a warning of the given
% kind. Used for partial functions, which are undefined when `b` doesn't hold.
function bool: mzn_assert_warn(string: kind, bool: b, string: msg) :: mzn_inline_call_by_name =
	if b then true else let { constraint trace_warn(kind, msg) } in false endif;

test assert(bool: b, string: msg) :: mzn_inline_call_by_name = if b then true else abort(msg) endif;
function any $T: assert(bool: b, string: msg, any $T: x) :: mzn_inline_call_by_name =
	let { constraint assert(b, msg) } in x;
% TODO: Only needed for compatibility with old minizinc library
function array [$U] of any $T: assert(bool: b, string: msg, array [$U] of any $T: x)
	:: mzn_inline_call_by_name = let { constraint assert(b, msg) } in x;
