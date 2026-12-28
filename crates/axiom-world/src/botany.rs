//! Two parallel rewrites of X -> F[+X][-X], followed by X -> FL.
//! Draw the resulting bracketed word into one reusable, scalable assembly.
use std::fmt::Write;

#[derive(Clone, Copy, Default)]
struct Turtle {
    at: [f64; 3],
    depth: usize,
    turn: f64,
}
fn word() -> String {
    let mut s = String::from("X");
    for _ in 0..2 {
        s = s.replace('X', "F[+X][-X]");
    }
    s.replace('X', "FL")
}
pub(super) fn linden(out: &mut String) {
    let mut turtle = Turtle {
        at: [0., -0.09, 0.],
        ..Default::default()
    };
    let mut stack = Vec::new();
    writeln!(out, "assembly(linden,height)").unwrap();
    for (i, c) in word().chars().enumerate() {
        match c {
            '[' => stack.push(turtle),
            ']' => turtle = stack.pop().unwrap(),
            '+' | '-' => {
                turtle.depth += 1;
                turtle.turn = if c == '+' { 1. } else { -1. };
            }
            'F' => {
                let d = turtle.depth;
                let length = [0.51, 0.221, 0.205][d];
                let radius = [0.04, 0.025, 0.014][d];
                let roll = turtle.turn * [0., 25., 21.][d];
                let yaw = [0f64, 8., 98.][d];
                let (s, a) = roll.to_radians().sin_cos();
                let (b, h) = yaw.to_radians().sin_cos();
                let delta = [-s * h * length, a * length, s * b * length];
                let mut center = turtle.at;
                for j in 0..3 {
                    center[j] += 0.5 * delta[j];
                    turtle.at[j] += delta[j];
                }
                let [x, y, z] = center;
                writeln!(out,"limb{i} = cylinder(height*{radius},height*{length},6) | rotate(0,0,{roll}deg) | rotate(0,{yaw}deg,0) | translate(height*{x:.8},height*{y:.8},height*{z:.8}) | material(9)").unwrap();
            }
            'L' => {
                let [x, y, z] = turtle.at;
                let slot = if z > 0. { 21 } else { 22 };
                writeln!(out,"leaf{i} = sphere(height*0.116,8,5) | scale(1,1.51,1) | translate(height*{x:.8},height*{y:.8},height*{z:.8}) | material({slot})").unwrap();
            }
            _ => unreachable!(),
        }
    }
    writeln!(
        out,
        "heart = sphere(height*0.192,9,6) | translate(0,height*0.651,0) | material(21)\nend()"
    )
    .unwrap();
}
