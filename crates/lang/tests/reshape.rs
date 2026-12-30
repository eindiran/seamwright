//! Panels that are made from others: cut in two, moved outward or inward, faced, and spread.

mod common;

use common::evaluate;
use seamwright_core::{Design, EdgeShape, Panel, Severity, check};

const START: &str = r#"load("@blocks/shapes.star", "circle", "rectangle")
canvas = material("canvas", construction = "woven", usable_width = 140 * cm)
sheet = rectangle("sheet", canvas, 40 * cm, 50 * cm, marks = {"button": (20 * cm, 45 * cm)})
bodice = panel("bodice", fabric = canvas,
    points = {"low": (0 * cm, 0 * cm), "side": (24 * cm, 0 * cm), "arm": (24 * cm, 25 * cm), "tip": (17 * cm, 44 * cm), "collar": (9 * cm, 46 * cm), "neck": (0 * cm, 36 * cm)},
    edges = {
        "hem": line("low", "side"), "side_seam": line("side", "arm"),
        "armhole": bend("arm", "tip", leave = "left", arrive = 100 * deg), "shoulder": line("tip", "collar"),
        "neckline": bend("collar", "neck", leave = "square", arrive = "left"), "middle": line("neck", "low"),
    },
    fold = "middle")
"#;

fn design(source: &str) -> Design {
    let source = START.to_owned() + source;
    evaluate("test.star", &source).unwrap_or_else(|e| panic!("{source}\n{e:?}"))
}

fn length(panel: &Panel, edge: &str) -> f64 {
    let parts = panel.chains.get(edge).cloned();
    let parts = parts.unwrap_or_else(|| vec![edge.to_owned()]);
    let long = |name: &String| EdgeShape::new(panel, &panel.edges[name]).map(|s| s.length_mm);
    parts.iter().filter_map(long).sum()
}

fn is_near(a: f64, b: f64, within: f64) -> bool {
    (a - b).abs() < within
}

#[test]
fn an_outline_moves_in_and_out() {
    let made = design(
        r#"
offset("smaller", sheet, -3 * mm)
offset("larger", sheet, 1 * cm, but = [sheet.top, sheet.bottom])
offset("disc", circle("round", canvas, 10 * cm), -1 * cm)
offset("rounded", outline("o", [go("a", right = 20 * cm, round = 3 * cm), go("b", up = 20 * cm), go("c", left = 20 * cm), go("d")], fabric = canvas), -5 * mm)
offset("lining", bodice, -4 * mm, but = [bodice.neckline_l, bodice.neckline_r])
"#,
    );
    let panel = |name: &str| &made.panels[name];
    assert!(is_near(length(panel("smaller"), "top"), 394.0, 1e-6));
    assert!(is_near(length(panel("smaller"), "right"), 494.0, 1e-6));
    assert!(is_near(length(panel("larger"), "top"), 420.0, 1e-6));
    assert!(is_near(length(panel("larger"), "right"), 500.0, 1e-6));
    let quarter = std::f64::consts::FRAC_PI_2;
    assert!(is_near(length(panel("disc"), "ne"), 90.0 * quarter, 0.05));
    assert!(is_near(
        length(panel("rounded"), "a_b"),
        25.0 * quarter,
        0.05
    ));
    assert!(is_near(length(panel("rounded"), "a"), 165.0, 1e-6));
    // Its neckline is where it was, and the lower shoulders end on it sooner.
    let [old, new] = ["bodice", "lining"].map(|name| length(panel(name), "neckline_r"));
    assert!(new < old - 3.0 && new > old - 5.0, "{old} {new}");
    assert_eq!(panel("lining").fold_x_mm, Some(0.0));
}

