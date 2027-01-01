//! Models of which size and volume are known: what the writer of `electura-core` makes, and small files
//! with the surfaces that it does not use.

use electura_core::solid::step::{write, Part, Source};
use electura_core::solid::{Frame, Loop, Material, Placement, Profile, Solid};
use electura_step::graft::Original;
use electura_step::read;
use std::f64::consts::PI;

fn near(a: f64, b: f64, part: f64) -> bool {
    (a - b).abs() <= b.abs() * part
}

/// A block of 10 × 6 × 2 with a round hole of 3 and a slot, and a pin on it.
fn block() -> (Vec<Solid>, f64) {
    let points = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 6.0], [0.0, 6.0]];
    let holes = vec![Loop::Circle { at: [3.0, 3.0], r: 1.5 }, Loop::Slot { a: [7.0, 2.0], b: [7.0, 4.0], r: 0.5 }];
    let plate = Solid { frame: Frame::level(0.0), profile: Profile { outline: Loop::Points(points), holes }, length: 2.0, material: Material::Epoxy };
    let pin = Solid { frame: Frame::level(2.0), profile: Profile { outline: Loop::Circle { at: [1.0, 1.0], r: 0.5 }, holes: vec![] }, length: 3.0, material: Material::Metal };
    (vec![plate, pin], 2.0 * (60.0 - PI * 2.25 - 2.0 - PI * 0.25) + 3.0 * PI * 0.25)
}

fn part<'a>(solids: &'a [Solid], model: Option<&'a dyn Source>, uses: &[Placement]) -> Part<'a> {
    Part { name: "Block".into(), about: String::new(), solids, model, uses: uses.iter().enumerate().map(|(i, p)| (format!("U{i}"), *p)).collect() }
}

#[test]
fn a_block_has_its_volume_and_colours() {
    let (solids, volume) = block();
    let m = read(&write("x", &[part(&solids, None, &[Placement::HERE])], None)).unwrap();
    assert!(near(m.volume(), volume, 0.005), "{} and not {volume}", m.volume());
    assert!(m.open() < 1e-6 && m.skipped == 0);
    assert_eq!(m.extent().unwrap(), [[0.0; 3], [10.0, 6.0, 5.0]]);
    assert_eq!(m.palette, [Material::Epoxy.color(), Material::Metal.color()]);
}

#[test]
fn a_grafted_model_stands_where_it_should() {
    let (solids, volume) = block();
    // Made elsewhere, already shifted there.
    let there = Placement { o: [100.0, 0.0, 0.0], ..Placement::HERE };
    let model = write("model", &[part(&solids, None, &[there])], None);
    let original = Original::read(&model).unwrap();
    // Turned by a right angle; and turned over.
    let uses = [Placement { o: [0.0, 0.0, 1.0], x: [0.0, 1.0, 0.0], y: [-1.0, 0.0, 0.0] }, Placement { o: [0.0, 50.0, 0.0], x: [-1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0] }];
    let text = write("whole", &[part(&solids, None, &[Placement::HERE]), part(&[], Some(&original), &uses)], None);
    let m = read(&text).unwrap();
    assert!(near(m.volume(), volume * 3.0, 0.005));
    // The first lies from x = -6 to 0 and y = 100 to 110, the second from x = -110 to -100 and y = 50 to 56.
    assert_eq!(m.extent().unwrap(), [[-110.0, 0.0, -5.0], [10.0, 110.0, 6.0]]);
    let inside = |lo: [f32; 3], hi: [f32; 3]| m.points.iter().filter(|p| (0..3).all(|i| p[i] >= lo[i] - 1e-3 && p[i] <= hi[i] + 1e-3)).count();
    let each = m.points.len() / 3;
    assert_eq!([inside([-6.0, 100.0, 1.0], [0.0, 110.0, 6.0]), inside([-110.0, 50.0, -5.0], [-100.0, 56.0, 0.0])], [each; 2]);
}

/// A file with one solid whose faces are `faces`; `data` begins at #100.
fn file(unit: &str, data: &str, faces: &str) -> String {
    format!(
        "ISO-10303-21;\nHEADER;ENDSEC;DATA;\n#1=CARTESIAN_POINT('',(0.,0.,0.));#2=DIRECTION('',(0.,0.,1.));#3=DIRECTION('',(1.,0.,0.));#4=AXIS2_PLACEMENT_3D('',#1,#2,#3);\n\
         #5={unit};#6=(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.));#7=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));#8=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#7);\n\
         #9=(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNIT_ASSIGNED_CONTEXT((#5,#6))REPRESENTATION_CONTEXT('',''));\n\
         {data}\n#10=CLOSED_SHELL('',({faces}));#11=MANIFOLD_SOLID_BREP('',#10);#12=ADVANCED_BREP_SHAPE_REPRESENTATION('',(#4,#11),#9);\n\
         #13=PRODUCT_DEFINITION('','',$,$);#14=PRODUCT_DEFINITION_SHAPE('','',#13);#15=SHAPE_DEFINITION_REPRESENTATION(#14,#12);\nENDSEC;END-ISO-10303-21;"
    )
}

const MM: &str = "(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))";
const INCH: &str = "(CONVERSION_BASED_UNIT('INCH',#8)LENGTH_UNIT()NAMED_UNIT(*))";

