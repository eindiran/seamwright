//! The order of steps that is proposed for a design.

mod common;

use common::evaluate;
use seamwright_core::{Design, Diagnostic, Operation, Severity, check, plan};

/// A lined pouch with a divided pocket, and no steps.
const POUCH: &str = r#"
load("@blocks/shapes.star", "rectangle")
design("pouch")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.5 * mm)
front, back, lining_front, lining_back = [
    piece(n, rectangle(n, canvas, 24 * cm, 16 * cm)) for n in ["front", "back", "lining_front", "lining_back"]
]
pocket = piece("pocket", rectangle("pocket", canvas, 12 * cm, 9 * cm, marks = {"divider": [(4 * cm, 0 * cm), (4 * cm, 9 * cm)]}))
hem(pocket.top, depth = 1 * cm)
hem(edges(pocket, but = "top"), depth = 1 * cm, folds = 1)
seam("shell", front, back, but = "top", allowance = 1 * cm)
seam("inner", lining_front, lining_back, but = "top", allowance = 1 * cm, opening = (lining_front.bottom.middle, 10 * cm))
seam("rim", rim_of(front.top), rim_of(lining_front.top), allowance = 1 * cm)
divide = stitch(pocket, "divider")
sew_pocket = sew_on(pocket, onto = front, at = from_edge(front.bottom, 3 * cm), edges = edges(pocket, but = "top"))
"#;

fn design(source: &str) -> Design {
    evaluate("test.star", source).unwrap_or_else(|e| panic!("{source}\n{e:?}"))
}

fn count(findings: &[Diagnostic], severity: Severity) -> usize {
    findings.iter().filter(|d| d.severity == severity).count()
}

/// Seams, hems, the turn, and the closing are added around the steps that are there, in an order that works.
#[test]
fn missing_steps_are_added() {
    let pouch = design(&(POUCH.to_owned() + "steps([divide, sew_pocket])\n"));
    let found = plan(&pouch).unwrap();
    let written: Vec<String> = found.steps.iter().map(|s| s.written(&pouch)).collect();
    let told = written.join("\n");
    let place = |step: &str| {
        let place = written.iter().position(|w| w == step);
        place.unwrap_or_else(|| panic!("no {step} in\n{told}"))
    };
    let all = [
        "work(pocket.top)",
        "sew_on(pocket, onto = front, ...)",
        "stitch(pocket, ...)",
        "sew(\"shell\")",
        "turn(through = \"inner\")",
        "close(\"inner\")",
    ];
    assert!(all.map(place).is_sorted(), "{told}");
    let turn = place("turn(through = \"inner\")");
    assert!(place("sew(\"rim\")") < turn && place("sew(\"inner\")") < turn);
    assert_eq!(found.steps[place("stitch(pocket, ...)")].was, Some(1));
    assert_eq!(found.steps[turn].was, None);
    assert!(found.findings.is_empty(), "{:?}\n{told}", found.findings);

    // What is proposed passes when it is taken over, and is not changed again.
    let mut taken = pouch;
    taken.steps = found.steps.into_iter().map(|s| s.step).collect();
    assert_eq!(check(&taken), []);
    let again = plan(&taken).unwrap();
    assert!(again.steps.iter().zip(1..).all(|(s, n)| s.was == Some(n)));
}

/// Designs that can be made still can when their steps come the other way around. An order that is good is kept.
#[test]
fn a_wrong_order_is_put_right() {
    for name in [
        "bib_apron",
        "half_moon_bag",
        "laptop_tote",
        "basket",
        "stuff_sack",
        "tool_roll",
    ] {
        let root = env!("CARGO_MANIFEST_DIR");
        let file = format!("{root}/../cli/tests/trials/products/{name}.star");
        let mut good = design(&std::fs::read_to_string(&file).unwrap());
        // Words have no place of their own.
        good.steps.retain(|s| s.operation != Operation::Manual);
        let own = check(&good);
        assert_eq!(count(&own, Severity::Error), 0, "{name}: {own:?}");

        let kept = plan(&good).unwrap();
        let new: Vec<_> = kept.steps.iter().filter(|s| s.was.is_none()).collect();
        assert!(new.is_empty(), "{name}: {new:?}");
        assert!(
            kept.findings.len() <= own.len(),
            "{name}: {:?}",
            kept.findings
        );

        let mut wrong = good;
        wrong.steps.reverse();
        assert!(count(&check(&wrong), Severity::Error) > 0, "{name}");
        let found = plan(&wrong).unwrap().findings;
        for severity in [Severity::Error, Severity::Warning] {
            assert_eq!(
                count(&found, severity),
                count(&own, severity),
                "{name}: {found:?}"
            );
        }
    }
}

