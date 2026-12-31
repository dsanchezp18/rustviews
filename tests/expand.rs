use rustviews::expand;

#[test]
fn nested_loops_and_substitution() {
    let program = r#"
        ' comment
        %prefix = "ln"
        !last = 1 + 1
        for %x gdp cpi
            for !i = 1 to !last
                series {%prefix}_{%x}{!i} = log({%x}(-!i))  ' trailing comment
            next
        next
    "#;
    assert_eq!(
        expand(program, "").unwrap(),
        [
            "series ln_gdp1 = log(gdp(-1))",
            "series ln_gdp2 = log(gdp(-2))",
            "series ln_cpi1 = log(cpi(-1))",
            "series ln_cpi2 = log(cpi(-2))",
        ]
    );
}

#[test]
fn continuation_quotes_and_step() {
    let program = "for !i = 4 to 2 step -2\nequation eq{!i}.ls y c _\n  x\nnext\ntitle \"it's fine\"";
    assert_eq!(
        expand(program, "").unwrap(),
        ["equation eq4.ls y c x", "equation eq2.ls y c x", "title \"it's fine\""]
    );
}

#[test]
fn unsupported_control_flow_stops_with_line_number() {
    let error = expand("series y = 1\nwhile !a > 0\nwend", "").unwrap_err();
    assert_eq!(error, "line 2: 'while' is not supported yet");
}

#[test]
fn string_functions() {
    let program = r#"
        %list = @wsort("inv gdp cons")
        !n = @wcount(%list)
        for !i = 1 to !n
            %name = @word(%list, !i)
            %tag = @upper(@left(%name, 1)) + @mid(%name, 2) + "_" + @str(2000 + !i)
            series {%tag}
        next
        wfopen %path
        %file = @runpath + "data.csv"
        import {%file}
    "#;
    assert_eq!(
        expand(program, "/work/").unwrap(),
        [
            "series Cons_2001",
            "series Gdp_2002",
            "series Inv_2003",
            "wfopen %path",
            "import /work/data.csv",
        ]
    );
}

#[test]
fn subroutines_receive_and_return_values() {
    let program = r#"
        !n = 1
        call add(!n, "gdp")
        series y{!n}
        stop
        subroutine add(scalar !x, string %name)
            !x = !x + 1
            series {%name}{!x}
        endsub
    "#;
    assert_eq!(expand(program, "").unwrap(), ["series gdp2", "series y2"]);
}

#[test]
fn include_reads_from_the_program_folder() {
    let folder = std::env::temp_dir().join("rustviews_include_test");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("shared.prg"), "%x = \"gdp\"\n").unwrap();

    let program = "include shared\nseries {%x}";
    let folder = folder.display().to_string();
    assert_eq!(expand(program, &folder).unwrap(), ["series gdp"]);
}

#[test]
fn if_blocks_and_numeric_functions() {
    let program = r#"
        %freq = "q"
        !n = @sqrt(16) + 2^3
        for !i = 1 to 10
            if !i > 2 then
                exitloop
            endif
            if @upper(%freq) = "Q" and (!i = 1 or !n < 0) then
                series first{!n}
            else
                series other{!i}
            endif
        next
    "#;
    assert_eq!(
        expand(program, "").unwrap(),
        ["series first12", "series other2"]
    );
}

#[test]
fn conditions_on_workfile_objects_stop_the_program() {
    let error = expand("if @isobject(%a) then\nendif", "").unwrap_err();
    assert!(error.starts_with("line 1:"), "{error}");
}