#[test]
fn a_ball_without_edges() {
    let sphere = "#100=SPHERICAL_SURFACE('',#4,2.);#101=VERTEX_POINT('',#102);#102=CARTESIAN_POINT('',(0.,0.,2.));#103=VERTEX_LOOP('',#101);#104=FACE_BOUND('',#103,.T.);#105=ADVANCED_FACE('',(#104),#100,.T.);";
    let want = 4.0 / 3.0 * PI * 8.0;
    let m = read(&file(MM, sphere, "#105")).unwrap();
    assert!(near(m.volume(), want, 0.03) && m.open() < 1e-6, "{} and not {want}", m.volume());
    // The same in inches.
    let m = read(&file(INCH, sphere, "#105")).unwrap();
    assert!(near(m.volume(), want * 25.4f64.powi(3), 0.01), "{}", m.volume());
    // And a ring.
    let m = read(&file(MM, &sphere.replace("SPHERICAL_SURFACE('',#4,2.)", "TOROIDAL_SURFACE('',#4,5.,1.)"), "#105")).unwrap();
    assert!(near(m.volume(), 2.0 * PI * PI * 5.0, 0.03) && m.open() < 1e-6, "{}", m.volume());
}

/// A cone with its tip up and half a ball under it: both faces have one edge, which goes all the way
/// around.
#[test]
fn faces_that_end_in_a_tip() {
    let data = "#100=CARTESIAN_POINT('',(3.,0.,0.));#101=VERTEX_POINT('',#100);#102=CIRCLE('',#4,3.);#103=EDGE_CURVE('',#101,#101,#102,.T.);\
         #104=ORIENTED_EDGE('',*,*,#103,.T.);#105=EDGE_LOOP('',(#104));#106=FACE_OUTER_BOUND('',#105,.T.);#107=FACE_OUTER_BOUND('',#105,.F.);\
         #108=DIRECTION('',(0.,0.,-1.));#109=AXIS2_PLACEMENT_3D('',#1,#108,#3);#110=CONICAL_SURFACE('',#109,3.,0.643501108793284);#111=SPHERICAL_SURFACE('',#4,3.);\
         #112=ADVANCED_FACE('',(#106),#110,.T.);#113=ADVANCED_FACE('',(#107),#111,.T.);";
    let m = read(&file(MM, data, "#112,#113")).unwrap();
    let want = PI * 9.0 * 4.0 / 3.0 + 2.0 / 3.0 * PI * 27.0;
    assert!(near(m.volume(), want, 0.02) && m.open() < 1e-4, "{} and not {want}", m.volume());
    let [lo, hi] = m.extent().unwrap();
    assert!((lo[2] + 3.0).abs() < 0.02 && (hi[2] - 4.0).abs() < 1e-5, "{lo:?} {hi:?}");
}

#[test]
fn a_damaged_file_does_no_harm() {
    let (solids, _) = block();
    let good = write("x", &[part(&solids, None, &[Placement::HERE])], None);
    assert!(read("").is_err() && read("solid x").is_err() && read("ISO-10303-21;").is_err());
    // Cut off anywhere; then with digits changed, so that records name others, themselves or nothing.
    for end in (0..good.len()).step_by(997) {
        let _ = read(&good[..end]);
        let _ = Original::read(&good[..end]);
    }
    let mut random = 12345u32;
    for _ in 0..300 {
        let mut text = good.clone().into_bytes();
        for _ in 0..8 {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let at = (random >> 8) as usize % text.len();
            if text[at].is_ascii_digit() {
                text[at] = b'0' + (random % 10) as u8;
            }
        }
        let text = String::from_utf8(text).unwrap();
        let _ = read(&text);
        if let Ok(o) = Original::read(&text) {
            o.graft(10);
        }
    }
    // Sizes out of this world.
    for size in ["1.E300", "1.E12", "999999."] {
        let text = good.replace("CIRCLE('',#", "CIRCLE_('',#").replace(",1.5)", &format!(",{size})")).replace(",0.5)", &format!(",{size})")).replace("CIRCLE_", "CIRCLE");
        assert!(text.contains(size));
        let _ = read(&text);
    }
    // Brackets without end are not followed.
    let deep = format!("ISO-10303-21;DATA;#1=CARTESIAN_POINT('',{}1.);ENDSEC;", "(".repeat(1_000_000));
    assert!(read(&deep).is_err() && Original::read(&deep).is_err());
}

/// Parts that hold each other.
#[test]
fn an_assembly_within_itself_is_refused() {
    let data = "#100=NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','','',#13,#101,$);#101=PRODUCT_DEFINITION('','',$,$);#102=NEXT_ASSEMBLY_USAGE_OCCURRENCE('2','','',#101,#13,$);#103=NEXT_ASSEMBLY_USAGE_OCCURRENCE('3','','',#104,#13,$);\
         #104=PRODUCT_DEFINITION('','',$,$);#105=PRODUCT_DEFINITION_SHAPE('','',#104);#106=SHAPE_DEFINITION_REPRESENTATION(#105,#12);#107=SPHERICAL_SURFACE('',#4,2.);#108=ADVANCED_FACE('',(),#107,.T.);";
    assert!(read(&file(MM, data, "#108")).is_err());
}
