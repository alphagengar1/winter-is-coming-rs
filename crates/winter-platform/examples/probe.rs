//! Prints what winter-platform sees, then follows changes for 20 s. Run on a Mac:
//! `cargo run -p winter-platform --example probe`
//! Try: move and resize windows, switch Spaces, minimize a window, lock the screen, unplug power.

#[cfg(target_os = "macos")]
fn main() {
    use objc2::MainThreadMarker;
    use objc2_foundation::{NSDate, NSRunLoop};
    use std::time::Instant;
    use winter_platform::*;

    let mtm = MainThreadMarker::new().expect("run on the main thread");
    let events = SystemEvents::new(mtm);
    events.set_handler(|e| println!("event: {e:?}"));
    let ds = displays(mtm);
    println!("primary height {}", primary_display_height());
    for d in &ds {
        println!("display {d:?}");
    }
    let mut source = SystemWindowSource::new(&events);
    let mut dock = DockTracker::new(false);
    let mut cursor = CursorTracker::new();
    let mut sched = PollScheduler::new();
    let mut polls = 0u32;
    let mut poll_ns = 0u128;
    let start = Instant::now();
    let mut last_print = 0.0;
    let dt = 1.0 / 60.0;
    while start.elapsed().as_secs_f64() < 20.0 {
        // Let notifications arrive
        NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(dt));
        cursor.update(dt);
        if sched.tick(dt, CursorTracker::mouse_down()).is_some() {
            let t0 = Instant::now();
            let changed = source.poll();
            let ws = source.windows();
            poll_ns += t0.elapsed().as_nanos();
            polls += 1;
            if changed {
                sched.note_change();
                println!("{} windows, front: {:?}", ws.len(), ws.first());
            }
        }
        let t = start.elapsed().as_secs_f64();
        if t - last_print >= 2.0 {
            last_print = t;
            let c = cursor.motion();
            println!(
                "cursor ({:.0}, {:.0}) speed {:.0} typing {} | dock {:?} | {:?} | Space change {:.1} s ago | {polls} polls, {:.2} ms avg",
                c.x, c.y, c.speed(), cursor.typing(), dock.snow_rect(mtm, &ds),
                read_power(events.suspended()), events.since_space_change(),
                poll_ns as f64 / polls.max(1) as f64 / 1e6
            );
        }
    }
    if let Some(w) = source.windows().first() {
        println!("front window {} exists: {}, classify after 1 s: {:?}", w.id, source.still_exists(w.id), source.classify(w.id, 1.0));
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("probe runs on macOS only");
}
