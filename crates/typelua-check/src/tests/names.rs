use super::check_source;
use crate::CheckErrorKind;

// These programs have no types, so only name errors count.
fn errors(source: &str) -> Vec<String> {
    let mut messages = Vec::new();
    for error in check_source(source) {
        let is_name_error = matches!(
            error.kind,
            CheckErrorKind::UndefinedVariable(_)
                | CheckErrorKind::AssignmentToConstant(_)
                | CheckErrorKind::UndefinedLabel(_)
                | CheckErrorKind::DuplicateLabel(_)
                | CheckErrorKind::JumpIntoScope { .. }
        );
        if is_name_error {
            messages.push(error.kind.to_string());
        }
    }
    messages
}

fn undefined(source: &str) -> Vec<String> {
    let mut names = Vec::new();
    for error in check_source(source) {
        if let CheckErrorKind::UndefinedVariable(name) = error.kind {
            names.push(name);
        }
    }
    names
}

#[test]
fn reports_undefined_variable() {
    assert_eq!(undefined("print(x)"), ["x"]);
}

#[test]
fn reports_every_use() {
    assert_eq!(undefined("f(a, a)"), ["f", "a", "a"]);
}

#[test]
fn knows_the_standard_library() {
    assert_eq!(
        undefined("print(string.format('%d', math.pi), pairs, _G, arg)"),
        Vec::<&str>::new()
    );
}

#[test]
fn local_is_known_after_its_declaration() {
    assert_eq!(undefined("local a, b = 1 print(a, b)"), Vec::<&str>::new());
    assert_eq!(undefined("print(a) local a = 1"), ["a"]);
}

#[test]
fn local_is_not_visible_in_its_own_value() {
    assert_eq!(undefined("local x = x"), ["x"]);
}

#[test]
fn assignment_to_an_undeclared_name_is_an_error() {
    assert_eq!(undefined("y = 1"), ["y"]);
    assert_eq!(undefined("a.b = 1"), ["a"]);
}

#[test]
fn global_is_known_after_its_declaration() {
    assert_eq!(undefined("global x = 1 x = x + 1"), Vec::<&str>::new());
    assert_eq!(undefined("global x, y print(x, y)"), Vec::<&str>::new());
    assert_eq!(undefined("print(x) global x"), ["x"]);
}

#[test]
fn global_is_visible_only_inside_its_block() {
    assert_eq!(undefined("do global x end x = 1"), ["x"]);
}

#[test]
fn global_star_declares_every_other_name() {
    assert_eq!(undefined("global * x = 1 print(y)"), Vec::<&str>::new());
    assert_eq!(undefined("x = 1 global *"), ["x"]);
    assert_eq!(undefined("do global * end x = 1"), ["x"]);
}

#[test]
fn field_and_method_names_are_not_variables() {
    assert_eq!(
        undefined("local t = {x = 1} print(t.x, t:m(), t.y.z)"),
        Vec::<&str>::new()
    );
}

#[test]
fn checks_keys_and_values_in_tables() {
    assert_eq!(
        undefined("local t = {k, [k] = v, n = v}"),
        ["k", "k", "v", "v"]
    );
}

#[test]
fn local_is_visible_only_inside_its_block() {
    assert_eq!(undefined("do local a = 1 print(a) end print(a)"), ["a"]);
    assert_eq!(undefined("if c then local a else print(a) end"), ["c", "a"]);
}

#[test]
fn inner_local_shadows_outer_one() {
    assert_eq!(
        undefined("local a = 1 do local a = a print(a) end"),
        Vec::<&str>::new()
    );
}

#[test]
fn loop_variables_are_visible_only_in_the_body() {
    assert_eq!(undefined("for i = 1, 2 do print(i) end print(i)"), ["i"]);
    assert_eq!(
        undefined("for k, v in pairs({}) do print(k, v) end print(v)"),
        ["v"]
    );
    assert_eq!(undefined("for i = i, 2 do end"), ["i"]);
}

#[test]
fn repeat_condition_sees_locals_of_the_body() {
    assert_eq!(
        undefined("repeat local done = true until done"),
        Vec::<&str>::new()
    );
}

#[test]
fn goto_can_jump_to_a_label_later_or_in_an_outer_block() {
    assert_eq!(
        errors("goto done do goto done end ::done::"),
        Vec::<String>::new()
    );
    assert_eq!(
        errors("for i = 1, 2 do if i then goto continue end ::continue:: end"),
        Vec::<String>::new()
    );
}

#[test]
fn goto_cannot_jump_into_the_scope_of_a_variable() {
    assert_eq!(
        errors("goto done local y = 1 ::done:: print(y)"),
        ["`goto done` jumps into the scope of `y`"]
    );
    assert_eq!(
        errors("do if true then goto skip end local v = 1 ::skip:: print(v) end"),
        ["`goto skip` jumps into the scope of `v`"]
    );
    assert_eq!(
        errors("::top:: local y = 1 if y then goto top end"),
        Vec::<String>::new()
    );
}

