//! Files with models come from anywhere. Whatever is in one, the answer is a result or a reason, and soon.

use electura_spice::deck::Deck;
use electura_spice::solve::Solver;
use electura_spice::Circuit;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn circuit(text: &str) -> Result<Circuit, String> {
    Circuit::new(&Deck::parse(text)?, 27.0)
}

fn refused(text: &str) -> String {
    let from = Instant::now();
    let why = circuit(text).err().unwrap_or_else(|| panic!("taken: {}", &text[..text.len().min(200)]));
    assert!(from.elapsed() < Duration::from_secs(5), "{:?} for {why}", from.elapsed());
    why
}

#[test]
fn circuits_that_grow_without_end() {
    refused(".subckt A 1\nX1 1 A\n.ends\nX1 1 A\nV1 1 0 1\n");
    refused(".subckt A 1\nX1 1 B\n.ends\n.subckt B 1\nX1 1 A\n.ends\nX1 1 A\n");
    // Ten of ten of ten …
    let mut text = String::from(".subckt S0 1\nR1 1 0 1\n.ends\n");
    for i in 1..15 {
        text += &format!(".subckt S{i} 1\n{}.ends\n", (0..10).map(|k| format!("X{k} 1 S{}\n", i - 1)).collect::<String>());
    }
    refused(&(text + "X1 1 S14\nV1 1 0 1\n"));
}

#[test]
fn formulas_that_grow_without_end() {
    refused(".param a={b} b={a}\nR1 1 0 {a}\nV1 1 0 1\n");
    refused(".func f(x) {f(x)}\nB1 1 0 V={f(1)}\nR1 1 0 1\n");
    let mut text = String::from(".func f0(x) {x+x}\n");
    for i in 1..40 {
        text += &format!(".func f{i}(x) {{f{}(x)+f{}(x)}}\n", i - 1, i - 1);
    }
    refused(&(text + "V1 2 0 1\nB1 1 0 V={f39(V(2))}\nR1 1 0 1\n"));
    refused(&format!("B1 1 0 V={{{}1{}}}\nR1 1 0 1\n", "(".repeat(100_000), ")".repeat(100_000)));
    refused(&format!("B1 1 0 V={{{}1}}\nR1 1 0 1\n", "-".repeat(100_000)));
}

/// The time for a line grows with its length, and no faster.
#[test]
fn lines_without_end() {
    refused(&format!("E1 a 0 POLY(1) b 0 {}\nR1 a 0 1\nV1 b 0 1\n", "1 ".repeat(500_000)));
    let many = (0..200_000).map(|i| format!("a{i}=1 ")).collect::<String>();
    for text in [format!(".param {many}\nR1 a 0 1\nV1 a 0 1\n"), format!(".model d D({many})\nR1 a 0 1\nV1 a 0 1\n")] {
        let from = Instant::now();
        let _ = circuit(&text);
        let _ = electura_spice::models::read(&text);
        let _ = electura_spice::deck::Outline::new(&text).map(|o| o.extract("d"));
        assert!(from.elapsed() < Duration::from_secs(5), "{:?}", from.elapsed());
    }
}

const CIRCUIT: &str = "* Made for this test
.param r=1k
.model DX D(IS=1n N=1.5 RS=0.1 CJO=10p BV=20)
.model QX NPN(IS=1e-15 BF=200 VAF=80 CJE=5p TF=0.3n)
.model MX NMOS(LEVEL=1 VTO=1 KP=0.1 LAMBDA=0.01)
.model SX SW(VT=2 VH=0.5 RON=1 ROFF=1meg)
.subckt AMP in out vcc
R1 in b {r}
Q1 c b 0 QX
R2 vcc c {2*r}
M1 vcc c out 0 MX
R3 out 0 1k
E1 x 0 c 0 2
B1 y 0 V={V(x)>1 ? 1/V(x) : exp(V(x))}
R4 x y 1k
.ends
V1 vcc 0 DC 9
V2 in 0 SIN(1 0.5 1k)
X1 in out vcc AMP
D1 out k DX
C1 k 0 1u IC=0
L1 k m 1m
S1 m 0 out 0 SX
R9 k 0 10k
";

/// Every place cut off, and many other changes: numbers, signs and names that make no sense.
#[test]
fn circuits_with_something_wrong_in_them() {
    assert!(Solver::new(circuit(CIRCUIT).unwrap()).point().is_ok());
    let odd = ["0", "-", "1e300", "1e-300", "{", "}", "(", "=", " ", "\n", "nan", "inf", "-1", "*", "/0", "µ", "\0", "9999999999999999999999"];
    let mut dice = 12345u64;
    let mut throw = |n: usize| {
        dice = dice.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (dice >> 33) as usize % n
    };
    // One that does not end would take all memory: it is named and everything stops.
    let busy = Arc::new(Mutex::new((Instant::now(), String::new())));
    let watched = busy.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(200));
        let now = watched.lock().unwrap();
        if now.0.elapsed() > Duration::from_secs(8) {
            eprintln!("no end to this one:\n{}", now.1);
            std::process::exit(1);
        }
    });
    let (mut solved, mut slowest) = (0, Duration::ZERO);
    for round in 0..20_000 {
        let mut text = CIRCUIT.to_string();
        if round < CIRCUIT.len() {
            text.truncate(round);
        } else {
            for _ in 0..=throw(3) {
                let at = throw(text.len());
                let end = (at + throw(4)).min(text.len());
                if text.is_char_boundary(at) && text.is_char_boundary(end) {
                    text.replace_range(at..end, odd[throw(odd.len())]);
                }
            }
        }
        let from = Instant::now();
        *busy.lock().unwrap() = (from, text.clone());
        if let Ok(c) = circuit(&text) {
            let mut s = Solver::new(c);
            if s.point().is_ok() {
                solved += 1;
                assert!(s.x.iter().all(|v| v.is_finite()), "{text}");
            }
        }
        slowest = slowest.max(from.elapsed());
    }
    assert!(solved > 100, "{solved}");
    assert!(slowest < Duration::from_secs(5), "{slowest:?}");
}
