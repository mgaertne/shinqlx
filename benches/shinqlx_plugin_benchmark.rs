#![feature(custom_test_frameworks)]
#![test_runner(criterion::runner)]
#![allow(missing_docs, reason = "not part of the public API")]

use core::hint::black_box;

use criterion::Criterion;
use criterion_macro::criterion;
use shinqlx::plugin_bench_support::{self, HubBench};

const PLUGIN_COUNTS: [usize; 3] = [0, 1, 5];
const CHAT: &str = "say \"good game everybody\"";
const OTHER_COMMAND: &str = "team red";

#[criterion]
fn frame_benchmark(c: &mut Criterion) {
    let mut group = c.benchmark_group("hub_frame");
    group.bench_function("before_the_hub", |b| {
        b.iter(plugin_bench_support::python_frame)
    });
    for plugins in PLUGIN_COUNTS {
        let hub = HubBench::new(plugins);
        group.bench_function(format!("rust_plugins_{plugins}"), |b| {
            b.iter(|| hub.frame())
        });
    }
    group.finish();
}

#[criterion]
fn damage_benchmark(c: &mut Criterion) {
    let mut group = c.benchmark_group("hub_damage");
    group.bench_function("before_the_hub", |b| {
        b.iter(|| plugin_bench_support::python_damage(black_box(40)))
    });
    for plugins in PLUGIN_COUNTS {
        let hub = HubBench::new(plugins);
        group.bench_function(format!("rust_plugins_{plugins}"), |b| {
            b.iter(|| hub.damage(black_box(40)))
        });
    }
    group.finish();
}

#[criterion]
fn client_command_benchmark(c: &mut Criterion) {
    let mut group = c.benchmark_group("hub_client_command");
    for (name, command) in [("other", OTHER_COMMAND), ("chat", CHAT)] {
        group.bench_function(format!("{name}/before_the_hub"), |b| {
            b.iter(|| plugin_bench_support::python_client_command(black_box(command)))
        });
        for plugins in PLUGIN_COUNTS {
            let hub = HubBench::new(plugins);
            group.bench_function(format!("{name}/rust_plugins_{plugins}"), |b| {
                b.iter(|| hub.client_command(black_box(command)))
            });
        }
    }
    group.finish();
}