#[test]
fn a_label_that_closes_a_block_is_outside_its_scopes() {
    assert_eq!(
        errors("for i = 1, 2 do if i == 1 then goto continue end local v = i ::continue:: end"),
        Vec::<String>::new()
    );
    assert_eq!(
        errors("do goto a local z = 1 ::a:: ::b:: end"),
        Vec::<String>::new()
    );
    assert_eq!(
        errors("repeat if true then goto continue end local v = 1 ::continue:: until true"),
        ["`goto continue` jumps into the scope of `v`"]
    );
}

#[test]
fn reports_goto_without_a_visible_label() {
    assert_eq!(
        errors("goto missing do ::inner:: end goto inner"),
        ["undefined label `missing`", "undefined label `inner`"]
    );
}

#[test]
fn reports_duplicate_labels() {
    assert_eq!(
        errors("::a:: ::a:: do ::a:: end"),
        ["duplicate label `a`", "duplicate label `a`"]
    );
}

#[test]
fn inner_label_may_come_before_an_outer_one_with_the_same_name() {
    assert_eq!(errors("do goto a ::a:: end ::a::"), Vec::<String>::new());
}

#[test]
fn knows_env() {
    assert_eq!(undefined("local print = _ENV.print"), Vec::<&str>::new());
}

#[test]
fn errors_come_in_source_order() {
    assert_eq!(
        errors("print(x) goto nowhere print(y)"),
        [
            "undefined variable `x`",
            "undefined label `nowhere`",
            "undefined variable `y`"
        ]
    );
}

#[test]
fn parameters_are_visible_only_in_the_body() {
    assert_eq!(
        undefined("local function f(a, ...) return a, ... end print(a)"),
        ["a"]
    );
}

#[test]
fn local_function_can_call_itself() {
    assert_eq!(
        undefined("local function f() return f() end"),
        Vec::<&str>::new()
    );
    assert_eq!(undefined("local f = function() return f() end"), ["f"]);
}

#[test]
fn function_statement_assigns_a_declared_variable() {
    assert_eq!(undefined("function g() end"), ["g"]);
    assert_eq!(
        undefined("local g function g() return g() end"),
        Vec::<&str>::new()
    );
    assert_eq!(undefined("function t.m() end"), ["t"]);
}

#[test]
fn global_function_can_call_itself() {
    assert_eq!(
        undefined("global function g() return g() end g()"),
        Vec::<&str>::new()
    );
}

#[test]
fn named_vararg_is_visible_in_the_body() {
    assert_eq!(
        undefined("local function f(...rest) return rest end print(rest)"),
        ["rest"]
    );
}

fn constants(source: &str) -> Vec<String> {
    let mut names = Vec::new();
    for error in check_source(source) {
        if let CheckErrorKind::AssignmentToConstant(name) = error.kind {
            names.push(name);
        }
    }
    names
}

#[test]
fn reports_assignment_to_constants() {
    assert_eq!(constants("local a <const> = 1 a = 2"), ["a"]);
    assert_eq!(constants("local a <close> = nil a = 2"), ["a"]);
    assert_eq!(constants("global <const> a, b a, b = 1, 2"), ["a", "b"]);
    assert_eq!(constants("local f <const> = 1 function f() end"), ["f"]);
}

#[test]
fn global_const_star_makes_other_names_read_only() {
    assert_eq!(constants("global<const> * print = nil"), ["print"]);
    assert_eq!(
        constants("global<const> * global x x = print"),
        Vec::<&str>::new()
    );
}

#[test]
fn declared_name_wins_over_global_star() {
    assert_eq!(constants("local a <const> = 1 global * a = 2"), ["a"]);
    assert_eq!(
        constants("local a <const> = 1 do local a = 2 a = 3 end"),
        Vec::<&str>::new()
    );
}

#[test]
fn first_loop_variable_is_read_only() {
    assert_eq!(constants("for i = 1, 2 do i = 3 end"), ["i"]);
    assert_eq!(constants("for k, v in pairs({}) do k, v = 1, 2 end"), ["k"]);
    assert_eq!(
        constants("for i = 1, 2 do local i = i i = 3 end"),
        Vec::<&str>::new()
    );
}

#[test]
fn methods_get_self() {
    assert_eq!(
        undefined("local t = {} function t:m() return self end"),
        Vec::<&str>::new()
    );
    assert_eq!(
        undefined("local t = {} function t.m() return self end"),
        ["self"]
    );
}

#[test]
fn functions_see_outer_locals() {
    assert_eq!(
        undefined("local a = 1 local f = function() return a end"),
        Vec::<&str>::new()
    );
}

#[test]
fn labels_are_not_visible_in_inner_functions() {
    assert_eq!(
        errors("::a:: local f = function() goto a end"),
        ["undefined label `a`"]
    );
    assert_eq!(
        errors("::a:: local f = function() ::a:: end"),
        Vec::<String>::new()
    );
}

#[test]
fn annotated_parameters_are_declared() {
    assert_eq!(
        undefined("local function f(a: number, ...rest: string) return a, rest, b end"),
        ["b"]
    );
}

#[test]
fn names_inside_a_cast_are_checked() {
    assert_eq!(undefined("local x = y as number"), ["y"]);
}

#[test]
fn names_in_types_are_not_variables() {
    assert_eq!(
        undefined("type Point = { x: Missing }\nlocal p: Point = {} as Other"),
        Vec::<&str>::new()
    );
}
