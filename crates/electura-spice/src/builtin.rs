//! Typical models for parts without one of their own.
//!
//! They are written in the language of SPICE, as those of makers are, so there is one way into the
//! solver and the exported netlist is what was calculated. The numbers are typical for their kind and
//! come from no maker; what matters most can be set for each part.

use crate::value::plain;

/// Thermal voltage at 27 °C.
const VT: f64 = 0.025865;

/// Saturation current of a junction with the forward voltage `vf` at 10 mA.
fn saturation(vf: f64, n: f64, rs: f64) -> f64 {
    0.01 / ((vf - 0.01 * rs) / (n * VT)).exp()
}

/// A diode of silicon with its forward voltage.
pub fn diode(name: &str, vf: f64) -> String {
    format!(".model {name} D(IS={} N=1.8 RS=0.05 CJO=10p VJ=0.7 M=0.4 TT=5n)", plain(saturation(vf, 1.8, 0.05)))
}

pub fn schottky(name: &str, vf: f64) -> String {
    format!(".model {name} D(IS={} N=1.05 RS=0.1 CJO=50p VJ=0.4 M=0.45 EG=0.69 XTI=2)", plain(saturation(vf, 1.05, 0.1)))
}

pub fn led(name: &str, vf: f64) -> String {
    format!(".model {name} D(IS={} N=2 RS=2 CJO=30p EG=2)", plain(saturation(vf, 2.0, 2.0)))
}

/// A Zener diode: an ordinary one that conducts backwards at its voltage.
pub fn zener(name: &str, vz: f64) -> String {
    let n = 1.5;
    format!(".model {name} D(IS={} N={n} RS=5 CJO=80p VJ=0.7 M=0.4 BV={} IBV=5m NBV=1.5)", plain(saturation(0.75, n, 5.0)), plain((vz - 0.025).max(0.1)))
}

pub fn bipolar(name: &str, pnp: bool, gain: f64) -> String {
    format!(".model {name} {}(IS=2e-14 BF={} VAF=80 IKF=0.4 BR=4 RB=5 RC=0.3 RE=0.05 CJE=20p CJC=8p TF=0.5n TR=50n XTB=1.5)", if pnp { "PNP" } else { "NPN" }, plain(gain))
}

/// A power MOSFET by its threshold and its resistance with 3 V more than that on the gate. Half of the
/// resistance is the channel, half is around it.
pub fn mosfet(name: &str, p: bool, threshold: f64, ron: f64, gate: f64) -> String {
    let sign = if p { "-" } else { "" };
    format!(
        ".model {name} VDMOS({} VTO={sign}{} KP={} LAMBDA=0.01 RD={} RS={} RG=2 CGS={} CGDMAX={} CGDMIN={} A=0.5 CJO={} VJ=0.7 M=0.45 IS=1e-12 N=1.1 RB={} TT=50n)",
        if p { "PCHAN" } else { "NCHAN" }, plain(threshold.abs()), plain(2.0 / (3.0 * ron)), plain(0.3 * ron), plain(0.2 * ron), plain(0.8 * gate), plain(0.6 * gate), plain(0.06 * gate), plain(0.4 * gate), plain(0.5 * ron),
    )
}

pub fn jfet(name: &str, p: bool, idss: f64, pinch: f64) -> String {
    let pinch = pinch.abs().max(0.1);
    format!(".model {name} {}(BETA={} VTO=-{} LAMBDA=5m RD=5 RS=5 CGS=5p CGD=3p IS=1e-14)", if p { "PJF" } else { "NJF" }, plain(idss / pinch / pinch), plain(pinch))
}

/// Gain that falls with the frequency, a slew rate, and an output that stays between the supplies and
/// gives no more than so much current, which it takes from them.
pub const OPAMP: &str = "\
* Operational amplifier: gain with one pole, slew rate, limits of the output. Typical, of no maker.
.subckt electura_opamp p n vp vm out PARAMS: GAIN=1e5 GBW=1e6 SLEW=5e5 HEAD=0.05 IMAX=0.02
RI p n 1G
CI p n 2p
* The voltage at x is what the output wants to be; 1 nF is charged by a current with a limit.
BG 0 x I={SLEW*1e-9*tanh((V(p,n)+1e-5)*6.2832*GBW/SLEW)}
BR x 0 I={(V(x)-(V(vp)+V(vm))/2)*6.2832e-9*GBW/GAIN}
BL x 0 I={uramp(V(x)-V(vp)+HEAD)-uramp(V(vm)+HEAD-V(x))}
CX x 0 1n
BP vp out I={uramp(IMAX*tanh((V(x)-V(out))/(50*IMAX)))}
BM out vm I={uramp(IMAX*tanh((V(out)-V(x))/(50*IMAX)))}
BQ vp vm I={1e-3*tanh(V(vp,vm))}
.ends";