#[test]
fn a_panel_is_cut_in_two() {
    let made = design(
        r#"
yoke, skirt = split(("yoke", "skirt"), sheet.left.at(10 * cm), sheet.right.at(-10 * cm))
piece("yoke", yoke)
piece("skirt", skirt, mirrored = True)
left, right = split(("left_half", "right_half"), sheet.bottom.middle, sheet.top.middle)
upper, lower = split(("upper", "lower"), bodice.side_seam_r.at(20 * cm), bodice.side_seam_l.at(-20 * cm))
"#,
    );
    let panel = |name: &str| &made.panels[name];
    for (name, right, whole) in [("yoke", 100.0, "top"), ("skirt", 400.0, "bottom")] {
        assert!(is_near(length(panel(name), "right"), right, 1e-3), "{name}");
        assert!(is_near(length(panel(name), whole), 400.0, 1e-6), "{name}");
        assert!(is_near(length(panel(name), "cut"), 400.0, 1e-3), "{name}");
    }
    // A mark goes with its part, and a fabric with both.
    assert!(panel("yoke").marks.contains_key("button") && panel("skirt").marks.is_empty());
    assert_eq!(made.pieces["yoke"].material, "canvas");
    assert!(panel("left_half").edges.contains_key("left"));
    assert!(!panel("left_half").edges.contains_key("right"));
    assert_eq!(panel("lower").fold_x_mm, Some(0.0));
    assert!(panel("upper").edges.contains_key("armhole_r"));
    let outlines = check(&made).into_iter();
    let wrong = outlines.filter(|d| d.severity == Severity::Error && d.message.contains("outline"));
    assert_eq!(wrong.count(), 0);
}

#[test]
fn a_facing_follows_its_edges() {
    let made = design(
        r#"
facing_of("neck", [bodice.neckline_l, bodice.neckline_r], 5 * cm)
facing_of("band", sheet.top, 4 * cm)
facing_of("corner", [sheet.right, sheet.top], 4 * cm)
"#,
    );
    let panel = |name: &str| &made.panels[name];
    let band = panel("band");
    assert!(is_near(length(band, "inner"), 400.0, 1e-6));
    assert!(
        is_near(length(band, "left"), 40.0, 1e-3) && is_near(length(band, "right"), 40.0, 1e-3)
    );
    let corner = panel("corner");
    assert!(
        is_near(length(corner, "inner_right"), 460.0, 1e-3),
        "{}",
        length(corner, "inner_right")
    );
    assert!(is_near(length(corner, "inner_top"), 360.0, 1e-3));
    let neck = panel("neck");
    assert!(is_near(
        length(neck, "neckline_r"),
        length(panel("bodice"), "neckline_r"),
        1e-9
    ));
    assert!(is_near(length(neck, "shoulder_r"), 50.0, 1e-3));
    // It is as deep in its middle.
    let middle = |edge: &str| {
        EdgeShape::new(neck, &neck.edges[edge])
            .expect("an edge")
            .at(0.5)
            .0
    };
    let [outer, inner] = ["neckline_r", "inner_neckline_r"].map(middle);
    assert!(
        is_near(outer.distance(inner), 50.0, 6.0),
        "{outer:?} {inner:?}"
    );
}

/// A rectangle becomes a part of a ring.
/// A shape that is drawn as a half gives the same as one that is drawn whole, and a flare is as high at both sides.
#[test]
fn a_half_is_spread_like_a_whole() {
    let made = design(
        r#"
whole = outline("whole", [go("low", right = 34 * cm), go("right", to = (32 * cm, 10 * cm)), go("high", left = 30 * cm), go("left")], fabric = canvas)
half = outline("half", [go("low", right = 17 * cm), go("side", to = (15 * cm, 10 * cm)), go("high", x = 0 * cm), go("middle")], fold = "middle", fabric = canvas)
spread("wide_whole", whole.low, whole.high, by = (10 * cm, 10 * cm))
spread("wide_half", half.low, half.high, by = (10 * cm, 10 * cm))
spread("flared", sheet.bottom, sheet.top, by = (20 * cm, 10 * cm))
"#,
    );
    for name in ["wide_whole", "wide_half"] {
        let panel = &made.panels[name];
        assert!(is_near(length(panel, "low"), 440.0, 1e-3), "{name}");
        let ys = panel.points.values().map(|p| p.y);
        let (low, high) = ys.fold((f64::MAX, f64::MIN), |(l, h), y| (l.min(y), h.max(y)));
        assert!(is_near(high - low, 100.0, 1e-3), "{name}: {low} {high}");
    }
    let flared = &made.panels["flared"];
    for [a, b] in [["bl", "br"], ["tl", "tr"]] {
        let [a, b] = [a, b].map(|point| flared.points[point]);
        assert!(is_near(a.y, b.y, 1e-3), "{a:?} {b:?}");
    }
}

