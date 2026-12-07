use super::log_collector;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier};

/// A neighbour that keeps registering a WARN-only subscriber, as a test that asserts on warnings
/// does: each registration recomputes tracing's process-wide level ceiling and callsite interest.
fn churn(stop: Arc<AtomicBool>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            let _scoped = tracing::subscriber::set_default(
                tracing_subscriber::fmt()
                    .with_max_level(tracing::Level::WARN)
                    .with_writer(std::io::sink)
                    .finish(),
            );
        }
    })
}

/// Distinct callsites, each fired for the first time in the round that uses it: tracing settles
/// a callsite's interest on that first firing, from whichever thread gets there first.
macro_rules! sites {
    ($($n:literal)*) => { [$((|| tracing::info!(site = $n, "heard")) as fn(),)*] };
}

#[test]
fn a_collector_hears_its_own_thread_while_neighbours_register() {
    let sites: &'static [fn()] = Box::leak(Box::new(
        sites!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61 62 63 64 65 66 67 68 69 70 71 72 73 74 75 76 77 78 79 80 81 82 83 84 85 86 87 88 89 90 91 92 93 94 95 96 97 98 99 100 101 102 103 104 105 106 107 108 109 110 111 112 113 114 115 116 117 118 119 120 121 122 123 124 125 126 127 128 129 130 131 132 133 134 135 136 137 138 139 140 141 142 143 144 145 146 147 148 149 150 151 152 153 154 155 156 157 158 159 160 161 162 163 164 165 166 167 168 169 170 171 172 173 174 175 176 177 178 179 180 181 182 183 184 185 186 187 188 189 190 191),
    ));
    let stop = Arc::new(AtomicBool::new(false));
    let neighbours: Vec<_> = (0..2).map(|_| churn(stop.clone())).collect();

    // Bystanders fire the same callsite as the collector at the same moment, with no subscriber
    // of their own, as an unrelated test reaching shared code does.
    let bystanders = 3;
    let start = Arc::new(Barrier::new(bystanders + 1));
    let others: Vec<_> = (0..bystanders)
        .map(|_| {
            let start = start.clone();
            std::thread::spawn(move || {
                for site in sites {
                    start.wait();
                    site();
                }
            })
        })
        .collect();

    let mut missed = 0;
    for site in sites {
        let (logs, guard) = log_collector();
        start.wait();
        site();
        drop(guard);
        if logs.lock().expect("the log mutex").is_empty() {
            missed += 1;
        }
    }

    stop.store(true, Ordering::Relaxed);
    for t in neighbours.into_iter().chain(others) {
        t.join().expect("a neighbour thread");
    }
    assert_eq!(
        missed,
        0,
        "{missed} of {} first-fired `info!` callsites never reached the collector on its own thread",
        sites.len()
    );
}