/// Each of two quilts is stitched right after its layers lie on each other, before its edge is bound.
#[test]
fn a_quilt_is_stitched_before_it_is_bound() {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../cli/tests/trials/cases/quilted_too_early.star"
    );
    let quilts = design(&std::fs::read_to_string(file).unwrap());
    let found = plan(&quilts).unwrap();
    let was: Vec<Option<usize>> = found.steps.iter().map(|s| s.was).collect();
    assert_eq!(was, [2, 1, 3, 4, 5, 6].map(Some), "{:?}", found.findings);
}

/// The parts that hang on a design are turned before a seam holds their open edge, and a buttonhole goes through both layers
/// of its flap.
#[test]
fn parts_are_turned_before_they_are_held() {
    let bag = design(
        &(POUCH.replace(
            "seam(\"rim\", rim_of(front.top), rim_of(lining_front.top), allowance = 1 * cm)\n",
            "",
        ) + r#"
shape = outline("flap", [go("tip", right = 24 * cm), go("side", up = 10 * cm), go("hinge", left = 24 * cm), go("left")], fabric = canvas)
flap, under = piece("flap", shape), piece("under", shape, mirrored = True)
seam("around_flap", flap, under, but = "hinge", allowance = 1 * cm)
seam("rim_front", front.top, lining_front.top, allowance = 1 * cm)
seam("rim_back", back.top, layer(flap.hinge, face = "down"), layer(under.hinge, face = "up"), lining_back.top, allowance = 1 * cm)
button = closure("button", "button", (flap, (12 * cm, 2 * cm)), (front, (12 * cm, 8 * cm)))
steps([divide, sew_pocket])
"#),
    );
    let found = plan(&bag).unwrap();
    let written: Vec<String> = found.steps.iter().map(|s| s.written(&bag)).collect();
    assert_eq!(found.findings, [], "{}", written.join("\n"));
    let place = |step: &str| written.iter().position(|w| w == step).expect(step);
    let all = [
        "sew(\"around_flap\")",
        "turn(through = flap.hinge)",
        "sew(\"rim_back\")",
        "turn(through = \"inner\")",
    ];
    assert!(all.map(place).is_sorted(), "{}", written.join("\n"));
    assert!(place("attach(button.one)") > place("sew(\"around_flap\")"));
}

/// The two rings of a cuff are a tube of their own, and lack one turn before the seam that holds them, and the sleeve
/// another one.
#[test]
fn a_cuff_and_its_sleeve_are_both_turned() {
    let sleeve = design(
        r#"
load("@blocks/shapes.star", "rectangle")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.5 * mm)
sleeve = piece("sleeve", rectangle("sleeve", canvas, 40 * cm, 30 * cm))
outer, inner = [piece(n, rectangle(n, canvas, 40 * cm, 12 * cm)) for n in ["outer", "inner"]]
for p in [sleeve, outer, inner]:
    seam(p.name + "_side", p.right, p.left, allowance = 1 * cm)
seam("edge", outer.top, inner.top, allowance = 1 * cm)
seam("join", sleeve.bottom, outer.bottom, layer(inner.bottom, face = "up"), allowance = 1 * cm)
hem(sleeve.top, depth = 1 * cm)
steps([topstitch("edge")])
"#,
    );
    let found = plan(&sleeve).unwrap();
    let written: Vec<String> = found.steps.iter().map(|s| s.written(&sleeve)).collect();
    assert_eq!(found.findings, [], "{}", written.join("\n"));
    let is_turn = |step: &&String| step.starts_with("turn(");
    assert_eq!(written.iter().filter(is_turn).count(), 2, "{written:?}");
}

#[test]
fn a_design_that_does_not_fit_is_not_planned() {
    let long = POUCH.replace("pocket.top, depth = 1 * cm", "front.left, depth = 1 * cm");
    let why = plan(&design(&long)).unwrap_err();
    assert!(why.starts_with("fix this first: "), "{why}");
}
