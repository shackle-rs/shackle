use expect_test::{Expect, expect};
use salsa::Setter;
use shackle_syntax::InputLang;

use crate::{
	Db, Item,
	db::CompilerDatabase,
	diagnostics::Errors,
	input::{InlineModelFile, InputFiles, ModelFile},
	typecheck::{accumulate_typecheck_diagnostics, typecheck},
};

#[salsa::tracked(returns(copy))]
fn compute_types(db: &dyn Db) {
	typecheck(db);
	accumulate_typecheck_diagnostics(db);
}

struct TypeTester {
	db: CompilerDatabase,
	preamble: ModelFile,
	file: ModelFile,
}

impl TypeTester {
	fn new() -> Self {
		let mut db = CompilerDatabase::default();
		let preamble = InlineModelFile::new(&db, "".to_owned(), InputLang::MiniZinc).into();
		let file = InlineModelFile::new(&db, "".to_owned(), InputLang::MiniZinc).into();
		let _ = InputFiles::get(&db)
			.set_files(&mut db)
			.to(vec![preamble, file]);
		Self { db, preamble, file }
	}

	fn set_model(&mut self, preamble: &str, model: &str) {
		let _ = self
			.preamble
			.unwrap_inline()
			.set_contents(&mut self.db)
			.to(preamble.to_owned());
		let _ = self
			.file
			.unwrap_inline()
			.set_contents(&mut self.db)
			.to(model.to_owned());
	}

	fn check_expression(&mut self, expr: &str, expected: Expect) {
		let ty = self.type_expression("", expr);
		expected.assert_eq(&ty);
	}

	fn check_expression_preamble(&mut self, preamble: &str, expr: &str, expected: Expect) {
		let ty = self.type_expression(preamble, expr);
		expected.assert_eq(&ty);
	}

	fn check_error(&mut self, model: &str, expected: Expect) {
		self.set_model("", model);
		let errors = compute_types::accumulated::<Errors>(&self.db);
		let result = errors
			.iter()
			.map(|e| e.to_string())
			.collect::<Vec<_>>()
			.join("\n");
		expected.assert_eq(&result);
	}

	/// Check that `model` reports exactly one error, whose title is `title`
	/// and whose message contains `msg`.
	fn check_error_message(&mut self, model: &str, title: &str, msg: &str) {
		self.set_model("", model);
		let errors = compute_types::accumulated::<Errors>(&self.db);
		let [error] = errors.as_slice() else {
			panic!("expected exactly one error, got {errors:#?}");
		};
		assert_eq!(error.to_string(), title);
		let debug = format!("{error:?}");
		assert!(
			debug.contains(msg),
			"error message does not contain '{msg}':\n{debug}"
		);
	}

	fn type_expression(&mut self, preamble: &str, expr: &str) -> String {
		self.set_model(preamble, &format!("any: _TEST_EXPR = {};", expr));
		let lowered = self.file.hir(&self.db);
		let item = lowered.items(&self.db).first().unwrap();
		let types = item.types(&self.db);
		let definition = match item {
			Item::Declaration(d) => d.declaration(&self.db).definition.unwrap(),
			x => unreachable!("{:?}", x),
		};
		types
			.get_expression(definition)
			.unwrap()
			.pretty_print(&self.db)
	}
}