/// The first name is for the part above the line, also when that is steep, and a part can be cut again.
#[test]
fn a_part_is_cut_again() {
    let made = design(
        r#"
for leg in [57 * mm, 57.1 * mm, 20 * cm]:
    name = str(leg).replace(".", "_").replace(" ", "_")
    split(("above_" + name, "below_" + name), sheet.left.at(-leg), sheet.bottom.at(leg))
split(("steep_above", "steep_below"), sheet.left.at(-40 * cm), sheet.bottom.at(5 * cm))
top, rest = split(("top", "rest"), sheet.left.at(10 * cm), sheet.right.at(-10 * cm))
middle, low = split(("middle", "low"), rest.left.at(10 * cm), rest.right.at(-10 * cm), cut = "waist")
offset("wider", sheet, 1 * cm, but = ["top", "bottom"])
"#,
    );
    let panels = made.panels.iter();
    let above = panels.filter(|(name, _)| name.starts_with("above") || *name == "steep_above");
    for (name, panel) in above {
        assert_eq!(panel.outline.len(), 5, "{name} has the upper corners");
    }
    let edges = |name: &str| made.panels[name].outline.join(" ");
    assert_eq!(edges("middle"), "right cut left waist");
    assert_eq!(edges("low"), "left bottom right waist");
    assert!(is_near(length(&made.panels["wider"], "top"), 420.0, 1e-6));
    let again = "a, b = split((\"a\", \"b\"), sheet.left.middle, sheet.right.middle)\nsplit((\"c\", \"d\"), a.left.middle, a.right.middle)\n";
    let found = evaluate("test.star", &(START.to_owned() + again)).unwrap_err();
    assert!(
        found.message.contains("cut = \"cut_2\""),
        "{}",
        found.message
    );
}

/// Half a circle and more is round and stays the right way up. Beyond three quarters of a circle, and between neighbors,
/// there is no such shape.
#[test]
fn a_wide_fan_is_round_and_upright() {
    let made = design("piece(\"p\", spread(\"fan\", sheet.bottom, sheet.top, by = 200 * cm))\n");
    let fan = &made.panels["fan"];
    for (edge, wanted) in [("bottom", 2400.0), ("top", 400.0), ("left", 500.0)] {
        assert!(
            is_near(length(fan, edge), wanted, 0.01),
            "{edge}: {}",
            length(fan, edge)
        );
    }
    // It opens by 4 in radians, so the upper edge has a radius of 100 mm, and the lower one of 600 mm.
    let center = {
        let [a, b] = ["tl", "bl"].map(|point| fan.points[point]);
        a + (a - b) * (100.0 / 500.0)
    };
    let mut lowest = f64::INFINITY;
    for (edge, radius) in [("bottom", 600.0), ("top", 100.0)] {
        for part in &fan.chains[edge] {
            let shape = EdgeShape::new(fan, &fan.edges[part]).expect("an edge");
            for place in &shape.points {
                let away = place.distance(center);
                assert!(is_near(away, radius, 0.2), "{part}: {away}");
                lowest = lowest.min(place.y);
            }
        }
    }
    assert!(
        is_near(center.y - lowest, 600.0, 0.5),
        "{center:?} {lowest}"
    );
    for (source, says) in [
        (
            "sheet.bottom, sheet.top, by = 300 * cm",
            "a fan of 344 degrees",
        ),
        ("sheet.bottom, sheet.right, by = 5 * cm", "meet in a corner"),
    ] {
        let source = format!("{START}spread(\"wrong\", {source})\n");
        let found = evaluate("test.star", &source).unwrap_err();
        assert!(found.message.contains(says), "{}", found.message);
    }
}