/// The output is a transistor to the lower supply: on when the minus input is above the plus input.
pub const COMPARATOR: &str = "\
* Comparator with an open collector. Typical, of no maker.
.subckt electura_comparator p n vp vm out PARAMS: DELAY=300n RON=50
RI p n 1G
BX x 0 V={0.5+0.5*tanh((V(n,p)+1e-5)*2e4)}
RX x y 1k
CX y 0 {DELAY/693}
BO out vm I={V(out,vm)*(0.5+0.5*tanh((V(y)-0.5)*20))/RON}
ROFF out vm 100Meg
CO out vm 5p
BQ vp vm I={1e-3*tanh(V(vp,vm))}
.ends";

/// A linear regulator: it lets through what is needed to hold its output, never backwards.
pub const REGULATOR: &str = "\
* Linear regulator: holds its output against its common pin. Typical, of no maker.
.subckt electura_regulator in out com PARAMS: VREG=5 DROP=1.2 IMAX=1
BO in out I={uramp(IMAX*tanh((min(VREG,V(in,com)-DROP)-V(out,com))/(0.02*IMAX)))}
BQ in com I={5e-5*tanh(V(in,com))}
CI in com 1p
.ends
.subckt electura_regulator_negative in out com PARAMS: VREG=5 DROP=1.2 IMAX=1
BO out in I={uramp(IMAX*tanh((min(VREG,V(com,in)-DROP)-V(com,out))/(0.02*IMAX)))}
BQ com in I={5e-5*tanh(V(com,in))}
CI com in 1p
.ends";

pub const REFERENCE: &str = "\
* Shunt reference: takes current as soon as its input is above the reference. Typical, of no maker.
.subckt electura_reference k a ref PARAMS: VREF=2.5
RI ref a 1Meg
BK k a I={uramp(2*(V(ref,a)-VREF))*tanh(uramp(V(k,a)-0.8)*2)+3e-4*tanh(uramp(V(k,a)))}
CK k a 10p
.ends";

/// Two comparators at a third and two thirds of the supply, a memory, an output, and a transistor that
/// empties the capacitor.
pub const TIMER: &str = "\
* 555 timer: two comparators, a memory and a discharge transistor. Typical, of no maker.
.subckt electura_555 gnd trig out reset cv thr dis vcc
R1 vcc cv 5k
R2 cv low 5k
R3 low gnd 5k
* The memory is a switch with hysteresis: m is above 1 while the trigger is low, which closes it, below
* -1 while the threshold is high or the reset low, which opens it, and 0 otherwise.
BM m 0 V={(1+tanh(2000*V(low,trig)+1e-3)-(1+tanh(2000*V(thr,cv)+1e-3))*(0.5-0.5*tanh(2000*V(low,trig))))*(0.5+0.5*tanh(20*(V(reset,gnd)-0.7)))-2+2*tanh(20*(V(reset,gnd)-0.7)+3)}
V1 one 0 1
S1 one r m 0 memory
.model memory SW(VT=0 VH=1 RON=1 ROFF=1G)
RS r 0 100
RT1 r s0 1k
CS s0 0 50p
BU u 0 V={min(max(2*V(s0)-0.5,0),1)}
BX s 0 V={V(u)*V(u)*(3-2*V(u))}
BP vcc out I={V(s)*uramp(0.2*tanh(V(vcc,out)-1.2))}
BN out gnd I={(1-V(s))*0.2*tanh(V(out,gnd)/2)}
BD dis gnd I={(1-V(s))*0.2*tanh(V(dis,gnd))}
CO out gnd 20p
CD dis gnd 10p
RT trig gnd 1G
RH thr gnd 1G
RD dis gnd 1G
RR reset vcc 100k
BI vcc gnd I={2e-3*tanh(V(vcc,gnd)/5)}
.ends";
