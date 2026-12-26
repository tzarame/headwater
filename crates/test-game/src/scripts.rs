//! Kinds of surfaces and of things that break. Layout: `docs/behaviour/map-physics.md`, 2.3 and 2.5. The
//! numbers are made up.

pub const FILES: [(&str, &str); 4] = [
    (
        "scripts/surfaceproperties_manifest.txt",
        r#"surfaceproperties_manifest
{
	"file"	"scripts/surfaces_first.txt"
	// The second one changes kinds of the first.
	"file"	"scripts/surfaces_second.txt"
}
"#,
    ),
    (
        "scripts/surfaces_first.txt",
        r#""default"
{
	"density"	"1500"
	"elasticity"	"0.2"
	"friction"	"0.7"
}
"Wood"
{
	"friction"	"0.5"
	"density"	"700"
}
"wood_wet"
{
	"base"	"wood"
	"elasticity"	"0.1"
}
"rubber"
{
	"elasticity"	"1000"
	"friction"	"1.4"
}
"#,
    ),
    (
        "scripts/surfaces_second.txt",
        r#""rubber"
{
	"base"	"wood_wet"
	"elasticity"	"900"
}
"#,
    ),
    (
        "scripts/propdata.txt",
        r#""PropData.txt"
{
	"Plank.Base"
	{
		"dmg.club"	"2"
		"health"	"12"
	}
	"Plank.Thin"
	{
		"base"	"Plank.Base"
	}
	"Plank.Thick"
	{
		"base"	"Plank.Base"
		"health"	"45"
	}
	"Metal.Medium"
	{
		"health"	"7"
	}
	"Round.One"
	{
		"base"	"Round.Two"
	}
	"Round.Two"
	{
		"base"	"round.one"
	}
}
"#,
    ),
];
