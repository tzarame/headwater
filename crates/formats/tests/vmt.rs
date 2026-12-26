use headwater_formats::keyvalues::{Value, find_block, find_text};
use headwater_formats::vmt::{Transform, Vmt, flag, number, texture_file, transform, vector};

fn parse(text: &str) -> Vmt {
    Vmt::parse(text.as_bytes()).unwrap()
}

#[test]
fn a_material_is_its_first_block() {
    let material = parse(
        r#"// note
"LightmappedGeneric"
{
	"$baseTexture" "models\test" // a single backslash is no escape
	$surfaceprop concrete
	$color "[1 .5 0]"
	$envmaptint [2 [$x360]
	$envmaptint [1 [!$x360]
	Proxies { Sine { min 0 } }
}"#,
    );
    assert_eq!(material.shader, "LightmappedGeneric");
    assert_eq!(material.text("$BASETEXTURE"), Some(r"models\test"));
    assert_eq!(material.text("$color"), Some("[1 .5 0]"));
    // What is for other machines is left out.
    assert_eq!(material.text("$envmaptint"), Some("[1"));
    assert_eq!(material.warnings, [""; 0]);
    let proxies = find_block(&material.pairs, "proxies").unwrap();
    assert!(find_block(proxies, "sine").is_some());

    // `$` elsewhere in brackets makes no condition in a material.
    let material = parse("a { b [x$] c [!$d] e }");
    assert_eq!(
        (material.text("b"), material.text("c")),
        (Some("[x$]"), Some("e"))
    );
}

#[test]
fn text_after_the_block_and_repeats_are_reported() {
    for tail in ["b { c d }", "word", "\"open", "{"] {
        let material = parse(&format!("a {{ x y }}\n{tail}"));
        assert_eq!(
            (material.shader.as_str(), material.text("x")),
            ("a", Some("y"))
        );
        assert_eq!(material.warnings.len(), 1, "{tail}");
        assert!(material.warnings[0].contains("after the first block"));
    }
    assert!(parse("a { x y } // comment\n").warnings.is_empty());

    let material = parse("a { $x 1\n $X 2 }");
    assert_eq!(material.text("$x"), Some("1"));
    assert!(material.warnings[0].contains("line 2") && material.warnings[0].contains("repeated"));
}

#[test]
fn unusable_texts_are_errors() {
    for (text, reason) in [
        ("", "no block"),
        ("a b", "no block"),
        ("a {", "not closed"),
        ("a { b { c d }", "not closed"),
        ("a { } }", "extra"),
        ("} a { }", "extra"),
        ("a { b }", "without a value"),
    ] {
        let error = Vmt::parse(text.as_bytes()).unwrap_err();
        assert!(error.contains(reason), "{text}: {error}");
    }
    let many = |count: usize| format!("a {{ b {{ {} }} }}", "c d ".repeat(count));
    assert!(Vmt::parse(many(1023).as_bytes()).is_ok());
    let error = Vmt::parse(many(1024).as_bytes()).unwrap_err();
    assert!(error.contains("too many"), "{error}");
}

#[test]
fn values_are_read_strictly() {
    assert_eq!((number(".5"), number(" -2 ")), (Some(0.5), Some(-2.0)));
    for text in ["", "x", "1 2", "nan", "inf", "-infinity", "1e99", "1x"] {
        assert_eq!(number(text), None, "{text}");
    }
    assert_eq!(
        (flag("0"), flag("1"), flag("2")),
        (Some(false), Some(true), Some(true))
    );
    assert_eq!(flag("yes"), None);

    for (text, expected) in [
        ("[1 0.5 0]", Some([1.0, 0.5, 0.0])),
        ("[ 1,.5,-3 ]", Some([1.0, 0.5, -3.0])),
        ("{255 51 0}", Some([1.0, 0.2, 0.0])),
        ("{ 510 0 0 }", Some([2.0, 0.0, 0.0])),
        ("0.25", Some([0.25; 3])),
        ("[4]", Some([4.0; 3])),
        ("[1 2]", None),
        ("[1 2 3 4]", None),
        ("[1 2 nan]", None),
        ("[1 2 3}", None),
        ("[", None),
        ("[]", None),
        ("1 2 3", None),
    ] {
        assert_eq!(vector::<3>(text), expected, "{text}");
    }

    let material = parse("a { $alpha much $frame 2 }");
    assert_eq!(material.value("$frame", number), Ok(Some(2.0)));
    assert_eq!(material.value("$color", number), Ok(None));
    let error = material.value("$alpha", number).unwrap_err();
    assert!(error.contains("$alpha") && error.contains("much"));
}

#[test]
fn transforms_keep_their_parts() {
    let expected = Transform::Parts {
        center: [0.5, 0.25],
        scale: [2.0, 1.0],
        rotate: 45.0,
        translate: [0.0, -0.5],
    };
    let text = "center .5 .25 scale 2 1 rotate 45 translate 0 -.5";
    assert_eq!(transform(text), Some(expected));
    let matrix = "[1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 7]";
    let Some(Transform::Matrix(values)) = transform(matrix) else {
        panic!("a matrix");
    };
    assert_eq!((values[0], values[15]), (1.0, 7.0));
    for text in [
        "",
        "scale 2 2",
        "center .5 .5 scale 1 1 rotate 0 translate 0",
        "center .5 .5 scale 1 1 rotate x translate 0 0",
        "center .5 .5 scale 1 1 scale 0 translate 0 0",
        "[1 2 3]",
        "[1]",
    ] {
        assert_eq!(transform(text), None, "{text}");
    }
}

#[test]
fn texture_names_lead_into_the_materials_folder() {
    for (name, expected) in [
        (r"Brick\Wall", "materials/Brick/Wall.vtf"),
        ("a/b.VTF", "materials/a/b.VTF"),
        ("a/b.vmt", "materials/a/b.vmt"),
        ("a.b", "materials/a.b.vtf"),
    ] {
        assert_eq!(texture_file(name).unwrap().to_string(), expected);
    }
    for name in ["", "../a", "/a", r"\a", "c:/a", "a/../../b"] {
        assert!(texture_file(name).is_err(), "{name}");
    }
}

#[test]
fn a_patch_changes_and_adds_parameters() {
    let mut material = parse(
        "LightmappedGeneric { $basetexture old $basetexture older $alpha 1 Proxies { Sine { min 0 } } }",
    );
    let patch = parse(
        r#"Patch
{
	include "materials/a.vmt"
	replace { $ALPHA 0.5 $glow 1 }
	insert { $alpha 0.25 $color 2 $BaseTexture new Proxies { sine { max 1 } Add { x y } } }
	$ignored 1
}"#,
    );
    assert_eq!(material.include(), None);
    let include = patch.include().unwrap().unwrap();
    assert_eq!(include.to_string(), "materials/a.vmt");

    material.warnings.clear();
    material.apply(patch).unwrap();
    assert_eq!(material.shader, "LightmappedGeneric");
    assert_eq!(material.text("$basetexture"), Some("new"));
    assert_eq!(material.text("$color"), Some("2"));
    // `replace` comes last, wherever it stands in the file.
    assert_eq!(material.text("$alpha"), Some("0.5"));
    // It also adds what was not there, but not silently.
    assert_eq!(material.text("$glow"), Some("1"));
    assert_eq!(material.warnings.len(), 1, "{:?}", material.warnings);
    assert!(material.warnings[0].contains("$glow"));
    assert_eq!(material.text("$ignored"), None);

    let proxies = find_block(&material.pairs, "proxies").unwrap();
    let sine = find_block(proxies, "sine").unwrap();
    assert_eq!(
        (find_text(sine, "min"), find_text(sine, "max")),
        (Some("0"), Some("1"))
    );
    assert!(find_block(proxies, "add").is_some());
    let blocks = material.pairs.iter();
    let blocks = blocks.filter(|pair| matches!(pair.value, Value::Block(_)));
    assert_eq!(blocks.count(), 1);
}

#[test]
fn patches_cannot_grow_a_material_without_limit() {
    let numbered = |name: &str| {
        let pairs: String = (0..1000).map(|n| format!("{name}{n} 0 ")).collect();
        pairs
    };
    let mut material = parse(&format!("a {{ {} }}", numbered("x")));
    let patch = parse(&format!("patch {{ insert {{ {} }} }}", numbered("y")));
    assert!(material.apply(patch).unwrap_err().contains("too many"));
}

#[test]
fn a_patch_needs_a_safe_include() {
    for text in [
        "patch { }",
        "patch { include ../a.vmt }",
        "patch { include { } }",
    ] {
        assert!(parse(text).include().unwrap().is_err(), "{text}");
    }
}

#[test]
fn blocks_for_our_graphics_cards_win_over_the_parameters() {
    let with = |text: &str| {
        let mut material = parse(text);
        material.apply_conditions();
        assert!(material.warnings.is_empty(), "{:?}", material.warnings);
        material
    };
    for (block, is_ours) in [
        (">=dx90", true),
        (">=DX90_20b", true),
        ("Water_DX9", true),
        ("water_dx90", true),
        ("Water_HDR_DX9", false),
        ("<dx90", false),
        ("<DX90_20b", false),
        ("Water_DX8", false),
        ("Water_DX80", false),
        ("Water_DX81", false),
        ("Water_DX7", false),
        ("Water_DX6", false),
        ("Water_DX60", false),
        ("Water_nobump_DX8", false),
    ] {
        // Before and after the parameter that it changes.
        for text in [
            format!("Water {{ $a 1 {block} {{ $A 2 $b 3 }} $c 4 }}"),
            format!("Water {{ {block} {{ $A 2 $b 3 }} $a 1 $c 4 }}"),
        ] {
            let material = with(&text);
            let texts = ["$a", "$b", "$c"].map(|name| material.text(name));
            let expected = match is_ours {
                true => [Some("2"), Some("3"), Some("4")],
                false => [Some("1"), None, Some("4")],
            };
            assert_eq!(texts, expected, "{text}");
            assert!(find_block(&material.pairs, block).is_none(), "{text}");
        }
    }
    let eye = "$iris a $halflambert 1 Eyes_dx8 { $basetexture b $iris c }";
    let texts = |shader: &str| {
        let material = with(&format!("{shader} {{ {eye} }}"));
        ["$basetexture", "$iris"].map(|name| material.text(name).map(str::to_owned))
    };
    assert_eq!(texts("EyeRefract"), [Some("b".into()), Some("c".into())]);
    assert_eq!(texts("Eyes"), [None, Some("a".into())]);
    // Neither a condition we know nor a block of this shader.
    let material = with("Water { Proxies { a b } <dx95 { $a 1 } Sky_DX9 { $a 1 } >=dx90 plain }");
    assert_eq!((material.pairs.len(), material.text("$a")), (4, None));
}
