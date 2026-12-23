//! Prints how long drawing takes: `cargo bench -p asd4op-ui`.
//!
//! The target is 99 % of drawings under 8 ms at 200 %, whole screen or part, so 60 pictures
//! a second leave the window system room. Nothing fails when it is missed: the numbers
//! depend on the machine.

#[path = "../tests/views/mod.rs"]
mod views;

use asd4op_engine::OP_B;
use asd4op_ui::{Knob, Part, Screen, View};
use std::hint::black_box;
use std::time::{Duration, Instant};

const DRAWINGS: usize = 1000;

fn main() {
    println!("{DRAWINGS} drawings each, in milliseconds");
    println!("{:<34}{:>8}{:>8}{:>8}", "", "median", "99 %", "worst");
    for percent in [100, 150, 200, 300] {
        for (name, view) in views::all() {
            let name = format!("{percent} %, {name}, all");
            measure(&name, percent, &view, |screen, view| screen.draw(view));
        }
        let level = [Part::Graph, Part::Display, Part::Knob(Knob::Level)];
        for parts in [&level[..], &level[..1], &level[1..2], &level[2..]] {
            let name = match parts {
                [part] => format!("{percent} %, {part:?}"),
                _ => format!("{percent} %, a level drag's parts"),
            };
            measure(&name, percent, &views::envelope(), |screen, view| {
                for part in parts {
                    screen.draw_part(view, *part);
                }
            });
        }
        let name = format!("{percent} %, an amount's drag");
        measure(&name, percent, &views::matrix(), |screen, view| {
            screen.draw_part(view, Part::Display);
        });
    }
}

fn measure(name: &str, percent: u32, view: &View, draw: impl Fn(&mut Screen, &View)) {
    let mut screen = Screen::new(f64::from(percent) / 100.0);
    // The first drawing sets up what later ones reuse, so it is not measured.
    draw(&mut screen, view);
    let mut view = view.clone();
    let mut times: Vec<Duration> = (0..DRAWINGS)
        .map(|i| {
            // A level going up and down, as in a drag.
            let level = 0.5 + 0.45 * (i as f32 / 20.0).sin();
            view.patch.ops[OP_B].level = level;
            view.readouts[Knob::Level].position = level;
            let start = Instant::now();
            draw(&mut screen, &view);
            let time = start.elapsed();
            black_box(screen.pixels());
            time
        })
        .collect();
    times.sort_unstable();
    let [median, most, worst] =
        [DRAWINGS / 2, DRAWINGS * 99 / 100, DRAWINGS - 1].map(|i| times[i].as_secs_f64() * 1000.0);
    println!("{name:<34}{median:>8.2}{most:>8.2}{worst:>8.2}");
}