#[test]
fn a_shape_is_spread_along_one_edge() {
    let made = design(
        r#"
flared = spread("flared", sheet.bottom, sheet.top, by = 20 * cm)
spread("fuller", sheet.top, sheet.bottom, by = (20 * cm, 20 * cm))
spread("taken_in", sheet.bottom, sheet.top, by = -10 * cm)
spread("dress", [bodice.hem], [bodice.shoulder_r, bodice.neckline_r, bodice.neckline_l, bodice.shoulder_l], by = 15 * cm)
piece("skirt", flared)
"#,
    );
    let panel = |name: &str| &made.panels[name];
    let flared = panel("flared");
    for (edge, wanted) in [
        ("bottom", 600.0),
        ("top", 400.0),
        ("left", 500.0),
        ("right", 500.0),
    ] {
        let found = length(flared, edge);
        assert!(is_near(found, wanted, 0.01), "{edge}: {found}");
    }
    // The radii of the two arcs are 100 and 150 cm, and the middle stays upright.
    let [low, high] = ["bottom", "top"].map(|e| {
        let shape = EdgeShape::new(flared, &flared.edges[e]).expect("an edge");
        shape.at(0.5).0
    });
    assert!(
        is_near(low.distance(high), 500.0, 0.5) && is_near(low.x, high.x, 0.5),
        "{low:?} {high:?}"
    );
    let ends = flared.points["bl"].distance(flared.points["br"]);
    let wanted = 2.0 * 1500.0 * (0.4_f64 / 2.0).sin();
    assert!(is_near(ends, wanted, 0.5), "{ends} {wanted}");
    assert!(is_near(length(panel("fuller"), "bottom"), 600.0, 0.01));
    assert!(is_near(length(panel("fuller"), "left"), 500.0, 1e-6));
    assert!(is_near(length(panel("taken_in"), "bottom"), 300.0, 0.01));
    assert!(
        is_near(length(panel("dress"), "hem"), 630.0, 0.01),
        "{}",
        length(panel("dress"), "hem")
    );
}

#[test]
fn shapes_that_cannot_be_are_explained() {
    for (source, says) in [
        ("offset(\"o\", sheet, -21 * cm)", "nothing is left of"),
        (
            "offset(\"o\", circle(\"c\", canvas, 5 * cm), 1 * cm, but = sheet.top)",
            "but has an edge of panel \"sheet\"",
        ),
        (
            "c = circle(\"c\", canvas, 5 * cm)\noffset(\"o\", c, 1 * cm, but = c.ne)",
            "can only move together",
        ),
        (
            "split((\"a\", \"b\"), sheet.top.at(1 * cm), sheet.top.at(5 * cm))",
            "both places lie on \"top\"",
        ),
        (
            "split((\"a\", \"b\"), sheet.top.middle, bodice.hem.middle)",
            "lie on two panels",
        ),
        ("facing_of(\"f\", sheet.top, 51 * cm)", "goes beyond it"),
        (
            "facing_of(\"f\", [sheet.top, sheet.bottom], 5 * cm)",
            "follow each other",
        ),
        (
            "facing_of(\"f\", [sheet.top, sheet.bottom, sheet.left, sheet.right], 5 * cm)",
            "not all around",
        ),
        (
            "spread(\"s\", sheet.top, sheet.top, by = 5 * cm)",
            "two different edges",
        ),
        (
            "spread(\"s\", sheet.top, sheet.bottom, by = -40 * cm)",
            "cannot get shorter by",
        ),
    ] {
        let source = START.to_owned() + source;
        let found = evaluate("test.star", &source).expect_err(says).message;
        assert!(found.contains(says), "{source}: {found}");
    }
    let darted = r#"
back = panel("back", fabric = canvas, points = {"a": (0 * cm, 0 * cm), "b": (30 * cm, 0 * cm), "c": (30 * cm, 40 * cm), "d": (0 * cm, 40 * cm)},
    edges = {"hem": line("a", "b"), "side": line("b", "c"), "waist": line("c", "d"), "middle": line("d", "a")},
    darts = {"dart": dart("waist", at = 15 * cm, width = 3 * cm, depth = 12 * cm)})
"#;
    let source = format!(
        "{START}{darted}upper, lower = split((\"upper\", \"lower\"), back.side.middle, back.middle.at(20 * cm))\n"
    );
    let made = evaluate("test.star", &source);
    let made = made.unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(made.panels["upper"].darts.len(), 1);
    assert_eq!(made.panels["lower"].darts.len(), 0);
    let source = format!("{START}{darted}offset(\"o\", back, 1 * cm)\n");
    let found = evaluate("test.star", &source).expect_err("darts").message;
    assert!(found.contains("the dart or pleat \"dart\""), "{found}");
}