#[test]
fn test_type_expressions() {
	let mut tester = TypeTester::new();
	tester.check_expression("true", expect!("bool"));
	tester.check_expression("false", expect!("bool"));
	tester.check_expression("1", expect!("int"));
	tester.check_expression("infinity", expect!("int"));
	tester.check_expression("1.5", expect!("float"));
	tester.check_expression(r#""foo""#, expect!("string"));
	tester.check_expression(r#"empty_annotation"#, expect!("ann"));
	tester.check_expression("[]", expect!("array [..] of .."));
	tester.check_expression("[1, 2, 3]", expect!("array [int] of int"));
	tester.check_expression("[1, 2.5]", expect!("array [int] of float"));
	tester.check_expression("[|1, 2|3, 4|]", expect!("array [int, int] of int"));
	tester.check_expression(r#"["foo", 1]"#, expect!("array [int] of error"));
	tester.check_expression("{1, 3}", expect!("set of int"));
	tester.check_expression("{1.5, 3}", expect!("set of float"));
	tester.check_expression("{}", expect!("set of .."));
	tester.check_expression(r#"{"foo", 1}"#, expect!("set of error"));
	tester.check_expression("(1, 2.5)", expect!("tuple(int, float)"));
	tester.check_expression("(1, (2, 3.5))", expect!("tuple(int, tuple(int, float))"));
	tester.check_expression(
		r#"(a: 1, b: (c: 2.5, d: "foo"))"#,
		expect!("record(int: a, record(float: c, string: d): b)"),
	);
	tester.check_expression("[i | i in 1..3]", expect!("array [int] of int"));
	tester.check_expression(
		"let { var 1..3: x } in [i | i in [x, 2 * x]]",
		expect!("array [int] of var int"),
	);
	tester.check_expression(
		"let { var bool: p } in [i | i in 1..3 where p]",
		expect!("array [int] of var opt int"),
	);
	tester.check_expression("{i | i in 1..3}", expect!("set of int"));
	tester.check_expression(
		"let { var bool: p } in {i | i in 1..3 where p}",
		expect!("var set of int"),
	);
	tester.check_expression(
		"let { var set of 1..3: s } in {i | i in s}",
		expect!("var set of int"),
	);
	tester.check_expression("let { any: x = (1, 2) } in x.1", expect!("int"));
	tester.check_expression(
		"let { any: x = (1, (1.5, 2)) } in x.2",
		expect!("tuple(float, int)"),
	);
	tester.check_expression("let { any: x = (a: 1, b: 2) } in x.a", expect!("int"));
	tester.check_expression(
		"let { any: x = (a: 1, b: (c: 1.5, d: 2)) } in x.b",
		expect!("record(float: c, int: d)"),
	);
	tester.check_expression("if true then 1 else 2 endif", expect!("int"));
	tester.check_expression(
		"if true then [1] else [2] endif",
		expect!("array [int] of int"),
	);
	tester.check_expression(
		r#"
        let {
            var bool: p;
        } in if p then 1 else 2 endif
        "#,
		expect!("var int"),
	);
	tester.check_expression(
		r#"
        let {
            var bool: p;
        } in if p then [1] else [2] endif
        "#,
		expect!("array [int] of var int"),
	);
	tester.check_expression("[1, 2, 3][1]", expect!("int"));
	tester.check_expression(
		r#"
        let {
            var 1..3: i;
        } in [1, 2, 3][i]
        "#,
		expect!("var int"),
	);
	tester.check_expression("[1, 2, 3][..]", expect!("array [int] of int"));
	tester.check_expression("[|1, 2|3, 4|][.., 2]", expect!("array [int] of int"));
	tester.check_expression("[|1, 2|3, 4|][1, 2..]", expect!("array [int] of int"));
	tester.check_expression(
		r#"
        case 1 of
            1 => 1,
            2 => 1.5,
            _ => 3
        "#,
		expect!("float"),
	);
	tester.check_expression("lambda (int: x) => x", expect!("op(int: (int))"));
	tester.check_expression(
		"lambda var int: (var bool: x) => x",
		expect!("op(var int: (var bool))"),
	);
	tester.check_expression("let { var int: x; } in true", expect!("bool"));
	tester.check_expression(
		"let { constraint let { var bool: p } in p } in true",
		expect!("var bool"),
	);
	tester.check_expression("(lambda int: (int: x) => x)(1)", expect!("int"));
}

#[test]
fn test_let_promise_total() {
	let mut tester = TypeTester::new();
	let preamble = "annotation promise_total; var int: x; var bool: b;";
	for (expression, expected) in [
		("let { var int: y = x; } in true", expect!("var bool")),
		(
			"let { var int: y :: promise_total = x; } in true",
			expect!("bool"),
		),
		(
			"let { tuple(int, var int): y :: promise_total = (1, x); } in true",
			expect!("bool"),
		),
		(
			"let { var int: y :: promise_total = x; constraint b; } in true",
			expect!("var bool"),
		),
		(
			"let { var int: y :: promise_total = x; var int: z = x; } in true",
			expect!("var bool"),
		),
	] {
		tester.check_expression_preamble(preamble, expression, expected);
	}
}

#[test]
fn test_function_resolution() {
	let mut tester = TypeTester::new();
	tester.check_expression_preamble(
		r#"
        function bool: foo(bool);
        function int: foo(int);
        function var int: foo(var int);
        function bool: foo(int);
        "#,
		"foo(1)",
		expect!("int"),
	);
	tester.check_expression_preamble(
		r#"
        function bool: foo(bool);
        function int: foo(int);
        function var int: foo(var int);
        function bool: foo(int);
        var bool: p;
        "#,
		"foo(p)",
		expect!("var int"),
	);
	tester.check_expression_preamble(
		r#"
        function any $T: foo(any $T);
        var 1..3: x;
        "#,
		"foo(x)",
		expect!("var int"),
	);
	tester.check_expression_preamble(
		r#"
        function any $T: foo(any $T);
        function bool: foo(var bool);
        var bool: x;
        "#,
		"foo(x)",
		expect!("bool"),
	);
	tester.check_expression_preamble(
		r#"
        function var $$E: foo($$E);
        "#,
		"foo(123)",
		expect!("var int"),
	);
	tester.check_expression_preamble(
		r#"
        function var $$E: foo($$E);
        enum Foo = {A};
        "#,
		"foo(A)",
		expect!("var Foo"),
	);
	tester.check_expression_preamble(
		r#"
        function int: foo(int, float);
        function int: foo(float, int);
        "#,
		"foo(1, 1)",
		expect!("error"),
	);
	tester.check_expression_preamble(
		r#"
        function int: foo(int, float);
        function int: foo(float, int);
        function int: foo(float, float);
        "#,
		"foo(1, 1)",
		expect!("error"),
	);
	tester.check_expression_preamble(
		r#"
        function int: foo(int: x, string: y);
		"#,
		r#"foo(y: "y", x: 1)"#,
		expect!("int"),
	);
	tester.check_expression_preamble(
		r#"
        function int: foo(int: x, string: y = "y");
		"#,
		r#"foo(1)"#,
		expect!("int"),
	);
	tester.check_expression_preamble(
		r#"
        function int: foo(int: x, string: y = "y");
		"#,
		r#"foo(1, y: "z")"#,
		expect!("int"),
	);
	tester.check_expression_preamble(
		r#"
        function int: foo(int: x = 1, string: y = "y");
		"#,
		r#"foo()"#,
		expect!("int"),
	);
	tester.check_expression_preamble(
		r#"
        function int: foo(int: x = 1, string: y = "y");
		"#,
		r#"foo(y: "z")"#,
		expect!("int"),
	);
	tester.check_expression_preamble(
		r#"
        function int: foo(int: x, string: y = "y", float: z = 1.5);
		"#,
		r#"foo(z: 2.0, x: 4, y: "q")"#,
		expect!("int"),
	);
	tester.check_expression_preamble(
		r#"
        function int: foo(int: x, string: y = "y", float: z = 1.5);
		"#,
		r#"foo(z: 2.0, x: 4)"#,
		expect!("int"),
	);
	tester.check_expression_preamble(
		r#"
        function any $T: id(any $T: x);
		"#,
		r#"id(x: 1.5)"#,
		expect!("float"),
	);
	tester.check_expression_preamble(
		r#"
        function bool: foo(int: x);
        function int: foo(int: x) = 5;
		"#,
		r#"foo(1)"#,
		expect!("int"),
	);
	tester.check_expression_preamble(
		r#"
        function int: foo(int: x) = 5;
        function bool: foo(int: x);
		"#,
		r#"foo(1)"#,
		expect!("int"),
	);
	tester.check_expression_preamble(
		r#"
        function bool: foo($T: x);
        function int: foo($T: x) = 5;
		"#,
		r#"foo(1)"#,
		expect!("int"),
	);
	tester.check_expression_preamble(
		r#"
        function int: foo($T: x) = 5;
        function bool: foo($T: x);
		"#,
		r#"foo(1)"#,
		expect!("int"),
	);
}

#[test]
fn test_type_errors() {
	let mut tester = TypeTester::new();
	tester.check_error(
		r#"
		int: x = 1.5;
		"#,
		expect!("Type mismatch"),
	);
	tester.check_error(
		r#"
		array [float] of int: x;
		"#,
		expect!("Illegal type"),
	);
	tester.check_error(
		r#"
		[1]: x;
		"#,
		expect!("Type mismatch"),
	);
	tester.check_error(
		r#"
		any: x = [1, "two"];
		"#,
		expect!("Invalid array literal"),
	);
	tester.check_error(
		r#"
		any: x = nope;
		"#,
		expect!("Undefined identifier"),
	);
	tester.check_error(
		r#"
		function int: foo(int: x, int: y);
		any: z = foo(x: 1, x: 2);
		"#,
		expect!("Invalid function call"),
	);
	tester.check_error(
		r#"
		function int: foo(int: x, int: y = 2);
		any: z = foo(y: 3);
		"#,
		expect!("No matching function"),
	);
	tester.check_error(
		r#"
		function int: foo(int: x, int: y = 2);
		any: z = foo(1, x: 2);
		"#,
		expect!("No matching function"),
	);
	tester.check_error(
		r#"
		function int: foo(int: x, int: y = 2);
		any: z = foo(z: 3);
		"#,
		expect!("No matching function"),
	);
}

/// `++` on two tuples concatenates them, on two records merges them, and the
/// empty tuple is the identity of merging. It needs no `++` function item.
#[test]
fn test_struct_concatenation() {
	let mut tester = TypeTester::new();
	tester.check_expression("(1, 2) ++ (true,)", expect!("tuple(int, int, bool)"));
	tester.check_expression("(b: 1) ++ (a: 2.5)", expect!("record(float: a, int: b)"));
	tester.check_expression("(a: 1) ++ ()", expect!("record(int: a)"));
	tester.check_expression("() ++ (a: 1) ++ (b: 2)", expect!("record(int: a, int: b)"));
	tester.check_expression("() ++ ()", expect!("tuple()"));
	tester.check_expression("'++'((1,), (2,))", expect!("tuple(int, int)"));
	tester.check_expression_preamble(
		"var int: x;",
		"(x: x) ++ (y: 1)",
		expect!("record(var int: x, int: y)"),
	);
	tester.check_error_message(
		"any: x = (a: 1) ++ (b: 2, a: 3);",
		"Type mismatch",
		"both have the field 'a'",
	);
	// Not two structures `++` concatenates, so it resolves to a `++` overload
	tester.check_error_message(
		"any: x = (1, 2) ++ (a: 3);",
		"No matching function",
		"No function '++'(tuple(int, int), record(int: a))",
	);
	tester.check_error_message(
		"opt tuple(int): o = (1,); any: x = o ++ (2,);",
		"No matching function",
		"No function '++'(opt tuple(int), tuple(int))",
	);
}

/// `++` on types follows the same rule as on values (see
/// `test_struct_concatenation`), also through type aliases
#[test]
fn test_type_concatenation() {
	let mut tester = TypeTester::new();
	let check = |tester: &mut TypeTester, decl: &str, expected: Expect| {
		tester.check_expression_preamble(decl, "x", expected);
	};
	check(
		&mut tester,
		"tuple(int) ++ tuple(bool, 1..3): x;",
		expect!("tuple(int, bool, int)"),
	);
	check(
		&mut tester,
		"record(int: b) ++ record(float: a): x;",
		expect!("record(float: a, int: b)"),
	);
	check(
		&mut tester,
		"type R = record(int: a); R ++ tuple(): x;",
		expect!("record(int: a)"),
	);
	check(
		&mut tester,
		"tuple() ++ record(int: a): x;",
		expect!("record(int: a)"),
	);
	check(
		&mut tester,
		"type T = tuple(int) ++ tuple(bool); T: x;",
		expect!("tuple(int, bool)"),
	);
	check(
		&mut tester,
		"var tuple(1..2) ++ var tuple(3..4): x;",
		expect!("tuple(var int, var int)"),
	);
	tester.check_error_message(
		"record(int: a) ++ record(bool: a): x = (a: 1);",
		"Type mismatch",
		"both have the field 'a'",
	);
	tester.check_error_message(
		"tuple(int) ++ record(int: a): x = (a: 1);",
		"Type mismatch",
		"Cannot concatenate types 'tuple(int)' and 'record(int: a)'",
	);
	tester.check_error_message(
		"opt tuple(int) ++ tuple(): x = (1,);",
		"Type mismatch",
		"Cannot concatenate types 'opt tuple(int)' and 'tuple()'",
	);
	tester.check_error_message(
		"int ++ tuple(): x = 1;",
		"Type mismatch",
		"Cannot concatenate types 'int' and 'tuple()'",
	);
}

/// An enum constructor over the empty set literal has no argument type: with
/// `{}` of ints `A(3)` would be undefined, of another enum a type error
#[test]
fn test_enum_constructor_over_empty_set() {
	let mut tester = TypeTester::new();
	tester.check_error_message(
		"enum E = A({});",
		"Type cannot be determined",
		"can't be determined from an empty set",
	);
	tester.check_error_message(
		"enum F = {p}; enum E = A({}) ++ B(F);",
		"Type cannot be determined",
		"can't be determined from an empty set",
	);
	tester.check_error("set of int: S = {}; enum E = A(S);", expect!(""));
}

#[test]
fn test_class_typecheck() {
	let mut tester = TypeTester::new();
	// A class, an object introduction supplying its input record, and a field read
	tester.check_error(
		r#"
		class A (
			1..10: x;
			constraint x >= 1;
		);
		new A: a = (x: 3);
		constraint a.x = 3;
		"#,
		expect!(""),
	);
	// Inherited attributes are in scope in the subclass body and readable through it
	tester.check_error(
		r#"
		class A (1..10: x);
		class B extends A (1..10: y; constraint y >= x);
		new B: b = (x: 1, y: 2);
		constraint b.x + b.y = 3;
		"#,
		expect!(""),
	);
	// A class name in a value position denotes the set of its objects
	tester.check_error(
		r#"
		class A (1..10: x);
		set of new A: as = [(x: 1), (x: 2)];
		constraint forall (a in A) (a.x >= 1);
		"#,
		expect!(""),
	);
}

/// A set of references is given as a set in the model, but the members of a
/// `set of new` are given as an array of input records: records cannot form a
/// set, and two equal records must still introduce two objects.
#[test]
fn test_class_set_attribute_input() {
	let mut tester = TypeTester::new();
	tester.check_error(
		r#"
		class C (1..3: c);
		class A (set of C: rs; set of new C: cs);
		new C: c1 = (c: 1);
		new A: a = (rs: {c1, c1}, cs: [(c: 2), (c: 2)]);
		"#,
		expect!(""),
	);
	tester.check_error_message(
		r#"
		class C (1..3: c);
		class A (set of C: rs);
		new C: c1 = (c: 1);
		new A: a = (rs: [c1]);
		"#,
		"Type mismatch",
		"Expected 'record(set of C: rs)' but got 'record(array [int] of C: rs)'",
	);
}

/// The elements of a comprehension over a var set, or with a var `where`
/// clause, are var and optional. An array, tuple or record has no such type, as
/// only its elements or fields can be var.
#[test]
fn test_var_opt_structured_comprehension() {
	let mut tester = TypeTester::new();
	for (template, ty) in [
		("[i, i]", "array [int] of int"),
		("(i, i)", "tuple(int, int)"),
		("(a: i, b: i)", "record(int: a, int: b)"),
	] {
		tester.check_error_message(
			&format!("var set of 1..3: s; any: x = [{template} | i in s];"),
			"Illegal type",
			&format!("array [..] of var opt {ty}"),
		);
		tester.check_error_message(
			&format!("var bool: p; any: x = [{template} | i in 1..3 where p];"),
			"Illegal type",
			&format!("array [..] of var opt {ty}"),
		);
	}
	// Also through `A.x` on a var set of objects
	tester.check_error_message(
		r#"
		class A (array [1..2] of var 1..3: v);
		var set(1..2) of new A: as;
		any: x = A.v;
		"#,
		"Illegal type",
		"array [A] of var opt array [int] of var int",
	);
}

/// `opt` on a tuple or record type makes the tuple or record optional
#[test]
fn test_opt_structured_type() {
	let mut tester = TypeTester::new();
	tester.check_expression_preamble(
		"opt tuple(int, 1..3): t = <>;",
		"t",
		expect!("opt tuple(int, int)"),
	);
	tester.check_expression_preamble(
		"opt record(int: a): r = (a: 1);",
		"r",
		expect!("opt record(int: a)"),
	);
	tester.check_expression(
		"if true then (a: 1) else <> endif",
		expect!("opt record(int: a)"),
	);
}

/// `var` on a tuple or record type makes every field var, as in MiniZinc, which
/// doesn't allow arrays among the fields, nor types that can't be var
#[test]
fn test_var_structured_type() {
	let mut tester = TypeTester::new();
	tester.check_expression_preamble(
		"var tuple(1..3, set of 1..2, tuple(int)): t;",
		"t",
		expect!("tuple(var int, var set of int, tuple(var int))"),
	);
	tester.check_expression_preamble(
		"var record(par int: a, opt 1..2: b): r;",
		"r",
		expect!("record(var int: a, var opt int: b)"),
	);
	tester.check_error_message(
		"var tuple(array [1..2] of int): t;",
		"Illegal type",
		"var tuple(array [int] of int)",
	);
	tester.check_error_message(
		"var record(string: s): r;",
		"Illegal type",
		"var record(string: s)",
	);
}

/// An opt tuple or record can only have par fields, as in MiniZinc, so there is
/// no `var opt` tuple or record either
#[test]
fn test_opt_structured_type_with_var_field() {
	let mut tester = TypeTester::new();
	for (model, ty) in [
		("opt tuple(var int): t;", "opt tuple(var int)"),
		("var opt record(1..2: a): r;", "opt record(var int: a)"),
		(
			"opt tuple(int, tuple(var int)): t;",
			"opt tuple(int, tuple(var int))",
		),
		(
			"array [1..2] of opt record(var int: a): rs;",
			"opt record(var int: a)",
		),
		(
			"function opt tuple(var int): f(var int: x) = (x,);",
			"opt tuple(var int)",
		),
		(
			"var int: y; any: x = if true then (y, 1) else <> endif;",
			"opt tuple(var int, int)",
		),
		(
			"var int: y; any: x = [(a: y), <>];",
			"array [int] of opt record(var int: a)",
		),
	] {
		tester.check_error_message(model, "Illegal type", ty);
	}
}

/// An indexed comprehension over a class is indexed by the par class, also
/// when it iterates over a var set of the class, whose generator binds `var`
/// objects so that their attributes read as var.
#[test]
fn test_class_indexed_comprehension() {
	let mut tester = TypeTester::new();
	tester.check_expression_preamble(
		"class A (1..3: x); set of new A: as = [(x: 1), (x: 2)];",
		"[a: a.x | a in A]",
		expect!("array [A] of int"),
	);
	tester.check_expression_preamble(
		"class A (1..3: x); var set(1..2) of new A: as;",
		"[a: a.x | a in A]",
		expect!("array [A] of var opt int"),
	);
	tester.check_expression_preamble(
		"class A (1..3: x); var set(1..2) of new A: as;",
		"[a: a.x | a in A where a.x > 1]",
		expect!("array [A] of var opt int"),
	);
	tester.check_expression_preamble(
		"class A (1..3: x); var set(1..2) of new A: as;",
		"[(a, j): a.x + j | a in A, j in 1..2]",
		expect!("array [A, int] of var opt int"),
	);
	// Only the variable bound by the generator indexes by the par class: a
	// var object is not an index
	tester.check_error(
		r#"
		class A (1..3: x);
		var set(1..2) of new A: as;
		var A: chosen;
		any: ys = [chosen: 1 | i in 1..1];
		"#,
		expect!("Illegal type"),
	);
	tester.check_error(
		r#"
		class A (1..3: x);
		class B (A: r);
		var set(1..2) of new A: as;
		var new B: b;
		any: ys = [b.r: 1 | i in 1..1];
		"#,
		expect!("Illegal type"),
	);
}

#[test]
fn test_class_type_errors() {
	let mut tester = TypeTester::new();
	tester.check_error(
		r#"
		class A (1..10: x);
		new A: a = (x: 1);
		constraint a.nope = 1;
		"#,
		expect!("Invalid field access"),
	);
	// The object's definition is checked against the class's input record
	tester.check_error(
		r#"
		class A (1..10: x);
		new A: a = (x: "not an int");
		"#,
		expect!("Type mismatch"),
	);
	tester.check_error(
		r#"
		int: notAClass;
		new notAClass: a;
		"#,
		expect!("Type mismatch"),
	);
	// A computed attribute is part of storage but must not be supplied by the caller
	tester.check_error(
		r#"
		class A (1..10: x; 1..20: y = x + 1);
		new A: a = (x: 1, y: 2);
		"#,
		expect!("Type mismatch"),
	);
	// Objects may only be introduced at the top level
	tester.check_error(
		r#"
		class A (1..10: x);
		any: a = let { new A: b = (x: 1) } in b.x;
		"#,
		expect!([r#"
    Syntax Error
    Type mismatch"#]),
	);
}

/// `A.x` on a class name `A` is the attribute of every object, typed like
/// `[a: a.x | a in A]`.
#[test]
fn test_class_name_attribute_access() {
	let mut tester = TypeTester::new();
	tester.check_expression_preamble(
		"class A (1..3: x); set of new A: as = [(x: 1), (x: 2)];",
		"A.x",
		expect!("array [A] of int"),
	);
	tester.check_expression_preamble(
		"class A (1..3: x); var set(1..2) of new A: as;",
		"A.x",
		expect!("array [A] of var opt int"),
	);
	// A reference attribute, and an inherited one
	tester.check_expression_preamble(
		"class A (opt B: b); class B (1..3: y); set of new A: as = [(b: <>)];",
		"A.b",
		expect!("array [A] of opt B"),
	);
	tester.check_expression_preamble(
		"class A (1..3: x); class B extends A (1..3: y); set of new B: bs = [(x: 1, y: 2)];",
		"B.x",
		expect!("array [B] of int"),
	);
	// An array attribute gives an array of arrays
	tester.check_expression_preamble(
		"class A (array [1..2] of 1..3: xs); set of new A: as = [(xs: [1, 2])];",
		"A.xs",
		expect!("array [A] of array [int] of int"),
	);
	tester.check_error_message(
		r#"
		class A (1..3: x);
		set of new A: as = [(x: 1)];
		any: y = A.nope;
		"#,
		"Invalid field access",
		"No such field nope for 'A'",
	);
	tester.check_error_message(
		r#"
		class A (1..3: x);
		set of new A: as = [(x: 1)];
		any: y = A.id;
		"#,
		"Invalid field access",
		"The object id of 'A' is only used in data files and solutions",
	);
	// Only a class name: any other set of objects is not a record
	tester.check_error(
		r#"
		class A (1..3: x);
		set of new A: as = [(x: 1)];
		any: y = as.x;
		"#,
		expect!("Type mismatch"),
	);
}

/// `id` names an object in data files and solutions: a class cannot declare an
/// attribute with that name, and the model cannot read it.
#[test]
fn test_class_reserved_object_id() {
	let mut tester = TypeTester::new();
	tester.check_error_message(
		r#"
		class A (1..10: id);
		"#,
		"Invalid declaration",
		"'id' is reserved for the object id",
	);
	// Also when a subclass declares it
	tester.check_error_message(
		r#"
		class A (1..10: x);
		class B extends A (1..10: id);
		"#,
		"Invalid declaration",
		"'id' is reserved for the object id",
	);
	tester.check_error_message(
		r#"
		class A (1..10: x);
		new A: a = (x: 1);
		string: s = a.id;
		"#,
		"Invalid field access",
		"The object id of 'A' is only used in data files and solutions",
	);
	// Other missing attributes keep the generic message
	tester.check_error_message(
		r#"
		class A (1..10: x);
		new A: a = (x: 1);
		int: s = a.nope;
		"#,
		"Invalid field access",
		"No such field nope for 'A'",
	);
}

/// A var-reached class has its whole storage record varified, so reads of its
/// attributes are var wherever they appear — not only through a var handle.
/// Typing them par would let the body resolve calls to par overloads that no
/// longer apply once lowering hands them the var projection, which used to
/// surface as a panic in THIR instead of an error here.
#[test]
fn test_var_reached_class_attribute_reads_are_var() {
	let mut tester = TypeTester::new();
	// Bare attribute name in a class body constraint.
	tester.check_error(
		r#"
		predicate foo(int: x);
		class A (1..10: x; constraint foo(x));
		var new A: a;
		"#,
		expect!("No matching function"),
	);
	// Same read written through `this`, which is itself par.
	tester.check_error(
		r#"
		predicate foo(int: x);
		class A (1..10: x; constraint foo(this.x));
		var new A: a;
		"#,
		expect!("No matching function"),
	);
	// A computed attribute's definition is a class-body expression too.
	tester.check_error(
		r#"
		function int: idx(int: x) = x + 1;
		class A (1..10: x; int: y = idx(x));
		var new A: a;
		"#,
		expect!("No matching function"),
	);
	// An attribute inherited from a superclass, read in the subclass body.
	tester.check_error(
		r#"
		predicate foo(int: x);
		class A (1..10: x);
		class B extends A (1..10: y; constraint foo(x));
		var new B: b;
		"#,
		expect!("No matching function"),
	);
	// A par handle still projects out of the one var storage array, so the read
	// is var even though the handle is not.
	tester.check_error(
		r#"
		predicate foo(int: x);
		class A (1..10: x);
		var new A: a1;
		new A: a2 = (x: 3);
		constraint foo(a2.x);
		"#,
		expect!("No matching function"),
	);
	// A class reached only par keeps par attributes, so the same body is fine.
	tester.check_error(
		r#"
		predicate foo(int: x);
		class A (1..10: x; constraint foo(x));
		new A: a = (x: 3);
		"#,
		expect!(""),
	);
}

#[test]
fn test_needs_rhs() {
	let mut tester = TypeTester::new();
	tester.check_error(
		r#"
		tuple(int, var 1..3): x;
		"#,
		expect!("Invalid declaration"),
	);
	tester.check_error(
		r#"
		int: x :: output_only;
		"#,
		expect!("Invalid declaration"),
	);
	tester.check_error(
		r#"
		int: x = let {
			int: y;
		} in 1;
		"#,
		expect!("Invalid declaration"),
	);
	tester.check_error(
		r#"
		int: x = let {
			tuple(int, var 1..3): y;
		} in 1;
		"#,
		expect!("Invalid declaration"),
	);
}

#[test]
fn test_mix_output_only() {
	let mut tester = TypeTester::new();
	tester.check_error(
		r#"
		int: y :: output_only = 3;
		var int: x = y;
		"#,
		expect!("Type mismatch"),
	);
}
